import { signal } from "@preact/signals";
import type { LayoutResult } from "./geometry";

export interface CurrentLayout {
  screen: string;
  state: string | null;
  layout: LayoutResult;
}

export const currentLayout = signal<CurrentLayout | null>(null);
