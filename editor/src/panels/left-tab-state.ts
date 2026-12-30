import { signal } from "@preact/signals";

export type LeftTab = "layers" | "components" | "tokens";

export const leftTab = signal<LeftTab>("layers");
