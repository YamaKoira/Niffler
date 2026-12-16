// The open line to the core (extension/native.js), against a pretend browser: answers come back
// in order, a core that goes away fails only the questions asked of it, and a late answer from a
// line that is gone never reaches a question asked on the next one.
const test = require("node:test");
const assert = require("node:assert");
const fs = require("node:fs");
const path = require("node:path");

function fakeBrowser() {
  const state = { opened: 0, last: null };
  const browser = {
    runtime: {
      lastError: null,
      sendNativeMessage: async (_host, msg) => ({ fallback: msg.n }),
      connectNative() {
        state.opened++;
        const on = { msg: [], gone: [] };
        const port = {
          onMessage: { addListener: (f) => on.msg.push(f) },
          onDisconnect: { addListener: (f) => on.gone.push(f) },
          postMessage: (msg) => setTimeout(() => on.msg.forEach((f) => f({ echo: msg.n })), 5),
          disconnect() {
            port.closed = true;
          },
          die: () => on.gone.forEach((f) => f({ error: { message: "the core stopped" } })),
        };
        state.last = port;
        return port;
      },
    },
  };
  return { browser, state };
}

function load(browser) {
  const src = fs.readFileSync(path.join(__dirname, "..", "extension", "native.js"), "utf8");
  return new Function("browser", src + "\nreturn nativeLine;")(browser);
}

test("answers come back in order over one line", async () => {
  const { browser, state } = fakeBrowser();
  const line = load(browser)("io.niffler.host");
  const answers = await Promise.all([1, 2, 3].map((n) => line.ask({ n })));
  assert.deepStrictEqual(answers.map((a) => a.echo), [1, 2, 3]);
  assert.strictEqual(state.opened, 1);
});

test("a core that stops fails its question, and the next one opens a new line", async () => {
  const { browser, state } = fakeBrowser();
  const line = load(browser)("io.niffler.host");
  const pending = line.ask({ n: 4 });
  state.last.die();
  await assert.rejects(pending, /the core stopped/);
  assert.strictEqual((await line.ask({ n: 5 })).echo, 5, "never the late answer to 4");
  assert.strictEqual(state.opened, 2);
});

test("close ends the line; asking again opens a new one", async () => {
  const { browser, state } = fakeBrowser();
  const line = load(browser)("io.niffler.host");
  await line.ask({ n: 1 });
  const old = state.last;
  line.close();
  assert.ok(old.closed);
  assert.strictEqual((await line.ask({ n: 2 })).echo, 2);
  assert.strictEqual(state.opened, 2);
});

test("without connectNative it asks the old way", async () => {
  const { browser } = fakeBrowser();
  browser.runtime.connectNative = () => {
    throw new Error("not here");
  };
  const line = load(browser)("io.niffler.host");
  assert.deepStrictEqual(await line.ask({ n: 7 }), { fallback: 7 });
});
