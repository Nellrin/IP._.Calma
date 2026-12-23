#!/bin/sh
# Libraries needed to build and run Calma. The package manager asks for confirmation.
set -e
# shellcheck source=/dev/null
. /etc/os-release
SUDO=""
[ "$(id -u)" -eq 0 ] || SUDO=sudo

case "$ID ${ID_LIKE:-}" in
    *debian* | *ubuntu*) # Ubuntu, Linux Mint, Debian
        $SUDO apt-get update
        $SUDO apt-get install build-essential pkg-config libfontconfig1-dev \
            libxkbcommon0 libxkbcommon-x11-0 libwayland-client0 libwayland-cursor0 libwayland-egl1 \
            libx11-6 libx11-xcb1 libxcursor1 libxrandr2 libxi6
        ;;
    *fedora*)
        $SUDO dnf install gcc pkgconf-pkg-config fontconfig-devel \
            libxkbcommon libxkbcommon-x11 libwayland-client libwayland-cursor libwayland-egl \
            libX11 libX11-xcb libXcursor libXrandr libXi
        ;;
    *arch*) # Arch, Manjaro
        $SUDO pacman -S --needed base-devel pkgconf fontconfig \
            libxkbcommon libxkbcommon-x11 wayland libx11 libxcb libxcursor libxrandr libxi
        ;;
    *)
        echo "Unrecognised distribution ($ID). Install gcc, pkg-config and the fontconfig development files." >&2
        exit 1
        ;;
esac

command -v cargo >/dev/null || echo "Rust is missing: install it from https://rustup.rs (1.95 or newer)."
