import { invoke } from "@tauri-apps/api/core";
import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { toast } from "sonner";

import {
  CHECK_FAILED_TEXT,
  decideCheck,
  DOWNLOADING_TEXT,
  INSTALL_FAILED_TEXT,
  NOT_CONFIGURED_TEXT,
  RESTART_LABEL,
  UP_TO_DATE_TEXT,
  updateAvailableText,
} from "./updatePolicy";

const TOAST_ID = "app-update";

async function isConfigured(): Promise<boolean> {
  try {
    return await invoke<boolean>("updater_configured");
  } catch {
    return false;
  }
}

async function install(update: Update): Promise<void> {
  toast.loading(DOWNLOADING_TEXT, { id: TOAST_ID });
  try {
    await update.downloadAndInstall();
    await relaunch();
  } catch {
    toast.error(INSTALL_FAILED_TEXT, { id: TOAST_ID });
  }
}

export async function checkForUpdates({ silent }: { silent: boolean }): Promise<void> {
  const decision = decideCheck(await isConfigured(), silent);
  if (decision === "skip") return;
  if (decision === "notConfigured") {
    toast.info(NOT_CONFIGURED_TEXT, { id: TOAST_ID });
    return;
  }
  try {
    const update = await check();
    if (!update) {
      if (!silent) toast.success(UP_TO_DATE_TEXT, { id: TOAST_ID });
      return;
    }
    toast(updateAvailableText(update.version), {
      id: TOAST_ID,
      duration: Infinity,
      action: {
        label: RESTART_LABEL,
        onClick: () => {
          void install(update);
        },
      },
    });
  } catch {
    if (!silent) toast.error(CHECK_FAILED_TEXT, { id: TOAST_ID });
  }
}
