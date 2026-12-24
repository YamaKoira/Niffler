#!/usr/bin/env bash
# =====================================================================
#  Development build of Niffler (Linux, the counterpart of setup.bat).
#
#  Builds into dist-dev/ and registers it as a SEPARATE "dev" Niffler: its own
#  Firefox host name, its own add-on ID, its own settings and history. An
#  installed Niffler (scripts/install.sh) keeps working untouched next to it.
# =====================================================================
set -euo pipefail
SELF="$(readlink -f "$0")"
cd "$(dirname "$SELF")"
. tools/common.sh

DEV_HOST="io.niffler.host.dev"
DEV_EXT_ID="niffler-dev@niffler-yamakoira"

echo "== Checking what is needed =="
check_deps build || exit 1

echo "== Building Niffler dev =="
# the binary is compiled so that it answers to the dev add-on only
NIFFLER_EXT_ID="$DEV_EXT_ID" cargo build --release --target-dir target-dev
mkdir -p dist-dev
# copy next to it, then rename: that works even while the old one is running
cp target-dev/release/niffler dist-dev/niffler.new
mv -f dist-dev/niffler.new dist-dev/niffler

# the dev copy keeps its own settings.toml next to the binary
[ -f dist-dev/portable.txt ] || echo "Niffler dev copy: settings.toml is kept in this folder." > dist-dev/portable.txt
cfg="${XDG_CONFIG_HOME:-$HOME/.config}/niffler/settings.toml"
if [ ! -f dist-dev/settings.toml ] && [ -f "$cfg" ]; then cp "$cfg" dist-dev/settings.toml; fi

echo "== Creating the dev add-on =="
bash tools/make-dev-extension.sh dist-dev/extension "$DEV_EXT_ID" "$DEV_HOST"

echo "== Registering the dev host with Firefox =="
write_host_manifest "$DEV_HOST" "Niffler native host (dev)" "$PWD/dist-dev/niffler" "$DEV_EXT_ID" "yarn-dev@yile-yamakoira"

echo
echo "Settings file of the dev copy:"
./dist-dev/niffler settings
echo
echo "Done. An installed Niffler was not touched."
echo "To test: in Firefox open about:debugging#/runtime/this-firefox, choose"
echo "\"Load Temporary Add-on\" and pick dist-dev/extension/manifest.json"
echo "The dev add-on is called \"Niffler (dev)\" and only talks to dist-dev/niffler."
