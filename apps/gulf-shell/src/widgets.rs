use crate::companion::{CompanionMood, CompanionState};
use crate::config::{self, AppearanceConfig};
use crate::sysinfo::{self, CpuSample};
use crate::theme;
use gtk::cairo::LineCap;
use gtk::prelude::*;
use gtk::{
    glib, Align, Application, ApplicationWindow, Box as GtkBox, CheckButton, DrawingArea, Label,
    Orientation, Overlay,
};
use gtk4 as gtk;
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use serde::{Deserialize, Serialize};
use std::cell::{Cell, RefCell};
use std::env;
use std::f64::consts::PI;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

const OPEN_METEO_URL: &str =
    "https://api.open-meteo.com/v1/forecast?latitude=26.2285&longitude=50.5860&current_weather=true";

thread_local! {
    static WEATHER_DISPATCHER: RefCell<Option<Rc<dyn Fn(Option<WeatherData>)>>> = const { RefCell::new(None) };
}

#[derive(Debug, Clone)]
struct WeatherData {
    temp_c: f64,
    weather_code: i32,
    is_day: bool,
}

#[derive(Debug, Deserialize)]
struct OpenMeteoResponse {
    current_weather: Option<OpenMeteoCurrent>,
}

#[derive(Debug, Deserialize)]
struct OpenMeteoCurrent {
    temperature: f64,
    weathercode: i32,
    #[serde(default = "default_is_day")]
    is_day: i32,
}

fn default_is_day() -> i32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct TaskItem {
    #[serde(default)]
    title: String,
    #[serde(default)]
    checked: bool,
}

#[derive(Clone)]
pub struct TasksWidgetHandle {
    reload_fn: Rc<dyn Fn()>,
}

impl TasksWidgetHandle {
    pub fn reload(&self) {
        (self.reload_fn)();
    }
}

#[derive(Clone)]
pub struct DesktopWidgetsHandle {
    pub tasks: TasksWidgetHandle,
    clock_card: GtkBox,
    weather_card: GtkBox,
    stats_card: GtkBox,
    tasks_card: GtkBox,
    clock_24h: Rc<Cell<bool>>,
    refresh_clock_fn: Rc<dyn Fn()>,
    ring_area: DrawingArea,
    ring_accent: Rc<Cell<(f64, f64, f64)>>,
    ring_dark: Rc<Cell<bool>>,
}

impl DesktopWidgetsHandle {
    pub fn apply_appearance(&self, cfg: &AppearanceConfig) {
        self.clock_card.set_visible(cfg.show_widget_clock);
        self.weather_card.set_visible(cfg.show_widget_weather);
        self.stats_card.set_visible(cfg.show_widget_stats);
        self.tasks_card.set_visible(cfg.show_widget_tasks);

        self.clock_24h.set(cfg.clock_24h);
        (self.refresh_clock_fn)();

        self.ring_accent.set(theme::accent_rgb(&cfg.accent_color));
        self.ring_dark.set(theme::resolve_is_dark(&cfg.theme_mode));
        self.ring_area.queue_draw();
    }
}

pub fn build_desktop_widgets(app: &Application, companion: CompanionState) -> DesktopWidgetsHandle {
    let window = ApplicationWindow::builder()
        .application(app)
        .title("Gulf OS Widgets")
        .decorated(false)
        .build();
    window.add_css_class("transparent-window");

    window.init_layer_shell();
    window.set_namespace(Some("gulf-shell-widgets"));
    window.set_layer(Layer::Bottom);
    window.set_anchor(Edge::Right, true);
    window.set_margin(Edge::Right, 20);
    window.set_exclusive_zone(0);
    window.set_keyboard_mode(KeyboardMode::OnDemand);

    let stack = GtkBox::new(Orientation::Vertical, 12);
    stack.add_css_class("widgets-stack");
    stack.set_width_request(260);
    stack.set_valign(Align::Center);

    let clock_24h = Rc::new(Cell::new(true));
    let ring_accent = Rc::new(Cell::new(theme::accent_rgb("teal")));
    let ring_dark = Rc::new(Cell::new(false));

    let (clock_card, refresh_clock_fn) = build_clock_card(clock_24h.clone());
    let weather_card = build_weather_card();
    let (stats_card, ring_area) =
        build_stats_card(companion.clone(), ring_accent.clone(), ring_dark.clone());
    let (tasks_card, tasks_handle) = build_tasks_card(companion);

    stack.append(&clock_card);
    stack.append(&weather_card);
    stack.append(&stats_card);
    stack.append(&tasks_card);

    window.set_child(Some(&stack));
    window.present();

    DesktopWidgetsHandle {
        tasks: tasks_handle,
        clock_card,
        weather_card,
        stats_card,
        tasks_card,
        clock_24h,
        refresh_clock_fn,
        ring_area,
        ring_accent,
        ring_dark,
    }
}

// ============================================================================
// Card 1: Clock & Location
// ============================================================================

fn build_clock_card(clock_24h: Rc<Cell<bool>>) -> (GtkBox, Rc<dyn Fn()>) {
    let card = GtkBox::new(Orientation::Vertical, 2);
    card.add_css_class("widget-card");
    card.add_css_class("widget-clock-card");

    let time_label = Label::new(Some("00:00"));
    time_label.add_css_class("widget-clock-time");
    time_label.set_halign(Align::Start);

    let date_label = Label::new(Some("Friday, Jan 1"));
    date_label.add_css_class("widget-clock-date");
    date_label.set_halign(Align::Start);

    let loc_label = Label::new(Some("Manama, Bahrain"));
    loc_label.add_css_class("widget-clock-loc");
    loc_label.set_halign(Align::Start);

    card.append(&time_label);
    card.append(&date_label);
    card.append(&loc_label);

    let refresh_fn: Rc<dyn Fn()> = {
        let t_lbl = time_label.clone();
        let d_lbl = date_label.clone();
        let c24 = clock_24h;
        Rc::new(move || {
            if let Ok(now) = glib::DateTime::now_local() {
                let fmt = if c24.get() { "%H:%M" } else { "%-I:%M %p" };
                if let Ok(t) = now.format(fmt) {
                    t_lbl.set_text(&t);
                }
                if let Ok(d) = now.format("%A, %b %-d") {
                    d_lbl.set_text(&d);
                }
            }
        })
    };

    refresh_fn();
    let timer_fn = refresh_fn.clone();
    glib::timeout_add_seconds_local(10, move || {
        timer_fn();
        glib::ControlFlow::Continue
    });

    (card, refresh_fn)
}

// ============================================================================
// Card 2: Weather (Open-Meteo via background curl every 30 min)
// ============================================================================

fn build_weather_card() -> GtkBox {
    let card = GtkBox::new(Orientation::Horizontal, 12);
    card.add_css_class("widget-card");
    card.add_css_class("widget-weather-card");
    card.set_valign(Align::Center);

    let glyph_label = Label::new(Some("☁"));
    glyph_label.add_css_class("widget-weather-glyph");
    glyph_label.set_valign(Align::Center);

    let info_box = GtkBox::new(Orientation::Vertical, 2);
    info_box.set_valign(Align::Center);
    info_box.set_hexpand(true);

    let title_label = Label::new(Some("Manama • --°C"));
    title_label.add_css_class("widget-weather-title");
    title_label.set_halign(Align::Start);

    let cond_label = Label::new(Some("Offline"));
    cond_label.add_css_class("widget-weather-cond");
    cond_label.set_halign(Align::Start);

    info_box.append(&title_label);
    info_box.append(&cond_label);

    card.append(&glyph_label);
    card.append(&info_box);

    WEATHER_DISPATCHER.with(|slot| {
        let g_lbl = glyph_label.clone();
        let t_lbl = title_label.clone();
        let c_lbl = cond_label.clone();
        *slot.borrow_mut() = Some(Rc::new(move |data: Option<WeatherData>| {
            if let Some(w) = data {
                let (glyph, desc) = weather_code_info(w.weather_code, w.is_day);
                g_lbl.set_text(glyph);
                t_lbl.set_text(&format!("Manama • {}°C", w.temp_c.round() as i32));
                c_lbl.set_text(desc);
            } else {
                g_lbl.set_text("☁");
                t_lbl.set_text("Manama • --°C");
                c_lbl.set_text("Offline");
            }
        }));
    });

    thread::spawn(move || loop {
        let fetched = fetch_open_meteo();
        glib::MainContext::default().invoke(move || {
            WEATHER_DISPATCHER.with(|slot| {
                if let Some(cb) = slot.borrow().as_ref() {
                    cb(fetched);
                }
            });
        });
        thread::sleep(Duration::from_secs(1800));
    });

    card
}

fn fetch_open_meteo() -> Option<WeatherData> {
    let out = Command::new("curl")
        .args(["-s", "--max-time", "5", OPEN_METEO_URL])
        .output()
        .ok()?;
    if !out.status.success() || out.stdout.is_empty() {
        return None;
    }
    let parsed: OpenMeteoResponse = serde_json::from_slice(&out.stdout).ok()?;
    let cw = parsed.current_weather?;
    Some(WeatherData {
        temp_c: cw.temperature,
        weather_code: cw.weathercode,
        is_day: cw.is_day != 0,
    })
}

fn weather_code_info(code: i32, is_day: bool) -> (&'static str, &'static str) {
    match code {
        0 => (if is_day { "☀" } else { "🌙" }, "Clear Sky"),
        1 => (if is_day { "🌤" } else { "🌙" }, "Mostly Clear"),
        2 => ("⛅", "Partly Cloudy"),
        3 => ("☁", "Overcast"),
        45 | 48 => ("🌫", "Foggy"),
        51 | 53 | 55 | 56 | 57 => ("🌦", "Drizzle"),
        61 | 63 | 65 | 66 | 67 | 80 | 81 | 82 => ("🌧", "Rain"),
        71 | 73 | 75 | 77 | 85 | 86 => ("❄", "Snow"),
        95 | 96 | 99 => ("⛈", "Thunderstorm"),
        _ => ("⛅", "Fair"),
    }
}

// ============================================================================
// Card 3: System Stats (Cairo RAM ring + RAM / CPU / Storage)
// ============================================================================

fn build_stats_card(
    companion: CompanionState,
    ring_accent: Rc<Cell<(f64, f64, f64)>>,
    ring_dark: Rc<Cell<bool>>,
) -> (GtkBox, DrawingArea) {
    let card = GtkBox::new(Orientation::Horizontal, 14);
    card.add_css_class("widget-card");
    card.add_css_class("widget-stats-card");
    card.set_valign(Align::Center);

    let ram_percent = Rc::new(Cell::new(0.0_f64));
    let prev_cpu: Rc<Cell<Option<CpuSample>>> = Rc::new(Cell::new(sysinfo::read_cpu_sample()));
    let last_ram_warn: Rc<Cell<Option<Instant>>> = Rc::new(Cell::new(None));

    let ring_overlay = Overlay::new();
    ring_overlay.set_valign(Align::Center);

    let ring_area = DrawingArea::new();
    ring_area.set_content_width(66);
    ring_area.set_content_height(66);

    {
        let ram_pct_c = ram_percent.clone();
        let accent_c = ring_accent;
        let dark_c = ring_dark;
        ring_area.set_draw_func(move |_, cr, width, height| {
            let w = width as f64;
            let h = height as f64;
            let cx = w / 2.0;
            let cy = h / 2.0;
            let stroke = 6.0;
            let radius = (w.min(h) / 2.0) - stroke;
            if radius <= 1.0 {
                return;
            }

            // Track ring
            cr.set_line_width(stroke);
            cr.set_line_cap(LineCap::Round);
            if dark_c.get() {
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.16);
            } else {
                cr.set_source_rgba(0.059, 0.090, 0.165, 0.12);
            }
            cr.arc(cx, cy, radius, 0.0, 2.0 * PI);
            let _ = cr.stroke();

            // Dynamic accent progress arc
            let frac = (ram_pct_c.get() / 100.0).clamp(0.0, 1.0);
            if frac > 0.005 {
                let start = -PI / 2.0;
                let end = start + (2.0 * PI * frac);
                let (r, g, b) = accent_c.get();
                cr.set_source_rgba(r, g, b, 0.96);
                cr.arc(cx, cy, radius, start, end);
                let _ = cr.stroke();
            }
        });
    }

    let ring_pct_label = Label::new(Some("0%"));
    ring_pct_label.add_css_class("widget-ring-pct");
    ring_pct_label.set_halign(Align::Center);
    ring_pct_label.set_valign(Align::Center);

    ring_overlay.set_child(Some(&ring_area));
    ring_overlay.add_overlay(&ring_pct_label);

    let metrics_box = GtkBox::new(Orientation::Vertical, 4);
    metrics_box.set_valign(Align::Center);
    metrics_box.set_hexpand(true);

    let ram_label = Label::new(Some("RAM: -- MB"));
    ram_label.add_css_class("widget-stat-line");
    ram_label.set_halign(Align::Start);

    let cpu_label = Label::new(Some("CPU: 0%"));
    cpu_label.add_css_class("widget-stat-line");
    cpu_label.set_halign(Align::Start);

    let storage_label = Label::new(Some("Storage: -- GB Free"));
    storage_label.add_css_class("widget-stat-line");
    storage_label.set_halign(Align::Start);

    metrics_box.append(&ram_label);
    metrics_box.append(&cpu_label);
    metrics_box.append(&storage_label);

    card.append(&ring_overlay);
    card.append(&metrics_box);

    let refresh_stats = {
        let ram_pct_c = ram_percent.clone();
        let prev_cpu_c = prev_cpu.clone();
        let last_warn_c = last_ram_warn.clone();
        let comp_c = companion.clone();
        let ring_area_c = ring_area.clone();
        let ring_pct_lbl = ring_pct_label.clone();
        let ram_lbl = ram_label.clone();
        let cpu_lbl = cpu_label.clone();
        let storage_lbl = storage_label.clone();
        move || {
            let ram = sysinfo::read_ram_stats();
            ram_pct_c.set(ram.percent);
            ring_pct_lbl.set_text(&format!("{}%", ram.percent.round() as u32));
            ram_lbl.set_text(&format!("RAM: {} MB", ram.used_mb));
            ram_lbl.set_tooltip_text(Some(&format!(
                "RAM: {} / {} MB ({:.0}%)",
                ram.used_mb, ram.total_mb, ram.percent
            )));
            ring_area_c.queue_draw();

            // Throttled >85% RAM warning on the 2D Companion (at most once every 5 minutes)
            if ram.percent > 85.0 {
                let now = Instant::now();
                let should_warn = match last_warn_c.get() {
                    None => true,
                    Some(prev) => now.duration_since(prev) >= Duration::from_secs(300),
                };
                if should_warn {
                    last_warn_c.set(Some(now));
                    comp_c.say_with_mood("RAM is high!", CompanionMood::Worried);
                }
            } else if ram.percent < 75.0 {
                // Allow re-warning promptly once memory recovers and spikes again later
                if let Some(prev) = last_warn_c.get() {
                    if Instant::now().duration_since(prev) >= Duration::from_secs(60) {
                        last_warn_c.set(None);
                    }
                }
            }

            if let Some(cur_cpu) = sysinfo::read_cpu_sample() {
                let pct = if let Some(prev) = prev_cpu_c.get() {
                    sysinfo::cpu_usage_percent(prev, cur_cpu)
                } else {
                    0.0
                };
                prev_cpu_c.set(Some(cur_cpu));
                cpu_lbl.set_text(&format!("CPU: {}%", pct.round() as u32));
            }

            let free_gb = sysinfo::read_storage_free_gb();
            storage_lbl.set_text(&format!("Storage: {:.1} GB Free", free_gb));

            glib::ControlFlow::Continue
        }
    };

    let _ = refresh_stats();
    glib::timeout_add_seconds_local(3, refresh_stats);

    (card, ring_area)
}

// ============================================================================
// Card 4: Interactive Tasks (persisted to ~/.config/gulf-os/tasks.json)
// ============================================================================

fn tasks_file_path() -> PathBuf {
    let home = env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    PathBuf::from(home).join(".config/gulf-os/tasks.json")
}

fn default_tasks() -> Vec<TaskItem> {
    vec![
        TaskItem {
            title: "Review Gulf OS Specs".to_string(),
            checked: true,
        },
        TaskItem {
            title: "Translate Arabic UI".to_string(),
            checked: false,
        },
        TaskItem {
            title: "Team Sync".to_string(),
            checked: false,
        },
    ]
}

fn load_or_seed_tasks() -> Vec<TaskItem> {
    let path = tasks_file_path();
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(items) = serde_json::from_str::<Vec<TaskItem>>(&raw) {
            return items;
        }
    }
    let seeded = default_tasks();
    save_tasks(&seeded);
    seeded
}

fn save_tasks(tasks: &[TaskItem]) {
    let path = tasks_file_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(tasks) {
        let _ = fs::write(&path, format!("{}\n", json));
    }
    let pending = tasks.iter().filter(|t| !t.checked).count();
    config::sync_greeter_meta(pending);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompleteTaskResult {
    Completed { title: String, remaining: usize },
    AlreadyDone { title: String },
    NotFound,
}

/// Appends a new unchecked task to `tasks.json`, syncs `meta.json`, and returns `(title, pending_count)`.
pub fn add_task(raw_title: &str) -> Option<(String, usize)> {
    let title = raw_title.trim().to_string();
    if title.is_empty() {
        return None;
    }
    let mut tasks = load_or_seed_tasks();
    tasks.push(TaskItem {
        title: title.clone(),
        checked: false,
    });
    save_tasks(&tasks);
    let pending = tasks.iter().filter(|t| !t.checked).count();
    Some((title, pending))
}

/// Marks the best matching task (by keyword, case-insensitive) as completed,
/// saves `tasks.json`, and syncs `meta.json`.
pub fn complete_task_by_keyword(raw_keyword: &str) -> CompleteTaskResult {
    let needle = raw_keyword.trim().to_lowercase();
    if needle.is_empty() {
        return CompleteTaskResult::NotFound;
    }
    let mut tasks = load_or_seed_tasks();

    // Prefer an unchecked exact match, then unchecked substring match
    let target_idx = tasks
        .iter()
        .position(|t| !t.checked && t.title.trim().to_lowercase() == needle)
        .or_else(|| {
            tasks
                .iter()
                .position(|t| !t.checked && t.title.to_lowercase().contains(&needle))
        });

    if let Some(idx) = target_idx {
        tasks[idx].checked = true;
        let title = tasks[idx].title.clone();
        save_tasks(&tasks);
        let remaining = tasks.iter().filter(|t| !t.checked).count();
        return CompleteTaskResult::Completed { title, remaining };
    }

    // Check if it already exists and is completed
    if let Some(existing) = tasks.iter().find(|t| {
        t.title.trim().to_lowercase() == needle || t.title.to_lowercase().contains(&needle)
    }) {
        return CompleteTaskResult::AlreadyDone {
            title: existing.title.clone(),
        };
    }

    CompleteTaskResult::NotFound
}

/// Removes the best matching task (by keyword, case-insensitive),
/// saves `tasks.json`, and syncs `meta.json`.
pub fn remove_task_by_keyword(raw_keyword: &str) -> Option<(String, usize)> {
    let needle = raw_keyword.trim().to_lowercase();
    if needle.is_empty() {
        return None;
    }
    let mut tasks = load_or_seed_tasks();

    let target_idx = tasks
        .iter()
        .position(|t| t.title.trim().to_lowercase() == needle)
        .or_else(|| {
            tasks
                .iter()
                .position(|t| t.title.to_lowercase().contains(&needle))
        })?;

    let removed = tasks.remove(target_idx);
    save_tasks(&tasks);
    let pending = tasks.iter().filter(|t| !t.checked).count();
    Some((removed.title, pending))
}

/// Immediately loads/seeds tasks and syncs privacy-safe `meta.json` (`pending_tasks` count only)
/// to `/var/lib/gulf-os/greeter-state/meta.json` on `gulf-shell` startup.
pub fn sync_tasks_meta_now() {
    let tasks = load_or_seed_tasks();
    let pending = tasks.iter().filter(|t| !t.checked).count();
    config::sync_greeter_meta(pending);
}

/// Appends quick notes captured from `gulf-greeter` as new unchecked tasks in `tasks.json`.
pub fn append_quick_notes(lines: &[String]) -> usize {
    let mut tasks = load_or_seed_tasks();
    let mut added = 0usize;
    for line in lines {
        let trimmed = line.trim();
        if !trimmed.is_empty() {
            tasks.push(TaskItem {
                title: trimmed.to_string(),
                checked: false,
            });
            added += 1;
        }
    }
    if added > 0 {
        save_tasks(&tasks);
    }
    added
}

fn build_tasks_card(companion: CompanionState) -> (GtkBox, TasksWidgetHandle) {
    let card = GtkBox::new(Orientation::Vertical, 8);
    card.add_css_class("widget-card");
    card.add_css_class("widget-tasks-card");

    let initial_tasks = load_or_seed_tasks();
    config::sync_greeter_meta(initial_tasks.iter().filter(|t| !t.checked).count());
    let tasks = Rc::new(RefCell::new(initial_tasks));

    let header_row = GtkBox::new(Orientation::Horizontal, 6);
    let title = Label::new(Some("Tasks"));
    title.add_css_class("widget-tasks-title");
    title.set_halign(Align::Start);
    title.set_hexpand(true);

    let count_label = Label::new(None);
    count_label.add_css_class("widget-tasks-count");
    count_label.set_halign(Align::End);

    header_row.append(&title);
    header_row.append(&count_label);
    card.append(&header_row);

    let list_box = GtkBox::new(Orientation::Vertical, 6);
    card.append(&list_box);

    let update_count = {
        let tasks_c = tasks.clone();
        let cnt_lbl = count_label.clone();
        Rc::new(move || {
            let list = tasks_c.borrow();
            let done = list.iter().filter(|t| t.checked).count();
            cnt_lbl.set_text(&format!("{}/{}", done, list.len()));
        })
    };

    let render_list = {
        let tasks_c = tasks.clone();
        let list_box_c = list_box.clone();
        let update_cnt_c = update_count.clone();
        let comp_c = companion.clone();
        Rc::new(move || {
            while let Some(child) = list_box_c.first_child() {
                list_box_c.remove(&child);
            }

            let snapshot = tasks_c.borrow().clone();
            for (idx, item) in snapshot.into_iter().enumerate() {
                let check = CheckButton::with_label(&item.title);
                check.add_css_class("widget-task-check");
                check.set_active(item.checked);
                if item.checked {
                    check.add_css_class("task-done");
                }

                let tasks_inner = tasks_c.clone();
                let update_cnt_inner = update_cnt_c.clone();
                let comp_inner = comp_c.clone();
                check.connect_toggled(move |btn| {
                    let active = btn.is_active();
                    if active {
                        btn.add_css_class("task-done");
                    } else {
                        btn.remove_css_class("task-done");
                    }
                    let remaining = {
                        let mut list = tasks_inner.borrow_mut();
                        if let Some(t) = list.get_mut(idx) {
                            t.checked = active;
                        }
                        save_tasks(&list);
                        list.iter().filter(|t| !t.checked).count()
                    };
                    update_cnt_inner();

                    if active {
                        let leveled_up = comp_inner.award_xp(10).is_some();
                        if !leveled_up {
                            let msg = if remaining == 0 {
                                "All tasks done! 🎉".to_string()
                            } else {
                                format!("Nice! {} left", remaining)
                            };
                            comp_inner.say_with_mood(&msg, CompanionMood::Happy);
                        }
                    }
                });

                list_box_c.append(&check);
            }

            update_cnt_c();
        })
    };

    render_list();

    let handle = TasksWidgetHandle {
        reload_fn: {
            let tasks_c = tasks.clone();
            let render_c = render_list.clone();
            Rc::new(move || {
                let fresh = load_or_seed_tasks();
                config::sync_greeter_meta(fresh.iter().filter(|t| !t.checked).count());
                *tasks_c.borrow_mut() = fresh;
                render_c();
            })
        },
    };

    (card, handle)
}
