import { useQuery } from "@tanstack/react-query";

import { ipc, queryKeys } from "@/lib/ipc";
import type { ObjectRef, QueryLanguage, TableStructure } from "@/types/ipc";

export type Editability =
  | { status: "pending" }
  | { status: "editable"; keyColumns: string[] }
  | { status: "readonly"; reason: string };

export function pickKey(structure: TableStructure): string[] | null {
  const primary = structure.columns.filter((column) => column.primaryKey);
  if (primary.length > 0) return primary.map((column) => column.name);
  const notNull = new Set(
    structure.columns.filter((column) => !column.nullable).map((column) => column.name),
  );
  const unique = structure.indexes.find(
    (index) =>
      (index.unique || index.primary) &&
      index.columns.length > 0 &&
      index.columns.every((name) => notNull.has(name)),
  );
  return unique ? unique.columns : null;
}

export function judge(structure: TableStructure): Editability {
  if (structure.kind !== "table") return { status: "readonly", reason: "View" };
  const key = pickKey(structure);
  return key
    ? { status: "editable", keyColumns: key }
    : { status: "readonly", reason: "No primary key" };
}

export function useEditability(
  connectionId: string,
  object: ObjectRef,
  language: QueryLanguage | undefined,
): Editability {
  const structure = useQuery({
    queryKey: queryKeys.structure(connectionId, object),
    queryFn: () => ipc.getStructure(connectionId, object),
    enabled: language === "sql",
  });
  if (language === "mongo") return { status: "editable", keyColumns: ["_id"] };
  if (language === undefined || structure.isPending) return { status: "pending" };
  if (structure.data) return judge(structure.data);
  return { status: "readonly", reason: "Structure unavailable" };
}
