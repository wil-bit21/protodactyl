import { effect, signal } from "@preact/signals";

export type ThemeChoice = "system" | "light" | "dark";

const KEY = "protodactyl.theme";
const ORDER: ThemeChoice[] = ["system", "light", "dark"];

function stored(): ThemeChoice {
  try {
    const value = localStorage.getItem(KEY);
    return ORDER.find((entry) => entry === value) ?? "system";
  } catch {
    return "system";
  }
}

export const themeChoice = signal<ThemeChoice>(stored());

export function nextTheme(choice: ThemeChoice): ThemeChoice {
  return ORDER[(ORDER.indexOf(choice) + 1) % ORDER.length];
}

export function chooseTheme(choice: ThemeChoice): void {
  themeChoice.value = choice;
  try {
    if (choice === "system") localStorage.removeItem(KEY);
    else localStorage.setItem(KEY, choice);
  } catch {
    return;
  }
}

export function installTheme(): () => void {
  return effect(() => {
    const root = document.documentElement;
    if (themeChoice.value === "system") delete root.dataset.theme;
    else root.dataset.theme = themeChoice.value;
  });
}
