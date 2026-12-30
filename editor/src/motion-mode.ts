import { computed, signal } from "@preact/signals";

export type MotionChoice = "system" | "reduce" | "play";

const KEY = "protodactyl.motion";
const CHOICES: MotionChoice[] = ["system", "reduce", "play"];

function stored(): MotionChoice {
  try {
    const value = localStorage.getItem(KEY);
    return CHOICES.find((entry) => entry === value) ?? "system";
  } catch {
    return "system";
  }
}

const query = typeof window !== "undefined" ? window.matchMedia?.("(prefers-reduced-motion: reduce)") : undefined;
const systemReduces = signal(query?.matches ?? false);
query?.addEventListener?.("change", (event) => (systemReduces.value = event.matches));

export const motionChoice = signal<MotionChoice>(stored());

export const motionReduced = computed(() => (motionChoice.value === "system" ? systemReduces.value : motionChoice.value === "reduce"));

export function chooseMotion(choice: MotionChoice): void {
  motionChoice.value = choice;
  try {
    if (choice === "system") localStorage.removeItem(KEY);
    else localStorage.setItem(KEY, choice);
  } catch {
    return;
  }
}

export function toggleMotion(): void {
  const reduce = !motionReduced.value;
  chooseMotion(reduce === systemReduces.value ? "system" : reduce ? "reduce" : "play");
}
