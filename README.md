# Niffler

Right-click anything shiny and Niffler collects the whole gallery with
[gallery-dl](https://github.com/mikf/gallery-dl). It is the gallery-dl sibling of Reynard:
a Firefox add-on plus a small Rust program (`niffler`) that Firefox starts through native messaging.
Windows and Arch Linux. Firefox only for now. The Linux side is largely untested for now.

Version 0.6.6: right-click download, a live count, Open and Folder buttons, a settings page with general settings and per-site rules, and Pixiv support (login, and ugoira as a video or an animated image, picked by size unless you choose).

## What it does

- **Right-click download.** The menu is one button, **Download with Niffler**. It starts the download immediately with
  your settings. With the default ugoira setting, *Let Niffler decide*, that is the whole menu on Pixiv too.
  - With any other ugoira setting, pixiv.net pages also get **Download, ugoira as animated image** and **Download, ugoira
    as video** (Firefox groups the three under a "Niffler" submenu): the same, but a Pixiv ugoira (an animation) becomes
    an animated image or a video for this one download. Links without an ugoira are unaffected.
  - Which address is used: a link's target if you right-clicked a link, otherwise the page you are on (a gallery lives on its
    page, so right-clicking one image of a post means the post). The image file itself is only the last resort.
- **A live count.** The popup shows `30 so far...` (and `(4 skipped)` for files you already had) and
  keeps counting while gallery-dl works. gallery-dl does not know a gallery's size in advance, so there
  is no "N of M".
- **Skips what you already have, by looking at the folder.** There is no list of past downloads: a file that is
  already in the download folder is skipped, and one you deleted is simply downloaded again. So you can
  download a Pixiv ugoira as an animated image, change your mind, and download it as a video too: both files end up side by
  side. Everything downloads straight into the folder; there is no staging folder.
- **Toolbar icon states.** idle (grey), active (orange), done (green), error (red).
- **Retry** on a failed or cancelled download starts it again with today's settings (files you already have are
  skipped) and replaces the entry. The folder line shows where the files really went, gallery-dl's own sub-folders
  included, and a *RULE* badge says one of your site rules was used (hover it to see which).
- **Cancel** stops gallery-dl and everything it started. **Open** opens the first file of the download with its own program
  (the first new one; if you had them all, the first of those), so you can start browsing at once, and it works while the
  rest is still arriving. **Folder** shows the last saved file in its folder: in Explorer, or in
  [Yile](https://github.com/YamaKoira/Yile) if you switch that on (*Settings*, Files, *Folder button*: a new tab in the Yile
  you have open, or a new Yile window; greyed out when Yile isn't installed).
- **Status tab**: the add-on's and the core's versions (and whether either is a dev build), gallery-dl, ffmpeg, whether Yile
  is installed and used, and where the settings file is. The popup keeps one size whatever is open or loading, laid out
  like Reynard's.
- Downloads keep running if you close Firefox.

Not yet: Chrome, likely never. If you somehow got here and want it, say please in your issue ticket. 

## Settings

Open the settings page from the toolbar popup: the *Settings* tab. It edits `settings.toml` in place, so
your own comments and spacing are kept, and a backup of the previous file goes to `data/settings.backup.toml`.
You can still edit the file by hand ("Open settings file").

The topics are on the left: Downloads, Files, Logins, Sites and Programs. Rest the pointer on a name or a choice for an
explanation; *Save* comes up once something has changed.

| setting | meaning |
| --- | --- |
| Download folder (`default_dir`) | where downloads go; gallery-dl adds its own sub-folders (site, artist, ...) below it |
| Flags (`extra_args`) | gallery-dl options for every download. Toggles for the common ones (cookies from your browser, waiting between files or requests, ZIP/CBZ packing, metadata and tags); anything else goes in *Custom flags* and is kept as written |
| Pixiv ugoira (`ugoira`, `ugoira_video`, `ugoira_image`) | what a plain Download does with an ugoira: *Let Niffler decide* (`auto`, the default: small ones become an animated image, bigger ones a video), make a video (`webm`, the default, or `mp4`), make an animated image (`apng`, the default, or `gif`), or keep the frames as a ZIP. Only in settings.toml: `ugoira_small_size = 500` and `ugoira_small_frames = 60`, what counts as small (longest side in pixels, and frames). `gif` is the older name of `image` and still works |
| Folder button (`use_yile`) | *Show it in Yile*: Folder opens the download in [Yile](https://github.com/YamaKoira/Yile) instead of Explorer, when Yile is installed |
| ffmpeg folder (`ffmpeg_dir`) | where ffmpeg is (under Programs); `bin` next to Niffler on Windows, empty = look on PATH on Linux |
| No sub-folders (`flat_folders`) | every file goes directly into the folder (uses gallery-dl's `-D` instead of `-d`) |
| Site folder first (`site_folder`) | on (default): gallery-dl's folders start with the site (`pixiv\artist\...`). Off: the site folder is left out and the rest stays (`artist\...`), so the download folder or a site rule decides where each site goes. Niffler asks gallery-dl which site a link is (`gallery-dl -E`, offline) and passes `-o path-sub={"pixiv":""}`; skipping files you already have still works |
| Names (`filename`) | gallery-dl's file name format, e.g. `{id}_{num}.{extension}`; empty = gallery-dl's default |
| gallery-dl program (`gallery_dl`) | `bin\gallery-dl.exe` on Windows, `gallery-dl` from PATH on Linux |

**Sites.** A line per rule; click one to unfold it. Add rules that match a link by pattern (`*` = anything, `?` = one character, matched against the whole
link, e.g. `*pixiv.net*`). The first matching rule wins. A rule can set its own folder, flags (added on top of the
default flags, or on their own), file names, sub-folders and site folder; everything it leaves alone follows the
general setting (including the ugoira choice). Paste a link in the box at the top to see which rule it gets, including your
unsaved changes.

Niffler runs gallery-dl with `--config-ignore` and reads **only its own** `gallery-dl.conf`, which sits next
to `settings.toml`. Your own gallery-dl configuration is never touched. Site logins and tokens go in that file, or use
*Cookies from browser* for a quick login.

Windows: `%APPDATA%\Niffler\`. Linux: `~/.config/niffler/`.

## e621, Gelbooru and rule34.xxx

In the settings page, under **Logins**, enter your e621 user name and API key, or your Gelbooru or rule34.xxx user ID and API key
(both are on the site's account options page, under API Access Credentials), and press *Save*. They go into
Niffler's own `gallery-dl.conf` (`extractor.e621.username` / `password`, and `extractor.gelbooru.user-id` /
`api-key` and `extractor.rule34.user-id` / `api-key`), and the key is never shown again. *Remove* deletes them. A leftover
`use_archive` line in an older `settings.toml` is ignored.

## Pixiv

gallery-dl needs a Pixiv login before it can download from Pixiv. In the settings page, under **Logins**, press
*Log in to Pixiv*:

1. Niffler runs gallery-dl's own `oauth:pixiv` in the background and opens Pixiv's login page in a new tab.
2. You log in on Pixiv's page (your password is never seen by Niffler).
3. When Pixiv sends the browser back, the add-on takes the one-time code from that address, stops the final redirect to
   `pixiv://`, and gives the code to Niffler, which lets gallery-dl trade it for a token. The token is stored in Niffler's
   own `gallery-dl.conf` (readable by you only on Linux) and is never shown on a page.

*Trouble logging in?* offers two fallbacks: paste the code (or the whole `callback?state=...&code=...` address) yourself, or paste
a refresh token you already have, for example from `gallery-dl oauth:pixiv`. The code only lasts 30 seconds.

**Ugoira** needs ffmpeg. The Windows installer fetches it (the latest build, no fixed checksum, as in Reynard); on Linux install
`ffmpeg` with pacman. Without it everything else still works. Niffler hands gallery-dl its ugoira converters (`-o extractor.postprocessors=...`):
WebM, MP4 and GIF use the same ffmpeg settings as gallery-dl's own `--ugoira` presets (WebM: VP9 by quality, CRF 12;
MP4: x264 at 5 Mbit/s). APNG has no preset, so Niffler adds one: full colour, loops forever, saved as `.png` (anything that
doesn't know APNG shows the first frame). *Let Niffler decide* passes two converters, each with a gallery-dl filter, so
exactly one runs: the animated image for an ugoira of at most 500 px on its longest side and 60 frames, the video for
everything else. *Keep the frames* is gallery-dl's `--ugoira zip`. If you write your own `--ugoira` in the flags, yours is used.

**Skipping an ugoira.** For everything but *Keep the frames*, Niffler asks gallery-dl for the animation's single ZIP (`extractor.ugoira=true`)
instead of one file per frame. gallery-dl then checks for the finished video or image (its name, with the new extension) before
downloading anything, so one you already have is skipped, an animated image does not block a video, and no frames pile up in your folder.
*Keep the frames (ZIP)* still downloads frame by frame. Version 0.4.x and 0.5.0 used a hidden `.niffler-tmp` staging folder; if
one is left over inside a download folder it is safe to delete.

The add-on needs the *webRequest* permissions for `app-api.pixiv.net` only to catch that one callback.

## Build and install

**Development copy** (separate add-on ID, host name, settings and history, so an installed Niffler is untouched):

- Windows: `setup.bat`. Linux: `bash setup.sh`.
- Then in Firefox: `about:debugging#/runtime/this-firefox`, *Load Temporary Add-on*, `dist-dev/extension/manifest.json`.
- Remove it again with `uninstall.bat` (Windows) and by deleting `dist-dev` and `target-dev`.

**Release:** `make-release.bat` / `bash make-release.sh` builds into `release-out/`:
`niffler(.exe)`, the installer and uninstaller, and `Niffler-extension-VERSION.zip` for addons.mozilla.org.
It refuses to release a dev build.

**Install:** Windows `install-local.bat` (next to `niffler.exe`), Linux `./install.sh`. No admin rights. On Linux,
install gallery-dl first: `sudo pacman -S gallery-dl`.

On Windows the installer also downloads ffmpeg.exe, and downloads gallery-dl.exe from the gallery-dl project's build repository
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

- `cargo test` runs the unit tests (settings, rule matching, saving in place, the command line, ugoira, logins, error messages, the host).
- `node tests/flags.test.js` tests the flag toggles and the pattern matcher the settings page uses.
- `node tests/pixiv-login.test.js` tests the login flow in the add-on with a fake browser and a fake core.

Beyond that, counting, cancel, site rules, ugoira conversion (a fake Pixiv ugoira through real gallery-dl and ffmpeg), the
Pixiv login helper (against a faithful fake of `oauth:pixiv`, and against the real gallery-dl as far as the network allows), the settings
page (in jsdom, against the real core), the submenu, the Firefox message protocol and the Linux scripts were exercised on Linux.
Not run yet: a real Pixiv login or download, the Windows scripts, the folder dialog, and the add-on inside a real Firefox.
