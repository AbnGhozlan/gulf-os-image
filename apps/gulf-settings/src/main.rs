mod niri_kdl;
mod pages;
mod state;
mod style;
mod widgets;

use gtk4::prelude::*;
use gtk4::{gio, glib};
use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, Entry, EntryIconPosition, Image,
    Label, Orientation, Overlay, PolicyType, ScrolledWindow, Stack, StackTransitionType,
};
use pages::{NavGroup, PageId, PAGES};
use std::cell::RefCell;
use std::env;
use std::process::ExitCode;
use std::rc::Rc;
use widgets::{set_css_flag, FloatingToast, QuickGuide};

enum CliResult {
    Launch(PageId),
    Exit(ExitCode),
}

const VALID_TABS_HELP: &str =
    "ai|studio|modes|appearance|network|device|language|privacy|maintenance|timemachine|about";

fn parse_cli_args() -> CliResult {
    let mut args = env::args().skip(1);
    let mut initial_tab = PageId::Ai;

    while let Some(arg) = args.next() {
        if arg == "--help" || arg == "-h" {
            println!("Gulf Settings — Gulf OS Control Center");
            println!("Usage: gulf-settings [--tab <{}>]", VALID_TABS_HELP);
            return CliResult::Exit(ExitCode::SUCCESS);
        } else if arg == "--tab" {
            let Some(val) = args.next() else {
                eprintln!("gulf-settings: --tab requires a value ({})", VALID_TABS_HELP);
                return CliResult::Exit(ExitCode::FAILURE);
            };
            let Some(page) = PageId::parse(&val) else {
                eprintln!(
                    "gulf-settings: unknown tab '{}' (expected: {})",
                    val, VALID_TABS_HELP
                );
                return CliResult::Exit(ExitCode::FAILURE);
            };
            initial_tab = page;
        } else if let Some(val) = arg.strip_prefix("--tab=") {
            let Some(page) = PageId::parse(val) else {
                eprintln!(
                    "gulf-settings: unknown tab '{}' (expected: {})",
                    val, VALID_TABS_HELP
                );
                return CliResult::Exit(ExitCode::FAILURE);
            };
            initial_tab = page;
        } else {
            eprintln!("gulf-settings: unknown argument '{}'", arg);
            return CliResult::Exit(ExitCode::FAILURE);
        }
    }

    CliResult::Launch(initial_tab)
}

fn build_ui(app: &Application, initial_tab: PageId) {
    style::load_css();
    style::apply_appearance(&state::load_appearance_config());

    let win = ApplicationWindow::builder()
        .application(app)
        .title("Gulf Settings")
        .default_width(960)
        .default_height(620)
        .build();
    win.set_size_request(780, 520);
    win.add_css_class("settings-window");
    win.set_icon_name(Some("gulf-settings"));

    let root = GtkBox::new(Orientation::Horizontal, 0);
    root.add_css_class("glass-root");
    root.set_hexpand(true);
    root.set_vexpand(true);

    // ── Left Frosted Sidebar ─────────────────────────────────────────────────
    let sidebar = GtkBox::new(Orientation::Vertical, 8);
    sidebar.add_css_class("sidebar-pane");
    sidebar.set_size_request(250, -1);
    sidebar.set_hexpand(false);
    sidebar.set_vexpand(true);

    let brand_box = GtkBox::new(Orientation::Vertical, 1);
    brand_box.set_margin_top(16);
    brand_box.set_margin_start(16);
    brand_box.set_margin_end(16);

    let app_title = Label::new(Some("Gulf Settings"));
    app_title.add_css_class("app-title");
    app_title.set_halign(Align::Start);
    app_title.set_xalign(0.0);
    brand_box.append(&app_title);
    sidebar.append(&brand_box);

    // Universal Search Entry
    let search_entry = Entry::new();
    search_entry.set_placeholder_text(Some("Search settings..."));
    search_entry.set_icon_from_icon_name(EntryIconPosition::Primary, Some("system-search-symbolic"));
    search_entry.add_css_class("sidebar-search");
    search_entry.set_margin_start(12);
    search_entry.set_margin_end(12);
    sidebar.append(&search_entry);

    // Collapsible Quick Guide pinned at sidebar bottom
    let guide = QuickGuide::new();
    let guide_toggle = guide.make_toggle();
    let guide_wrap = GtkBox::new(Orientation::Vertical, 6);
    guide_wrap.set_margin_start(12);
    guide_wrap.set_margin_end(12);
    guide_wrap.set_margin_bottom(12);
    guide_wrap.append(guide.widget());
    guide_wrap.append(&guide_toggle);

    // Grouped Nav List inside smooth scrollable container
    let nav_scroll = ScrolledWindow::builder()
        .hscrollbar_policy(PolicyType::Never)
        .vscrollbar_policy(PolicyType::Automatic)
        .vexpand(true)
        .build();
    nav_scroll.set_overlay_scrolling(true);
    nav_scroll.set_propagate_natural_height(false);
    nav_scroll.set_propagate_natural_width(false);
    nav_scroll.set_kinetic_scrolling(true);

    let nav_box = GtkBox::new(Orientation::Vertical, 3);
    nav_box.set_margin_start(10);
    nav_box.set_margin_end(10);
    nav_box.set_margin_top(2);
    nav_box.set_margin_bottom(6);

    let no_match_lbl = Label::new(Some("No matching settings found."));
    no_match_lbl.add_css_class("nav-empty-hint");
    no_match_lbl.set_halign(Align::Start);
    no_match_lbl.set_visible(false);

    // ── Right Content Stack + Overlay Floating Toast ─────────────────────────
    let content_wrap = GtkBox::new(Orientation::Vertical, 0);
    content_wrap.add_css_class("content-pane");
    content_wrap.set_hexpand(true);
    content_wrap.set_vexpand(true);
    content_wrap.set_overflow(gtk4::Overflow::Hidden);

    let toast = FloatingToast::new();

    let stack = Stack::new();
    stack.set_transition_type(StackTransitionType::Crossfade);
    stack.set_transition_duration(140);
    stack.set_hexpand(true);
    stack.set_vexpand(true);

    stack.add_named(
        &pages::ai::build_page(&win, &guide, &toast),
        Some(PageId::Ai.slug()),
    );
    stack.add_named(
        &pages::studio::build_page(&guide, &toast),
        Some(PageId::Studio.slug()),
    );
    stack.add_named(
        &pages::modes::build_page(&guide, &toast),
        Some(PageId::Modes.slug()),
    );
    stack.add_named(
        &pages::appearance::build_page(&win, &guide, &toast),
        Some(PageId::Appearance.slug()),
    );
    stack.add_named(
        &pages::network::build_page(&win, &guide, &toast),
        Some(PageId::Network.slug()),
    );
    stack.add_named(
        &pages::device::build_page(&guide, &toast),
        Some(PageId::Device.slug()),
    );
    stack.add_named(
        &pages::language::build_page(&guide, &toast),
        Some(PageId::Language.slug()),
    );
    stack.add_named(
        &pages::privacy::build_page(&win, &guide, &toast),
        Some(PageId::Privacy.slug()),
    );
    stack.add_named(
        &pages::maintenance::build_page(&win, &guide, &toast),
        Some(PageId::Maintenance.slug()),
    );
    stack.add_named(
        &pages::timemachine::build_page(&guide, &toast),
        Some(PageId::TimeMachine.slug()),
    );
    stack.add_named(
        &pages::about::build_page(&guide, &toast),
        Some(PageId::About.slug()),
    );

    let overlay = Overlay::new();
    overlay.set_hexpand(true);
    overlay.set_vexpand(true);
    overlay.set_child(Some(&stack));

    let close_btn = Button::with_label("×");
    close_btn.add_css_class("window-close-btn");
    close_btn.set_halign(Align::End);
    close_btn.set_valign(Align::Start);
    close_btn.set_margin_top(14);
    close_btn.set_margin_end(16);
    let win_close = win.clone();
    close_btn.connect_clicked(move |_| {
        win_close.close();
    });
    overlay.add_overlay(&close_btn);
    overlay.add_overlay(toast.widget());

    content_wrap.append(&overlay);

    // Build grouped sidebar entries with 32x32 pastel-squircle symbolic icon badges
    let nav_buttons: Rc<RefCell<Vec<(PageId, Button)>>> = Rc::new(RefCell::new(Vec::new()));
    let section_headers: Rc<RefCell<Vec<(NavGroup, Label)>>> = Rc::new(RefCell::new(Vec::new()));

    let groups = [
        NavGroup::GulfAi,
        NavGroup::Personalize,
        NavGroup::Device,
        NavGroup::System,
    ];

    for group in groups {
        let hdr = Label::new(Some(group.label()));
        hdr.add_css_class("nav-section-header");
        hdr.set_halign(Align::Start);
        hdr.set_xalign(0.0);
        nav_box.append(&hdr);
        section_headers.borrow_mut().push((group, hdr));

        for meta in PAGES.iter().filter(|m| m.group == group) {
            let btn = Button::new();
            btn.add_css_class("nav-item");
            btn.set_halign(Align::Fill);
            btn.set_hexpand(true);

            let row_box = GtkBox::new(Orientation::Horizontal, 10);
            row_box.set_halign(Align::Fill);
            row_box.set_hexpand(true);
            row_box.set_valign(Align::Center);

            let badge = GtkBox::new(Orientation::Horizontal, 0);
            badge.add_css_class("nav-icon-badge");
            badge.add_css_class(meta.badge_class);
            badge.set_halign(Align::Start);
            badge.set_hexpand(false);
            badge.set_valign(Align::Center);
            badge.set_size_request(30, 30);

            let icon = Image::from_icon_name(meta.icon_name);
            icon.set_pixel_size(17);
            icon.set_halign(Align::Center);
            icon.set_valign(Align::Center);
            icon.set_hexpand(true);
            icon.set_vexpand(true);
            badge.append(&icon);

            let text = Label::new(Some(meta.title));
            text.add_css_class("nav-label");
            text.set_hexpand(true);
            text.set_halign(Align::Fill);
            text.set_xalign(0.0);
            text.set_wrap(false);
            text.set_ellipsize(gtk4::pango::EllipsizeMode::End);

            row_box.append(&badge);
            row_box.append(&text);
            btn.set_child(Some(&row_box));

            let id = meta.id;
            let stack_c = stack.clone();
            let btns_c = nav_buttons.clone();
            btn.connect_clicked(move |_| {
                stack_c.set_visible_child_name(id.slug());
                for (pid, b) in btns_c.borrow().iter() {
                    set_css_flag(b, "active", *pid == id);
                }
            });

            nav_box.append(&btn);
            nav_buttons.borrow_mut().push((id, btn));
        }
    }

    nav_box.append(&no_match_lbl);
    nav_scroll.set_child(Some(&nav_box));
    sidebar.append(&nav_scroll);
    sidebar.append(&guide_wrap);

    // Select initial page from `--tab` CLI argument
    let select_page = {
        let stack_c = stack.clone();
        let btns_c = nav_buttons.clone();
        move |target: PageId| {
            stack_c.set_visible_child_name(target.slug());
            for (pid, b) in btns_c.borrow().iter() {
                set_css_flag(b, "active", *pid == target);
            }
        }
    };
    select_page(initial_tab);

    // Universal Search fuzzy/intent filtering + instant jump to best match
    {
        let btns_c = nav_buttons.clone();
        let hdrs_c = section_headers.clone();
        let no_match_c = no_match_lbl.clone();
        let stack_c = stack.clone();

        search_entry.connect_changed(move |entry| {
            let query = entry.text().to_string();
            let trimmed = query.trim();

            let mut best_match: Option<(u32, PageId)> = None;
            let mut visible_count = 0usize;

            for (pid, btn) in btns_c.borrow().iter() {
                let meta = PAGES.iter().find(|m| m.id == *pid);
                let score = meta.map(|m| m.match_score(trimmed)).unwrap_or(0);
                let visible = trimmed.is_empty() || score > 0;
                btn.set_visible(visible);
                if visible {
                    visible_count += 1;
                    if !trimmed.is_empty() {
                        match best_match {
                            Some((best_score, _)) if score <= best_score => {}
                            _ => best_match = Some((score, *pid)),
                        }
                    }
                }
            }

            for (group, hdr) in hdrs_c.borrow().iter() {
                let has_visible = btns_c.borrow().iter().any(|(pid, btn)| {
                    btn.is_visible()
                        && PAGES
                            .iter()
                            .any(|m| m.id == *pid && m.group == *group)
                });
                hdr.set_visible(has_visible);
            }

            no_match_c.set_visible(visible_count == 0);

            if let Some((_, target)) = best_match {
                stack_c.set_visible_child_name(target.slug());
                for (pid, btn) in btns_c.borrow().iter() {
                    set_css_flag(btn, "active", *pid == target);
                }
            }
        });
    }

    root.append(&sidebar);
    root.append(&content_wrap);
    win.set_child(Some(&root));
    win.present();
}

fn main() -> ExitCode {
    let initial_tab = match parse_cli_args() {
        CliResult::Launch(tab) => tab,
        CliResult::Exit(code) => return code,
    };

    glib::set_prgname(Some("gulf-settings"));
    glib::set_application_name("Gulf Settings");

    let app = Application::builder()
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();

    app.connect_activate(move |application| {
        build_ui(application, initial_tab);
    });

    let gtk_code = app.run_with_args::<&str>(&[]);
    if gtk_code == glib::ExitCode::SUCCESS {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
