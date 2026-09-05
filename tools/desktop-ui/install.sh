#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
set -euo pipefail
root="$(cd "$(dirname "$0")" && pwd)"
cargo build --locked --release --manifest-path "$root/pointer/Cargo.toml" >&2
chmod +x "$root/scripts/desktop-ui"
mkdir -p "$HOME/.local/bin"
link() {
    local target="$1" dest="$2"
    if [[ -e "$dest" || -L "$dest" ]]; then
        [[ "$(readlink -f "$dest")" == "$target" ]] || { printf 'Existing path: %s\nFix: preserve it before installing this capability.\n' "$dest" >&2; exit 4; }
    else
        ln -s "$target" "$dest"
    fi
}
link "$root/scripts/desktop-ui" "$HOME/.local/bin/desktop-ui"
for base in "$HOME/.claude/skills" "$HOME/.agents/skills" "$HOME/.jcode/skills"; do
    mkdir -p "$base"
    link "$root" "$base/desktop-ui"
done
"$root/scripts/desktop-ui" schema
