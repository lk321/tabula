import { Download } from "lucide-react";
import { useState } from "react";

import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { useConnection } from "@/lib/queries";
import type { ResultSet } from "@/types/ipc";

import { quoteStyleFor, type ExportFormat } from "./formats";
import { runExport, type ExportTarget } from "./runExport";
import { TableNameDialog } from "./TableNameDialog";

interface ExportMenuProps {
  result: ResultSet | null;
  connectionId: string;
  defaultTable: string;
  fileBase: string;
}

interface PendingInsert {
  target: ExportTarget;
}

const ITEMS: { format: ExportFormat; label: string }[] = [
  { format: "csv", label: "CSV" },
  { format: "json", label: "JSON" },
  { format: "sql", label: "SQL INSERTs" },
];

export function ExportMenu({ result, connectionId, defaultTable, fileBase }: ExportMenuProps) {
  const connection = useConnection(connectionId);
  const [pending, setPending] = useState<PendingInsert | null>(null);
  const engine = connection.data?.engine;
  const exportable = result !== null && result.columns.length > 0 && engine !== undefined;

  function start(format: ExportFormat, target: ExportTarget) {
    if (format === "sql") {
      setPending({ target });
      return;
    }
    finish(format, target, defaultTable);
  }

  function finish(format: ExportFormat, target: ExportTarget, table: string) {
    if (!result || !engine) return;
    void runExport({
      result,
      format,
      target,
      table,
      fileBase,
      quote: quoteStyleFor(engine),
    });
  }

  return (
    <>
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <Button variant="ghost" size="sm" className="h-7 gap-1.5" disabled={!exportable}>
            <Download className="size-3.5" />
            Export
          </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end">
          {result?.hasMore && (
            <>
              <DropdownMenuLabel className="text-muted-foreground text-xs font-normal">
                Only the loaded rows are exported
              </DropdownMenuLabel>
              <DropdownMenuSeparator />
            </>
          )}
          {ITEMS.map(({ format, label }) => (
            <DropdownMenuItem
              key={`save-${format}`}
              onSelect={() => {
                start(format, "file");
              }}
            >
              {`Save as ${label}…`}
            </DropdownMenuItem>
          ))}
          <DropdownMenuSeparator />
          {ITEMS.map(({ format, label }) => (
            <DropdownMenuItem
              key={`copy-${format}`}
              onSelect={() => {
                start(format, "clipboard");
              }}
            >
              {`Copy as ${label}`}
            </DropdownMenuItem>
          ))}
        </DropdownMenuContent>
      </DropdownMenu>
      {pending && (
        <TableNameDialog
          defaultName={defaultTable}
          onCancel={() => {
            setPending(null);
          }}
          onConfirm={(table) => {
            setPending(null);
            finish("sql", pending.target, table);
          }}
        />
      )}
    </>
  );
}
