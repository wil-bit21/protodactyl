import { spawnSync } from "node:child_process";
import { existsSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const editor = join(dirname(fileURLToPath(import.meta.url)), "..");
const root = join(editor, "..");
const out = join(editor, "src", "wasm");

if (process.argv.includes("--if-missing") && existsSync(join(out, "protodactyl_render.js"))) {
  console.log("wasm output present, skipping the cargo and wasm-bindgen steps");
  process.exit(0);
}

function run(command, args) {
  const result = spawnSync(command, args, { cwd: root, stdio: "inherit" });
  if (result.error) {
    console.error(`${command}: ${result.error.message}`);
    process.exit(1);
  }
  if (result.status !== 0) {
    process.exit(result.status ?? 1);
  }
}

run("cargo", ["build", "--locked", "--release", "--target", "wasm32-unknown-unknown", "-p", "protodactyl-render-wasm"]);
run(process.env.WASM_BINDGEN || "wasm-bindgen", [
  "--target",
  "web",
  "--out-dir",
  out,
  "--out-name",
  "protodactyl_render",
  join(process.env.CARGO_TARGET_DIR ? resolve(root, process.env.CARGO_TARGET_DIR) : join(root, "target"), "wasm32-unknown-unknown", "release", "protodactyl_render_wasm.wasm"),
]);
