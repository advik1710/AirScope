import assert from "node:assert/strict";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import test from "node:test";
import { lookupPath, parsePhoto } from "../frontend/js/photos.js";
import { photoForType } from "../frontend/js/type-photos.js";

const root = new URL("../", import.meta.url);

test("photo lookup prefers the registration and skips invalid codes", () => {
  assert.equal(lookupPath({ registration: "a6-evs", hex: "8964a1" }), "reg/A6-EVS");
  assert.equal(lookupPath({ registration: null, hex: "43c5e4" }), "hex/43C5E4");
  assert.equal(lookupPath({ registration: "../x", hex: "~2ab3c4" }), null);
  assert.equal(lookupPath({}), null);
});

test("photos are only used with a credit and trusted links", () => {
  const photo = { thumbnail_large: { src: "https://t.plnspttrs.net/1/2_280.jpg" }, link: "https://www.planespotters.net/photo/2", photographer: "Sam" };
  assert.deepEqual(parsePhoto({ photos: [photo] }), { src: photo.thumbnail_large.src, link: photo.link, author: "Sam" });
  assert.equal(parsePhoto({ photos: [] }), null);
  assert.equal(parsePhoto({ photos: [{ ...photo, photographer: "" }] }), null);
  assert.equal(parsePhoto({ photos: [{ ...photo, link: "javascript:alert(1)" }] }), null);
  assert.equal(parsePhoto({ photos: [{ ...photo, link: "https://evilplanespotters.net/" }] }), null);
});

test("type photos say whether they show the exact variant", () => {
  assert.equal(photoForType("a20n").name, "Airbus A320neo");
  assert.equal(photoForType("A20N").exact, true);
  assert.equal(photoForType("B789").exact, false);
  assert.equal(photoForType("C172"), null);
  assert.equal(photoForType("constructor"), null);
  assert.equal(photoForType(null), null);
});

test("every type photo exists and is credited", () => {
  const source = readFileSync(new URL("frontend/js/type-photos.js", root), "utf8");
  const credits = readFileSync(new URL("assets/aircraft/CREDITS.md", root), "utf8");
  const codes = [...source.matchAll(/\b([A-Z][A-Z0-9]{3}): "/g)].map((match) => match[1]);
  assert.ok(codes.length > 50);
  const used = new Set();
  for (const code of codes) {
    const photo = photoForType(code);
    assert.ok(photo.name && photo.author && photo.license && photo.source && photo.licenseUrl, code);
    assert.ok(existsSync(new URL(photo.src, root)), photo.src);
    used.add(photo.src.split("/").pop());
  }
  for (const file of readdirSync(new URL("assets/aircraft/", root)).filter((name) => name.endsWith(".webp"))) {
    assert.ok(used.has(file), `${file} is unused`);
    assert.ok(credits.includes(`\`${file}\``), `${file} has no credit`);
  }
});
