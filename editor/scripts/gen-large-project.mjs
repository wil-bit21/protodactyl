import { cpSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { deflateSync } from "node:zlib";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const source = join(root, "fixtures", "compare", "design");
const target = join(root, "fixtures", "large-project", "design");

const WORDS = ["Account", "Balance", "Transfer", "Payment", "Receipt", "Invoice", "Savings", "Budget", "Report", "Profile"];
const SCREENS = 17;
const DEVICES = ["pixel-8", "acme-tablet"];

function textNode(id, text, style = "{type.body}") {
  return { id, type: "text", text, style, fill: "{color.on-surface}" };
}

function chip(id, slot) {
  return { id, type: "frame", size: { w: 12, h: 12 }, fill: slot % 2 ? "{color.primary}" : "{color.on-surface}" };
}

function row(prefix, index, slots) {
  const children = [];
  for (let slot = 0; slot < slots; slot += 1) {
    children.push(slot % 5 < 3 ? textNode(`t-${prefix}${index}-${slot}`, `${WORDS[(index + slot) % WORDS.length]} ${index * 10 + slot}`) : chip(`b-${prefix}${index}-${slot}`, slot));
  }
  return {
    id: `row-${prefix}${index}`,
    type: "frame",
    layout: { mode: "row", gap: 2, align: "center" },
    size: { w: "fill", h: 24 },
    children,
  };
}

function screen(id, name, device, rows, slots, withImage) {
  const children = [textNode("title", name, "{type.headline}")];
  if (withImage) children.push({ id: "hero", type: "image", src: "images/hero.png", size: { w: 64, h: 64 } });
  for (let index = 0; index < rows; index += 1) children.push(row("", index, slots));
  return {
    schema: "protodactyl/1",
    id,
    name,
    device,
    mode: "light",
    root: {
      id: "root",
      type: "frame",
      layout: { mode: "column", gap: 2, padding: [8, 8, 8, 8], align: "start" },
      size: { w: "fill", h: "fill" },
      fill: "{color.surface}",
      children,
    },
    states: {
      error: { overrides: [{ target: "title", set: { text: `${name} failed` } }] },
      empty: { overrides: [{ target: "title", set: { text: `${name} is empty` } }] },
    },
  };
}

const crcTable = Array.from({ length: 256 }, (_, n) => {
  let c = n;
  for (let k = 0; k < 8; k += 1) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  return c >>> 0;
});

function crc32(buffer) {
  let c = 0xffffffff;
  for (const byte of buffer) c = crcTable[(c ^ byte) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

function chunk(type, data) {
  const head = Buffer.alloc(8);
  head.writeUInt32BE(data.length, 0);
  head.write(type, 4, "ascii");
  const tail = Buffer.alloc(4);
  tail.writeUInt32BE(crc32(Buffer.concat([head.subarray(4), data])), 0);
  return Buffer.concat([head, data, tail]);
}

function png(size) {
  const header = Buffer.alloc(13);
  header.writeUInt32BE(size, 0);
  header.writeUInt32BE(size, 4);
  header[8] = 8;
  header[9] = 2;
  const raw = Buffer.alloc((size * 3 + 1) * size);
  for (let y = 0; y < size; y += 1) {
    const offset = y * (size * 3 + 1);
    for (let x = 0; x < size; x += 1) {
      raw[offset + 1 + x * 3] = (x * 16) & 255;
      raw[offset + 2 + x * 3] = (y * 16) & 255;
      raw[offset + 3 + x * 3] = 160;
    }
  }
  return Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk("IHDR", header), chunk("IDAT", deflateSync(raw)), chunk("IEND", Buffer.alloc(0))]);
}

rmSync(target, { recursive: true, force: true });
mkdirSync(join(target, "screens"), { recursive: true });
mkdirSync(join(target, "assets", "images"), { recursive: true });
cpSync(join(source, "protodactyl.json"), join(target, "protodactyl.json"));
cpSync(join(source, "tokens.json"), join(target, "tokens.json"));
writeFileSync(join(target, "assets", "images", "hero.png"), png(16));

const dense = screen("dense", "Dense", "pixel-8", 30, 9, false);
writeFileSync(join(target, "screens", "dense.json"), `${JSON.stringify(dense, null, 2)}\n`);
for (let index = 1; index <= SCREENS; index += 1) {
  const id = `s-${String(index).padStart(2, "0")}`;
  const built = screen(id, `${WORDS[index % WORDS.length]} ${index}`, DEVICES[index % DEVICES.length], 6 + (index % 5), 5, index % 4 === 0);
  writeFileSync(join(target, "screens", `${id}.json`), `${JSON.stringify(built, null, 2)}\n`);
}
