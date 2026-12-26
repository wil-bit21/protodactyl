#!/bin/sh
set -eu

repo="${PROTODACTYL_REPO:-OWNER/protodactyl}"
version="${PROTODACTYL_VERSION:-latest}"
install_dir="${PROTODACTYL_INSTALL_DIR:-$HOME/.local/bin}"

fail() {
    echo "protodactyl install: $1" >&2
    exit 1
}

fetch() {
    if command -v curl >/dev/null 2>&1; then
        curl -fsSL "$1" -o "$2" || fail "could not download $1"
    elif command -v wget >/dev/null 2>&1; then
        wget -qO "$2" "$1" || fail "could not download $1"
    else
        fail "curl or wget is required"
    fi
}

detect_target() {
    case "$(uname -s)" in
        Linux) system="unknown-linux-gnu" ;;
        Darwin) system="apple-darwin" ;;
        *) fail "unsupported system $(uname -s). On Windows, use install.ps1" ;;
    esac
    case "$(uname -m)" in
        x86_64 | amd64) cpu="x86_64" ;;
        arm64 | aarch64) cpu="aarch64" ;;
        *) fail "unsupported processor $(uname -m)" ;;
    esac
    echo "$cpu-$system"
}

checksum() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | awk '{print $1}'
    elif command -v shasum >/dev/null 2>&1; then
        shasum -a 256 "$1" | awk '{print $1}'
    else
        fail "sha256sum or shasum is required"
    fi
}

add_to_path() {
    line="export PATH=\"$install_dir:\$PATH\""
    profile=""
    case "${SHELL:-}" in
        */zsh) profile="${ZDOTDIR:-$HOME}/.zshrc" ;;
        */bash)
            if [ "$(uname -s)" != "Darwin" ]; then
                profile="$HOME/.bashrc"
            elif [ -f "$HOME/.bash_profile" ] || [ ! -f "$HOME/.profile" ]; then
                profile="$HOME/.bash_profile"
            else
                profile="$HOME/.profile"
            fi
            ;;
    esac
    if [ -n "${PROTODACTYL_NO_PATH:-}" ] || [ -z "$profile" ]; then
        echo "Add this to your shell profile: $line"
        return
    fi
    grep -qsF "$line" "$profile" || printf '\n%s\n' "$line" >>"$profile"
    echo "Added $install_dir to PATH in $profile. Open a new terminal to use it."
}

install_skill() {
    skills="protodactyl protodactyl-mockup protodactyl-build protodactyl-check protodactyl-import"
    for skill in $skills; do
        fetch "$base/$skill.SKILL.md" "$tmp/$skill.SKILL.md"
    done
    for agent in "$HOME/.claude" "$HOME/.codex"; do
        if [ -d "$agent" ]; then
            for skill in $skills; do
                mkdir -p "$agent/skills/$skill"
                cp "$tmp/$skill.SKILL.md" "$agent/skills/$skill/SKILL.md"
            done
            echo "Added the protodactyl skills to $agent/skills"
        fi
    done
}

main() {
    target="${PROTODACTYL_TARGET:-}"
    [ -n "$target" ] || target="$(detect_target)"

    if [ -n "${PROTODACTYL_DOWNLOAD_URL:-}" ]; then
        base="$PROTODACTYL_DOWNLOAD_URL"
    elif [ "$version" = "latest" ]; then
        base="https://github.com/$repo/releases/latest/download"
    else
        base="https://github.com/$repo/releases/download/v${version#v}"
    fi

    archive="protodactyl-$target.tar.gz"
    tmp="$(mktemp -d)"
    trap 'rm -rf "$tmp"' EXIT

    echo "Downloading protodactyl for $target"
    fetch "$base/$archive" "$tmp/$archive"
    fetch "$base/SHA256SUMS" "$tmp/SHA256SUMS"

    expected="$(awk -v f="$archive" '$2 == f || $2 == ("*" f) {print $1}' "$tmp/SHA256SUMS")"
    [ -n "$expected" ] || fail "no checksum published for $archive"
    actual="$(checksum "$tmp/$archive")"
    [ "$expected" = "$actual" ] || fail "checksum mismatch for $archive"

    tar -xzf "$tmp/$archive" -C "$tmp"
    mkdir -p "$install_dir"
    mv -f "$tmp/protodactyl" "$install_dir/protodactyl"
    chmod 755 "$install_dir/protodactyl"

    installed="$("$install_dir/protodactyl" --version)" || fail "protodactyl was installed but does not run on this system"
    echo "Installed $installed to $install_dir"

    [ -n "${PROTODACTYL_NO_SKILL:-}" ] || install_skill

    case ":$PATH:" in
        *":$install_dir:"*) ;;
        *) add_to_path ;;
    esac
}

main
