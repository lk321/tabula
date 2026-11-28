import { toast } from "sonner";

import { errorMessage, ipc } from "@/lib/ipc";
import type { ResultSet } from "@/types/ipc";

import { formatResult, type ExportFormat, type QuoteStyle } from "./formats";

export type ExportTarget = "file" | "clipboard";

export interface ExportRequest {
  result: ResultSet;
  format: ExportFormat;
  target: ExportTarget;
  table: string;
  fileBase: string;
  quote: QuoteStyle;
}

const FORMAT_LABELS: Record<ExportFormat, string> = {
  csv: "CSV",
  json: "JSON",
  sql: "SQL INSERTs",
};

function rowsLabel(count: number): string {
  return `${count.toLocaleString("en-US")} ${count === 1 ? "row" : "rows"}`;
}

export async function runExport(request: ExportRequest): Promise<void> {
  const { result, format, target } = request;
  const contents = formatResult(result, format, request.table, request.quote);
  const rows = rowsLabel(result.rows.length);
  try {
    if (target === "clipboard") {
      await navigator.clipboard.writeText(contents);
      toast.success(`Copied ${rows} as ${FORMAT_LABELS[format]}`);
      return;
    }
    const path = await ipc.saveExport(request.fileBase, format, contents);
    if (path !== null) toast.success(`Exported ${rows} to ${path}`);
  } catch (error) {
    toast.error(`Export failed: ${errorMessage(error)}`);
  }
}
