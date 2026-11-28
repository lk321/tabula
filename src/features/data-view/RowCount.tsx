import { useQuery } from "@tanstack/react-query";
import { Loader2, Sigma } from "lucide-react";

import { Button } from "@/components/ui/button";
import { errorMessage, ipc, queryKeys } from "@/lib/ipc";
import type { ObjectRef, RowQuery } from "@/types/ipc";

interface RowCountProps {
  connectionId: string;
  object: ObjectRef;
  query: RowQuery;
}

const FORMAT = new Intl.NumberFormat("en-US");

export function RowCount({ connectionId, object, query }: RowCountProps) {
  const { data, error, isFetching, refetch } = useQuery({
    queryKey: queryKeys.rowCount(connectionId, object, query),
    queryFn: () => ipc.countRows(connectionId, object, query),
    enabled: false,
    retry: false,
    staleTime: Infinity,
  });

  let label = "Count rows";
  if (isFetching) label = "Counting...";
  else if (data !== undefined) label = `${FORMAT.format(data)} ${data === 1 ? "row" : "rows"}`;
  else if (error) label = "Count failed";

  return (
    <Button
      variant="ghost"
      size="sm"
      className="h-7 gap-1.5"
      disabled={isFetching}
      title={error ? errorMessage(error) : "Count rows matching the current filters"}
      aria-live="polite"
      onClick={() => void refetch()}
    >
      {isFetching ? <Loader2 className="size-3.5 animate-spin" /> : <Sigma className="size-3.5" />}
      <span className={data === undefined ? undefined : "font-mono tabular-nums"}>{label}</span>
    </Button>
  );
}
