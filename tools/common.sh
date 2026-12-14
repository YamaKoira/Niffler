# shellcheck shell=bash
# Shared helpers for setup.sh and make-release.sh. Sourced, not run.
# (scripts/install.sh is meant to be copied around alone, so it carries its own copies.)

have() { command -v "$1" >/dev/null 2>&1; }

# check_deps build|run
# Lists what is missing and how to get it on Arch. Returns 1 if anything is.
#   run   = what Niffler needs at runtime: gallery-dl (ffmpeg is optional: Pixiv ugoira only)
#   build = the same, plus Rust (rust or rustup) and a C linker
check_deps() {
    local mode="${1:-run}" pkgs=() notes=() optional=()
    have gallery-dl || pkgs+=(gallery-dl)
    have ffmpeg || optional+=("ffmpeg (turns Pixiv ugoira into a video or an animated image): sudo pacman -S --needed ffmpeg")
    if [ "$mode" = build ]; then
        if have cargo && cargo --version >/dev/null 2>&1; then
            :
        elif have rustup; then
            notes+=("rustup is installed but has no toolchain yet: run  rustup default stable")
        else
            pkgs+=(rust)
            notes+=("(rustup works too: sudo pacman -S rustup && rustup default stable)")
        fi
        { have cc || have gcc; } || pkgs+=(gcc)
    fi
    local o
    for o in "${optional[@]}"; do echo "  Optional: $o"; done
    if [ ${#pkgs[@]} -eq 0 ] && [ ${#notes[@]} -eq 0 ]; then
        return 0
    fi
    echo
    if [ ${#pkgs[@]} -gt 0 ]; then
        echo "  Missing: ${pkgs[*]}"
        echo "  Install with:  sudo pacman -S --needed ${pkgs[*]}"
    fi
    local n
    for n in "${notes[@]}"; do echo "  $n"; done
    echo
    return 1
}

# write_host_manifest NAME DESCRIPTION EXE_PATH EXTENSION_ID [MORE_EXTENSION_IDS...]
# Tells Firefox where the native host is: one small .json file, no admin rights.
write_host_manifest() {
    local dir="$HOME/.mozilla/native-messaging-hosts" exe name="$1" desc="$2" ids x
    mkdir -p "$dir"
    exe=$(printf '%s' "$3" | sed 's/\\/\\\\/g; s/"/\\"/g')
    ids="\"$4\""
    shift 4
    for x in "$@"; do ids="$ids, \"$x\""; done
    cat > "$dir/$name.json" <<JSON
{
  "name": "$name",
  "description": "$desc",
  "path": "$exe",
  "type": "stdio",
  "allowed_extensions": [$ids]
}
JSON
}
