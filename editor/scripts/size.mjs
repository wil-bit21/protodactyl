import { readdirSync, readFileSync } from "node:fs";
import { dirname, extname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";
import { gzipSync } from "node:zlib";

const LIMIT = 1_000_000;
const assets = join(dirname(fileURLToPath(import.meta.url)), "..", "dist", "assets");

function walk(dir) {
  const found = [];
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) found.push(...walk(path));
    else found.push(path);
  }
  return found.sort();
}

let total = 0;
let fonts = 0;
for (const path of walk(assets)) {
  const extension = extname(path);
  const name = relative(assets, path).replaceAll("\\", "/");
  if ([".js", ".css"].includes(extension)) {
    const size = gzipSync(readFileSync(path), { level: 9 }).length;
    total += size;
    console.log(`${String(size).padStart(9)}  ${name}`);
  } else if ([".woff", ".woff2", ".ttf", ".otf"].includes(extension)) {
    const size = readFileSync(path).length;
    fonts += size;
    console.log(`${String(size).padStart(9)}  ${name}  (font, not counted)`);
  }
}
console.log(`${String(fonts).padStart(9)}  fonts total (not counted)`);
console.log(`${String(total).padStart(9)}  total gzip (js + css), limit ${LIMIT}`);
if (total > LIMIT) {
  console.error("editor bundle exceeds the gzip budget");
  process.exit(1);
}
