// Niffler background script: the context menu, and the toolbar icon that shows how it is going.
"use strict";

const ICONS = {
  idle: "icons/idle.png",
  active: "icons/active.png",
  done: "icons/done.png",
  error: "icons/error.png",
};

let timer = null;
let flashError = null; // set when the core could not be reached or refused a link

function host(msg) {
  return browser.runtime.sendNativeMessage(NATIVE_HOST, msg);
}

function isHttp(u) {
  return typeof u === "string" && /^https?:\/\//i.test(u);
}

// Right-clicking a link collects what the link points to. Otherwise Niffler takes the page you
// are on, because galleries live on pages: right-clicking one image of a post means the post.
// The image file itself is only the last resort.
function pickUrl(info) {
  return [info.linkUrl, info.pageUrl, info.srcUrl].find(isHttp) || null;
}

function setIcon(state, title, badge) {
  browser.browserAction.setIcon({ path: { 96: ICONS[state] } });
  browser.browserAction.setTitle({ title });
  browser.browserAction.setBadgeText({ text: badge || "" });
}

// While something runs the icon asks every 1.5 seconds, over one open line to the core. It is
// closed again once all is quiet, so no core process is left waiting.
const line = nativeLine(NATIVE_HOST);

// Looks at the job list and shows the right icon. Keeps checking while something is running.
async function refresh() {
  clearTimeout(timer);
  timer = null;
  let reply;
  try {
    reply = await line.ask({ type: "jobs" });
  } catch (e) {
    line.close();
    setIcon("error", "Niffler: cannot reach the core. Run install-local.bat (or ./install.sh).");
    return;
  }
  if (!reply || !reply.ok) {
    line.close();
    setIcon("error", "Niffler: " + ((reply && reply.error) || "no answer from the core"));
    return;
  }

  const jobs = reply.jobs || [];
  const active = jobs.filter((j) => j.status === "queued" || j.status === "running");
  if (active.length > 0) {
    const one = active.length === 1 ? active[0] : null;
    const title = one ? "Niffler: " + (one.progress || "starting...") : "Niffler: " + active.length + " downloads running";
    setIcon("active", title, active.length > 1 ? String(active.length) : "");
    timer = setTimeout(refresh, 1500);
    return;
  }

  // Nothing running: show how the newest finished download went, for a short while.
  const finished = jobs.filter((j) => j.finished).sort((a, b) => b.finished - a.finished)[0];
  const age = finished ? reply.now - finished.finished : Infinity;
  if (flashError) {
    setIcon("error", "Niffler: " + flashError);
  } else if (finished && finished.status === "done" && age < 8) {
    setIcon("done", "Niffler: " + (finished.progress || "done"));
  } else if (finished && finished.status === "error" && age < 30) {
    setIcon("error", "Niffler: " + (finished.error || "the download failed"));
  } else {
    setIcon("idle", "Niffler");
    line.close();
    return;
  }
  timer = setTimeout(refresh, 4000); // come back and let the icon settle to idle
}

// What each menu entry asks the core to do with a Pixiv ugoira (animation).
// Keep the entries in alphabetical order: this is the order they appear in the menu.
// pixivOnly entries are only offered on pixiv.net pages, they mean nothing elsewhere.
// These are top-level entries on purpose: with one visible entry Firefox shows it as a plain
// button, with several it groups them under a "Niffler" submenu by itself.
// Yarn (Yile's add-on) lists our downloads too: tell it one started, so its icon turns orange at once instead of at
// its next look. Nothing happens if Yarn isn't installed.
const YARN_IDS = ["yarn@yile-yamakoira", "yarn-dev@yile-yamakoira"];
function pokeYarn() {
  for (const id of YARN_IDS) {
    try {
      const sent = browser.runtime.sendMessage(id, { type: "started" });
      if (sent && sent.catch) sent.catch(() => {});
    } catch (_) {}
  }
}

const MENU = {
  "niffler-download": { title: "Download with Niffler", ugoira: "" }, // your default: Settings
  "niffler-ugoira-image": { title: "Download, ugoira as animated image", ugoira: "image", pixivOnly: true },
  "niffler-ugoira-video": { title: "Download, ugoira as video", ugoira: "video", pixivOnly: true },
};
const PIXIV_PAGES = ["*://*.pixiv.net/*"]; // also matches pixiv.net itself

// Shows the error for a while, then lets the icon settle. Replaces any pending check, so a
// running download's next look can't come in between and two loops never run at once.
function clearFlashIn(ms) {
  clearTimeout(timer);
  timer = setTimeout(() => { flashError = null; refresh(); }, ms);
}

async function onMenuClick(info) {
  const choice = MENU[info.menuItemId];
  if (!choice) return;
  const url = pickUrl(info);
  flashError = null;
  if (!url) {
    flashError = "there is no web address to download here.";
    setIcon("error", "Niffler: " + flashError);
    clearFlashIn(6000);
    return;
  }
  setIcon("active", "Niffler: starting...");
  try {
    const reply = await host({ type: "download", url, ugoira: choice.ugoira });
    if (!reply || !reply.ok) {
      flashError = (reply && reply.error) || "the core did not accept the download";
      setIcon("error", "Niffler: " + flashError);
      clearFlashIn(8000);
      return;
    }
    pokeYarn();
  } catch (e) {
    flashError = "cannot reach the core. Run install-local.bat (or ./install.sh).";
    setIcon("error", "Niffler: " + flashError);
    clearFlashIn(8000);
    return;
  }
  refresh();
}

const CONTEXTS = ["link", "image", "video", "audio", "page"];
browser.contextMenus.removeAll().then(() => {
  for (const [id, entry] of Object.entries(MENU)) {
    const item = { id, title: entry.title, contexts: CONTEXTS };
    if (entry.pixivOnly) item.documentUrlPatterns = PIXIV_PAGES;
    browser.contextMenus.create(item);
  }
  syncMenu();
});
browser.contextMenus.onClicked.addListener(onMenuClick);

// With "Let Niffler decide" for Pixiv there is nothing to pick, so only "Download with Niffler" is shown.
// Asked again after the settings page saves, and each time the menu opens on Pixiv (settings.toml may
// have been edited by hand). A core too old to answer keeps the entries.
let ugoiraEntriesShown = true;
async function syncMenu() {
  let auto = false;
  try {
    const reply = await host({ type: "menu" });
    auto = !!(reply && reply.ok && reply.ugoira_auto);
  } catch (_) {}
  if (ugoiraEntriesShown === !auto) return false;
  ugoiraEntriesShown = !auto;
  for (const [id, entry] of Object.entries(MENU)) {
    if (entry.ugoira) await browser.contextMenus.update(id, { visible: !auto }).catch(() => {});
  }
  return true;
}
if (browser.contextMenus.onShown) {
  browser.contextMenus.onShown.addListener(async (info) => {
    if (!/^https?:\/\/([^/]*\.)?pixiv\.net\//i.test(info.pageUrl || "")) return;
    if (await syncMenu()) browser.contextMenus.refresh();
  });
}

// Pixiv login (see pixiv-login.js). The settings page shows the result.
const pixivLogin = PixivLogin.create({
  host,
  browser,
  notify: (result) => browser.runtime.sendMessage({ type: "pixiv_login_result", ...result }).catch(() => {}),
});
browser.tabs.onRemoved.addListener((tabId) => pixivLogin.tabClosed(tabId));

// The popup asks us to re-check right after it changed something (cancel, clear).
browser.runtime.onMessage.addListener((msg) => {
  if (!msg) return;
  if (msg.type === "refresh") refresh();
  if (msg.type === "settings_saved") syncMenu();
  if (msg.type === "pixiv_login_start") return pixivLogin.start();
  if (msg.type === "pixiv_login_cancel") return pixivLogin.cancel().then(() => ({ ok: true }));
});

refresh();
