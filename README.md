# Niffler

Right-click anything shiny and Niffler collects the whole gallery with
[gallery-dl](https://github.com/mikf/gallery-dl). It is the gallery-dl sibling of Reynard:
a Firefox add-on plus a small Rust program (`niffler`) that Firefox starts through native messaging.
Windows and Arch Linux. Firefox only for now.

Version 0.2.0: the right-click download, a live count, and a settings page with general settings and per-site rules.

## What it does

- **One context-menu entry, "Niffler".** Click it and the download starts immediately.
  - On a link it takes the link's address.
  - Anywhere else it takes the address of the page you are on (a gallery lives on its page, so
    right-clicking one image of a post means the post).
  - The image file itself is used only if there is nothing else.
- **A live count.** The popup shows `30 so far...` (and `(4 skipped)` for files you already had) and
  keeps counting while gallery-dl works. gallery-dl does not know a gallery's size in advance, so there
  is no "N of M".
- **Skips what you already have.** gallery-dl's download archive is on by default, so running the same
  gallery again only fetches what is new. It is kept in `data/archive.sqlite3`.
- **Toolbar icon states.** idle (grey), active (orange), done (green), error (red).
- **Cancel** stops gallery-dl and everything it started. **Folder** shows the last saved file in its folder.
- Downloads keep running if you close Firefox.

Not yet: Pixiv logins/ugoira conversion, artist pages, Chrome.

## Settings

Open the settings page from the toolbar popup: *Status*, then *Settings...*. It edits `settings.toml` in place, so
your own comments and spacing are kept, and a backup of the previous file goes to `data/settings.backup.toml`.
You can still edit the file by hand ("Open settings file").

**General**

| setting | meaning |
| --- | --- |
| Download folder (`default_dir`) | where downloads go; gallery-dl adds its own sub-folders (site, artist, ...) below it |
| Flags (`extra_args`) | gallery-dl options for every download. Toggles for the common ones (cookies from your browser, waiting between files or requests, ZIP/CBZ packing, metadata and tags); anything else goes in *Custom flags* and is kept as written |
| Skip files downloaded before (`use_archive`) | gallery-dl remembers what it fetched, so running a gallery again only gets what is new |
| No sub-folders (`flat_folders`) | every file goes directly into the folder (uses gallery-dl's `-D` instead of `-d`) |
| File names (`filename`) | gallery-dl's file name format, e.g. `{id}_{num}.{extension}`; empty = gallery-dl's default |
| gallery-dl program (`gallery_dl`) | `bin\gallery-dl.exe` on Windows, `gallery-dl` from PATH on Linux |

**Sites.** Add rules that match a link by pattern (`*` = anything, `?` = one character, matched against the whole
link, e.g. `*pixiv.net*`). The first matching rule wins. A rule can set its own folder, flags (added on top of the
default flags, or on their own), file names, sub-folders and archive behaviour; everything it leaves alone follows the
general setting. *Try a link* shows which rule a link would use, including your unsaved changes.

Niffler runs gallery-dl with `--config-ignore` and reads **only its own** `gallery-dl.conf`, which sits next
to `settings.toml`. Your own gallery-dl configuration is never touched. Site logins and tokens go in that file, or use
*Cookies from browser* for a quick login.

Windows: `%APPDATA%\Niffler\`. Linux: `~/.config/niffler/`.

## Build and install

**Development copy** (separate add-on ID, host name, settings and history, so an installed Niffler is untouched):

- Windows: `setup.bat`. Linux: `./setup.sh`.
- Then in Firefox: `about:debugging#/runtime/this-firefox`, *Load Temporary Add-on*, `dist-dev/extension/manifest.json`.
- Remove it again with `uninstall.bat` (Windows) and by deleting `dist-dev` and `target-dev`.

**Release:** `make-release.bat` / `./make-release.sh` builds into `release-out/`:
`niffler(.exe)`, the installer and uninstaller, and `Niffler-extension-VERSION.zip` for addons.mozilla.org.
It refuses to release a dev build.

**Install:** Windows `install-local.bat` (next to `niffler.exe`), Linux `./install.sh`. No admin rights. On Linux,
install gallery-dl first: `sudo pacman -S gallery-dl`.

On Windows the installer downloads gallery-dl.exe from the gallery-dl project's build repository
(github.com/gdl-org/builds), pinned to one version and checked against a fixed SHA-256. To change the pinned
version, update `tools/gallery-dl-pin.txt`, `tools/fetch.ps1` and `scripts/install-local.bat` together;
`make-release.bat` checks that they agree. To update an installed gallery-dl, delete
`%LOCALAPPDATA%\Niffler\bin\gallery-dl.exe` and run `install-local.bat` again.

## Command line

```
niffler download <url>   download now, with a live count
niffler jobs             list downloads and their status
niffler kill <id>        stop a download
niffler clear            forget finished downloads
niffler settings         show where settings.toml is
niffler version          release or dev build
```

## Tests

- `cargo test` runs the unit tests (settings, rule matching, saving in place, the command line, error messages, the host).
- `node tests/flags.test.js` tests the flag toggles and the pattern matcher the settings page uses.

Beyond that, counting, the archive, cancel, site rules, the settings page (in jsdom, against the real core), the Firefox
message protocol and the Linux scripts were exercised against a real gallery-dl on Linux. The Windows scripts, the folder
dialog and the add-on inside a real Firefox have not been run yet.
