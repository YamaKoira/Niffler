// Run with:  node tests/flags.test.js
"use strict";
const assert = require("assert");
const Flags = require("../extension/options/flags.js");

const roundtrip = (s) => { const p = Flags.parse(s); return Flags.join(Flags.compose(p.values, p.extra)); };

// every toggle and select round-trips
assert.strictEqual(roundtrip("--write-metadata"), "--write-metadata");
assert.strictEqual(roundtrip("--sleep 2"), "--sleep 2");
assert.strictEqual(roundtrip("--sleep=2"), "--sleep 2", "--flag=value is normalised");
assert.strictEqual(roundtrip("--cookies-from-browser firefox --sleep 5 --zip"), "--cookies-from-browser firefox --sleep 5 --zip");
assert.strictEqual(roundtrip("--cbz --no-mtime --write-tags --write-info-json"), "--cbz --write-tags --write-info-json --no-mtime", "generated in page order");

// anything the toggles don't know is kept, untouched
assert.strictEqual(roundtrip("--range 1-5 --sleep 2 --filter \"width > 100\""), "--sleep 2 --range 1-5 --filter \"width > 100\"");
assert.deepStrictEqual(Flags.parse("--sleep 1.5").extra, ["--sleep", "1.5"], "a value the page doesn't list stays as typed");
assert.deepStrictEqual(Flags.parse("--sleep 1.5").values, {});
assert.deepStrictEqual(Flags.parse("--cookies-from-browser firefox:default").extra, ["--cookies-from-browser", "firefox:default"], "a profile suffix is not lost");
assert.deepStrictEqual(Flags.parse("").values, {});
assert.strictEqual(roundtrip(""), "");
assert.strictEqual(roundtrip("   "), "");

// quoting survives
assert.deepStrictEqual(Flags.tokenize('--filter "a b" -x'), ["--filter", "a b", "-x"]);
assert.deepStrictEqual(Flags.tokenize(String.raw`-c C:\Users\x\y.conf`), ["-c", String.raw`C:\Users\x\y.conf`]);
assert.strictEqual(Flags.join(["--filter", "a b", ""]), '--filter "a b" ""');

// toggles off remove their flags
assert.strictEqual(Flags.join(Flags.compose({ sleep: "2", metadata: true }, [])), "--sleep 2 --write-metadata");
assert.strictEqual(Flags.join(Flags.compose({}, ["--range", "1-5"])), "--range 1-5");

// the page's wildcard matches the Rust one
const w = Flags.wildcard;
assert(w("*pixiv.net*", "https://www.pixiv.net/en/artworks/1"));
assert(w("https://x.test/?", "https://x.test/a"));
assert(!w("https://x.test/?", "https://x.test/ab"));
assert(!w("pixiv.net", "https://www.pixiv.net/"));
assert(w("*", ""));
assert(w("a**", "a"));
assert(!w("*.png", "https://x.test/a.png?x=1"));

console.log("flags.test.js: all passed");
