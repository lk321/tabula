export type CheckDecision = "skip" | "notConfigured" | "check";

export const NOT_CONFIGURED_TEXT = "Updates are not configured for this build";
export const UP_TO_DATE_TEXT = "Tabula is up to date";
export const CHECK_FAILED_TEXT = "Could not check for updates";
export const INSTALL_FAILED_TEXT = "Update failed";
export const DOWNLOADING_TEXT = "Downloading update…";
export const RESTART_LABEL = "Restart to update";

export function decideCheck(configured: boolean, silent: boolean): CheckDecision {
  if (configured) return "check";
  return silent ? "skip" : "notConfigured";
}

export function updateAvailableText(version: string): string {
  return `Tabula ${version.replace(/^v/, "")} is available`;
}
