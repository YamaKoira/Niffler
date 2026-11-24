"use strict";
// Turns a gallery-dl flag string into toggles and back. No DOM in here.
//
// Anything we don't recognise is kept as "extra" tokens, so flags you pasted by
// hand are never lost or hidden by the toggles.

const Flags = (() => {
  const BROWSERS = ["firefox", "chrome", "edge", "brave", "chromium", "opera", "vivaldi"];
  const sleepOptions = (none, secs) => [["", none], ...secs.map((s) => [s, s === "1" ? "1 second" : s + " seconds"])];

  // Order here = order in the page = order of the generated flags.
  const CONTROLS = [
    { id: "cookies", type: "select", flag: "--cookies-from-browser", label: "Cookies from browser", help: "Act as if you were logged in: private or age-restricted posts",
      options: [["", "None"], ...BROWSERS.map((b) => [b, b])] },
    { id: "sleep", type: "select", flag: "--sleep", label: "Wait between files", help: "Pause before each file, to be gentle on the site",
      options: sleepOptions("No wait", ["1", "2", "5", "10"]) },
    { id: "sleepRequest", type: "select", flag: "--sleep-request", label: "Wait between requests", help: "Pause between page requests (helps against rate limits)",
      options: sleepOptions("No wait", ["1", "2", "5", "10"]) },
    { id: "pack", type: "select", label: "Pack into archive", help: "Store each gallery's files in one ZIP or CBZ (comic book) file",
      options: [["", "Off"], ["zip", "ZIP"], ["cbz", "CBZ"]] },
    { id: "metadata", type: "toggle", flag: "--write-metadata", label: "Save metadata", help: "A .json file with the details next to every file" },
    { id: "tags", type: "toggle", flag: "--write-tags", label: "Save tags", help: "A .txt file with the tags next to every file" },
    { id: "infoJson", type: "toggle", flag: "--write-info-json", label: "Save gallery info", help: "One info.json file with the gallery's details" },
    { id: "noMtime", type: "toggle", flag: "--no-mtime", label: "Don't set file dates", help: "Files get today's date instead of the post's date" },
  ];

  // Same rules as split_args in the Rust code: spaces separate, "quotes" group,
  // backslashes are literal (Windows paths).
  function tokenize(s) {
    const out = [];
    let cur = "";
    let quoted = false;
    let has = false;
    for (const c of s) {
      if (c === '"') {
        quoted = !quoted;
        has = true;
      } else if (/\s/.test(c) && !quoted) {
        if (has) {
          out.push(cur);
          cur = "";
          has = false;
        }
      } else {
        cur += c;
        has = true;
      }
    }
    if (has) out.push(cur);
    return out;
  }

  const quote = (t) => (t === "" ? '""' : /\s/.test(t) ? `"${t}"` : t);
  const join = (tokens) => tokens.map(quote).join(" ");

  // "--flag value" or "--flag=value" -> { value, used }, else null
  function takeValue(tokens, i, name) {
    if (tokens[i] === name && tokens[i + 1] !== undefined) return { value: tokens[i + 1], used: 2 };
    if (tokens[i].startsWith(name + "=")) return { value: tokens[i].slice(name.length + 1), used: 1 };
    return null;
  }

  function parse(argString) {
    const tokens = tokenize(argString || "");
    const values = {};
    const extra = [];
    for (let i = 0; i < tokens.length; ) {
      const t = tokens[i];
      const toggle = CONTROLS.find((c) => c.type === "toggle" && c.flag === t);
      if (toggle) {
        values[toggle.id] = true;
        i++;
        continue;
      }
      if (t === "--zip" || t === "--cbz") {
        values.pack = t.slice(2);
        i++;
        continue;
      }
      let taken = false;
      for (const c of CONTROLS) {
        if (c.type !== "select" || !c.flag) continue;
        const hit = takeValue(tokens, i, c.flag);
        // only a value the page lists becomes a toggle: --sleep 1.5 stays exactly as written
        if (hit && c.options.some(([v]) => v !== "" && v === hit.value)) {
          values[c.id] = hit.value;
          i += hit.used;
          taken = true;
          break;
        }
      }
      if (taken) continue;
      extra.push(t); // not ours: keep it, untouched
      i++;
    }
    return { values, extra };
  }

  function compose(values, extra = []) {
    const t = [];
    for (const c of CONTROLS) {
      const v = values[c.id];
      if (!v) continue;
      if (c.id === "pack") t.push("--" + v);
      else if (c.type === "toggle") t.push(c.flag);
      else t.push(c.flag, v);
    }
    return t.concat(extra);
  }

  // Same wildcard rules as the Rust matcher: * and ?, case handled by the caller.
  function wildcard(pat, text) {
    let p = 0, t = 0, star = -1, mark = 0;
    while (t < text.length) {
      if (p < pat.length && (pat[p] === "?" || pat[p] === text[t])) { p++; t++; }
      else if (p < pat.length && pat[p] === "*") { star = p; mark = t; p++; }
      else if (star !== -1) { p = star + 1; mark++; t = mark; }
      else return false;
    }
    while (p < pat.length && pat[p] === "*") p++;
    return p === pat.length;
  }

  return { CONTROLS, tokenize, join, parse, compose, wildcard };
})();

if (typeof module !== "undefined") module.exports = Flags;
