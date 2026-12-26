import { existsSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { gzipSync } from "node:zlib";

const dist = process.argv[2] ?? join(dirname(fileURLToPath(import.meta.url)), "..", "dist");

if (!existsSync(dist)) {
  console.error(`pack: ${dist} does not exist`);
  process.exit(1);
}

const UNIX = 3;

for (const entry of readdirSync(dist, { recursive: true, withFileTypes: true })) {
  if (!entry.isFile() || !entry.name.endsWith(".wasm")) continue;
  const path = join(entry.parentPath, entry.name);
  const raw = readFileSync(path);
  const packed = gzipSync(raw, { level: 9 });
  packed.writeUInt32LE(0, 4);
  packed[9] = UNIX;
  writeFileSync(`${path}.gz`, packed);
  rmSync(path);
  console.log(`${String(raw.length).padStart(9)} -> ${String(packed.length).padStart(9)}  ${entry.name}.gz`);
}
