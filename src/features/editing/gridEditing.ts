import type { CellValue } from "@/types/ipc";

import type { RowMeta } from "./display";

export type RowClickMode = "single" | "toggle" | "range";

export interface GridEditing {
  meta: readonly RowMeta[];
  editable: readonly boolean[];
  onEdit: (row: number, col: number, value: CellValue) => void;
  onRowClick: (row: number, mode: RowClickMode) => void;
  onDeleteRows: () => void;
}
