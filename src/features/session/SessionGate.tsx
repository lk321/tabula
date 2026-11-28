import { useQuery } from "@tanstack/react-query";
import { useState, type ReactNode } from "react";

import { TabsProvider } from "@/features/workspace/TabsProvider";
import { useTabs } from "@/features/workspace/tabs";
import { ipc, queryKeys } from "@/lib/ipc";
import { useConnectionsQuery, useSavedQueriesQuery } from "@/lib/queries";
import type { ConnectionConfig, SavedQuery } from "@/types/ipc";

import { seedSession } from "./sessionStore";
import { restoreFrom } from "./snapshot";
import { useSessionPersistence } from "./useSessionPersistence";

interface RestoredProps {
  session: unknown;
  connections: ConnectionConfig[];
  savedQueries: SavedQuery[] | undefined;
  persist: boolean;
  children: ReactNode;
}

function SessionPersistence({ enabled }: { enabled: boolean }) {
  const { state } = useTabs();
  useSessionPersistence(state, enabled);
  return null;
}

function Restored({ session, connections, savedQueries, persist, children }: RestoredProps) {
  const [restored] = useState(() => {
    const ids = new Set(connections.map((connection) => connection.id));
    const savedSql = savedQueries
      ? new Map(savedQueries.map((saved) => [saved.id, saved.sql]))
      : undefined;
    const result = restoreFrom(session, ids, savedSql);
    seedSession(result.texts, result.historyOpen);
    return result;
  });
  return (
    <TabsProvider initialState={restored.state}>
      {children}
      <SessionPersistence enabled={persist} />
    </TabsProvider>
  );
}

export function SessionGate({ children }: { children: ReactNode }) {
  const session = useQuery({
    queryKey: queryKeys.session,
    queryFn: ipc.loadSession,
    staleTime: Infinity,
    gcTime: Infinity,
    retry: false,
  });
  const connections = useConnectionsQuery();
  const savedQueries = useSavedQueriesQuery();

  if (session.isPending || connections.isPending || savedQueries.isPending) {
    return (
      <div className="bg-background text-muted-foreground flex h-full w-full items-center justify-center text-sm">
        Loading workspace…
      </div>
    );
  }

  return (
    <Restored
      session={session.data}
      connections={connections.data ?? []}
      savedQueries={savedQueries.data}
      persist={session.isSuccess && connections.isSuccess}
    >
      {children}
    </Restored>
  );
}
