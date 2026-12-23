#!/bin/sh
# Installs (or updates) Calma on Linux and macOS, for the current user only:
#   curl -fsSL https://github.com/__REPO__/releases/latest/download/install.sh | sh
# To remove it (tasks are kept): the same command ending in "| sh -s remove".
set -eu

fail() { echo "Error: $*" >&2; exit 1; }

checksum() {
    if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1
}

# Everything is inside functions: a download cut off halfway runs nothing.
download() {
    curl -fsSL --proto "=https${CALMA_BASE:+,file}" -o "$tmp/$1" "$base/$1" ||
        fail "could not download $base/$1"
}

install_calma() {
    repo="${CALMA_REPO:-__REPO__}"
    base="${CALMA_BASE:-https://github.com/$repo/releases/latest/download}"
    os=$(uname -s)
    bin="$HOME/.local/bin/calma"
    data="${XDG_DATA_HOME:-$HOME/.local/share}"
    icon="$data/icons/hicolor/512x512/apps/calma.png"
    entry="$data/applications/calma.desktop"

    if [ "${1:-}" = remove ]; then
        if [ "$os" = Darwin ]; then
            rm -rf "$HOME/Applications/Calma.app"
        else
            rm -f "$bin" "$icon" "$entry"
        fi
        echo "Calma has been removed. Your tasks have been kept."
        return
    fi

    case "$os $(uname -m)" in
        "Linux x86_64") file=calma-linux-x86_64.tar.gz ;;
        Darwin\ *) file=calma-macos.zip ;;
        *) fail "there is no ready-made version for $os $(uname -m); build it with: make install" ;;
    esac

    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' EXIT
    download "$file"
    download SHA256SUMS
    expected=$(awk -v f="$file" '$2 == f || $2 == "*" f { print $1 }' "$tmp/SHA256SUMS")
    # shellcheck disable=SC2015
    [ -n "$expected" ] && [ "$(checksum "$tmp/$file")" = "$expected" ] ||
        fail "the SHA-256 checksum of $file does not match; nothing was installed"

    if [ "$os" = Darwin ]; then
        mkdir -p "$HOME/Applications"
        rm -rf "$HOME/Applications/Calma.app"
        ditto -x -k "$tmp/$file" "$HOME/Applications"
        echo "Installed in ~/Applications/Calma.app"
    else
        tar -xzf "$tmp/$file" -C "$tmp"
        mkdir -p "$HOME/.local/bin" "${icon%/*}" "${entry%/*}"
        # Replacing it with "mv" does not damage a copy of Calma that is open.
        cp "$tmp/calma" "$bin.new" && chmod 755 "$bin.new" && mv "$bin.new" "$bin"
        cp "$tmp/calma.png" "$icon"
        # The full path: an icon cache left by another program would hide a new icon.
        sed "s|@BIN@|$bin|; s|@ICON@|$icon|" "$tmp/calma.desktop" >"$entry"
        echo "Installed. Search for \"Calma\" in the applications menu."
        "$bin" --version >/dev/null 2>&1 ||
            echo "Warning: it does not start on this system (it needs glibc 2.36 or newer and fontconfig)."
    fi
}

install_calma "$@"
