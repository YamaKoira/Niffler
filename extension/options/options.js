"use strict";
const $ = (sel) => document.querySelector(sel);
const send = (msg) => browser.runtime.sendNativeMessage(NATIVE_HOST, msg);

// Text always goes in as text nodes, never HTML (URLs and paths come from outside).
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

let bannerTimer;
function banner(text, bad = true) {
  const box = $("#banner");
  box.textContent = text;
  box.className = "banner " + (bad ? "bad" : "good");
  box.hidden = false;
  clearTimeout(bannerTimer);
  if (!bad) bannerTimer = setTimeout(() => (box.hidden = true), 4000);
}

document.title = `${NATIVE_LABEL} settings`;
$("h1").textContent = NATIVE_LABEL;
$("#version").textContent = `Version ${browser.runtime.getManifest().version}`;

// ------------------------------------------------------------------- topics

// The address keeps the topic (#t-sites), so a reload stays where you were.
const topics = [...document.querySelectorAll("main > section")];
function showTopic(id) {
  const shown = topics.find((t) => t.id === id) || topics[0];
  for (const t of topics) t.hidden = t !== shown;
  for (const a of document.querySelectorAll("nav a")) a.classList.toggle("on", a.getAttribute("href") === `#${shown.id}`);
  window.scrollTo(0, 0);
}
window.addEventListener("hashchange", () => showTopic(location.hash.slice(1)));
showTopic(location.hash.slice(1));

// ------------------------------------------------------------- flag toggles

// One editor = the toggles (or a raw text box in "Custom flags" mode) for one
// set of gallery-dl flags. Flags it doesn't recognise are kept, never dropped.
function flagsEditor(initialArgs, { additive = false, headLeft = null } = {}) {
  const state = { custom: false, values: {}, extra: [], raw: "", additive };
  let touched = false; // until you touch it, we hand back your original text unchanged
  const root = el("div", { class: "flags" });

  function load(args) {
    const parsed = Flags.parse(args);
    state.values = parsed.values;
    state.extra = parsed.extra;
  }
  const asText = () => Flags.join(Flags.compose(state.values, state.extra));
  load(initialArgs);
  const untouched = asText();

  function changed() {
    touched = true;
    root.dispatchEvent(new Event("flagschange", { bubbles: true }));
  }

  function getArgs() {
    if (!touched) return initialArgs;
    const now = state.custom ? state.raw.trim() : asText();
    return now === untouched ? initialArgs : now; // changed and changed back
  }

  function setCustom(on) {
    if (on === state.custom) return;
    if (on) state.raw = asText();
    else load(state.raw);
    state.custom = on;
    changed();
    render();
  }

  function render() {
    const customBox = el("input", { type: "checkbox", class: "custom-switch" });
    customBox.checked = state.custom;
    customBox.addEventListener("change", () => setCustom(customBox.checked));
    const parts = [];
    const foot = el("div", { class: "foot" }, headLeft,
      el("label", { class: "check", title: "Type them yourself. Flags the choices don't know are kept when you switch this off again." }, customBox, "Custom flags"));

    if (state.custom) {
      const area = el("textarea", { spellcheck: "false", placeholder: "--sleep 2 --range 1-20 ..." });
      area.value = state.raw;
      area.addEventListener("input", () => {
        state.raw = area.value;
        changed();
      });
      parts.push(area);
    } else {
      const [choices, ticks] = [el("div", { class: "choices" }), el("div", { class: "ticks" })];
      for (const c of Flags.CONTROLS) {
        if (c.type === "toggle") {
          const box = el("input", { type: "checkbox", "data-id": c.id });
          box.checked = !!state.values[c.id];
          box.addEventListener("change", () => {
            if (box.checked) state.values[c.id] = true;
            else delete state.values[c.id];
            changed();
          });
          ticks.append(el("label", { class: "opt", title: c.help }, box, el("span", { class: "name" }, c.label)));
        } else {
          const select = el("select", { "data-id": c.id });
          for (const [value, label] of c.options) {
            select.append(el("option", { value }, value === "" && state.additive ? "Default" : label));
          }
          select.value = state.values[c.id] || "";
          select.addEventListener("change", () => {
            if (select.value) state.values[c.id] = select.value;
            else delete state.values[c.id];
            changed();
          });
          choices.append(el("label", { class: "opt sel", title: c.help }, el("span", { class: "name" }, c.label), select));
        }
      }
      parts.push(choices, ticks);
      if (state.extra.length) {
        parts.push(el("div", { class: "hint" }, "Other flags, kept as they are: ", el("code", {}, Flags.join(state.extra)), ". Switch on Custom flags to edit them."));
      }
    }
    root.replaceChildren(...parts, foot);
  }
  render();

  return {
    root,
    getArgs,
    setAdditive(value) {
      state.additive = value;
      render();
    },
  };
}

// -------------------------------------------------------------------- sites

// Commas, semicolons, spaces and line breaks all separate patterns (a link never
// contains a space, so a space can only mean "next pattern").
const parsePatterns = (text) => text.split(/[\s,;]+/).filter(Boolean);
let defaults = null;
let sites = [];
let loadedGeneral = {}; // what settings.toml had, so settings the page has no field for are kept

async function browseInto(input) {
  try {
    const reply = await send({ type: "pick_folder", start: input.value.trim() });
    if (!reply || !reply.ok) return banner((reply && reply.error) || "No answer from Niffler");
    if (reply.path) {
      input.value = reply.path;
      input.dispatchEvent(new Event("input", { bubbles: true }));
    }
  } catch (err) {
    banner("Can't reach Niffler: " + err.message);
  }
}

// a yes/no/follow-general choice <-> null/true/false
const toChoice = (b) => (b === true ? "yes" : b === false ? "no" : "");
const fromChoice = (v) => (v === "" ? null : v === "yes");

function choiceSelect(cls, title, followText, yesText, noText) {
  return el("select", { class: cls, title }, el("option", { value: "" }, followText), el("option", { value: "yes" }, yesText), el("option", { value: "no" }, noText));
}

function siteComponent(site, open = false) {
  const patterns = el("input", { type: "text", spellcheck: "false", placeholder: "*example.com*, *another.org*   (separate with commas or spaces)", title: "Separate with commas or spaces. Patterns match the whole link, so you usually want a * at both ends, like *pixiv.net*." });
  patterns.value = (site.patterns || []).join(", ");
  const dir = el("input", { type: "text", spellcheck: "false", placeholder: "Empty = the default folder" });
  dir.value = site.dir || "";
  const filename = el("input", { type: "text", spellcheck: "false", placeholder: "Empty = as set under Files" });
  filename.value = site.filename || "";
  const inherit = el("input", { type: "checkbox", class: "inherit" });
  inherit.checked = site.inherit_args !== false;
  const inheritLabel = el("label", { class: "check", title: "Ticked: this rule's flags are added on top of the default flags. Unticked: only this rule's own flags are used." }, inherit, "Start from the default flags");
  const editor = flagsEditor(site.args || "", { additive: inherit.checked, headLeft: inheritLabel });
  inherit.addEventListener("change", () => editor.setAdditive(inherit.checked));

  const flat = choiceSelect("flat-choice", "Whether this site's files go into sub-folders", "Sub-folders: as set under Files", "No sub-folders", "Make sub-folders");
  flat.value = toChoice(site.flat_folders);
  const siteFolder = choiceSelect("site-folder-choice", "Whether gallery-dl's site folder (pixiv, e621 ...) is made, with the artist folder below it", "Site folder: as set under Files", "Keep the site folder", "Leave the site folder out");
  siteFolder.value = toChoice(site.site_folder);
  const syncSiteFolder = () => (siteFolder.disabled = flat.value === "yes");
  flat.addEventListener("change", syncSiteFolder);
  syncSiteFolder();

  const ugoira = el("select", { class: "ugoira-choice", title: "What a plain Download does with a Pixiv ugoira on this site" },
    el("option", { value: "" }, "As set under Downloads"), el("option", { value: "auto" }, "Let Niffler decide"),
    el("option", { value: "video" }, "Make a video"), el("option", { value: "image" }, "Make an animated image"),
    el("option", { value: "zip" }, "Keep the frames (ZIP)"));
  ugoira.value = ugoiraValue(site.ugoira || "");

  const title = el("span", { class: "title" });
  const goes = el("span", { class: "goes" });
  // (A button in the line that unfolds the rule: it must not unfold it as well.)
  const act = (f) => (e) => {
    e.preventDefault();
    f();
  };
  const up = el("button", { class: "btn small up", type: "button", title: "Move up (earlier rules win)", onclick: act(() => move(comp, -1)) }, "\u2191");
  const down = el("button", { class: "btn small down", type: "button", title: "Move down", onclick: act(() => move(comp, 1)) }, "\u2193");
  const del = el("button", { class: "btn small danger delete", type: "button", onclick: act(() => remove(comp)) }, "Delete");

  const body = el(
    "div",
    { class: "body" },
    el("label", { class: "field" }, el("span", { class: "label" }, "Patterns"), patterns),
    el("label", { class: "field" }, el("span", { class: "label" }, "Folder"),
      el("span", { class: "with-button" }, dir, el("button", { class: "btn browse", type: "button", onclick: () => browseInto(dir) }, "Browse..."))),
    el("div", { class: "field" }, el("span", { class: "label" }, "Below it"), el("span", { class: "inline-fields" }, flat, siteFolder)),
    el("label", { class: "field" }, el("span", { class: "label" }, "Names"), filename),
    el("div", { class: "field" }, el("span", { class: "label" }, "Ugoira"), el("span", { class: "inline-fields" }, ugoira)),
    el("div", { class: "field top" }, el("span", { class: "label" }, "Flags"), editor.root)
  );
  const root = el("details", { class: "site" }, el("summary", {}, title, goes, up, down, del), body);
  root.open = open;

  const comp = {
    root,
    patterns,
    dir,
    inherit,
    flat,
    filename,
    ugoira,
    editor,
    label(index, count) {
      const all = parsePatterns(patterns.value);
      title.textContent = `${index + 1}.  ${all.length ? all.join(", ") : "New rule"}`;
      goes.textContent = dir.value.trim() ? `\u2192 ${dir.value.trim()}` : "";
      title.title = all.length > 1 ? `${all.length} patterns` : "";
      up.disabled = index === 0;
      down.disabled = index === count - 1;
    },
    get: () => ({
      patterns: parsePatterns(patterns.value),
      dir: dir.value.trim(),
      args: editor.getArgs(),
      inherit_args: inherit.checked,
      filename: filename.value.trim(),
      flat_folders: fromChoice(flat.value),
      site_folder: fromChoice(siteFolder.value),
      ugoira: ugoira.value,
    }),
  };
  patterns.addEventListener("input", renderSites);
  dir.addEventListener("input", renderSites);
  return comp;
}

// "gif" is the older name of "image" (an animated image, GIF or APNG).
function ugoiraValue(v) {
  return v === "gif" ? "image" : v;
}

function renderSites() {
  sites.forEach((s, i) => s.label(i, sites.length));
  const nodes = sites.map((s) => s.root);
  const current = [...$("#sites").children];
  if (nodes.length !== current.length || nodes.some((n, i) => n !== current[i])) $("#sites").replaceChildren(...nodes);
  $("#no-sites").hidden = sites.length > 0;
  $("#site-count").textContent = sites.length || "";
}

function move(comp, delta) {
  const i = sites.indexOf(comp);
  const j = i + delta;
  if (j < 0 || j >= sites.length) return;
  [sites[i], sites[j]] = [sites[j], sites[i]];
  renderSites();
  updateDirty();
}

function remove(comp) {
  if (!confirm("Delete this site rule?")) return;
  sites = sites.filter((s) => s !== comp);
  renderSites();
  updateDirty();
}

$("#add-site").addEventListener("click", () => {
  const comp = siteComponent({ patterns: [], dir: "", args: "", inherit_args: true, filename: "", flat_folders: null, site_folder: null, ugoira: "" }, true);
  sites.push(comp);
  renderSites();
  updateDirty();
  if (comp.root.scrollIntoView) comp.root.scrollIntoView({ block: "center" });
  comp.patterns.focus();
});

// "Site folder" means nothing without sub-folders.
document.addEventListener("change", (e) => {
  if (e.target && e.target.id === "flat-folders") $("#site-folder").disabled = e.target.checked;
});

// ------------------------------------------------------------ whole settings

function collect() {
  return {
    general: {
      ...loadedGeneral, // settings that are only in settings.toml (ugoira_small_size ...) stay as they are
      gallery_dl: $("#gallery-dl").value.trim(),
      default_dir: $("#default-dir").value.trim(),
      extra_args: defaults ? defaults.getArgs() : "",
      filename: $("#filename").value.trim(),
      flat_folders: $("#flat-folders").checked,
      site_folder: $("#site-folder").checked,
      use_yile: $("#use-yile").checked,
      ugoira: $("#ugoira").value,
      ugoira_video: $("#ugoira-video").value,
      ugoira_image: $("#ugoira-image").value,
      ffmpeg_dir: $("#ffmpeg-dir").value.trim(),
    },
    site: sites.map((s) => s.get()),
  };
}

function validate() {
  document.querySelectorAll(".invalid").forEach((n) => n.classList.remove("invalid"));
  const problems = [];
  if (!$("#default-dir").value.trim()) {
    $("#default-dir").classList.add("invalid");
    problems.push("The default download folder can't be empty.");
  }
  if (!$("#gallery-dl").value.trim()) {
    $("#gallery-dl").classList.add("invalid");
    problems.push("The gallery-dl program can't be empty.");
  }
  sites.forEach((s, i) => {
    if (!parsePatterns(s.patterns.value).length) {
      s.patterns.classList.add("invalid");
      s.root.open = true;
      problems.push(`Rule ${i + 1} needs at least one pattern.`);
    }
  });
  return problems;
}

let baseline = "";
function updateDirty() {
  const dirty = JSON.stringify(collect()) !== baseline;
  $("#save").disabled = !dirty;
  $("#revert").disabled = !dirty;
  $("#dirty").textContent = dirty ? "Unsaved changes" : "";
  $("footer").hidden = !dirty;
  renderTry();
  return dirty;
}
["input", "change", "flagschange"].forEach((type) => document.addEventListener(type, updateDirty));
window.addEventListener("beforeunload", (e) => {
  if (updateDirty()) e.preventDefault();
});

// Yile (a file manager) for the Folder button: offered when it's installed. Ticked without Yile, it can still be
// unticked; the core falls back to the system's file manager anyway.
function fillYile(on, path) {
  const box = $("#use-yile");
  box.checked = !!on;
  box.disabled = !path && !on;
  // undefined: a core from before this setting existed, which can't tell (and ignores the setting).
  $("#yile-note").textContent = path === undefined ? "(the core is too old for this: update it)" : path ? "" : "(Yile isn't installed)";
  $("#yile-note").title = path || "";
}

function fill(settings) {
  const g = settings.general;
  $("#default-dir").value = g.default_dir || "";
  $("#gallery-dl").value = g.gallery_dl || "";
  $("#filename").value = g.filename || "";
  $("#flat-folders").checked = !!g.flat_folders;
  $("#site-folder").checked = g.site_folder !== false;
  $("#site-folder").disabled = !!g.flat_folders;
  loadedGeneral = { ...g };
  $("#ugoira").value = ugoiraValue(g.ugoira || "auto");
  $("#ugoira-video").value = g.ugoira_video || "webm";
  $("#ugoira-image").value = g.ugoira_image || "apng";
  $("#ffmpeg-dir").value = g.ffmpeg_dir || "";
  defaults = flagsEditor(g.extra_args || "");
  $("#default-flags").replaceChildren(defaults.root);
  sites = (settings.site || []).map((s) => siteComponent(s));
  renderSites();
}

async function load() {
  try {
    const reply = await send({ type: "get_settings" });
    if (!reply || !reply.ok) throw new Error((reply && reply.error) || "no answer");
    fill(reply.settings);
    fillYile(reply.settings.general.use_yile, reply.yile);
    $("#path").textContent = reply.path;
    document.querySelectorAll(".invalid").forEach((n) => n.classList.remove("invalid"));
    $("#banner").hidden = true;
    baseline = JSON.stringify(collect());
    updateDirty();
  } catch (err) {
    banner("Can't read the settings: " + err.message);
  }
}

async function save() {
  const problems = validate();
  if (problems.length) {
    const bad = $(".invalid");
    const topic = bad.closest("section").id;
    history.replaceState(null, "", `#${topic}`); // (or the link back to where you were would lead nowhere new)
    showTopic(topic);
    bad.focus();
    return banner(problems[0]);
  }
  const settings = collect();
  try {
    const reply = await send({ type: "save_settings", settings });
    if (!reply || !reply.ok) return banner((reply && reply.error) || "No answer from Niffler");
    baseline = JSON.stringify(settings);
    browser.runtime.sendMessage({ type: "settings_saved" }).catch(() => {}); // the right-click menu follows the ugoira setting
    banner("Saved. The next download uses these settings.", false);
    updateDirty();
  } catch (err) {
    banner("Can't reach Niffler: " + err.message);
  }
}

// ------------------------------------------------------------- "try a link"

function renderTry() {
  const url = $("#try").value.trim();
  const out = $("#try-result");
  if (!url) return out.replaceChildren();
  const now = collect();
  const lower = url.toLowerCase();
  let rule = -1;
  let pattern = "";
  now.site.some((s, i) => {
    const hit = s.patterns.find((p) => Flags.wildcard(p.toLowerCase(), lower));
    if (hit) {
      rule = i;
      pattern = hit;
    }
    return !!hit;
  });
  const site = rule >= 0 ? now.site[rule] : null;
  const g = now.general;
  const folder = (site && site.dir) || g.default_dir;
  const flat = site && typeof site.flat_folders === "boolean" ? site.flat_folders : g.flat_folders;
  const siteFolder = site && typeof site.site_folder === "boolean" ? site.site_folder : g.site_folder !== false;
  const names = (site && site.filename) || g.filename;
  const ugoiraChoice = (site && site.ugoira) || g.ugoira;
  const image = g.ugoira_image === "gif" ? "a GIF" : "an APNG";
  const ugoiraText = {
    auto: `Niffler decides: ${image} when small (${g.ugoira_small_size || 500} px, ${g.ugoira_small_frames || 60} frames at most), otherwise a video (${g.ugoira_video})`,
    video: `a video (${g.ugoira_video})`,
    image,
    zip: "kept as a ZIP of frames",
  }[ugoiraValue(ugoiraChoice)];
  const flags = site ? (site.inherit_args ? [g.extra_args, site.args] : [site.args]).filter(Boolean).join(" ") : g.extra_args;
  out.replaceChildren(
    el("div", {}, el("b", {}, site ? `Rule ${rule + 1}` : "No rule matches"), site ? ` (pattern ${pattern})` : ": the defaults are used"),
    el("div", {}, "Folder: ", el("code", {}, folder), flat ? " (no sub-folders)" : siteFolder ? " (gallery-dl adds sub-folders: site, artist ...)" : " (gallery-dl adds sub-folders, without the site folder: artist ...)"),
    el("div", {}, "Flags: ", el("code", {}, flags || "(none)")),
    el("div", {}, "File names: ", el("code", {}, names || "(gallery-dl's default)")),
    el("div", {}, "Pixiv ugoira: ", ugoiraText)
  );
}

// ------------------------------------------------------------------- logins

function loginMessage(text, bad = false) {
  const box = $("#pixiv-msg");
  box.textContent = text;
  box.className = bad ? "muted bad-text" : "muted";
}

async function refreshLogin() {
  try {
    const reply = await send({ type: "login_status" });
    const yes = !!(reply && reply.ok && reply.pixiv);
    $("#pixiv-status").textContent = yes ? "Logged in" : "Not logged in";
    $("#pixiv-login").textContent = yes ? "Log in again" : "Log in to Pixiv";
    $("#pixiv-logout").hidden = !yes;
    for (const box of document.querySelectorAll(".api-login")) {
      const account = reply && reply.ok ? reply[box.dataset.site] : null;
      box.querySelector(".api-status").textContent = account ? `Saved for ${account}` : "Not saved";
      box.querySelector(".api-remove").hidden = !account;
    }
  } catch (err) {
    $("#pixiv-status").textContent = "Can't reach Niffler";
  }
}

$("#pixiv-login").addEventListener("click", async () => {
  loginMessage("Opening Pixiv in a new tab. Log in there and Niffler does the rest.");
  const reply = await browser.runtime.sendMessage({ type: "pixiv_login_start" }).catch((e) => ({ ok: false, error: e.message }));
  if (!reply || !reply.ok) loginMessage((reply && reply.error) || "Could not start the login.", true);
});

$("#pixiv-logout").addEventListener("click", async () => {
  if (!confirm("Remove the Pixiv login from Niffler?")) return;
  const reply = await send({ type: "clear_token", site: "pixiv" }).catch((e) => ({ ok: false, error: e.message }));
  loginMessage(reply.ok ? "Logged out." : reply.error, !reply.ok);
  refreshLogin();
});

// the add-on's background script reports how the login ended
browser.runtime.onMessage.addListener((msg) => {
  if (!msg || msg.type !== "pixiv_login_result") return;
  loginMessage(msg.ok ? "Logged in to Pixiv." : msg.error, !msg.ok);
  refreshLogin();
});

$("#pixiv-code-go").addEventListener("click", async () => {
  const code = PixivLogin.extractCode($("#pixiv-code").value);
  if (!code) return loginMessage("That doesn't contain a login code.", true);
  const reply = await send({ type: "pixiv_login_code", code }).catch((e) => ({ ok: false, error: e.message }));
  if (!reply.ok) return loginMessage(reply.error, true);
  $("#pixiv-code").value = "";
  loginMessage("Code sent, finishing the login...");
  for (let i = 0; i < 60; i++) {
    const s = await send({ type: "pixiv_login_state" }).catch(() => null);
    if (s && s.state === "done") return (loginMessage("Logged in to Pixiv."), refreshLogin());
    if (s && (s.state === "error" || s.state === "cancelled")) return loginMessage(s.error || "The login was cancelled.", true);
    await new Promise((r) => setTimeout(r, 500));
  }
  loginMessage("Pixiv took too long to answer. Try again.", true);
});

$("#pixiv-token-go").addEventListener("click", async () => {
  const token = $("#pixiv-token").value.trim();
  const reply = await send({ type: "save_token", site: "pixiv", token }).catch((e) => ({ ok: false, error: e.message }));
  if (reply.ok) $("#pixiv-token").value = "";
  loginMessage(reply.ok ? "Token saved." : reply.error, !reply.ok);
  refreshLogin();
});

// ------------------------------------------------------------ API key logins (e621, Gelbooru, rule34.xxx)

for (const box of document.querySelectorAll(".api-login")) {
  const site = box.dataset.site;
  const say = (text, bad = false) => {
    const m = box.querySelector(".api-msg");
    m.textContent = text;
    m.className = bad ? "muted api-msg bad-text" : "muted api-msg";
  };
  const fields = [...box.querySelectorAll("[data-field]")];
  box.querySelector(".api-save").addEventListener("click", async () => {
    const values = {};
    for (const input of fields) values[input.dataset.field] = input.value.trim();
    const reply = await send({ type: "save_api_keys", site, values }).catch((e) => ({ ok: false, error: e.message }));
    if (reply.ok) for (const input of fields) input.value = ""; // the key is never shown again
    say(reply.ok ? "" : reply.error, !reply.ok); // (refreshLogin says what is saved)
    refreshLogin();
  });
  box.querySelector(".api-remove").addEventListener("click", async () => {
    if (!confirm(`Remove the ${site} API key from Niffler?`)) return;
    const reply = await send({ type: "clear_api_keys", site }).catch((e) => ({ ok: false, error: e.message }));
    say(reply.ok ? "" : reply.error, !reply.ok);
    refreshLogin();
  });
}

// -------------------------------------------------------------------- wiring

$("#browse-default").addEventListener("click", () => browseInto($("#default-dir")));
$("#save").addEventListener("click", save);
$("#revert").addEventListener("click", load);
load();
refreshLogin();
