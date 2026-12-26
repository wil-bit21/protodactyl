import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import path from "node:path";
import { createSender, type SenderDeps } from "../../src/ops";
import type { LayoutNode } from "../../src/panels/geometry";
import { createRenderer, type Renderer, type WasmModule } from "../../src/renderer";

type Raw = Record<string, any>;

const EDITOR = process.cwd();
const DESIGN = path.join(EDITOR, "..", "fixtures", "basic", "design");
const WASM = path.join(EDITOR, "src", "wasm", "protodactyl_render_bg.wasm");
const LOGIN = "screens/login.json";

export const SHOWN = { screen: "login", state: null, mode: null, device: null };
export const WASM_IS_BUILT = existsSync(WASM);

function readDesign(dir: string, into: Raw): Raw {
  for (const entry of readdirSync(dir)) {
    const full = path.join(dir, entry);
    if (statSync(full).isDirectory()) readDesign(full, into);
    else if (full.endsWith(".json")) into[path.relative(DESIGN, full).replaceAll("\\", "/")] = JSON.parse(readFileSync(full, "utf8"));
  }
  return into;
}

export type RealLayout = Awaited<ReturnType<typeof realLayout>>;

export async function realLayout() {
  const base = readDesign(DESIGN, {});
  const glue = (await import(/* @vite-ignore */ "../../src/wasm/protodactyl_render.js" as string)) as {
    initSync: (input: { module: Uint8Array }) => void;
    Session: WasmModule["Session"];
  };
  const renderer: Renderer = createRenderer({
    load: async () => ({ init: async () => glue.initSync({ module: new Uint8Array(readFileSync(WASM)) }), Session: glue.Session }),
    fetchAsset: async (file) => new Uint8Array(readFileSync(path.join(DESIGN, file))),
  });
  let revision = 0;

  const show = () => (renderer.layout(SHOWN) as { root: LayoutNode }).root;

  const open = async (root: Raw) => {
    revision += 1;
    const login = { ...base[LOGIN], root };
    delete login.states;
    const files: Raw = { ...base, [LOGIN]: login };
    const revs = Object.fromEntries(Object.keys(files).map((file) => [file, file === LOGIN ? `r${revision}` : "0"]));
    await renderer.sync(files, `p${revision}`, revs);
    const deps: SenderDeps = {
      renderer,
      post: () => new Promise(() => {}),
      reload: async () => true,
      fileRev: () => "r",
      loadedRev: () => "r",
      projectRev: () => "p",
      baseFiles: () => files,
      adopt: () => {},
      preview: () => {},
      record: () => {},
      notify: () => {},
      sleep: async () => {},
      subscribe: () => () => {},
    };
    return { sender: createSender(deps), layout: show() };
  };

  return { renderer, open, show };
}
