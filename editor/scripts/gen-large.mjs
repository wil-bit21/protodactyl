import { cpSync, mkdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const source = join(root, "fixtures", "compare", "design");
const target = join(root, "fixtures", "large", "design");

const WORDS = ["Account", "Balance", "Transfer", "Payment", "Receipt", "Invoice", "Savings", "Budget", "Report", "Profile"];
const ROWS = 30;

function row(index) {
  const count = index === ROWS - 1 ? 8 : 9;
  const children = [];
  for (let slot = 0; slot < count; slot += 1) {
    if (slot % 9 < 4) {
      children.push({
        id: `t-${index}-${slot}`,
        type: "text",
        text: `${WORDS[(index + slot) % WORDS.length]} ${index * 10 + slot}`,
        style: "{type.body}",
        fill: "{color.on-surface}",
      });
    } else {
      children.push({
        id: `b-${index}-${slot}`,
        type: "frame",
        size: { w: 12, h: 12 },
        fill: slot % 2 ? "{color.primary}" : "{color.on-surface}",
      });
    }
  }
  return {
    id: `row-${index}`,
    type: "frame",
    layout: { mode: "row", gap: 2, align: "center" },
    size: { w: "fill", h: 24 },
    children,
  };
}

const screen = {
  schema: "protodactyl/1",
  id: "dense",
  name: "Dense",
  device: "pixel-8",
  mode: "light",
  root: {
    id: "root",
    type: "frame",
    layout: { mode: "column", gap: 2, padding: [8, 8, 8, 8], align: "start" },
    size: { w: "fill", h: "fill" },
    fill: "{color.surface}",
    children: Array.from({ length: ROWS }, (_, index) => row(index)),
  },
};

mkdirSync(join(target, "screens"), { recursive: true });
cpSync(join(source, "protodactyl.json"), join(target, "protodactyl.json"));
cpSync(join(source, "tokens.json"), join(target, "tokens.json"));
writeFileSync(join(target, "screens", "dense.json"), `${JSON.stringify(screen, null, 2)}\n`);
