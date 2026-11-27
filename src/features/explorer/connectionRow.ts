import type { ConnectionConfig } from "@/types/ipc";

import { engineLabel } from "../connections/connectionForm";

export function connectionRowProps(connection: ConnectionConfig) {
  return {
    trailing: engineLabel(connection.engine),
    title: `${connection.host}:${String(connection.port)}`,
    badge: connection.production ? "PROD" : undefined,
    className: connection.production ? "border-l-2 border-l-red-500" : undefined,
  };
}
