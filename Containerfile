# Gulf OS 0.1 (Atomic) — Base bootc image
#
# Verified Fedora RPMs (Fedora 45):
# - Core desktop, gaming & system: gamescope, kitty, NetworkManager, pipewire,
#   wireplumber, zram-generator (official Fedora repos)
# - Typography (AGENTS.md): julietaula-montserrat-fonts (Montserrat, OFL-1.1),
#   ibm-plex-sans-arabic-fonts (IBM Plex Sans Arabic, OFL-1.1)
# - Hyprland: Retired from official Fedora repos after F43; sourced from the
#   maintained `lionheartp/Hyprland` Fedora COPR (disabled after install).

FROM quay.io/fedora/fedora-bootc:latest

LABEL org.opencontainers.image.title="Gulf OS 0.1 (Atomic)" \
      org.opencontainers.image.description="Minimal atomic Gulf OS base image built on Fedora bootc" \
      org.opencontainers.image.version="0.1"

# Install core packages and fonts, then clean DNF caches in the same layer.
# Keep services minimal to honor the 0 MB Idle rule (no extra resident daemons).
RUN set -eux && \
    dnf -y install dnf5-plugins && \
    dnf -y copr enable lionheartp/Hyprland && \
    dnf -y install \
        hyprland \
        gamescope \
        kitty \
        NetworkManager \
        pipewire \
        wireplumber \
        zram-generator \
        julietaula-montserrat-fonts \
        ibm-plex-sans-arabic-fonts && \
    dnf -y copr disable lionheartp/Hyprland && \
    dnf clean all && \
    rm -rf /var/cache/dnf /var/cache/libdnf5

# Install static system configuration (zRAM config for 4 GB+ RAM responsiveness)
COPY system_files/ /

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

