# Gulf OS — Agent & Contributor Rules (`AGENTS.md`)

These rules apply to all AI agents and human contributors working across Gulf OS repositories. They are normative: treat every `MUST` and `MUST NOT` as a hard requirement.

---

## 1. Workflow & Git Discipline

- **Plan First**: Before creating, modifying, or deleting any code or specification files, present a concise plan of what will change and why, and wait for approval when making non-trivial changes.
- **Never Commit Directly to `main`**: All work MUST happen on dedicated feature, fix, or spec branches and be integrated via pull request / review. Direct commits and force-pushes to `main` are forbidden.
- **Verify Before Finishing**: Before reporting a task complete, run the relevant builds, linters, type checks, schema validations, and tests for every modified component, and report the exact verification results. Never claim success without running checks.

---

## 2. Resource & Performance Budgets

- **0 MB Idle Rule**: Gulf OS enforces a strict **0 MB Idle** budget for optional features and user-space services.
  - Background daemons MUST NOT be introduced, enabled, or left resident in memory without explicit architectural approval.
  - On-demand capabilities (such as voice sessions or local AI inference) MUST spawn lazily on user invocation and release all memory when stopped or idle.
- **Local AI Memory Gate (< 8 GB RAM)**:
  - Systems with less than **8 GB (8192 MB)** of total physical RAM MUST automatically disable local AI inference and prevent local model loading.
  - Components querying AI readiness (e.g., `gulf-ctl ai status`) MUST report the memory-gate status clearly and gracefully degrade without errors or crashes.

---

## 3. UI, Localization & Design System

- **RTL-First Arabic / English UI**:
  - Every UI surface MUST be designed **RTL-First** with first-class parity between Arabic (`ar`, `rtl`) and English (`en`, `ltr`).
  - Use logical layout properties (e.g., start/end margins, padding, alignment, and directional icon mirroring) rather than hardcoded left/right coordinates.
- **Typography**:
  - Latin script MUST use **Montserrat**.
  - Arabic script MUST use **IBM Plex Sans Arabic**.
  - Both font families MUST be configured with consistent weight and fallback definitions matching `design-tokens.json`.
- **Single Source of Truth for Styling**:
  - All Liquid Glass surfaces, blur radii, opacities, borders, corner radii, colors, and motion timings MUST be sourced from [`design-tokens.json`](./design-tokens.json).
  - Do not hardcode ad-hoc colors, blur values, radii, or animation durations in UI components.

---

## 4. Build Configuration & Licensing

- **Rust Release Profiles**:
  - Every Rust crate shipped in Gulf OS MUST configure its `[profile.release]` in `Cargo.toml` with binary stripping and link-time optimization enabled:
    ```toml
    [profile.release]
    strip = true
    lto = true
    ```
- **License Hygiene (`gulf-core`)**:
  - **No GPL code** (GPLv2, GPLv3, AGPL, or other strong copyleft code/dependencies) is permitted inside the private `gulf-core` repository or linked into private `gulf-core` binaries.
  - Prefer permissive licenses (`MIT`, `Apache-2.0`, `BSD-2-Clause`, `BSD-3-Clause`, `ISC`, `MPL-2.0` where file-level separation is preserved) and verify crate/dependency licenses before adding new dependencies.

---

## 5. Specifications & Contracts

- Inter-process and CLI interactions MUST conform to [`ipc-contract.md`](./ipc-contract.md).
- Visual tokens MUST conform to [`design-tokens.json`](./design-tokens.json).
- Any breaking change to a spec file MUST be proposed in a branch, reviewed, and version-bumped before downstream implementations depend on it.

---

## 6. Build, Bootc & Greetd Guardrails

All changes to the image build, greeter, and authentication stack MUST obey these verified rules:

1. **Multi-stage `Containerfile`**: Both `FROM` lines MUST use the exact same Fedora bootc base image tag (Stage 1: `AS greeter-builder`, Stage 2: final OS image). NEVER delete the second `FROM`.
2. **Cargo cache path in bootc**: `/root` is a symlink to `/var/roothome` during image builds; ALWAYS run Cargo with `CARGO_HOME=/tmp/cargo`.
3. **Fedora `greetd` user**: Fedora's `greetd` package uses the system user `greetd` (NOT `greeter`). ALWAYS keep `user = "greetd"` in `/etc/greetd/config.toml`.
4. **TTY2 rescue shell**: NEVER disable `getty@tty2.service`; ALWAYS keep it enabled alongside `greetd.service` and `graphical.target`.
5. **PAM safety**: NEVER remove `pam_unix.so` as a `sufficient` auth method in `/etc/pam.d/greetd`; standard password login MUST always work as a fallback.
6. **UI Identity**: Maintain the Deepin-inspired floating glass aesthetic (no opaque card containers, no guest mode), the Gulf OS palette (deep navy `#060d19`/`#0b1930`, emerald `#10b981`, gold `#d4af37`), and fonts `Montserrat` + `IBM Plex Sans Arabic`.

---

## Gulf UI Design System (Mandatory for ALL GUI Apps)

All Gulf OS GTK4 desktop applications MUST consume the shared lightweight crate `crates/gulf-ui/` (`gulf-ui = { path = "../../crates/gulf-ui" }`) and obey every rule below:

- **Shared Crate & Runtime**: Pure Rust + GTK4 + `serde`/`serde_json` only. **NO `tokio` runtime** in GUI apps or `gulf-ui`; use `std::thread` + `mpsc` channels + `glib::timeout_add_local` timers for async work and live config watching.
- **Exact Frosted-Glass Tokens & Live Sync**: Source all colors, radii, spacing, and typography from `gulf_ui::tokens`, synchronized live via `~/.config/gulf-os/appearance.json` (`watch_appearance` polling mtime every 500 ms; `auto` switches to Midnight between 19:00 and 06:00):
  - **Clear (Morning Light)**: outer `rgba(236, 243, 246, 0.62)`, card `rgba(255, 255, 255, 0.50)`, hover `rgba(255, 255, 255, 0.68)`, border `rgba(255, 255, 255, 0.55)`, text `#0f172a` / `#475569`.
  - **Tinted (Morning Light)**: outer `rgba(236, 243, 246, 0.80)`, card `rgba(255, 255, 255, 0.72)`.
  - **Midnight Clear**: outer `rgba(18, 26, 36, 0.68)`, card `rgba(30, 41, 59, 0.56)`, hover `rgba(51, 65, 85, 0.68)`, border `rgba(255, 255, 255, 0.14)`, text `#f8fafc` / `#cbd5e1`.
  - **Midnight Tinted**: outer `rgba(18, 26, 36, 0.84)`, card `rgba(30, 41, 59, 0.72)`.
  - **Accent Presets**: Teal `#0d9488`, Blue `#2563eb`, Gold `#d97706`, Graphite `#475569`.
- **Zero Container `opacity`**: NEVER set CSS `opacity` on containers, text, or icons. Achieve translucency strictly with `rgba(...)` backgrounds and borders so text and icons stay crisp and 100% opaque.
- **No GTK White-Button Bleed**: Always declare `background-image: none; box-shadow: none;` on styled buttons, dropdowns, entries, spinbuttons, switches, and scrollbars so Adwaita gradients never bleed through in Midnight mode.
- **Typography Scale**: Use `Montserrat` (Latin) + `IBM Plex Sans Arabic` (Arabic) with consistent hierarchy: `22px` page title (700), `17px` app title (700), `15px` section title (600), `13.5px` row title (500), `13px` body (500), `12px` subtitle (500), `10.5px` uppercase section header (700).
- **Aligned Sidebar Icons**: Every sidebar navigation item uses `gulf_ui::sidebar_nav_button`: a `30×30px` pastel-squircle badge (`border-radius: 9px`, centered `17px` symbolic icon) paired with a single-line label (`Align::Fill`, `hexpand(true)`, `xalign(0.0)`, `EllipsizeMode::End`).
- **Thin `4px` Translucent Scrollbars**: Use overlay kinetic scrolling (`gulf_ui::page_scroll`) with transparent trough and `4px` rounded translucent slider (`rgba(148, 163, 184, 0.35)`, hover `0.58`).
- **3-Tier Page Hierarchy**: Place primary everyday controls at the top, secondary controls in frosted cards below, and power-user options inside a collapsed-by-default `gulf_ui::advanced_expander("Advanced")`.
- **Silent Live-Apply (Zero Layout Jitter)**: Apply settings changes silently in real time. Never insert inline status banners that shift page geometry; use `gulf_ui::ToastController` (bottom-center floating overlay pill, auto-hides after 2 s) for confirmations and errors.
- **Zero Developer Jargon**: Write concise, plain-language user copy in UI titles, subtitles, and toasts (avoid internal tool names, config paths, JSON keys, or CLI flags).
- **Lazy Low-RAM Asset Decoding**: Defer scanning and decoding heavy image galleries (e.g., wallpapers) until `connect_map`, run filesystem scans on a background `std::thread`, and decode scaled thumbnails via `gdk_pixbuf::Pixbuf::from_file_at_scale`.

