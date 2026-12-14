#!/usr/bin/env bash
# =====================================================================
#  Niffler installer for Arch Linux. It is a plain script: read it first.
#
#  What it does, in order:
#    1. Puts niffler into  ~/.local/share/niffler  (the "niffler" file next to this
#       script, put there by make-release.sh)
#    2. Checks that gallery-dl is installed (it comes from your package manager)
#    3. Tells Firefox where niffler is: one small .json file in
#       ~/.mozilla/native-messaging-hosts
#  No root needed. Nothing else on your system is changed.
#  uninstall.sh removes all of it. Run this script again to update.
# =====================================================================
set -euo pipefail

# ---- the only things that ever need editing ----
EXT_ID="niffler@niffler-yamakoira"
HOST_NAME="io.niffler.host"
NF_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/niffler"
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

have() { command -v "$1" >/dev/null 2>&1; }
fail() { echo; echo "  $*" >&2; exit 1; }

echo
echo "  Niffler installer"
echo "  -----------------"
echo "  Install folder : $NF_DIR"
echo "  Firefox link   : ~/.mozilla/native-messaging-hosts/$HOST_NAME.json"
echo

# ---- what has to be on the system already ----
if ! have gallery-dl; then
    echo "  Missing: gallery-dl"
    echo "  Install with:  sudo pacman -S --needed gallery-dl"
    echo
    echo "  Niffler cannot download anything without it."
    if [ -t 0 ]; then
        read -r -p "  Install Niffler anyway? [y/N] " answer
        case "$answer" in y|Y) ;; *) exit 1 ;; esac
    else
        exit 1
    fi
elif [ -t 0 ]; then
    read -r -p "  Press Enter to install, or Ctrl+C to cancel. "
fi
echo

# ---- 1. niffler ----
echo "[1/3] Installing niffler ..."
mkdir -p "$NF_DIR"
if [ -f "$HERE/niffler" ]; then
    src="$HERE/niffler"
else
    fail "There is no \"niffler\" file next to this script. Run make-release.sh in the project folder and use the install.sh in release-out."
fi
# copy next to it, then rename: this works even while the old one is running
cp "$src" "$NF_DIR/niffler.new"
chmod 755 "$NF_DIR/niffler.new"
mv -f "$NF_DIR/niffler.new" "$NF_DIR/niffler"

# ---- 2. gallery-dl ----
echo "[2/3] Checking gallery-dl ..."
if have gallery-dl; then
    echo "      gallery-dl $(gallery-dl --version 2>/dev/null || echo '(version unknown)')"
else
    echo "      gallery-dl is not installed yet: install it before downloading."
fi
if have ffmpeg; then
    echo "      ffmpeg found (used to turn Pixiv ugoira into a video or an animated image)"
else
    echo "      ffmpeg is not installed. It is only needed for Pixiv ugoira: sudo pacman -S ffmpeg"
fi

# ---- 3. tell Firefox about it ----
echo "[3/3] Registering with Firefox ..."
mkdir -p "$HOME/.mozilla/native-messaging-hosts"
json_path=$(printf '%s' "$NF_DIR/niffler" | sed 's/\\/\\\\/g; s/"/\\"/g')
cat > "$HOME/.mozilla/native-messaging-hosts/$HOST_NAME.json" <<JSON
{
  "name": "$HOST_NAME",
  "description": "Niffler native host",
  "path": "$json_path",
  "type": "stdio",
  "allowed_extensions": ["$EXT_ID", "yarn@yile-yamakoira"]
}
JSON

# ---- check that it starts (also creates your settings file) ----
"$NF_DIR/niffler" settings || fail "niffler was installed but would not start."

echo
echo "  Niffler is installed."
echo "  Last step: add the Niffler add-on to Firefox: about:addons, the gear icon,"
echo "  Install Add-on From File."
echo
