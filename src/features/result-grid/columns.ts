import {
  columnResizingFeature,
  columnSizingFeature,
  createColumnHelper,
  tableFeatures,
} from "@tanstack/react-table";

import type { CellValue, ResultColumn } from "@/types/ipc";

import { initialWidth } from "./format";

export const gridFeatures = tableFeatures({ columnSizingFeature, columnResizingFeature });

const helper = createColumnHelper<typeof gridFeatures, CellValue[]>();

export function buildColumns(columns: ResultColumn[]) {
  return helper.columns(
    columns.map((column, index) =>
      helper.accessor((row) => row[index], {
        id: `${String(index)}:${column.name}`,
        header: column.name,
        size: initialWidth(column.kind),
        minSize: 50,
        maxSize: 1200,
      }),
    ),
  );
}
