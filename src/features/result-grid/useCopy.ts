import { toast } from "sonner";

import { errorMessage } from "@/lib/ipc";
import type { ResultSet } from "@/types/ipc";

import { formatCell } from "./format";

export function useCopy(result: ResultSet) {
  function copyText(text: string) {
    navigator.clipboard.writeText(text).catch((error: unknown) => {
      toast.error(`Copy failed: ${errorMessage(error)}`);
    });
  }

  function copyCell(row: number, col: number) {
    copyText(formatCell(result.rows[row][col], result.columns[col].kind));
  }

  function copyRow(row: number) {
    const cells = result.rows[row];
    copyText(cells.map((value, i) => formatCell(value, result.columns[i].kind)).join("\t"));
  }

  function copyColumnName(col: number) {
    copyText(result.columns[col].name);
  }

  return { copyCell, copyRow, copyColumnName };
}
