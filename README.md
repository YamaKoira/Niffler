# Niffler

Right-click anything shiny and Niffler collects the whole gallery with
[gallery-dl](https://github.com/mikf/gallery-dl). It is the gallery-dl sibling of Reynard:
a Firefox add-on plus a small Rust program (`niffler`) that Firefox starts through native messaging.
Windows and Arch Linux. Firefox only for now.

Version 0.1.0 is deliberately small.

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

Not in 0.1.0: Pixiv logins/ugoira, artist pages, per-site rules, filename templates, an options page, Chrome.

## Settings

`settings.toml` is created on first use. Open it from the popup's Status tab ("Open settings file").

| key | meaning |
| --- | --- |
| `gallery_dl` | which gallery-dl to run (`bin\gallery-dl.exe` on Windows, `gallery-dl` from PATH on Linux) |
| `default_dir` | where downloads go; gallery-dl adds its own sub-folders (site, artist, ...) below it |
| `use_archive` | `true` = skip files that were downloaded before |
| `extra_args` | extra gallery-dl options for every download, e.g. `--sleep 1` |

Niffler runs gallery-dl with `--config-ignore` and reads **only its own** `gallery-dl.conf`, which sits next
to `settings.toml`. Your own gallery-dl configuration is never touched. Site logins and tokens go in that file.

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

`cargo test` runs the unit tests. Everything else (counting, archive, cancel, the Firefox message protocol,
the Linux scripts) was exercised against a real gallery-dl on Linux. The Windows scripts and the add-on inside a
real Firefox have not been run yet.
