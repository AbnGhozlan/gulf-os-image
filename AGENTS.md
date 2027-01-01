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

