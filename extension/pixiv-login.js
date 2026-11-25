"use strict";
// Pixiv login. The Niffler core runs gallery-dl's own `oauth:pixiv` in the background and gives us the
// login address. We open it in a tab, and when Pixiv sends the browser back to its callback address,
// we take the `code` from that address and hand it to the core, which finishes the login and stores
// the token. The token never passes through this add-on.

const PixivLogin = (() => {
  const CALLBACK_PATTERN = "https://app-api.pixiv.net/web/v1/users/auth/pixiv/callback*";
  const CODE_RE = /^[A-Za-z0-9_-]{8,200}$/;

  // The login code from a callback address ("...callback?state=...&code=..."), from the
  // pixiv:// address it redirects to, or a bare code someone pasted. null if it isn't one.
  function extractCode(text) {
    const t = String(text || "").trim();
    if (CODE_RE.test(t)) return t;
    let code = null;
    try {
      code = new URL(t).searchParams.get("code");
    } catch (e) {
      const m = /[?&]code=([A-Za-z0-9_-]+)/.exec(t);
      code = m ? m[1] : null;
    }
    return code && CODE_RE.test(code) ? code : null;
  }

  // deps: { host(msg) -> Promise<reply>, browser (tabs + webRequest), notify(result), poll(ms) }
  function create({ host, browser, notify, pollMs = 500, giveUpMs = 60000 }) {
    let current = null; // { tabId, listener, finished }

    function cleanup(c) {
      if (c.listener) browser.webRequest.onBeforeRequest.removeListener(c.listener);
      c.listener = null;
    }

    async function finish(c, result, closeTab = true) {
      if (c.finished) return;
      c.finished = true;
      cleanup(c);
      if (current === c) current = null;
      if (closeTab) browser.tabs.remove(c.tabId).catch(() => {});
      notify(result);
    }

    async function submit(c, code) {
      try {
        const sent = await host({ type: "pixiv_login_code", code });
        if (!sent || !sent.ok) return finish(c, { ok: false, error: (sent && sent.error) || "The core did not accept the login code." });
        const until = Date.now() + giveUpMs;
        while (Date.now() < until) {
          const s = await host({ type: "pixiv_login_state" });
          if (s && s.state === "done") return finish(c, { ok: true });
          if (s && (s.state === "error" || s.state === "cancelled")) return finish(c, { ok: false, error: s.error || "The login was cancelled." });
          await new Promise((r) => setTimeout(r, pollMs));
        }
        return finish(c, { ok: false, error: "Pixiv took too long to answer. Try again." });
      } catch (e) {
        return finish(c, { ok: false, error: "Can't reach the Niffler core: " + e.message });
      }
    }

    async function start() {
      if (current) await cancel();
      let reply;
      try {
        reply = await host({ type: "pixiv_login_start" });
      } catch (e) {
        return { ok: false, error: "Can't reach the Niffler core: " + e.message };
      }
      if (!reply || !reply.ok) return { ok: false, error: (reply && reply.error) || "The core could not start the login." };

      const tab = await browser.tabs.create({ url: reply.url });
      const c = { tabId: tab.id, listener: null, finished: false };
      current = c;
      // Pixiv ends the login by loading its callback address, which then redirects to pixiv://
      // (that is what the Pixiv app answers to). We take the code and stop that last redirect.
      c.listener = (details) => {
        const code = extractCode(details.url);
        if (code && !c.finished && !c.sent) {
          c.sent = true;
          cleanup(c);
          submit(c, code);
        }
        return { cancel: true };
      };
      browser.webRequest.onBeforeRequest.addListener(c.listener, { urls: [CALLBACK_PATTERN], tabId: tab.id }, ["blocking"]);
      return { ok: true };
    }

    async function cancel() {
      const c = current;
      if (!c) return;
      await host({ type: "pixiv_login_cancel" }).catch(() => {});
      finish(c, { ok: false, error: "The login was cancelled." });
    }

    // someone closed the login tab: nothing more will come
    function tabClosed(tabId) {
      const c = current;
      if (c && c.tabId === tabId && !c.finished && !c.sent) {
        host({ type: "pixiv_login_cancel" }).catch(() => {});
        finish(c, { ok: false, error: "The login tab was closed before you finished." }, false);
      }
    }

    return { start, cancel, tabClosed };
  }

  return { CALLBACK_PATTERN, extractCode, create };
})();

if (typeof module !== "undefined") module.exports = PixivLogin;
