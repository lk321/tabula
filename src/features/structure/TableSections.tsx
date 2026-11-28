import { KeyRound } from "lucide-react";

import { Badge } from "@/components/ui/badge";
import { PRIMARY_KEY_CLASS } from "@/features/explorer/objectIcons";
import { objectLabel } from "@/features/workspace/tabs";
import type { ColumnInfo, ForeignKeyInfo, IndexInfo, ObjectRef } from "@/types/ipc";

import { fkActionBadges, fkTargetLabel, indexBadges, joinColumns } from "./format";
import { Empty, Section } from "./Section";

const CELL = "px-2 py-1 text-left align-top";
const HEAD = "text-muted-foreground border-border border-b px-2 py-1 text-left font-medium";

export function ColumnsSection({ columns }: { columns: ColumnInfo[] }) {
  return (
    <Section title="Columns" count={columns.length}>
      <table className="w-full text-xs">
        <thead>
          <tr>
            <th className={`${HEAD} w-6`} />
            <th className={HEAD}>Name</th>
            <th className={HEAD}>Type</th>
            <th className={HEAD}>Nullable</th>
          </tr>
        </thead>
        <tbody>
          {columns.map((column) => (
            <tr key={column.name} className="hover:bg-accent/40">
              <td className={CELL}>
                {column.primaryKey && (
                  <KeyRound aria-label="Primary key" className={`size-3.5 ${PRIMARY_KEY_CLASS}`} />
                )}
              </td>
              <td className={`${CELL} font-mono`}>{column.name}</td>
              <td className={`${CELL} text-muted-foreground font-mono`}>{column.dataType}</td>
              <td className={CELL}>{column.nullable ? "Yes" : "No"}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </Section>
  );
}

export function IndexesSection({ indexes }: { indexes: IndexInfo[] }) {
  return (
    <Section title="Indexes" count={indexes.length}>
      {indexes.length === 0 ? (
        <Empty>No indexes.</Empty>
      ) : (
        <table className="w-full text-xs">
          <thead>
            <tr>
              <th className={HEAD}>Name</th>
              <th className={HEAD}>Columns</th>
              <th className={HEAD} />
            </tr>
          </thead>
          <tbody>
            {indexes.map((index) => (
              <tr key={index.name} className="hover:bg-accent/40">
                <td className={`${CELL} font-mono`}>{index.name}</td>
                <td className={`${CELL} font-mono`}>{joinColumns(index.columns)}</td>
                <td className={CELL}>
                  <div className="flex gap-1">
                    {indexBadges(index).map((badge) => (
                      <Badge key={badge} variant="secondary">
                        {badge}
                      </Badge>
                    ))}
                  </div>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </Section>
  );
}

interface ForeignKeysSectionProps {
  foreignKeys: ForeignKeyInfo[];
  onOpenTarget: (object: ObjectRef) => void;
}

export function ForeignKeysSection({ foreignKeys, onOpenTarget }: ForeignKeysSectionProps) {
  return (
    <Section title="Foreign keys" count={foreignKeys.length}>
      {foreignKeys.length === 0 ? (
        <Empty>No foreign keys.</Empty>
      ) : (
        <table className="w-full text-xs">
          <thead>
            <tr>
              <th className={HEAD}>Name</th>
              <th className={HEAD}>Columns</th>
              <th className={HEAD}>References</th>
              <th className={HEAD} />
            </tr>
          </thead>
          <tbody>
            {foreignKeys.map((key) => (
              <tr key={key.name} className="hover:bg-accent/40">
                <td className={`${CELL} font-mono`}>{key.name}</td>
                <td className={`${CELL} font-mono`}>{joinColumns(key.columns)}</td>
                <td className={CELL}>
                  <button
                    type="button"
                    title={`View structure of ${objectLabel(key.referenced)}`}
                    className="text-primary font-mono hover:underline"
                    onClick={() => {
                      onOpenTarget(key.referenced);
                    }}
                  >
                    {fkTargetLabel(key)}
                  </button>
                </td>
                <td className={CELL}>
                  <div className="flex flex-wrap gap-1">
                    {fkActionBadges(key).map((badge) => (
                      <Badge key={badge} variant="secondary">
                        {badge}
                      </Badge>
                    ))}
                  </div>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </Section>
  );
}
