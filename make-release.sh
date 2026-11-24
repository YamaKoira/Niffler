#!/usr/bin/env bash
# =====================================================================
#  Builds everything you hand over, into release-out/ (counterpart of make-release.bat):
#    niffler                          the real build (works with the real add-on)
#    install.sh, uninstall.sh         for your users (install.sh uses the niffler next to it)
#    Niffler-extension-VERSION.zip    the add-on, to submit to addons.mozilla.org
#
#  Not to be confused with setup.sh, which makes the DEV copy in dist-dev/.
# =====================================================================
set -euo pipefail
SELF="$(readlink -f "$0")"
cd "$(dirname "$SELF")"
. tools/common.sh

echo "== Checking what is needed =="
check_deps build || exit 1

echo "== Building Niffler (release) =="
# make sure no dev add-on ID leaks into this build
env -u NIFFLER_EXT_ID cargo build --release
rm -rf release-out
mkdir release-out
cp target/release/niffler release-out/niffler
cp scripts/install.sh scripts/uninstall.sh release-out/
chmod +x release-out/niffler release-out/install.sh release-out/uninstall.sh

# safety check: the binary says what it is, and a dev build must never be released
line=$(release-out/niffler version)
devbuild() {
    echo
    echo "STOP: this niffler is not a release build, it says: $line"
    echo "Do not release it. Run make-release.sh again from a fresh terminal."
    exit 1
}
case "$line" in *"(release)"*) ;; *) devbuild ;; esac
if grep -q 'niffler-dev@' release-out/niffler; then devbuild; fi

# the version number comes from the add-on manifest
ver=$(sed -n 's/.*"version":[[:space:]]*"\([^"]*\)".*/\1/p' extension/manifest.json | head -n 1)
[ -n "$ver" ] || { echo "no version found in extension/manifest.json" >&2; exit 1; }
echo "== Packing the add-on $ver =="
zipfile="$PWD/release-out/Niffler-extension-$ver.zip"
if have bsdtar; then
    bsdtar -a -c -f "$zipfile" -C extension .
elif have zip; then
    (cd extension && zip -q -r -X "$zipfile" .)
else
    echo "Need bsdtar (package libarchive) or zip to pack the add-on." >&2
    exit 1
fi
# checksum, so people can verify the download
(cd release-out && sha256sum niffler > SHA256SUMS.txt)

echo
echo "Ready in release-out/ :"
ls release-out
echo
echo "Handing it over directly? Send niffler, install.sh and uninstall.sh together."
echo "Submit Niffler-extension-$ver.zip to addons.mozilla.org."
