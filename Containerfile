# المرحلة الأولى: بناء gulf-greeter و gulf-shell بـ Rust + GTK4
FROM quay.io/fedora/fedora-bootc:latest AS greeter-builder
RUN dnf install -y cargo rustc gtk4-devel gtk4-layer-shell-devel pkgconf-pkg-config gcc && dnf clean all

WORKDIR /build/greeter
COPY greeter/Cargo.toml ./Cargo.toml
COPY greeter/src ./src
RUN CARGO_HOME=/tmp/cargo cargo build --release && \
    mkdir -p /build/wallpapers && \
    /build/greeter/target/release/gen-wallpaper /build/wallpapers

WORKDIR /build/gulf-shell
COPY apps/gulf-shell/Cargo.toml ./Cargo.toml
COPY apps/gulf-shell/src ./src
RUN CARGO_HOME=/tmp/cargo cargo build --release

COPY crates /build/crates

WORKDIR /build/apps/gulf-settings
COPY apps/gulf-settings/Cargo.toml ./Cargo.toml
COPY apps/gulf-settings/src ./src
RUN CARGO_HOME=/tmp/cargo cargo build --release

WORKDIR /build/apps/gulf-launcher
COPY apps/gulf-launcher/Cargo.toml ./Cargo.toml
COPY apps/gulf-launcher/src ./src
RUN CARGO_HOME=/tmp/cargo cargo build --release

WORKDIR /build/apps/gulf-super-tap
COPY apps/gulf-super-tap/Cargo.toml ./Cargo.toml
COPY apps/gulf-super-tap/src ./src
RUN CARGO_HOME=/tmp/cargo cargo build --release

WORKDIR /build/apps/gulf-files
COPY apps/gulf-files/Cargo.toml ./Cargo.toml
COPY apps/gulf-files/src ./src
RUN CARGO_HOME=/tmp/cargo cargo build --release

# Gulf OS 0.1 (Atomic) — Base bootc image
#
# Verified Fedora RPMs (Fedora 45):
# - Core desktop, gaming & system: niri, xwayland-satellite, foot, swaybg,
#   gtk4, gtk4-layer-shell, wl-clipboard, cliphist, brightnessctl, gamescope,
#   xdg-desktop-portal, xdg-desktop-portal-gtk, xdg-desktop-portal-gnome,
#   mate-polkit, swaylock, swayidle, mako, udiskie, curl, NetworkManager,
#   pipewire, wireplumber, spice-vdagent, zram-generator, papirus-icon-theme,
#   papirus-icon-theme-dark
# - Typography (AGENTS.md + Unicode/Arabic/Symbols): julietaula-montserrat-fonts
#   (Montserrat, OFL-1.1), ibm-plex-sans-arabic-fonts (IBM Plex Sans Arabic,
#   OFL-1.1), google-noto-sans-fonts, google-noto-sans-arabic-fonts,
#   google-noto-color-emoji-fonts, google-noto-sans-symbols-2-fonts

FROM quay.io/fedora/fedora-bootc:latest

LABEL org.opencontainers.image.title="Gulf OS 0.1 (Atomic)" \
      org.opencontainers.image.description="Minimal atomic Gulf OS base image built on Fedora bootc" \
      org.opencontainers.image.version="0.1"

# Add Brave Browser RPM repository before installing packages
COPY system_files/etc/yum.repos.d/brave-browser.repo /etc/yum.repos.d/brave-browser.repo

# Install core packages and fonts, then clean DNF caches in the same layer.
# Keep services minimal to honor the 0 MB Idle rule (no extra resident daemons).
RUN set -eux && \
    dnf -y install \
        niri \
        xwayland-satellite \
        gamescope \
        foot \
        swaybg \
        procps-ng \
        gtk4 \
        gtk4-layer-shell \
        wl-clipboard \
        cliphist \
        brightnessctl \
        xdg-desktop-portal \
        xdg-desktop-portal-gtk \
        xdg-desktop-portal-gnome \
        mate-polkit \
        swaylock \
        swayidle \
        mako \
        udiskie \
        curl \
        brave-browser \
        NetworkManager \
        pipewire \
        wireplumber \
        spice-vdagent \
        zram-generator \
        fontconfig \
        julietaula-montserrat-fonts \
        ibm-plex-sans-arabic-fonts \
        google-noto-sans-fonts \
        google-noto-sans-arabic-fonts \
        google-noto-color-emoji-fonts \
        google-noto-sans-symbols-2-fonts \
        papirus-icon-theme \
        papirus-icon-theme-dark && \
    fc-cache -f && \
    command -v brave-browser && \
    readlink -f /usr/bin/brave-browser && \
    if [ -e /var/opt/brave.com ] && [ ! -L /var/opt/brave.com ] && [ ! /var/opt/brave.com -ef /usr/lib/opt/brave.com ]; then \
        mkdir -p /usr/lib/opt && \
        mv /var/opt/brave.com /usr/lib/opt/brave.com; \
    elif [ -e /opt/brave.com ] && [ ! -L /opt/brave.com ] && [ ! /opt/brave.com -ef /usr/lib/opt/brave.com ]; then \
        mkdir -p /usr/lib/opt && \
        mv /opt/brave.com /usr/lib/opt/brave.com && \
        ln -s /usr/lib/opt/brave.com /opt/brave.com; \
    fi && \
    dnf clean all && \
    rm -rf /var/cache/dnf /var/cache/libdnf5

# Install static system configuration (zRAM config for 4 GB+ RAM responsiveness)
COPY system_files/ /
COPY system_files/etc/xdg/foot/foot.ini /etc/xdg/foot/foot.ini
COPY system_files/etc/xdg/mako/config /etc/xdg/mako/config
COPY system_files/usr/share/gulf-os/niri/config.kdl /usr/share/gulf-os/niri/config.kdl
COPY system_files/usr/bin/gulf-session /usr/bin/gulf-session
RUN chmod 0755 /usr/bin/gulf-session && \
    chmod 0644 /etc/xdg/mako/config /usr/share/xdg-desktop-portal/niri-portals.conf && \
    rm -f /usr/share/dbus-1/services/fr.emersion.mako.service && \
    niri validate -c /usr/share/gulf-os/niri/config.kdl && \
    if [ ! -e /usr/lib/opt/brave.com ]; then rm -f /usr/lib/tmpfiles.d/gulf-brave.conf; fi

# تثبيت greetd + cage + أيقونات Adwaita + OpenSSL ونسخ gulf-greeter و gulf-shell و gulf-settings وخلفيات الدخول ونظام PIN
RUN dnf install -y greetd cage adwaita-icon-theme openssl && \
    dnf clean all && \
    rm -rf /var/cache/dnf /var/cache/libdnf5

COPY --from=greeter-builder /build/greeter/target/release/gulf-greeter /usr/bin/gulf-greeter
COPY --from=greeter-builder /build/gulf-shell/target/release/gulf-shell /usr/bin/gulf-shell
COPY --from=greeter-builder /build/apps/gulf-settings/target/release/gulf-settings /usr/bin/gulf-settings
COPY --from=greeter-builder /build/apps/gulf-launcher/target/release/gulf-launcher /usr/bin/gulf-launcher
COPY --from=greeter-builder /build/apps/gulf-files/target/release/gulf-files /usr/bin/gulf-files
COPY --from=greeter-builder /build/apps/gulf-super-tap/target/release/gulf-super-tap /usr/libexec/gulf-super-tap
COPY --from=greeter-builder /build/wallpapers /usr/share/backgrounds/gulf-os
COPY system_files/etc/greetd/config.toml /etc/greetd/config.toml
COPY greeter/system/pam-greetd /etc/pam.d/greetd
COPY greeter/system/gulf-pin-auth /usr/libexec/gulf-pin-auth
COPY greeter/system/gulf-set-pin /usr/bin/gulf-set-pin

# Apply OS branding cleanly in /usr/lib/os-release (preserving Fedora ID/VERSION_ID),
# enable core services (greetd on tty1, tty2 rescue shell, spice-vdagentd for GNOME Boxes),
# and lint the bootc container layout.
RUN set -eux && \
    sed -i 's/^PRETTY_NAME=.*/PRETTY_NAME="Gulf OS 0.1 (Atomic)"/' /usr/lib/os-release && \
    grep -q '^PRETTY_NAME="Gulf OS 0.1 (Atomic)"$' /usr/lib/os-release && \
    mkdir -p /var/lib/gulf-os/greeter-state && \
    chmod 1777 /var/lib/gulf-os/greeter-state && \
    chmod 0755 /usr/bin/gulf-greeter /usr/bin/gulf-shell /usr/bin/gulf-settings /usr/bin/gulf-launcher /usr/bin/gulf-files /usr/libexec/gulf-super-tap /usr/libexec/gulf-pin-auth /usr/bin/gulf-set-pin && \
    chmod 0644 /etc/greetd/config.toml /etc/pam.d/greetd /usr/share/applications/gulf-files.desktop /usr/share/icons/hicolor/scalable/apps/gulf-files.svg && \
    (if command -v gtk-update-icon-cache >/dev/null 2>&1; then gtk-update-icon-cache -f -t /usr/share/icons/hicolor || true; fi) && \
    systemctl mask kmsconvt@.service && \
    (systemctl disable getty@tty1.service || true) && \
    systemctl enable NetworkManager.service spice-vdagentd.service greetd.service getty@tty2.service gulf-super-tap.service && \
    systemctl set-default graphical.target && \
    bootc container lint
