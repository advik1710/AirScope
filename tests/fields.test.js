import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { describeAircraft, isEmergency } from "../frontend/js/fields.js";
import { normalizeResponse } from "../frontend/js/api.js";

// The Windows app checks itself against the same file (desktop/src/fields.rs).
const cases = JSON.parse(readFileSync(new URL("./fixtures/fields.json", import.meta.url), "utf8"));

test("formats every field of the sample records", () => {
  for (const { raw, emergency, expected } of cases) {
    assert.deepEqual(describeAircraft(raw), expected);
    assert.equal(isEmergency(raw), emergency);
  }
});

test("keeps every received field visible, including unknown ones", () => {
  const { sections } = describeAircraft({ hex: "abc123", brandNew: 5, mach: "odd" });
  const rows = sections.flatMap((section) => section.rows);
  assert.deepEqual(rows, [{ label: "Mach", value: "odd" }, { label: "brandNew", value: "5" }]);
});

test("normalized aircraft carry the record they came from", () => {
  const raw = { hex: "abc123", lat: 1, lon: 2, mach: 0.8 };
  assert.equal(normalizeResponse({ ac: [raw] }).aircraft[0].raw, raw);
});
