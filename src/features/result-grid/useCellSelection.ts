import { useState } from "react";

import type { ResultSet } from "@/types/ipc";

export interface CellPosition {
  row: number;
  col: number;
}

interface Selection extends CellPosition {
  source: ResultSet;
}

export function useCellSelection(result: ResultSet) {
  const [selection, setSelection] = useState<Selection | null>(null);
  const selected: CellPosition | null =
    selection?.source === result ? { row: selection.row, col: selection.col } : null;

  function select(position: CellPosition) {
    setSelection({ source: result, row: position.row, col: position.col });
  }

  function move(deltaRow: number, deltaCol: number): CellPosition | null {
    const rowCount = result.rows.length;
    const colCount = result.columns.length;
    if (rowCount === 0 || colCount === 0) return null;
    const next = selected
      ? {
          row: Math.min(rowCount - 1, Math.max(0, selected.row + deltaRow)),
          col: Math.min(colCount - 1, Math.max(0, selected.col + deltaCol)),
        }
      : { row: 0, col: 0 };
    select(next);
    return next;
  }

  return { selected, select, move };
}
