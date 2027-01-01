# المرحلة الأولى: بناء gulf-greeter بـ Rust + GTK4
FROM quay.io/fedora/fedora-bootc:latest AS greeter-builder
RUN dnf install -y cargo rustc gtk4-devel pkgconf-pkg-config gcc && dnf clean all
WORKDIR /build
COPY greeter/Cargo.toml ./Cargo.toml
COPY greeter/src ./src
RUN CARGO_HOME=/tmp/cargo cargo build --release && \
    mkdir -p /build/wallpapers && \
    /build/target/release/gen-wallpaper /build/wallpapers

# Gulf OS 0.1 (Atomic) — Base bootc image
#
# Verified Fedora RPMs (Fedora 45):
# - Core desktop, gaming & system: niri, xwayland-satellite, foot, swaybg,
#   waybar, rofi, wl-clipboard, gamescope, NetworkManager, pipewire,
#   wireplumber, zram-generator, papirus-icon-theme, papirus-icon-theme-dark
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
        waybar \
        rofi \
        procps-ng \
        wl-clipboard \
        brave-browser \
        NetworkManager \
        pipewire \
        wireplumber \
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
COPY system_files/etc/xdg/waybar/config.jsonc /etc/xdg/waybar/config.jsonc
COPY system_files/etc/xdg/waybar/style.css /etc/xdg/waybar/style.css
COPY system_files/etc/xdg/rofi/config.rasi /etc/xdg/rofi/config.rasi
COPY system_files/etc/xdg/rofi/gulf-launcher.rasi /etc/xdg/rofi/gulf-launcher.rasi
COPY system_files/etc/xdg/rofi/gulf-menu.rasi /etc/xdg/rofi/gulf-menu.rasi
COPY system_files/etc/xdg/rofi/gulf-ai.rasi /etc/xdg/rofi/gulf-ai.rasi
COPY system_files/usr/share/gulf-os/niri/config.kdl /usr/share/gulf-os/niri/config.kdl
COPY system_files/usr/bin/gulf-session /usr/bin/gulf-session
COPY system_files/usr/bin/gulf-rofi-toggle /usr/bin/gulf-rofi-toggle
COPY system_files/usr/bin/gulf-ai-bar /usr/bin/gulf-ai-bar
COPY system_files/usr/bin/gulf-shortcuts /usr/bin/gulf-shortcuts
RUN chmod 0755 /usr/bin/gulf-session /usr/bin/gulf-rofi-toggle /usr/bin/gulf-ai-bar /usr/bin/gulf-shortcuts && \
    chmod 0644 /etc/xdg/waybar/config.jsonc /etc/xdg/waybar/style.css /etc/xdg/rofi/*.rasi && \
    niri validate -c /usr/share/gulf-os/niri/config.kdl && \
    if [ ! -e /usr/lib/opt/brave.com ]; then rm -f /usr/lib/tmpfiles.d/gulf-brave.conf; fi

# Apply OS branding cleanly in /usr/lib/os-release (preserving Fedora ID/VERSION_ID),
# ensure only core networking is enabled, and lint the bootc container layout.
RUN set -eux && \
    sed -i 's/^PRETTY_NAME=.*/PRETTY_NAME="Gulf OS 0.1 (Atomic)"/' /usr/lib/os-release && \
    grep -q '^PRETTY_NAME="Gulf OS 0.1 (Atomic)"$' /usr/lib/os-release && \
    systemctl enable NetworkManager.service && \
    bootc container lint
    RUN dnf install -y spice-vdagent wl-clipboard && \
    dnf clean all && \
    systemctl mask kmsconvt@.service && \
    systemctl enable getty@tty1.service spice-vdagentd.service


# تثبيت greetd + cage + GTK4 + أيقونات Adwaita + OpenSSL ونسخ gulf-greeter وخلفيات الدخول ونظام PIN
RUN dnf install -y greetd cage gtk4 adwaita-icon-theme openssl && \
    dnf clean all && \
    rm -rf /var/cache/dnf /var/cache/libdnf5

COPY --from=greeter-builder /build/target/release/gulf-greeter /usr/bin/gulf-greeter
COPY --from=greeter-builder /build/wallpapers /usr/share/backgrounds/gulf-os
COPY system_files/etc/greetd/config.toml /etc/greetd/config.toml
COPY greeter/system/pam-greetd /etc/pam.d/greetd
COPY greeter/system/gulf-pin-auth /usr/libexec/gulf-pin-auth
COPY greeter/system/gulf-set-pin /usr/bin/gulf-set-pin

# تفعيل شاشة الدخول على tty1 مع إبقاء tty2 كشبكة أمان (Ctrl+Alt+F2)
RUN chmod 0755 /usr/bin/gulf-greeter /usr/libexec/gulf-pin-auth /usr/bin/gulf-set-pin && \
    chmod 0644 /etc/greetd/config.toml /etc/pam.d/greetd && \
    (systemctl disable getty@tty1.service || true) && \
    systemctl enable greetd.service getty@tty2.service && \
    systemctl set-default graphical.target
