#!/usr/bin/env bash
# Removes what install.sh added: the Firefox link and the Niffler folder.
set -euo pipefail

HOST_NAME="io.niffler.host"
NF_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/niffler"
CFG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/niffler"
HOST_JSON="$HOME/.mozilla/native-messaging-hosts/$HOST_NAME.json"

echo
echo "  This removes Niffler:"
echo "    - the Firefox link  $HOST_JSON"
echo "    - the folder  $NF_DIR  with niffler, your download history and the list of what was downloaded"
echo "  The files you downloaded are not touched."
echo
read -r -p "  Continue? [y/N] " answer
case "$answer" in y|Y) ;; *) exit 0 ;; esac

if command -v pgrep >/dev/null 2>&1 && pgrep -f "$NF_DIR/niffler run" >/dev/null 2>&1; then
    echo
    echo "  A download is running right now. Wait for it to finish, then try again."
    exit 1
fi

rm -f "$HOST_JSON"
rm -rf "$NF_DIR"
if [ -e "$NF_DIR" ]; then
    echo "  Some files could not be deleted. Delete the folder $NF_DIR by hand."
    exit 1
fi

if [ -d "$CFG_DIR" ]; then
    echo
    echo "  Your settings file is kept in $CFG_DIR"
    read -r -p "  Delete that too? [y/N] " answer
    case "$answer" in y|Y) rm -rf "$CFG_DIR" ;; esac
fi
echo
echo "  Done. Last step: remove the Niffler add-on in Firefox (about:addons)."
echo
