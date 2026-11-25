// Run with:  node tests/pixiv-login.test.js
"use strict";
const assert = require("assert");
const PixivLogin = require("../extension/pixiv-login.js");

// ---- finding the code
const code = "abcDEF123_-xyz789";
assert.strictEqual(PixivLogin.extractCode(code), code, "a bare code");
assert.strictEqual(PixivLogin.extractCode(`  ${code}\n`), code);
assert.strictEqual(PixivLogin.extractCode(`https://app-api.pixiv.net/web/v1/users/auth/pixiv/callback?state=ST4TE&code=${code}`), code, "the callback address");
assert.strictEqual(PixivLogin.extractCode(`https://app-api.pixiv.net/web/v1/users/auth/pixiv/callback?code=${code}&state=ST4TE`), code, "code first");
assert.strictEqual(PixivLogin.extractCode(`pixiv://account/login?code=${code}&via=login`), code, "the pixiv:// address");
assert.strictEqual(PixivLogin.extractCode(`callback?state=x&code=${code}`), code, "a half-copied address");
for (const bad of ["", "short", "has space in it", "https://app-api.pixiv.net/x?state=only", null, undefined, "code=" + "a".repeat(300)]) {
  assert.strictEqual(PixivLogin.extractCode(bad), null, String(bad));
}

// ---- the flow, with a fake browser and a fake core
function setup({ coreStates = ["working", "done"], codeReply = { ok: true }, startReply = { ok: true, url: "https://app-api.pixiv.net/web/v1/login?x=1" } } = {}) {
  const log = { host: [], tabs: [], removed: [], notified: [] };
  let listener = null, listenerOpts = null, polls = 0;
  const browser = {
    tabs: { create: async ({ url }) => (log.tabs.push(url), { id: 42 }), remove: async (id) => log.removed.push(id) },
    webRequest: { onBeforeRequest: {
      addListener: (fn, opts, extra) => { listener = fn; listenerOpts = { opts, extra }; },
      removeListener: (fn) => { if (listener === fn) listener = null; },
    } },
  };
  const host = async (m) => {
    log.host.push(m.type);
    if (m.type === "pixiv_login_start") return startReply;
    if (m.type === "pixiv_login_code") return codeReply;
    if (m.type === "pixiv_login_state") { const s = coreStates[Math.min(polls++, coreStates.length - 1)]; return { ok: true, state: s, error: s === "error" ? "Pixiv did not accept the login code." : "" }; }
    return { ok: true };
  };
  const done = new Promise((resolve) => { var flow; });
  let resolveResult; const result = new Promise((r) => (resolveResult = r));
  const flow = PixivLogin.create({ host, browser, notify: (r) => { log.notified.push(r); resolveResult(r); }, pollMs: 1, giveUpMs: 200 });
  return { flow, log, result, fire: (url) => listener && listener({ url }), hasListener: () => !!listener, listenerOpts: () => listenerOpts };
}

(async () => {
  // success
  let t = setup();
  assert.deepStrictEqual(await t.flow.start(), { ok: true });
  assert.deepStrictEqual(t.log.tabs, ["https://app-api.pixiv.net/web/v1/login?x=1"]);
  const { opts, extra } = t.listenerOpts();
  assert.deepStrictEqual(opts, { urls: [PixivLogin.CALLBACK_PATTERN], tabId: 42 }, "only the login tab's callback is watched");
  assert.deepStrictEqual(extra, ["blocking"]);
  const verdict = t.fire(`https://app-api.pixiv.net/web/v1/users/auth/pixiv/callback?state=s&code=${code}`);
  assert.deepStrictEqual(verdict, { cancel: true }, "the redirect to pixiv:// is stopped");
  assert.deepStrictEqual(await t.result, { ok: true });
  assert.deepStrictEqual(t.log.host, ["pixiv_login_start", "pixiv_login_code", "pixiv_login_state", "pixiv_login_state"]);
  assert.deepStrictEqual(t.log.removed, [42], "the login tab is closed");
  assert(!t.hasListener(), "the listener is removed");

  // a second callback for the same login sends no second code
  t = setup();
  await t.flow.start();
  t.fire(`https://app-api.pixiv.net/x/callback?code=${code}`); t.fire(`https://app-api.pixiv.net/x/callback?code=${code}`);
  await t.result;
  assert.strictEqual(t.log.host.filter((h) => h === "pixiv_login_code").length, 1);

  // a callback without a code (for example an error page) is stopped but ignored
  t = setup();
  await t.flow.start();
  assert.deepStrictEqual(t.fire("https://app-api.pixiv.net/x/callback?error=access_denied"), { cancel: true });
  assert(!t.log.host.includes("pixiv_login_code"));
  assert(t.hasListener(), "still waiting");

  // Pixiv refuses the code
  t = setup({ coreStates: ["error"] });
  await t.flow.start(); t.fire(`https://app-api.pixiv.net/x/callback?code=${code}`);
  assert.deepStrictEqual(await t.result, { ok: false, error: "Pixiv did not accept the login code." });

  // the core refuses the code
  t = setup({ codeReply: { ok: false, error: "There is no Pixiv login waiting for a code. Start the login again." } });
  await t.flow.start(); t.fire(`https://app-api.pixiv.net/x/callback?code=${code}`);
  assert(/no Pixiv login waiting/.test((await t.result).error));

  // the core never answers: give up
  t = setup({ coreStates: ["working"] });
  await t.flow.start(); t.fire(`https://app-api.pixiv.net/x/callback?code=${code}`);
  assert(/too long/.test((await t.result).error));

  // the core can't start the login (gallery-dl missing)
  t = setup({ startReply: { ok: false, error: "gallery-dl did not give a login address in time." } });
  assert.deepStrictEqual(await t.flow.start(), { ok: false, error: "gallery-dl did not give a login address in time." });
  assert.strictEqual(t.log.tabs.length, 0, "no tab is opened");

  // someone closes the login tab: the core is told to stop waiting
  t = setup();
  await t.flow.start();
  t.flow.tabClosed(7); assert(!t.log.host.includes("pixiv_login_cancel"), "another tab: ignored");
  t.flow.tabClosed(42);
  assert(/tab was closed/.test((await t.result).error)); assert(t.log.host.includes("pixiv_login_cancel")); assert.deepStrictEqual(t.log.removed, []);
  assert(!t.hasListener());

  // cancel from the settings page
  t = setup();
  await t.flow.start(); await t.flow.cancel();
  assert(/cancelled/.test((await t.result).error)); assert(t.log.host.includes("pixiv_login_cancel")); assert.deepStrictEqual(t.log.removed, [42]);

  // starting again replaces the old login
  t = setup();
  await t.flow.start(); await t.flow.start();
  assert.strictEqual(t.log.tabs.length, 2); assert.strictEqual(t.log.host.filter((h) => h === "pixiv_login_cancel").length, 1);

  console.log("pixiv-login.test.js: all passed");
})().catch((e) => { console.error("FAIL", e); process.exit(1); });
