import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { CLOSEST, EXACT, PHOTOS } from "../frontend/js/type-photos.js";

test("the Windows app has the current photo list", () => {
  const exported = JSON.parse(readFileSync(new URL("../desktop/assets/type-photos.json", import.meta.url), "utf8"));
  assert.deepEqual(exported, { photos: PHOTOS, exact: EXACT, closest: CLOSEST }, "Run node scripts/export-type-photos.mjs");
});
