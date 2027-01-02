mod ai_bar;
mod ai_engine;
mod chat_history;
mod companion;
mod companion_bubble;
mod config;
mod desktop_entries;
mod doctor;
mod follow_along;
mod ipc;
mod launcher;
mod modes;
mod niri;
mod osd;
mod overlays;
mod quicksettings;
mod shelf;
mod shortcuts;
mod smart_clipboard;
mod sysinfo;
mod theme;
mod widgets;

use ai_bar::AiBarOverlay;
use ai_engine::FollowAlongAction;
use companion::{CompanionMood, CompanionState};
use companion_bubble::CompanionBubble;
use desktop_entries::scan_desktop_entries;
use follow_along::FollowAlongPill;
use gtk::prelude::*;
use gtk::{gdk, gio, glib, Application, CssProvider};
use gtk4 as gtk;
use ipc::{OverlayKind, ShellCommand};
use launcher::LauncherOverlay;
use osd::OsdPill;
use quicksettings::QuickSettingsOverlay;
use shelf::BottomShelf;
use shortcuts::ShortcutsOverlay;
use std::cell::RefCell;
use std::env;
use std::fs;
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

const STYLE_CSS: &str = include_str!("style.css");

static SIGUSR1_PENDING: AtomicBool = AtomicBool::new(false);

extern "C" fn handle_sigusr1(_sig: libc::c_int) {
    SIGUSR1_PENDING.store(true, Ordering::Release);
}

fn install_sigusr1_handler() {
    unsafe {
        let mut sa: libc::sigaction = std::mem::zeroed();
        sa.sa_sigaction = handle_sigusr1 as *const () as usize;
        sa.sa_flags = libc::SA_RESTART;
        libc::sigemptyset(&mut sa.sa_mask);
        libc::sigaction(libc::SIGUSR1, &sa, std::ptr::null_mut());
    }
}

thread_local! {
    static COMMAND_DISPATCHER: RefCell<Option<Rc<dyn Fn(ShellCommand)>>> = const { RefCell::new(None) };
    static NIRI_DISPATCHER: RefCell<Option<Rc<dyn Fn(niri::NiriSnapshot)>>> = const { RefCell::new(None) };
    static SELECTION_DISPATCHER: RefCell<Option<Rc<dyn Fn(String)>>> = const { RefCell::new(None) };
    static CLIPBOARD_DISPATCHER: RefCell<Option<Rc<dyn Fn(smart_clipboard::ClipboardSuggestion)>>> = const { RefCell::new(None) };
}

struct ShellController {
    app: Application,
    shelf: BottomShelf,
    launcher: LauncherOverlay,
    quicksettings: QuickSettingsOverlay,
    shortcuts: ShortcutsOverlay,
    ai_bar: AiBarOverlay,
    osd: OsdPill,
    follow_pill: FollowAlongPill,
    companion_bubble: CompanionBubble,
    ai_prefs: RefCell<config::AiConfig>,
    active_overlay: RefCell<Option<OverlayKind>>,
}

impl ShellController {
    fn toggle_overlay(&self, kind: OverlayKind) {
        self.follow_pill.hide_immediate();

        let current = *self.active_overlay.borrow();
        if current == Some(kind)
            || (current == Some(OverlayKind::FollowAlong) && kind == OverlayKind::Ai)
        {
            *self.active_overlay.borrow_mut() = None;
            self.shelf.set_active_overlay(None);
            self.close_overlay_animated(kind);
            return;
        }

        // If AI bar is already open and FollowAlong is triggered, grab selection in place.
        if current == Some(OverlayKind::Ai) && kind == OverlayKind::FollowAlong {
            *self.active_overlay.borrow_mut() = Some(OverlayKind::FollowAlong);
            self.shelf
                .set_active_overlay(Some(OverlayKind::FollowAlong));
            self.ai_bar.open_follow_along();
            return;
        }

        // Hide any other open overlay immediately before opening the requested one.
        if let Some(prev) = current {
            self.close_overlay_immediate(prev);
        }

        *self.active_overlay.borrow_mut() = Some(kind);
        self.shelf.set_active_overlay(Some(kind));

        match kind {
            OverlayKind::Launcher => self.launcher.open(),
            OverlayKind::QuickSettings => self.quicksettings.open(),
            OverlayKind::Shortcuts => self.shortcuts.open(),
            OverlayKind::Ai => self.ai_bar.open(),
            OverlayKind::FollowAlong => self.ai_bar.open_follow_along(),
        }
    }

    /// Companion customization now lives in the standalone Gulf Settings app.
    fn open_studio(&self) {
        shelf::open_settings("studio");
    }

    fn open_follow_along_action(&self, text: String, action: FollowAlongAction) {
        self.follow_pill.hide_immediate();
        let current = *self.active_overlay.borrow();
        if let Some(prev) = current {
            if !matches!(prev, OverlayKind::Ai | OverlayKind::FollowAlong) {
                self.close_overlay_immediate(prev);
            }
        }
        *self.active_overlay.borrow_mut() = Some(OverlayKind::FollowAlong);
        self.shelf
            .set_active_overlay(Some(OverlayKind::FollowAlong));
        self.ai_bar.open_follow_along_with_action(text, action);
    }

    fn open_chat_with_prompt(
        &self,
        display_user_msg: String,
        llm_prompt: String,
        action_tag: Option<&'static str>,
    ) {
        self.follow_pill.hide_immediate();
        let current = *self.active_overlay.borrow();
        if let Some(prev) = current {
            if !matches!(prev, OverlayKind::Ai | OverlayKind::FollowAlong) {
                self.close_overlay_immediate(prev);
            }
        }
        *self.active_overlay.borrow_mut() = Some(OverlayKind::Ai);
        self.shelf.set_active_overlay(Some(OverlayKind::Ai));
        self.ai_bar
            .open_and_send_prompt(display_user_msg, llm_prompt, action_tag);
    }

    fn handle_text_selection(&self, text: String) {
        if !self.ai_prefs.borrow().ai_follow_along || self.ai_bar.is_open() {
            return;
        }
        self.follow_pill.show_for_selection(text);
    }

    fn handle_clipboard_suggestion(
        self: &Rc<Self>,
        suggestion: smart_clipboard::ClipboardSuggestion,
    ) {
        if !self.ai_prefs.borrow().smart_clipboard_bubbles || self.ai_bar.is_open() {
            return;
        }
        let ctrl = self.clone();
        let display_msg = suggestion.display_user_msg;
        let prompt = suggestion.prompt;
        let tag = suggestion.action_tag;
        self.companion_bubble
            .show_clickable(suggestion.bubble_label, 4000, move || {
                ctrl.open_chat_with_prompt(display_msg.clone(), prompt.clone(), Some(tag));
            });
    }

    fn clear_if_active(&self, kind: OverlayKind) {
        let mut active = self.active_overlay.borrow_mut();
        let matches_kind = *active == Some(kind)
            || (kind == OverlayKind::Ai && *active == Some(OverlayKind::FollowAlong));
        if matches_kind {
            *active = None;
            self.shelf.set_active_overlay(None);
        }
    }

    fn close_overlay_animated(&self, kind: OverlayKind) {
        match kind {
            OverlayKind::Launcher => self.launcher.host.close(),
            OverlayKind::QuickSettings => self.quicksettings.host.close(),
            OverlayKind::Shortcuts => self.shortcuts.host.close(),
            OverlayKind::Ai | OverlayKind::FollowAlong => self.ai_bar.host.close(),
        }
    }

    fn close_overlay_immediate(&self, kind: OverlayKind) {
        match kind {
            OverlayKind::Launcher => self.launcher.host.close_immediate(),
            OverlayKind::QuickSettings => self.quicksettings.host.close_immediate(),
            OverlayKind::Shortcuts => self.shortcuts.host.close_immediate(),
            OverlayKind::Ai | OverlayKind::FollowAlong => self.ai_bar.host.close_immediate(),
        }
    }

    fn handle_command(&self, cmd: ShellCommand) {
        match cmd {
            ShellCommand::Toggle(kind) => self.toggle_overlay(kind),
            ShellCommand::Osd(kind) => self.osd.show(kind),
            ShellCommand::Quit => {
                let _ = fs::remove_file(ipc::socket_path());
                self.app.quit();
            }
        }
    }
}

fn handle_cli_args() -> Option<ExitCode> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        if ipc::is_instance_running() {
            eprintln!("gulf-shell: already running");
            return Some(ExitCode::SUCCESS);
        }
        return None;
    }

    match args[0].as_str() {
        "--toggle" => {
            let Some(target) = args.get(1).and_then(|s| ipc::parse_overlay(s)) else {
                eprintln!(
                    "Usage: gulf-shell --toggle <launcher|shortcuts|ai|followalong|quicksettings>"
                );
                return Some(ExitCode::FAILURE);
            };
            match ipc::send_command(ShellCommand::Toggle(target)) {
                Ok(()) => Some(ExitCode::SUCCESS),
                Err(err) => {
                    eprintln!("{}", err);
                    Some(ExitCode::FAILURE)
                }
            }
        }
        "--osd" => {
            let Some(kind) = args.get(1).and_then(|s| ipc::parse_osd(s)) else {
                eprintln!("Usage: gulf-shell --osd <volume|brightness>");
                return Some(ExitCode::FAILURE);
            };
            match ipc::send_command(ShellCommand::Osd(kind)) {
                Ok(()) => Some(ExitCode::SUCCESS),
                Err(err) => {
                    eprintln!("{}", err);
                    Some(ExitCode::FAILURE)
                }
            }
        }
        "--quit" => {
            let _ = ipc::send_command(ShellCommand::Quit);
            Some(ExitCode::SUCCESS)
        }
        "--replace" => {
            if ipc::is_instance_running() {
                let _ = ipc::send_command(ShellCommand::Quit);
                for _ in 0..40 {
                    if !ipc::is_instance_running() {
                        break;
                    }
                    thread::sleep(Duration::from_millis(50));
                }
            }
            None
        }
        "--help" | "-h" => {
            println!("Gulf OS Desktop Shell (gulf-shell)");
            println!("  gulf-shell                                           Start desktop shell");
            println!("  gulf-shell --toggle <launcher|shortcuts|ai|followalong|quicksettings>");
            println!("  gulf-shell --osd <volume|brightness>");
            println!(
                "  gulf-shell --replace                                 Restart running shell"
            );
            Some(ExitCode::SUCCESS)
        }
        other => {
            eprintln!("gulf-shell: unknown argument '{}'", other);
            Some(ExitCode::FAILURE)
        }
    }
}

fn load_css() {
    let provider = CssProvider::new();
    provider.load_from_string(STYLE_CSS);
    if let Some(display) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

fn build_shell(app: &Application) {
    load_css();
    // Immediately load/seed configs and sync companion.json, modes.json, and meta.json
    // to /var/lib/gulf-os/greeter-state/ (0644) right on startup.
    config::ensure_default_configs();
    let _ = modes::load_or_seed_modes();
    widgets::sync_tasks_meta_now();
    // Read and cache MemTotal once at startup
    let _ = sysinfo::total_ram_gb();

    let companion_state = CompanionState::new();
    let companion_bubble = CompanionBubble::new(app, &companion_state);
    let shared_entries = Rc::new(RefCell::new(scan_desktop_entries()));
    let controller_slot: Rc<RefCell<Option<Rc<ShellController>>>> = Rc::new(RefCell::new(None));

    // Shelf (with perched interactive 2D RPG Companion on ✦ Gulf AI)
    let shelf = {
        let ctrl_toggle = controller_slot.clone();
        let ctrl_studio = controller_slot.clone();
        let ctrl_timer = controller_slot.clone();
        BottomShelf::new(
            app,
            shared_entries.clone(),
            companion_state.clone(),
            move |kind| {
                if let Some(ctrl) = ctrl_toggle.borrow().as_ref() {
                    ctrl.toggle_overlay(kind);
                }
            },
            move || {
                if let Some(ctrl) = ctrl_studio.borrow().as_ref() {
                    ctrl.open_studio();
                }
            },
            move || {
                if let Some(ctrl) = ctrl_timer.borrow().as_ref() {
                    ctrl.ai_bar.start_quick_timer(5, None, true);
                }
            },
        )
    };

    let osd = OsdPill::new(app);

    let follow_pill = {
        let ctrl_slot = controller_slot.clone();
        FollowAlongPill::new(app, move |text, action| {
            if let Some(ctrl) = ctrl_slot.borrow().as_ref() {
                ctrl.open_follow_along_action(text, action);
            }
        })
    };

    // Overlays
    let launcher = {
        let ctrl_slot = controller_slot.clone();
        LauncherOverlay::new(app, shared_entries.clone(), move || {
            if let Some(ctrl) = ctrl_slot.borrow().as_ref() {
                ctrl.clear_if_active(OverlayKind::Launcher);
            }
        })
    };

    let quicksettings = {
        let ctrl_slot = controller_slot.clone();
        QuickSettingsOverlay::new(app, move || {
            if let Some(ctrl) = ctrl_slot.borrow().as_ref() {
                ctrl.clear_if_active(OverlayKind::QuickSettings);
            }
        })
    };

    let shortcuts = {
        let ctrl_slot = controller_slot.clone();
        let shelf_for_lang = shelf.clone();
        ShortcutsOverlay::new(
            app,
            companion_state.clone(),
            move || {
                shelf_for_lang.refresh_language_now();
            },
            move || {
                if let Some(ctrl) = ctrl_slot.borrow().as_ref() {
                    ctrl.clear_if_active(OverlayKind::Shortcuts);
                }
            },
        )
    };

    let widgets_handle = widgets::build_desktop_widgets(app, companion_state.clone());
    let tasks_widget = widgets_handle.tasks.clone();

    // Immediately apply unified frosted-glass theme, accent, dock size, widget visibility & clock format
    let initial_appearance = config::load_appearance_config();
    theme::apply_appearance_css(&initial_appearance);
    shelf.apply_appearance(&initial_appearance);
    widgets_handle.apply_appearance(&initial_appearance);
    if let Some(wp) = initial_appearance.wallpaper_path.clone() {
        glib::timeout_add_local_once(Duration::from_millis(400), move || {
            theme::apply_wallpaper_if_needed(Some(&wp), true);
        });
    }

    let ai_bar = {
        let ctrl_slot = controller_slot.clone();
        let osd_c = osd.clone();
        let shelf_for_lang = shelf.clone();
        AiBarOverlay::new(
            app,
            companion_state.clone(),
            tasks_widget.clone(),
            move |kind| {
                osd_c.show(kind);
            },
            move || {
                shelf_for_lang.refresh_language_now();
            },
            move || {
                if let Some(ctrl) = ctrl_slot.borrow().as_ref() {
                    ctrl.clear_if_active(OverlayKind::Ai);
                }
            },
        )
    };

    let controller = Rc::new(ShellController {
        app: app.clone(),
        shelf: shelf.clone(),
        launcher,
        quicksettings,
        shortcuts,
        ai_bar: ai_bar.clone(),
        osd,
        follow_pill,
        companion_bubble,
        ai_prefs: RefCell::new(config::load_ai_config()),
        active_overlay: RefCell::new(None),
    });

    *controller_slot.borrow_mut() = Some(controller.clone());

    // Live 500ms config watcher: appearance.json + ai.json + auto day/night theme rollover
    {
        let shelf_w = shelf.clone();
        let widgets_w = widgets_handle.clone();
        let ctrl_w = controller.clone();
        let last_app_mtime = RefCell::new(config::appearance_config_mtime());
        let last_ai_mtime = RefCell::new(config::ai_config_mtime());
        let last_dark = RefCell::new(theme::resolve_is_dark(&initial_appearance.theme_mode));
        let last_theme_mode = RefCell::new(initial_appearance.theme_mode.clone());

        glib::timeout_add_local(Duration::from_millis(500), move || {
            let cur_app_mtime = config::appearance_config_mtime();
            let app_changed = cur_app_mtime != *last_app_mtime.borrow();
            if app_changed {
                *last_app_mtime.borrow_mut() = cur_app_mtime;
                let cfg = config::load_appearance_config();
                *last_dark.borrow_mut() = theme::resolve_is_dark(&cfg.theme_mode);
                *last_theme_mode.borrow_mut() = cfg.theme_mode.clone();
                theme::apply_appearance_css(&cfg);
                shelf_w.apply_appearance(&cfg);
                widgets_w.apply_appearance(&cfg);
                theme::apply_wallpaper_if_needed(cfg.wallpaper_path.as_deref(), false);
            } else if last_theme_mode.borrow().as_str() == "auto" {
                let now_dark = theme::resolve_is_dark("auto");
                if now_dark != *last_dark.borrow() {
                    *last_dark.borrow_mut() = now_dark;
                    let cfg = config::load_appearance_config();
                    theme::apply_appearance_css(&cfg);
                    widgets_w.apply_appearance(&cfg);
                }
            }

            let cur_ai_mtime = config::ai_config_mtime();
            if cur_ai_mtime != *last_ai_mtime.borrow() {
                *last_ai_mtime.borrow_mut() = cur_ai_mtime;
                *ctrl_w.ai_prefs.borrow_mut() = config::load_ai_config();
            }

            glib::ControlFlow::Continue
        });
    }

    // Post-login consumption of greeter Entry Mode & Quick Notes (after ~1.5s so Niri is ready)
    {
        let comp_boot = companion_state.clone();
        let ai_boot = ai_bar.clone();
        let tasks_boot = tasks_widget.clone();
        glib::timeout_add_local_once(Duration::from_millis(1500), move || {
            let mut showed_mode_bubble = false;

            if let Some(raw_mode_id) = modes::consume_temp_file(modes::ENTRY_MODE_TMP_PATH) {
                let mode_id = raw_mode_id.trim();
                let all_modes = modes::load_or_seed_modes();
                if let Some(selected) = all_modes
                    .iter()
                    .find(|m| m.id.eq_ignore_ascii_case(mode_id))
                    .or_else(|| all_modes.first())
                {
                    let _ = modes::apply_entry_mode(selected, &comp_boot, &ai_boot);
                    showed_mode_bubble = true;
                }
            }

            if let Some(raw_notes) = modes::consume_temp_file(modes::QUICK_NOTE_TMP_PATH) {
                let lines: Vec<String> = raw_notes
                    .lines()
                    .map(|l| l.trim().to_string())
                    .filter(|l| !l.is_empty())
                    .collect();
                if !lines.is_empty() {
                    let added = widgets::append_quick_notes(&lines);
                    tasks_boot.reload();
                    if added > 0 {
                        let msg = if added == 1 {
                            "✎ Added 1 quick note to Tasks".to_string()
                        } else {
                            format!("✎ Added {} quick notes to Tasks", added)
                        };
                        if showed_mode_bubble {
                            let comp_delayed = comp_boot.clone();
                            glib::timeout_add_local_once(Duration::from_millis(2900), move || {
                                comp_delayed.say_with_mood(&msg, CompanionMood::Happy);
                            });
                        } else {
                            comp_boot.say_with_mood(&msg, CompanionMood::Happy);
                        }
                    }
                }
            }
        });
    }

    // Register thread-local dispatchers invoked safely on the GTK main loop
    COMMAND_DISPATCHER.with(|slot| {
        let ctrl = controller.clone();
        *slot.borrow_mut() = Some(Rc::new(move |cmd| ctrl.handle_command(cmd)));
    });

    // Install SIGUSR1 handler (`pkill -USR1 -x gulf-shell` / `gulf-super-tap`)
    // to toggle the Googlebook All-Apps Grid cleanly without spawning extra processes.
    install_sigusr1_handler();
    {
        let ctrl_sig = controller.clone();
        glib::timeout_add_local(Duration::from_millis(40), move || {
            if SIGUSR1_PENDING.swap(false, Ordering::AcqRel) {
                ctrl_sig.toggle_overlay(OverlayKind::Launcher);
            }
            glib::ControlFlow::Continue
        });
    }

    NIRI_DISPATCHER.with(|slot| {
        let shelf_c = shelf.clone();
        *slot.borrow_mut() = Some(Rc::new(move |snap| shelf_c.apply_niri_snapshot(snap)));
    });

    SELECTION_DISPATCHER.with(|slot| {
        let ctrl = controller.clone();
        *slot.borrow_mut() = Some(Rc::new(move |text| ctrl.handle_text_selection(text)));
    });

    CLIPBOARD_DISPATCHER.with(|slot| {
        let ctrl = controller.clone();
        *slot.borrow_mut() = Some(Rc::new(move |suggestion| {
            ctrl.handle_clipboard_suggestion(suggestion)
        }));
    });

    // Start Unix socket IPC listener (0% CPU when idle)
    ipc::start_listener(|cmd| {
        glib::MainContext::default().invoke(move || {
            COMMAND_DISPATCHER.with(|slot| {
                if let Some(cb) = slot.borrow().as_ref() {
                    cb(cmd);
                }
            });
        });
    });

    // Start Niri event-stream watcher (0% CPU when idle)
    niri::start_event_watcher(|snap| {
        glib::MainContext::default().invoke(move || {
            NIRI_DISPATCHER.with(|slot| {
                if let Some(cb) = slot.borrow().as_ref() {
                    cb(snap);
                }
            });
        });
    });

    // Start event-driven primary selection watcher for automatic AI FollowAlong pill (0% CPU idle)
    follow_along::start_selection_watcher(|text| {
        glib::MainContext::default().invoke(move || {
            SELECTION_DISPATCHER.with(|slot| {
                if let Some(cb) = slot.borrow().as_ref() {
                    cb(text);
                }
            });
        });
    });

    // Start event-driven clipboard watcher for Smart Clipboard companion suggestions (0% CPU idle)
    smart_clipboard::start_clipboard_watcher(|suggestion| {
        glib::MainContext::default().invoke(move || {
            CLIPBOARD_DISPATCHER.with(|slot| {
                if let Some(cb) = slot.borrow().as_ref() {
                    cb(suggestion);
                }
            });
        });
    });
}

fn main() -> ExitCode {
    if let Some(code) = handle_cli_args() {
        return code;
    }

    let app = Application::builder()
        .application_id("org.gulfos.shell")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();

    app.connect_activate(build_shell);

    let gtk_code = app.run_with_args::<&str>(&[]);
    let _ = fs::remove_file(ipc::socket_path());

    if gtk_code == glib::ExitCode::SUCCESS {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
