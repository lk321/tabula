import type { ConnectionConfig } from "@/types/ipc";

import { engineLabel } from "../connections/connectionForm";

export function connectionRowProps(connection: ConnectionConfig) {
  const address = `${connection.host}:${String(connection.port)}`;
  return {
    trailing: engineLabel(connection.engine),
    trailingOnHover: true,
    title: connection.production ? `${address} · Production` : address,
    iconClassName: connection.production ? "text-red-400/80" : undefined,
    emphasis: true,
  };
}
