export function ago(ms: number): string {
  const seconds = Math.max(0, Math.round(ms / 1000));
  if (seconds < 60) return `${seconds}s ago`;
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) return `${minutes}m ago`;
  return `${Math.round(minutes / 60)}h ago`;
}

export function compareSummary(summary: { errors?: number; warnings?: number } | null | undefined): string | null {
  if (!summary || typeof summary.errors !== "number") return null;
  const warnings = summary.warnings ?? 0;
  return `${summary.errors} ${summary.errors === 1 ? "error" : "errors"}, ${warnings} warn`;
}
