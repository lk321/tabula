const MINUTE_MS = 60_000;
const HOUR_MS = 60 * MINUTE_MS;
const DAY_MS = 24 * HOUR_MS;
const WEEK_MS = 7 * DAY_MS;
const SUMMARY_CHARS = 140;

export function relativeTime(iso: string, now: number): string {
  const time = Date.parse(iso);
  if (Number.isNaN(time)) return "";
  const age = Math.max(0, now - time);
  if (age < MINUTE_MS) return "just now";
  if (age < HOUR_MS) return `${String(Math.floor(age / MINUTE_MS))}m ago`;
  if (age < DAY_MS) return `${String(Math.floor(age / HOUR_MS))}h ago`;
  if (age < WEEK_MS) return `${String(Math.floor(age / DAY_MS))}d ago`;
  return new Date(time).toLocaleDateString();
}

export function firstLine(sql: string): string {
  const line = sql.split("\n").find((candidate) => candidate.trim() !== "") ?? "";
  const collapsed = line.trim().replace(/\s+/g, " ");
  return collapsed.length > SUMMARY_CHARS ? `${collapsed.slice(0, SUMMARY_CHARS)}…` : collapsed;
}

export function formatDuration(ms: number): string {
  if (ms < 1000) return `${String(ms)} ms`;
  if (ms < MINUTE_MS) return `${(ms / 1000).toFixed(1)} s`;
  const minutes = Math.floor(ms / MINUTE_MS);
  const seconds = Math.floor((ms % MINUTE_MS) / 1000);
  return `${String(minutes)}m ${String(seconds).padStart(2, "0")}s`;
}

export function formatRows(rows: number): string {
  return `${rows.toLocaleString("en-US")} ${rows === 1 ? "row" : "rows"}`;
}
