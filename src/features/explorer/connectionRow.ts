import type { ConnectionConfig } from "@/types/ipc";

import { connectionIconClass } from "../connections/connectionColor";
import { engineLabel } from "../connections/connectionForm";

export function connectionRowProps(connection: ConnectionConfig) {
  const address = `${connection.host}:${String(connection.port)}`;
  return {
    trailing: engineLabel(connection.engine),
    trailingOnHover: true,
    title: connection.production ? `${address} · Production` : address,
    iconClassName: connectionIconClass(connection),
    emphasis: true,
  };
}
