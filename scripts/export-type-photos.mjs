// Writes the manufacturer-livery photo list for the desktop app. Run after changing frontend/js/type-photos.js.
import { writeFile } from "node:fs/promises";
import { CLOSEST, EXACT, PHOTOS } from "../frontend/js/type-photos.js";

const target = new URL("../desktop/assets/type-photos.json", import.meta.url);
await writeFile(target, `${JSON.stringify({ photos: PHOTOS, exact: EXACT, closest: CLOSEST }, null, 2)}\n`);
