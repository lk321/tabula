import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useState } from "react";

import { useDisconnectConnection } from "@/features/connections/useConnectionMutations";
import type { PaletteMode } from "@/features/search/paletteState";
import { useTabs } from "@/features/workspace/tabs";
import { queryKeys } from "@/lib/ipc";
import { useConnectionsQuery } from "@/lib/queries";
import type { ConnectionConfig } from "@/types/ipc";

import { findKeydownCommand } from "./keydown";
import { menuSpec } from "./menu";
import { installAppMenu } from "./menuAdapter";
import { isMac } from "./platform";
import { staticCommands, type CommandContext } from "./registry";
import { getCommandContext, runCommand, setCommandContext } from "./runtime";

interface CommandHostProps {
  openPalette: (mode: PaletteMode) => void;
  openConnectionDialog: (connection: ConnectionConfig | null) => void;
}

function useAppMenu(): boolean {
  const [installed, setInstalled] = useState(false);
  useEffect(() => {
    if (!isMac) return;
    let active = true;
    void installAppMenu(menuSpec(staticCommands)).then((ok) => {
      if (active) setInstalled(ok);
    });
    return () => {
      active = false;
    };
  }, []);
  return installed;
}

function useKeydownDispatcher(menuInstalled: boolean) {
  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      if (event.defaultPrevented || event.isComposing) return;
      const ctx = getCommandContext();
      if (!ctx) return;
      const command = findKeydownCommand(staticCommands, event, { isMac, menuInstalled });
      if (!command) return;
      event.preventDefault();
      runCommand(command.id);
    }
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [menuInstalled]);
}

export function CommandHost({ openPalette, openConnectionDialog }: CommandHostProps) {
  const { state, dispatch } = useTabs();
  const connections = useConnectionsQuery().data;
  const queryClient = useQueryClient();
  const disconnect = useDisconnectConnection();
  const menuInstalled = useAppMenu();

  const ctx: CommandContext = {
    tabs: state,
    connections: connections ?? [],
    dispatchTab: dispatch,
    openPalette,
    openConnectionDialog,
    refreshConnection: (connectionId) => {
      void queryClient.invalidateQueries({ queryKey: queryKeys.connection(connectionId) });
    },
    disconnect: (connectionId) => {
      disconnect.mutate(connectionId);
    },
  };

  useEffect(() => {
    setCommandContext(ctx);
  });

  useEffect(
    () => () => {
      setCommandContext(null);
    },
    [],
  );

  useKeydownDispatcher(menuInstalled);
  return null;
}
