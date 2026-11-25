"use strict";

const $ = (id) => document.getElementById(id);
const host = (msg) => browser.runtime.sendNativeMessage(NATIVE_HOST, msg);

function el(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

function say(text, kind) {
  const m = $("msg");
  if (!text) { m.hidden = true; return; }
  m.hidden = false;
  m.textContent = text;
  m.className = kind || "";
}

function siteOf(url) {
  try { return new URL(url).hostname.replace(/^www\./, ""); } catch (e) { return url; }
}

const LABEL = { queued: "Queued", running: "Running", done: "Done", error: "Error", cancelled: "Cancelled" };
const COLOUR = { queued: "blue", running: "blue", done: "green", error: "red", cancelled: "grey" };

function card(job) {
  const c = el("div", "card " + (COLOUR[job.status] === "grey" ? "" : COLOUR[job.status] || ""));
  const row = el("div", "row");
  row.append(el("span", "site", siteOf(job.url)), el("span", "pill " + (COLOUR[job.status] || "grey"), LABEL[job.status] || job.status));
  c.append(row);
  c.append(el("div", "line", job.url));

  if (job.status === "error") {
    c.append(el("div", "err", job.error || "The download failed."));
  } else if (job.progress) {
    c.append(el("div", "prog", job.progress));
  }
  if (job.note) c.append(el("div", "line", job.note));

  const actions = el("div", "actions");
  if (job.status === "queued" || job.status === "running") {
    const b = el("button", "btn mini danger", "Cancel");
    b.addEventListener("click", async () => {
      b.disabled = true;
      const r = await host({ type: "kill", id: job.id }).catch((e) => ({ ok: false, error: String(e) }));
      if (!r.ok) say(r.error, "bad");
      browser.runtime.sendMessage({ type: "refresh" }).catch(() => {});
      load();
    });
    actions.append(b);
  } else {
    const b = el("button", "btn mini", "Folder");
    b.addEventListener("click", async () => {
      const r = await host({ type: "reveal", id: job.id }).catch((e) => ({ ok: false, error: String(e) }));
      say(r.ok ? "" : "Could not open the folder: " + r.error, "bad");
    });
    actions.append(b);
  }
  c.append(actions);
  return c;
}

let timer = null;

async function load() {
  clearTimeout(timer);
  let reply;
  try {
    reply = await host({ type: "jobs" });
  } catch (e) {
    say("Cannot reach the Niffler core. Run install-local.bat (Windows) or ./install.sh (Linux).", "bad");
    return;
  }
  if (!reply || !reply.ok) {
    say((reply && reply.error) || "No answer from the core.", "bad");
    return;
  }
  say("");

  const list = $("list");
  list.replaceChildren();
  const jobs = (reply.jobs || []).slice().reverse(); // newest first
  if (jobs.length === 0) {
    list.append(el("div", "empty", "Nothing collected yet. Right-click a page or link and choose Niffler."));
  }
  for (const j of jobs) list.append(card(j));
  $("clear").hidden = !jobs.some((j) => j.status !== "queued" && j.status !== "running");

  const busy = jobs.some((j) => j.status === "queued" || j.status === "running");
  timer = setTimeout(load, busy ? 1000 : 4000);
}

async function loadStatus() {
  const panel = $("status");
  panel.replaceChildren();
  const row = (k, v, cls) => {
    const r = el("div", "kv");
    r.append(el("span", "k", k), el("span", "v" + (cls ? " " + cls : ""), v));
    panel.append(r);
  };
  row("Add-on", browser.runtime.getManifest().version);
  let s;
  try {
    s = await host({ type: "status" });
  } catch (e) {
    row("Core", "not reachable", "bad");
    return;
  }
  row("Core", s.version + (s.build === "dev" ? " (dev build)" : ""));
  row("gallery-dl", s.gallery_dl || "not found", s.gallery_dl ? "" : "bad");
  row("ffmpeg", s.ffmpeg || "not found (only needed for Pixiv ugoira)", s.ffmpeg ? "" : "muted");
  row("Pixiv login", s.pixiv_login ? "logged in" : "not logged in", s.pixiv_login ? "" : "muted");
  row("Settings", s.settings_path, "path");
}

for (const t of document.querySelectorAll(".tab")) {
  t.addEventListener("click", () => {
    for (const x of document.querySelectorAll(".tab")) x.classList.toggle("active", x === t);
    $("tab-downloads").hidden = t.dataset.tab !== "downloads";
    $("tab-status").hidden = t.dataset.tab !== "status";
    if (t.dataset.tab === "status") loadStatus();
  });
}

$("clear").addEventListener("click", async () => {
  await host({ type: "clear" }).catch(() => {});
  browser.runtime.sendMessage({ type: "refresh" }).catch(() => {});
  load();
});

$("settings").addEventListener("click", () => {
  browser.runtime.openOptionsPage();
  window.close();
});

$("open-settings").addEventListener("click", async () => {
  const r = await host({ type: "open_settings" }).catch((e) => ({ ok: false, error: String(e) }));
  say(r.ok ? "" : "Could not open settings.toml: " + r.error, "bad");
});

load();
