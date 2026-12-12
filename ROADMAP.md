# Niffler roadmap

Small releases. Done releases first (newest on top), then what's agreed, later ideas and dropped ones.

## 0.5.5 — Tell when the core is behind (done)
- An add-on newer than its core no longer sends mixed signals. A core from before the Yile setting doesn't answer about Yile at all, and the add-on used to read that as "not installed". Now the Status tab and the settings page say "the core is too old for this (update it)", and the Core row gets an "older than the add-on" tag whenever the core's version is lower than the add-on's. Seen after signing the new add-on but before installing the new core, and in a settings tab that was still open from before the core update (each question starts the installed core fresh, so the popup was already right). The core's version is bumped with the add-on's, so the tag only shows when the core is really behind.

## 0.5.4 — Leave out the site folder (done)
- Settings > General > Files: "Site folder" (on by default). Off: gallery-dl's site folder ("pixiv", "e621"...) is left out and everything below it stays (the artist, the tags...), so `H:\art` + a Pixiv link gives `H:\art\<id> <artist>\...`. A site rule can decide differently (Follow / Keep / Leave out). Greyed out with "No sub-folders" (which already puts everything in one folder).
- How: before the download Niffler asks `gallery-dl -E <link>` for the link's category (gallery-dl's own lookup, no network) and passes `-o path-sub={"<category>":""}`: gallery-dl turns a folder named exactly that into nothing and skips empty folder names. The path is still worked out before downloading, so files you already have are skipped as before. A link gallery-dl can't place keeps its site folder (logged).
- Settings page: API key fields are dark like the other fields (password fields had no style and came out white).

## 0.5.3 — Open, Yile for Folder, Reynard's popup (done)
- Open: opens the first file of a download with its own program (the first new one; if every file was skipped because you had them, the first of those), so you can start browsing at once. Shows as soon as the first file has arrived, also while the rest is still downloading. The core keeps it as `first` in the history, next to `last` (what Folder shows).
- Settings > General > Folder button: "Show it in Yile" (as in Reynard 0.8.6): Folder runs `yile --tab <file>` (a new tab in the open Yile, or a new window). Off by default, greyed out without Yile. Saved as `use_yile`.
- Popup laid out like Reynard's: Downloads / Status / Settings tabs (Settings opens the settings page), the buttons in each card's header row, "Clear Downloads" at the bottom, one fixed size (340 x 440) on every tab and while loading, messages floating over the bottom.
- Status: a fixed panel (add-on version with "(dev)" for the dev copy, core with a green / red dot, version and build, gallery-dl, ffmpeg, Yile, settings file). The Pixiv login row is gone (it's on the settings page with the API keys).
- Removed `src/staging.rs`: the old `.niffler-tmp` staging folder, unused since 0.5.1 (nothing loaded it).

## Next (agreed)
- (nothing queued)

## Later (ideas)
- Pixiv artist pages; Chrome.
- A "newer gallery-dl available" note on the Status tab (the Windows build is pinned to one version with a checksum, so a note rather than an update button).

## Dropped
- Staging folder (0.4.x–0.5.0): gallery-dl skips finished ugoira by itself when asked for the animation's zip.
