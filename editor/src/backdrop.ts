import { BLACK, WHITE } from "./defaults";

export function backdropFor(mode: string | null | undefined): string {
  return mode?.toLowerCase() === "dark" ? BLACK : WHITE;
}
