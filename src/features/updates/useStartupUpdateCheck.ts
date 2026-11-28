import { useEffect } from "react";

import { checkForUpdates } from "./checkForUpdates";

const STARTUP_DELAY_MS = 3000;

export function useStartupUpdateCheck(): void {
  useEffect(() => {
    const timer = setTimeout(() => {
      void checkForUpdates({ silent: true });
    }, STARTUP_DELAY_MS);
    return () => {
      clearTimeout(timer);
    };
  }, []);
}
