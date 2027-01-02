use crate::companion::{self, CompanionState};
use crate::config::AppearanceConfig;
use crate::desktop_entries::{build_icon_image, find_entry_for_app_id, spawn_detached, DesktopEntry};
use crate::ipc::OverlayKind;
use crate::niri::{self, KeyboardLayouts, NiriSnapshot, NiriWindow, NiriWorkspace, MINIMIZED_WORKSPACE_NAME};
use crate::sysinfo::{self, NetKind};
use gtk::prelude::*;
use gtk::{
    gdk, glib, Align, Application, ApplicationWindow, Box as GtkBox, Button, CenterBox,
    DrawingArea, EventControllerMotion, GestureClick, IconTheme, Image, Label, Orientation,
    Overlay, Popover, PositionType, Separator,
};
use gtk4 as gtk;
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::fs;
use std::rc::Rc;
use std::time::{Duration, Instant};

const SEARCH_CLOSE_DEBOUNCE_MS: u64 = 240;

struct PinnedApp {
    name: &'static str,
    match_tokens: &'static [&'static str],
    icon_candidates: &'static [&'static str],
    cmd: &'static [&'static str],
}

const PINNED_APPS: &[PinnedApp] = &[
    PinnedApp {
        name: "Brave Browser",
        match_tokens: &["brave"],
        icon_candidates: &["brave-browser", "brave-desktop", "web-browser"],
        cmd: &["brave-browser", "--ozone-platform=wayland"],
    },
    PinnedApp {
        name: "Gulf Settings",
        match_tokens: &["gulf-settings", "org.gulfos.settings"],
        icon_candidates: &["gulf-settings", "preferences-system", "applications-system"],
        cmd: &["gulf-settings"],
    },
    PinnedApp {
        name: "Terminal",
        match_tokens: &["foot"],
        icon_candidates: &["foot", "utilities-terminal"],
        cmd: &["foot"],
    },
];

/// Returns `true` for app IDs that must never appear as running icons in the Dock.
pub fn is_dock_excluded_app_id(app_id: Option<&str>) -> bool {
    let Some(raw) = app_id else {
        return false;
    };
    let lower = raw.trim().to_ascii_lowercase();
    lower == "gulf-launcher" || lower == "org.gulfos.launcher"
}

/// Filters out excluded overlay/launcher windows from the Dock window list.
pub fn filter_dock_windows(windows: &[NiriWindow]) -> Vec<&NiriWindow> {
    windows
        .iter()
        .filter(|w| !is_dock_excluded_app_id(w.app_id.as_deref()))
        .collect()
}

/// Extracts the single-character process state from `/proc/<pid>/stat` (handles spaces/parens).
pub fn parse_proc_stat_state(stat_line: &str) -> Option<char> {
    let (_, after_comm) = stat_line.rsplit_once(')')?;
    after_comm.chars().find(|c| !c.is_whitespace())
}

/// Returns `true` only for live process states (rejects zombies `Z` and dead `X`/`x`).
pub fn is_live_proc_state(state: char) -> bool {
    !matches!(state, 'Z' | 'X' | 'x')
}

fn find_live_pids_by_comm(comm_name: &str) -> Vec<u32> {
    let Ok(entries) = fs::read_dir("/proc") else {
        return Vec::new();
    };
    let mut pids = Vec::new();
    for entry in entries.flatten() {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let Ok(pid) = name.parse::<u32>() else {
            continue;
        };
        let dir = entry.path();
        let Ok(comm) = fs::read_to_string(dir.join("comm")) else {
            continue;
        };
        if comm.trim() != comm_name {
            continue;
        }
        let Ok(stat) = fs::read_to_string(dir.join("stat")) else {
            continue;
        };
        if parse_proc_stat_state(&stat).is_some_and(is_live_proc_state) {
            pids.push(pid);
        }
    }
    pids
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DockClickAction {
    Launch,
    Minimize(u64),
    Restore {
        window_id: u64,
        target_ws_ref: String,
    },
    Focus(u64),
}

fn minimized_workspace_id(workspaces: &[NiriWorkspace]) -> Option<u64> {
    workspaces
        .iter()
        .find(|ws| ws.name.as_deref() == Some(MINIMIZED_WORKSPACE_NAME))
        .map(|ws| ws.id)
}

fn active_restore_workspace_ref(workspaces: &[NiriWorkspace]) -> String {
    let target = workspaces
        .iter()
        .find(|ws| ws.is_focused && ws.name.as_deref() != Some(MINIMIZED_WORKSPACE_NAME))
        .or_else(|| {
            workspaces
                .iter()
                .find(|ws| ws.is_active && ws.name.as_deref() != Some(MINIMIZED_WORKSPACE_NAME))
        })
        .or_else(|| {
            workspaces
                .iter()
                .find(|ws| ws.name.as_deref() != Some(MINIMIZED_WORKSPACE_NAME))
        });

    if let Some(ws) = target {
        if let Some(name) = ws.name.as_deref().filter(|n| !n.is_empty()) {
            return name.to_string();
        }
        if ws.idx > 0 {
            return ws.idx.to_string();
        }
    }
    "main".to_string()
}

/// Pure click state machine for Dock icons:
/// 1. Not running -> launch detached.
/// 2. Focused on active workspace -> move to `gulf-minimized` (`--focus false`).
/// 3. Unfocused visible window -> focus it.
/// 4. Minimized on `gulf-minimized` -> move back to active workspace and focus it.
pub fn decide_dock_click(
    matching_windows: &[&NiriWindow],
    workspaces: &[NiriWorkspace],
    minimized_ids: &HashSet<u64>,
) -> DockClickAction {
    if matching_windows.is_empty() {
        return DockClickAction::Launch;
    }

    let min_ws_id = minimized_workspace_id(workspaces);
    let is_minimized = |w: &NiriWindow| {
        min_ws_id.is_some_and(|mid| w.workspace_id == Some(mid)) || minimized_ids.contains(&w.id)
    };

    if let Some(focused) = matching_windows
        .iter()
        .find(|w| w.is_focused && !is_minimized(w))
    {
        return DockClickAction::Minimize(focused.id);
    }

    if let Some(visible) = matching_windows.iter().find(|w| !is_minimized(w)) {
        return DockClickAction::Focus(visible.id);
    }

    let target_ws_ref = active_restore_workspace_ref(workspaces);
    DockClickAction::Restore {
        window_id: matching_windows[0].id,
        target_ws_ref,
    }
}

#[derive(Clone)]
pub struct BottomShelf {
    window: ApplicationWindow,
    shortcuts_btn: Button,
    ai_btn: Button,
    search_btn: Button,
    launcher_btn: Button,
    dock_pill: GtkBox,
    status_pill: GtkBox,
    dock_items_box: GtkBox,
    net_icon: Image,
    net_btn: Button,
    bat_btn: Button,
    bat_icon: Image,
    bat_label: Label,
    lang_btn: Button,
    clock_label: Label,
    desktop_entries: Rc<RefCell<Vec<DesktopEntry>>>,
    last_windows: Rc<RefCell<Vec<NiriWindow>>>,
    last_workspaces: Rc<RefCell<Vec<NiriWorkspace>>>,
    minimized_ids: Rc<RefCell<HashSet<u64>>>,
    search_was_open: Rc<Cell<bool>>,
    last_search_closed_at: Rc<Cell<Option<Instant>>>,
    last_search_toggle_at: Rc<Cell<Option<Instant>>>,
    clock_24h: Rc<Cell<bool>>,
    dock_icon_size: Rc<Cell<i32>>,
}

impl BottomShelf {
    pub fn new<F, S, T>(
        app: &Application,
        desktop_entries: Rc<RefCell<Vec<DesktopEntry>>>,
        companion_state: CompanionState,
        on_toggle: F,
        on_open_studio: S,
        on_quick_timer: T,
    ) -> Self
    where
        F: Fn(OverlayKind) + 'static,
        S: Fn() + 'static,
        T: Fn() + 'static,
    {
        let on_toggle = Rc::new(on_toggle);
        let on_open_studio = Rc::new(on_open_studio);
        let on_quick_timer = Rc::new(on_quick_timer);

        let window = ApplicationWindow::builder()
            .application(app)
            .title("Gulf OS Shelf")
            .decorated(false)
            .build();
        window.add_css_class("transparent-window");

        window.init_layer_shell();
        window.set_namespace(Some("gulf-shell-shelf"));
        window.set_layer(Layer::Top);
        window.set_anchor(Edge::Bottom, true);
        window.set_anchor(Edge::Left, true);
        window.set_anchor(Edge::Right, true);
        window.set_exclusive_zone(60);
        window.set_margin(Edge::Bottom, 8);
        window.set_margin(Edge::Left, 12);
        window.set_margin(Edge::Right, 12);
        window.set_keyboard_mode(KeyboardMode::None);

        let root = CenterBox::new();
        root.set_hexpand(true);

        // ====================================================================
        // Left: Frosted-Glass Cluster (⌘ Shortcuts | ✦ Gulf AI | Gulf Search)
        // ====================================================================
        let left_box = GtkBox::new(Orientation::Horizontal, 8);
        left_box.set_valign(Align::End);

        let shortcuts_btn = Button::with_label("⌘ Shortcuts");
        shortcuts_btn.set_widget_name("shortcuts-pill");
        shortcuts_btn.add_css_class("shelf-outer-pill");
        shortcuts_btn.set_valign(Align::End);
        shortcuts_btn.set_tooltip_text(Some("Quick Shortcuts & Actions"));
        {
            let toggle = on_toggle.clone();
            shortcuts_btn.connect_clicked(move |_| toggle(OverlayKind::Shortcuts));
        }

        let ai_btn = Button::with_label("✦ Gulf AI");
        ai_btn.set_widget_name("gulf-ai-pill");
        ai_btn.add_css_class("shelf-outer-pill");
        ai_btn.set_valign(Align::End);
        ai_btn.set_tooltip_text(Some("Gulf AI (Mod+Ctrl+Space) • FollowAlong (Mod+Shift+A)"));
        {
            let toggle = on_toggle.clone();
            ai_btn.connect_clicked(move |_| toggle(OverlayKind::Ai));
        }

        // Perched 2D RPG Companion sitting neatly above ✦ Gulf AI (unchanged anchor)
        let ai_overlay = Overlay::new();
        ai_overlay.set_valign(Align::End);

        let ai_base_col = GtkBox::new(Orientation::Vertical, 0);
        ai_base_col.set_valign(Align::End);

        let companion_headroom = GtkBox::new(Orientation::Vertical, 0);
        companion_headroom.set_size_request(1, 36);
        companion_headroom.set_visible(companion_state.is_visible());

        ai_base_col.append(&companion_headroom);
        ai_base_col.append(&ai_btn);

        let companion_area = DrawingArea::new();
        companion_area.set_content_width(42);
        companion_area.set_content_height(46);
        {
            let comp_c = companion_state.clone();
            companion_area.set_draw_func(move |_, cr, w, h| {
                let cfg = comp_c.config();
                let frame = comp_c.anim_frame();
                companion::draw_companion(cr, w as f64, h as f64, &cfg, frame);
            });
        }

        let companion_box = GtkBox::new(Orientation::Vertical, 0);
        companion_box.add_css_class("companion-perch-box");
        companion_box.set_halign(Align::Start);
        companion_box.set_valign(Align::Start);
        companion_box.set_margin_start(8);
        companion_box.set_visible(companion_state.is_visible());
        companion_box.append(&companion_area);
        {
            let cfg = companion_state.config();
            companion_box.set_tooltip_text(Some(&format!(
                "{} (Lv. {}) — Double-click to chat • Right-click for menu",
                cfg.display_name(),
                cfg.effective_level()
            )));
        }

        // Hover: cheerful smile + hand-wave animation
        {
            let motion = EventControllerMotion::new();
            let comp_enter = companion_state.clone();
            motion.connect_enter(move |_, _, _| {
                comp_enter.set_hovered(true);
            });
            let comp_leave = companion_state.clone();
            motion.connect_leave(move |_| {
                comp_leave.set_hovered(false);
            });
            companion_area.add_controller(motion);
        }

        // Double-click (left button): toggle Gulf AI Chat overlay directly
        {
            let dbl_click = GestureClick::new();
            dbl_click.set_button(1);
            let toggle = on_toggle.clone();
            dbl_click.connect_pressed(move |_, n_press, _, _| {
                if n_press == 2 {
                    toggle(OverlayKind::Ai);
                }
            });
            companion_area.add_controller(dbl_click);
        }

        // Right-click popover menus on both the perched Companion and ✦ Gulf AI pill
        let companion_vis_label_1 = attach_companion_popover(
            &companion_box,
            companion_state.clone(),
            on_open_studio.clone(),
            on_quick_timer.clone(),
        );
        let companion_vis_label_2 = attach_companion_popover(
            &ai_btn,
            companion_state.clone(),
            on_open_studio.clone(),
            on_quick_timer.clone(),
        );

        ai_overlay.set_child(Some(&ai_base_col));
        ai_overlay.add_overlay(&companion_box);

        // Third pill: Gulf Search (Spotlight launcher `gulf-launcher`)
        let search_btn_content = GtkBox::new(Orientation::Horizontal, 6);
        search_btn_content.set_halign(Align::Center);
        search_btn_content.set_valign(Align::Center);
        let search_icon = Image::from_icon_name("system-search-symbolic");
        search_icon.set_pixel_size(14);
        let search_lbl = Label::new(Some("Gulf Search"));
        search_btn_content.append(&search_icon);
        search_btn_content.append(&search_lbl);

        let search_btn = Button::new();
        search_btn.set_widget_name("gulf-search-pill");
        search_btn.add_css_class("shelf-outer-pill");
        search_btn.set_valign(Align::End);
        search_btn.set_tooltip_text(Some("Gulf Search (Mod+Space)"));
        search_btn.set_child(Some(&search_btn_content));

        left_box.append(&shortcuts_btn);
        left_box.append(&ai_overlay);
        left_box.append(&search_btn);

        // ====================================================================
        // Center: Slim Icon-Forward Dock ([ + ] | [ Pinned & Running Apps ])
        // ====================================================================
        let dock_pill = GtkBox::new(Orientation::Horizontal, 8);
        dock_pill.set_widget_name("dock-pill");
        dock_pill.set_valign(Align::End);

        // Restored Googlebook-style All-Apps Grid on Dock `+`
        let launcher_btn = Button::with_label("+");
        launcher_btn.add_css_class("dock-launcher-btn");
        launcher_btn.set_valign(Align::Center);
        launcher_btn.set_tooltip_text(Some("All Applications (Super)"));
        {
            let toggle = on_toggle.clone();
            launcher_btn.connect_clicked(move |_| toggle(OverlayKind::Launcher));
        }

        let sep = Separator::new(Orientation::Vertical);
        sep.add_css_class("dock-separator");
        sep.set_valign(Align::Center);
        sep.set_size_request(1, 22);

        let dock_items_box = GtkBox::new(Orientation::Horizontal, 8);
        dock_items_box.set_valign(Align::Center);

        dock_pill.append(&launcher_btn);
        dock_pill.append(&sep);
        dock_pill.append(&dock_items_box);

        // ====================================================================
        // Right: 1 floating Status Pill (Network, Battery, EN/AR, Clock)
        // ====================================================================
        let status_pill = GtkBox::new(Orientation::Horizontal, 4);
        status_pill.set_widget_name("status-pill");
        status_pill.set_valign(Align::End);

        let net_icon = Image::from_icon_name("network-offline-symbolic");
        net_icon.set_pixel_size(16);
        let net_btn = Button::new();
        net_btn.add_css_class("status-segment-btn");
        net_btn.set_child(Some(&net_icon));
        {
            let toggle = on_toggle.clone();
            net_btn.connect_clicked(move |_| toggle(OverlayKind::QuickSettings));
        }

        let bat_inner = GtkBox::new(Orientation::Horizontal, 4);
        bat_inner.set_valign(Align::Center);
        let bat_icon = Image::from_icon_name("battery-level-100-symbolic");
        bat_icon.set_pixel_size(16);
        let bat_label = Label::new(Some("100%"));
        bat_inner.append(&bat_icon);
        bat_inner.append(&bat_label);

        let bat_btn = Button::new();
        bat_btn.add_css_class("status-segment-btn");
        bat_btn.set_child(Some(&bat_inner));
        bat_btn.set_visible(false);
        {
            let toggle = on_toggle.clone();
            bat_btn.connect_clicked(move |_| toggle(OverlayKind::QuickSettings));
        }

        let lang_btn = Button::with_label("EN");
        lang_btn.add_css_class("status-lang-btn");
        lang_btn.set_tooltip_text(Some("Keyboard layout (click or Alt+Shift to switch)"));

        let clock_label = Label::new(Some("00:00"));
        clock_label.add_css_class("status-clock-label");
        let clock_btn = Button::new();
        clock_btn.add_css_class("status-segment-btn");
        clock_btn.set_child(Some(&clock_label));
        clock_btn.set_tooltip_text(Some("Quick Settings"));
        {
            let toggle = on_toggle.clone();
            clock_btn.connect_clicked(move |_| toggle(OverlayKind::QuickSettings));
        }

        status_pill.append(&net_btn);
        status_pill.append(&bat_btn);
        status_pill.append(&lang_btn);
        status_pill.append(&clock_btn);

        root.set_start_widget(Some(&left_box));
        root.set_center_widget(Some(&dock_pill));
        root.set_end_widget(Some(&status_pill));

        window.set_child(Some(&root));
        window.present();

        let shelf = Self {
            window,
            shortcuts_btn,
            ai_btn,
            search_btn: search_btn.clone(),
            launcher_btn,
            dock_pill,
            status_pill,
            dock_items_box,
            net_icon,
            net_btn,
            bat_btn,
            bat_icon,
            bat_label,
            lang_btn: lang_btn.clone(),
            clock_label,
            desktop_entries,
            last_windows: Rc::new(RefCell::new(Vec::new())),
            last_workspaces: Rc::new(RefCell::new(Vec::new())),
            minimized_ids: Rc::new(RefCell::new(HashSet::new())),
            search_was_open: Rc::new(Cell::new(false)),
            last_search_closed_at: Rc::new(Cell::new(None)),
            last_search_toggle_at: Rc::new(Cell::new(None)),
            clock_24h: Rc::new(Cell::new(true)),
            dock_icon_size: Rc::new(Cell::new(34)),
        };

        // Race-free toggle for Gulf Search (`gulf-launcher`)
        {
            let shelf_c = shelf.clone();
            search_btn.connect_clicked(move |_| {
                shelf_c.toggle_gulf_search();
            });
        }

        // Language click switches Niri layout, updates badge, and triggers companion speech bubble
        {
            let shelf_c = shelf.clone();
            let comp_c = companion_state.clone();
            lang_btn.connect_clicked(move |_| {
                niri::switch_layout_next();
                shelf_c.refresh_language_now();
                if let Some(layouts) = niri::query_keyboard_layouts() {
                    let (code, _) = niri::short_layout_code(&layouts);
                    comp_c.say(&format!("Switched to {}", code));
                }
            });
        }

        // Initial render of dock, status, and clock
        shelf.rebuild_dock(&[], &[]);
        shelf.refresh_system_status();
        shelf.refresh_clock();

        // Update clock every second
        {
            let shelf_c = shelf.clone();
            glib::timeout_add_seconds_local(1, move || {
                shelf_c.refresh_clock();
                glib::ControlFlow::Continue
            });
        }

        // Update network & battery status every 5 seconds
        {
            let shelf_c = shelf.clone();
            glib::timeout_add_seconds_local(5, move || {
                shelf_c.refresh_system_status();
                glib::ControlFlow::Continue
            });
        }

        // Sync perched companion visibility, tooltip, popover labels, and redraw on state changes
        {
            let comp_c = companion_state.clone();
            let area_c = companion_area.clone();
            let box_c = companion_box.clone();
            let head_c = companion_headroom.clone();
            let vis_l1 = companion_vis_label_1.clone();
            let vis_l2 = companion_vis_label_2.clone();
            companion_state.subscribe(move || {
                let cfg = comp_c.config();
                head_c.set_visible(cfg.visible);
                box_c.set_visible(cfg.visible);
                let toggle_txt = if cfg.visible {
                    "Hide Companion"
                } else {
                    "Show Companion"
                };
                vis_l1.set_text(toggle_txt);
                vis_l2.set_text(toggle_txt);
                box_c.set_tooltip_text(Some(&format!(
                    "{} (Lv. {}) — Double-click to chat • Right-click for menu",
                    cfg.display_name(),
                    cfg.effective_level()
                )));
                if cfg.visible {
                    area_c.queue_draw();
                }
            });
        }

        // Lightweight idle breathing bob, ~4s blink, thinking/happy FX, and config file hot-reload
        {
            let comp_c = companion_state.clone();
            let area_c = companion_area.clone();
            glib::timeout_add_local(Duration::from_millis(80), move || {
                comp_c.advance_tick();
                if comp_c.tick_count() % 30 == 0 {
                    comp_c.reload_if_changed();
                }
                if comp_c.is_visible() {
                    area_c.queue_draw();
                }
                glib::ControlFlow::Continue
            });
        }

        shelf
    }

    /// Race-free toggle for `gulf-launcher` (ignores defunct zombies and focus-loss races).
    pub fn toggle_gulf_search(&self) {
        let now = Instant::now();
        if let Some(prev) = self.last_search_toggle_at.get() {
            if now.duration_since(prev) < Duration::from_millis(120) {
                return;
            }
        }
        self.last_search_toggle_at.set(Some(now));

        let open_windows: Vec<u64> = self
            .last_windows
            .borrow()
            .iter()
            .filter(|w| is_dock_excluded_app_id(w.app_id.as_deref()))
            .map(|w| w.id)
            .collect();
        let live_pids = find_live_pids_by_comm("gulf-launcher");

        if !open_windows.is_empty() || !live_pids.is_empty() {
            for wid in open_windows {
                niri::close_window(wid);
            }
            for pid in live_pids {
                unsafe {
                    libc::kill(pid as libc::pid_t, libc::SIGTERM);
                }
            }
            self.last_search_closed_at.set(Some(now));
            set_css_flag(&self.search_btn, "pill-active", false);
            return;
        }

        // If Gulf Search just dismissed due to focus-loss as this pill was clicked, don't bounce open.
        if let Some(closed_at) = self.last_search_closed_at.get() {
            if now.duration_since(closed_at) < Duration::from_millis(SEARCH_CLOSE_DEBOUNCE_MS) {
                return;
            }
        }

        spawn_detached(&["gulf-launcher".to_string()]);
    }

    pub fn set_active_overlay(&self, active: Option<OverlayKind>) {
        set_css_flag(
            &self.shortcuts_btn,
            "pill-active",
            active == Some(OverlayKind::Shortcuts),
        );
        set_css_flag(
            &self.ai_btn,
            "pill-active",
            matches!(active, Some(OverlayKind::Ai | OverlayKind::FollowAlong)),
        );
        set_css_flag(
            &self.launcher_btn,
            "pill-active",
            active == Some(OverlayKind::Launcher),
        );
        set_css_flag(
            &self.status_pill,
            "pill-active",
            active == Some(OverlayKind::QuickSettings),
        );
    }

    pub fn apply_niri_snapshot(&self, snap: NiriSnapshot) {
        if let Some(layouts) = &snap.layouts {
            self.apply_language(layouts);
        }

        // Track Gulf Search open/close transitions so focus-loss + pill click never double-fires.
        let search_open_now = snap
            .windows
            .iter()
            .any(|w| is_dock_excluded_app_id(w.app_id.as_deref()));
        let was_open = self.search_was_open.replace(search_open_now);
        if was_open && !search_open_now {
            self.last_search_closed_at.set(Some(Instant::now()));
        }
        set_css_flag(&self.search_btn, "pill-active", search_open_now);

        // Keep minimized_ids synchronized with real Niri window & workspace state.
        let min_ws_id = minimized_workspace_id(&snap.workspaces);
        {
            let mut min_ids = self.minimized_ids.borrow_mut();
            let live_ids: HashSet<u64> = snap.windows.iter().map(|w| w.id).collect();
            min_ids.retain(|id| live_ids.contains(id));
            if let Some(mid) = min_ws_id {
                for w in &snap.windows {
                    if w.workspace_id == Some(mid) {
                        min_ids.insert(w.id);
                    } else if w.workspace_id.is_some() {
                        min_ids.remove(&w.id);
                    }
                }
            }
        }

        let windows_changed = *self.last_windows.borrow() != snap.windows;
        let workspaces_changed = *self.last_workspaces.borrow() != snap.workspaces;
        if windows_changed || workspaces_changed {
            self.rebuild_dock(&snap.windows, &snap.workspaces);
            *self.last_windows.borrow_mut() = snap.windows;
            *self.last_workspaces.borrow_mut() = snap.workspaces;
        }
    }

    pub fn refresh_language_now(&self) {
        if let Some(layouts) = niri::query_keyboard_layouts() {
            self.apply_language(&layouts);
        }
    }

    fn apply_language(&self, layouts: &KeyboardLayouts) {
        let (code, full_name) = niri::short_layout_code(layouts);
        self.lang_btn.set_label(code);
        self.lang_btn.set_tooltip_text(Some(&format!(
            "Keyboard: {} (click or Alt+Shift)",
            full_name
        )));
        set_css_flag(&self.lang_btn, "lang-ar", code == "AR");
    }

    pub fn apply_appearance(&self, cfg: &AppearanceConfig) {
        self.clock_24h.set(cfg.clock_24h);
        self.refresh_clock();

        let (icon_px, spacing, zone) = match cfg.dock_size.as_str() {
            "compact" => (28, 6, 52),
            "large" => (40, 10, 68),
            _ => (34, 8, 60),
        };
        self.dock_pill.set_spacing(spacing);
        self.dock_items_box.set_spacing(spacing);
        self.window.set_exclusive_zone(zone);
        if self.dock_icon_size.get() != icon_px {
            self.dock_icon_size.set(icon_px);
            let wins = self.last_windows.borrow().clone();
            let wss = self.last_workspaces.borrow().clone();
            self.rebuild_dock(&wins, &wss);
        }
    }

    fn refresh_clock(&self) {
        if let Ok(now) = glib::DateTime::now_local() {
            let fmt = if self.clock_24h.get() {
                "%H:%M"
            } else {
                "%-I:%M %p"
            };
            if let Ok(t) = now.format(fmt) {
                self.clock_label.set_text(&t);
            }
            if let Ok(date_tip) = now.format("%A, %d %B %Y") {
                self.clock_label.set_tooltip_text(Some(&date_tip));
            }
        }
    }

    fn refresh_system_status(&self) {
        let net = sysinfo::read_network_status();
        self.net_icon.set_icon_name(Some(net.icon_name()));
        self.net_btn.set_tooltip_text(Some(&net.tooltip()));
        set_css_flag(
            &self.net_btn,
            "status-net-offline",
            net.kind == NetKind::Disconnected,
        );

        if let Some(bat) = sysinfo::read_battery_status() {
            self.bat_btn.set_visible(true);
            self.bat_icon.set_icon_name(Some(bat.icon_name()));
            self.bat_label.set_text(&format!("{}%", bat.capacity));
            self.bat_btn.set_tooltip_text(Some(&format!(
                "Battery: {}% ({})",
                bat.capacity, bat.status_text
            )));
            set_css_flag(
                &self.bat_btn,
                "status-bat-charging",
                bat.charging || bat.full,
            );
            set_css_flag(
                &self.bat_btn,
                "status-bat-low",
                !bat.charging && bat.capacity <= 15,
            );
        } else {
            self.bat_btn.set_visible(false);
        }
    }

    fn execute_dock_action(&self, action: DockClickAction, launch_cmd: Option<&[String]>) {
        match action {
            DockClickAction::Launch => {
                if let Some(cmd) = launch_cmd {
                    spawn_detached(cmd);
                }
            }
            DockClickAction::Minimize(win_id) => {
                self.minimized_ids.borrow_mut().insert(win_id);
                niri::minimize_window(win_id);
            }
            DockClickAction::Restore {
                window_id,
                target_ws_ref,
            } => {
                self.minimized_ids.borrow_mut().remove(&window_id);
                niri::restore_and_focus_window(window_id, target_ws_ref);
            }
            DockClickAction::Focus(win_id) => {
                niri::focus_window(win_id);
            }
        }
    }

    fn rebuild_dock(&self, windows: &[NiriWindow], workspaces: &[NiriWorkspace]) {
        while let Some(child) = self.dock_items_box.first_child() {
            self.dock_items_box.remove(&child);
        }

        let dock_windows = filter_dock_windows(windows);
        let min_ws_id = minimized_workspace_id(workspaces);
        let min_ids_snapshot = self.minimized_ids.borrow().clone();

        let mut matched_window_ids: Vec<u64> = Vec::new();
        let entries = self.desktop_entries.borrow();
        let icon_px = self.dock_icon_size.get();

        // 1. Pinned apps (Brave, Gulf Settings, Terminal) with click-to-minimize / click-to-restore
        for pinned in PINNED_APPS {
            let matching_wins: Vec<&NiriWindow> = dock_windows
                .iter()
                .copied()
                .filter(|w| window_matches_tokens(w, pinned.match_tokens))
                .collect();

            for w in &matching_wins {
                matched_window_ids.push(w.id);
            }

            let is_running = !matching_wins.is_empty();
            let is_focused = matching_wins.iter().any(|w| w.is_focused);
            let is_minimized = is_running
                && !is_focused
                && matching_wins.iter().all(|w| {
                    min_ws_id.is_some_and(|mid| w.workspace_id == Some(mid))
                        || min_ids_snapshot.contains(&w.id)
                });
            let click_action = decide_dock_click(&matching_wins, workspaces, &min_ids_snapshot);

            let icon_name = pick_available_icon(pinned.icon_candidates);
            let icon = build_icon_image(Some(icon_name), icon_px);

            let btn = make_dock_button(icon, is_running, is_focused, is_minimized);
            let tip = if let Some(w) = matching_wins.first() {
                if let Some(title) = &w.title {
                    if !title.is_empty() {
                        format!("{} — {}", pinned.name, title)
                    } else {
                        pinned.name.to_string()
                    }
                } else {
                    pinned.name.to_string()
                }
            } else {
                pinned.name.to_string()
            };
            btn.set_tooltip_text(Some(&tip));

            let cmd_args: Vec<String> = pinned.cmd.iter().map(|s| s.to_string()).collect();
            let cmd_for_click = cmd_args.clone();
            let shelf_c = self.clone();
            btn.connect_clicked(move |_| {
                shelf_c.execute_dock_action(click_action.clone(), Some(&cmd_for_click));
            });

            // Middle click always spawns a fresh instance
            let mid_click = GestureClick::new();
            mid_click.set_button(2);
            mid_click.connect_released(move |_, _, _, _| {
                spawn_detached(&cmd_args);
            });
            btn.add_controller(mid_click);

            self.dock_items_box.append(&btn);
        }

        // 2. Other running Niri windows not covered by pinned apps (gulf-launcher excluded)
        for win in dock_windows {
            if matched_window_ids.contains(&win.id) {
                continue;
            }
            let app_id = win.app_id.as_deref().unwrap_or("");
            let matched_entry = find_entry_for_app_id(&entries, app_id);
            let icon_opt =
                matched_entry
                    .and_then(|e| e.icon.as_deref())
                    .or(if !app_id.is_empty() {
                        Some(app_id)
                    } else {
                        None
                    });
            let icon = build_icon_image(icon_opt, icon_px);

            let is_minimized = min_ws_id.is_some_and(|mid| win.workspace_id == Some(mid))
                || min_ids_snapshot.contains(&win.id);
            let click_action = decide_dock_click(&[win], workspaces, &min_ids_snapshot);

            let btn = make_dock_button(icon, true, win.is_focused, is_minimized);
            let tooltip = win
                .title
                .as_deref()
                .filter(|t| !t.is_empty())
                .or_else(|| matched_entry.map(|e| e.name.as_str()))
                .or(if !app_id.is_empty() {
                    Some(app_id)
                } else {
                    None
                })
                .unwrap_or("Application");
            btn.set_tooltip_text(Some(tooltip));

            let shelf_c = self.clone();
            btn.connect_clicked(move |_| {
                shelf_c.execute_dock_action(click_action.clone(), None);
            });

            self.dock_items_box.append(&btn);
        }
    }
}

fn set_css_flag<W: IsA<gtk::Widget>>(widget: &W, class_name: &str, enabled: bool) {
    if enabled {
        widget.add_css_class(class_name);
    } else {
        widget.remove_css_class(class_name);
    }
}

fn make_dock_button(icon: Image, running: bool, focused: bool, minimized: bool) -> Button {
    let vbox = GtkBox::new(Orientation::Vertical, 1);
    vbox.set_halign(Align::Center);
    vbox.set_valign(Align::Center);

    icon.set_halign(Align::Center);

    let dot = GtkBox::new(Orientation::Horizontal, 0);
    dot.add_css_class("dock-dot");
    dot.set_halign(Align::Center);
    if focused {
        dot.add_css_class("dock-dot-focused");
    } else if minimized {
        dot.add_css_class("dock-dot-minimized");
    } else if running {
        dot.add_css_class("dock-dot-running");
    }

    vbox.append(&icon);
    vbox.append(&dot);

    let btn = Button::new();
    btn.add_css_class("dock-item-btn");
    if focused {
        btn.add_css_class("dock-focused");
    } else if minimized {
        btn.add_css_class("dock-minimized");
    } else if running {
        btn.add_css_class("dock-running");
    }
    btn.set_child(Some(&vbox));
    btn
}

fn window_matches_tokens(win: &NiriWindow, tokens: &[&str]) -> bool {
    let app_id = win.app_id.as_deref().unwrap_or("").to_ascii_lowercase();
    tokens.iter().any(|tok| app_id.contains(tok))
}

fn pick_available_icon(candidates: &[&'static str]) -> &'static str {
    if let Some(display) = gdk::Display::default() {
        let theme = IconTheme::for_display(&display);
        for &name in candidates {
            if theme.has_icon(name) {
                return name;
            }
        }
    }
    candidates
        .last()
        .copied()
        .unwrap_or("application-x-executable")
}

/// Spawns `gulf-settings --tab <tab>` detached in the background (no daemon, no wait).
pub fn open_settings(tab: &str) {
    spawn_detached(&[
        "gulf-settings".to_string(),
        "--tab".to_string(),
        tab.to_string(),
    ]);
}

fn attach_companion_popover<W: IsA<gtk::Widget>>(
    target: &W,
    companion_state: CompanionState,
    on_open_studio: Rc<dyn Fn()>,
    on_quick_timer: Rc<dyn Fn()>,
) -> Label {
    let popover = Popover::new();
    popover.set_parent(target);
    popover.set_position(PositionType::Top);
    popover.set_has_arrow(true);
    popover.set_autohide(true);
    popover.add_css_class("companion-popover");

    let menu_box = GtkBox::new(Orientation::Vertical, 4);
    menu_box.add_css_class("companion-menu-box");

    let studio_btn = Button::with_label("🎭 Open Studio");
    studio_btn.add_css_class("companion-menu-btn");
    {
        let pop = popover.clone();
        let cb = on_open_studio.clone();
        studio_btn.connect_clicked(move |_| {
            pop.popdown();
            cb();
        });
    }

    let timer_btn = Button::with_label("⏱ Quick 5m Timer");
    timer_btn.add_css_class("companion-menu-btn");
    {
        let pop = popover.clone();
        let cb = on_quick_timer.clone();
        timer_btn.connect_clicked(move |_| {
            pop.popdown();
            cb();
        });
    }

    let vis_label = Label::new(Some(if companion_state.is_visible() {
        "Hide Companion"
    } else {
        "Show Companion"
    }));
    vis_label.set_halign(Align::Start);
    let vis_btn = Button::new();
    vis_btn.add_css_class("companion-menu-btn");
    vis_btn.set_child(Some(&vis_label));
    {
        let pop = popover.clone();
        let comp_c = companion_state.clone();
        vis_btn.connect_clicked(move |_| {
            pop.popdown();
            let mut cfg = comp_c.config();
            cfg.visible = !cfg.visible;
            comp_c.set_config(cfg, true);
        });
    }

    menu_box.append(&studio_btn);
    menu_box.append(&timer_btn);
    menu_box.append(&vis_btn);
    popover.set_child(Some(&menu_box));

    let right_click = GestureClick::new();
    right_click.set_button(3);
    {
        let pop = popover.clone();
        right_click.connect_pressed(move |_, _, _, _| {
            pop.popup();
        });
    }
    target.add_controller(right_click);

    vis_label
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_win(id: u64, app_id: &str, workspace_id: Option<u64>, is_focused: bool) -> NiriWindow {
        NiriWindow {
            id,
            title: Some(app_id.to_string()),
            app_id: Some(app_id.to_string()),
            workspace_id,
            is_focused,
        }
    }

    fn mk_ws(id: u64, idx: u8, name: Option<&str>, is_active: bool, is_focused: bool) -> NiriWorkspace {
        NiriWorkspace {
            id,
            idx,
            name: name.map(|s| s.to_string()),
            is_active,
            is_focused,
        }
    }

    #[test]
    fn filters_gulf_launcher_out_of_dock_windows() {
        let windows = vec![
            mk_win(1, "brave-browser", Some(1), true),
            mk_win(2, "gulf-launcher", Some(1), false),
            mk_win(3, "Gulf-Launcher", Some(1), false),
            mk_win(4, "foot", Some(1), false),
        ];
        let filtered = filter_dock_windows(&windows);
        let ids: Vec<u64> = filtered.iter().map(|w| w.id).collect();
        assert_eq!(ids, vec![1, 4]);
    }

    #[test]
    fn dock_click_state_machine_covers_launch_minimize_focus_restore() {
        let wss = vec![
            mk_ws(10, 1, Some("main"), true, true),
            mk_ws(20, 2, Some("work"), false, false),
            mk_ws(99, 3, Some(MINIMIZED_WORKSPACE_NAME), false, false),
        ];
        let empty_min = HashSet::new();

        // 1. Not running -> Launch
        assert_eq!(decide_dock_click(&[], &wss, &empty_min), DockClickAction::Launch);

        // 2. Focused on active workspace -> Minimize
        let focused = mk_win(5, "foot", Some(10), true);
        assert_eq!(
            decide_dock_click(&[&focused], &wss, &empty_min),
            DockClickAction::Minimize(5)
        );

        // 3. Minimized on `gulf-minimized` -> Restore to active workspace ("main")
        let minimized = mk_win(5, "foot", Some(99), false);
        assert_eq!(
            decide_dock_click(&[&minimized], &wss, &empty_min),
            DockClickAction::Restore {
                window_id: 5,
                target_ws_ref: "main".to_string(),
            }
        );

        // 4. Unfocused on another visible workspace -> Focus
        let other_ws = mk_win(5, "foot", Some(20), false);
        assert_eq!(
            decide_dock_click(&[&other_ws], &wss, &empty_min),
            DockClickAction::Focus(5)
        );

        // 5. Fallback to minimized_ids when workspace hasn't updated yet
        let mut tracked_min = HashSet::new();
        tracked_min.insert(5);
        let stale = mk_win(5, "foot", Some(10), false);
        assert_eq!(
            decide_dock_click(&[&stale], &wss, &tracked_min),
            DockClickAction::Restore {
                window_id: 5,
                target_ws_ref: "main".to_string(),
            }
        );
    }

    #[test]
    fn non_zombie_proc_stat_check_rejects_defunct() {
        assert_eq!(
            parse_proc_stat_state("6040 (gulf-launcher) Z 1234 6040 6040 0 -1 4194560"),
            Some('Z')
        );
        assert!(!is_live_proc_state('Z'));
        assert!(!is_live_proc_state('X'));
        assert!(is_live_proc_state('S'));
        assert!(is_live_proc_state('R'));
    }
}
