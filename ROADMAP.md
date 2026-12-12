# Niffler roadmap

Small releases. Done releases first (newest on top), then what's agreed, later ideas and dropped ones.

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
