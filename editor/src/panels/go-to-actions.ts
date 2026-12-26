import { registerPaletteSource, type PaletteAction } from "../palette/actions";
import { openComponent, openTokens, project } from "../store";
import { componentIds, focusNode } from "./components-model";
import { readTokens } from "./tokens-model";

export function goToTokenActions(): PaletteAction[] {
  return readTokens(project.value?.files["tokens.json"]).rows.map(({ path, kind }) => ({
    id: `go:token:${path}`,
    title: `Go to token: ${path}`,
    group: "go",
    keywords: ["open", "token", kind],
    run: () => openTokens(path),
  }));
}

export function goToComponentActions(): PaletteAction[] {
  return componentIds(project.value?.files).map((id) => ({
    id: `go:component:${id}`,
    title: `Go to component: ${id}`,
    group: "go",
    keywords: ["open", "component"],
    run: () => {
      focusNode(id, null);
      openComponent(id);
    },
  }));
}

registerPaletteSource(goToTokenActions);
registerPaletteSource(goToComponentActions);
