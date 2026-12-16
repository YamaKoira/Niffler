"use strict";
// Laid out like Reynard's popup: Downloads, Status, Settings (opens the settings page).
const $ = (sel) => document.querySelector(sel);
const send = (msg) => browser.runtime.sendNativeMessage(NATIVE_HOST, msg);
// The list refreshes every second while the popup is open: over one open line to the core
// (it closes by itself with the popup).
const line = nativeLine(NATIVE_HOST);
const DEV = NATIVE_LABEL.includes("(dev)");

// Small DOM helper. Text always goes in as text nodes, never as HTML, because
// URLs and error messages come from the outside world.
function el(tag, props = {}, ...kids) {
  const node = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (k === "class") node.className = v;
    else if (k.startsWith("on")) node.addEventListener(k.slice(2), v);
    else node.setAttribute(k, v);
  }
  node.append(...kids.filter((x) => x !== null && x !== undefined && x !== false));
  return node;
}

// ------------------------------------------------------------------ messages

let msgTimer;
function flash(text, bad = true) {
  const box = $("#msg");
  box.textContent = text;
  box.className = bad ? "bad" : "good";
  box.hidden = false;
  clearTimeout(msgTimer);
  msgTimer = setTimeout(() => (box.hidden = true), 4000);
}

async function act(msg, okText) {
  try {
    const reply = await send(msg);
    if (!reply || !reply.ok) flash((reply && reply.error) || "No answer from Niffler");
    else if (okText) flash(okText, false);
  } catch (err) {
    flash("Can't reach Niffler: " + err.message);
  }
  browser.runtime.sendMessage({ type: "refresh" }).catch(() => {});
  refresh();
}

// ---------------------------------------------------------------------- tabs

function selectTab(name) {
  if (name === "settings") {
    // The settings live on their own page (a popup closes when you click away).
    browser.runtime.openOptionsPage();
    window.close();
    return;
  }
  document.querySelectorAll(".tab").forEach((t) => t.classList.toggle("active", t.dataset.tab === name));
  $("#downloads").hidden = name !== "downloads";
  $("#status").hidden = name !== "status";
  if (name === "status") loadStatus();
  else refresh();
}
document.querySelectorAll(".tab").forEach((t) => t.addEventListener("click", () => selectTab(t.dataset.tab)));

// ---------------------------------------------------------------- downloads

const LABELS = {
  queued: ["QUEUED", "blue"],
  running: ["DOWNLOADING", "blue"],
  done: ["DONE", "green"],
  error: ["FAILED", "red"],
  cancelled: ["CANCELLED", "grey"],
};

function siteName(url) {
  try {
    return new URL(url).hostname.replace(/^www\./, "");
  } catch {
    return url;
  }
}

function mini(label, cls, title, onclick) {
  return el("button", { class: `btn mini ${cls}`.trim(), title, onclick }, label);
}

function card(job) {
  const [label, color] = LABELS[job.status] || [String(job.status).toUpperCase(), "grey"];
  const active = job.status === "running" || job.status === "queued";

  // One compact header row: site, status, and the buttons that make sense now.
  // Open works as soon as the first file is there, so you can start looking while the rest arrives.
  const buttons = [];
  if (job.first) buttons.push(mini("Open", "", "Open the first file", () => act({ type: "open", id: job.id }, "Opening...")));
  if (active) buttons.push(mini("Cancel", "danger", "Stop this download", () => act({ type: "kill", id: job.id })));
  else buttons.push(mini("Folder", "", "Show the last file in its folder", () => act({ type: "reveal", id: job.id }, "Opening the folder...")));
  if (job.status === "error" || job.status === "cancelled") {
    buttons.push(mini("Retry", "", "Start this download again (it replaces this entry; files you have are skipped)", () => act({ type: "retry", id: job.id }, "Starting again...")));
  }

  const kids = [
    el(
      "div",
      { class: "row" },
      el("span", { class: "site", title: siteName(job.url) }, siteName(job.url)),
      job.rule ? el("span", { class: "pill rule", title: `Your site rule for ${job.rule} was used` }, "RULE") : null,
      el("span", { class: `pill ${color}` }, label),
      ...buttons
    ),
    el("div", { class: "line", title: job.url }, job.url),
    folderLine(job),
  ];
  if (active) {
    // gallery-dl doesn't know a gallery's size in advance: a moving bar and a count, no percentage.
    kids.push(el("div", { class: "bar unknown" }, el("div", { class: "fill" })));
    kids.push(el("div", { class: "prog" }, job.progress || "Starting..."));
  } else if (job.status === "error") {
    kids.push(el("div", { class: "err" }, job.error || "The download failed."));
  } else if (job.progress) {
    kids.push(el("div", { class: "prog" }, job.progress));
  }
  if (job.note) kids.push(el("div", { class: "prog", title: job.note }, job.note));
  return el("div", { class: `card ${color}` }, ...kids);
}

// Where the files went. gallery-dl adds its own sub-folders (site, artist ...), so once a file
// is in, its own folder is shown rather than the base folder. A long path keeps its end, which
// is the part that tells folders apart; the whole path is in the tooltip.
function folderLine(job) {
  const file = job.first || job.last;
  const cut = file ? Math.max(file.lastIndexOf("/"), file.lastIndexOf("\\")) : -1;
  const path = cut > 0 ? file.slice(0, cut) : job.dir;
  return el("div", { class: "line folder", title: path }, shortPath(path));
}

function shortPath(path, keep = 3) {
  const sep = path.includes("\\") ? "\\" : "/";
  const parts = path.split(/[\\/]/).filter(Boolean);
  return parts.length > keep + 1 ? "…" + sep + parts.slice(-keep).join(sep) : path;
}

function renderJobs(jobs) {
  const list = $("#list");
  if (!jobs.length) list.replaceChildren(el("div", { class: "empty" }, "Nothing collected yet. Right-click a page or link and choose Niffler."));
  else list.replaceChildren(...[...jobs].reverse().map(card));
  $("#clear").disabled = !jobs.some((j) => j.status !== "running" && j.status !== "queued");
}

let lastJobs = "";
let refreshing = false;
async function refresh() {
  if (refreshing) return;
  refreshing = true;
  try {
    const reply = await line.ask({ type: "jobs" });
    if (!reply || !reply.ok) throw new Error((reply && reply.error) || "no answer");
    const json = JSON.stringify(reply.jobs);
    if (json !== lastJobs) {
      lastJobs = json;
      renderJobs(reply.jobs || []);
    }
    $("#offline").hidden = true;
  } catch (err) {
    $("#offline").textContent = "Can't reach Niffler. Run install-local.bat (Windows) or ./install.sh (Linux). (" + err.message + ")";
    $("#offline").hidden = false;
  } finally {
    refreshing = false;
  }
}

$("#clear").addEventListener("click", async () => {
  await act({ type: "clear" });
  lastJobs = ""; // force a redraw
  refresh();
});

setInterval(() => {
  if (!$("#downloads").hidden) refresh();
}, 1000);

// ------------------------------------------------------------------- status

function cmpVersion(a, b) {
  const pa = String(a).split(".").map(Number);
  const pb = String(b).split(".").map(Number);
  for (let i = 0; i < Math.max(pa.length, pb.length); i++) {
    const x = pa[i] || 0;
    const y = pb[i] || 0;
    if (x !== y) return x < y ? -1 : 1;
  }
  return 0;
}

function setRow(id, text, cls = "", title = "") {
  const box = $(id);
  box.textContent = text;
  box.className = "v" + (cls ? " " + cls : "");
  box.title = title;
}

async function loadStatus() {
  // the add-on knows its own version without asking anyone
  setRow("#st-addon", "v" + browser.runtime.getManifest().version + (DEV ? " (dev)" : ""));
  $("#st-core").textContent = "checking...";
  $("#dot").className = "dot";
  try {
    const s = await send({ type: "status" });
    if (!s || !s.ok) throw new Error((s && s.error) || "no answer");
    $("#dot").className = "dot ok";
    $("#st-core").replaceChildren("Ready, v" + s.version + (s.build ? ` (${s.build})` : ""));
    // An add-on newer than the core: things the add-on asks for may be missing (install the new core).
    if (cmpVersion(s.version, browser.runtime.getManifest().version) < 0) {
      $("#st-core").append(el("span", { class: "tag old", title: "Install the core that goes with this add-on (make-release, then install-local.bat or ./install.sh)." }, "older than the add-on"));
    }
    setRow("#st-gdl", s.gallery_dl || "not found", s.gallery_dl ? "" : "bad");
    setRow("#st-ffmpeg", s.ffmpeg || "not found (only needed for Pixiv ugoira)", s.ffmpeg ? "" : "muted");
    if (s.yile === undefined) setRow("#st-yile", "the core is too old for this (update it)", "muted"); // a core from before 0.5.3
    else if (!s.yile) setRow("#st-yile", "not installed", "muted");
    else setRow("#st-yile", s.use_yile ? "used for Folder" : "installed (off in Settings)", s.use_yile ? "" : "muted", s.yile);
    setRow("#st-settings", s.settings_path, "path");
  } catch (err) {
    $("#dot").className = "dot bad";
    $("#st-core").textContent = "Can't reach Niffler";
    for (const id of ["#st-gdl", "#st-ffmpeg", "#st-yile"]) setRow(id, "-");
    flash(err.message);
  }
}

$("#open-settings").addEventListener("click", () => act({ type: "open_settings" }));

refresh();
