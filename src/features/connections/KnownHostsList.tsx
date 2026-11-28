import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";

import { Button } from "@/components/ui/button";
import { errorMessage, ipc, queryKeys } from "@/lib/ipc";
import type { KnownHost } from "@/types/ipc";

function useRemoveKnownHost() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (host: KnownHost) => ipc.removeKnownHost(host.host, host.port),
    onSuccess: async () => {
      await queryClient.invalidateQueries({ queryKey: queryKeys.knownHosts });
    },
    onError: (error) => {
      toast.error(errorMessage(error));
    },
  });
}

export function KnownHostsList() {
  const hosts = useQuery({ queryKey: queryKeys.knownHosts, queryFn: ipc.listKnownHosts });
  const remove = useRemoveKnownHost();

  return (
    <div className="grid gap-1">
      <span className="text-xs font-medium">Trusted SSH hosts</span>
      {hosts.data?.length === 0 && (
        <p className="text-muted-foreground text-xs">No host has been trusted yet.</p>
      )}
      {hosts.data?.map((host) => (
        <div
          key={`${host.host}:${String(host.port)}`}
          className="border-border flex items-center gap-2 rounded-md border px-2 py-1"
        >
          <div className="min-w-0 flex-1">
            <div className="truncate text-xs">
              {host.host}:{host.port}
            </div>
            <div className="text-muted-foreground truncate font-mono text-[11px]">
              {host.fingerprint}
            </div>
          </div>
          <Button
            type="button"
            size="sm"
            variant="ghost"
            disabled={remove.isPending}
            onClick={() => {
              remove.mutate(host);
            }}
          >
            Remove
          </Button>
        </div>
      ))}
    </div>
  );
}
