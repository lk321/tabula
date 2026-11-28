import {
  MSSQL,
  MySQL,
  PostgreSQL,
  SQLite,
  StandardSQL,
  type SQLDialect,
} from "@codemirror/lang-sql";

import type { Engine } from "@/types/ipc";

export const DIALECTS: Partial<Record<Engine, SQLDialect>> = {
  mysql: MySQL,
  mssql: MSSQL,
  postgres: PostgreSQL,
  sqlite: SQLite,
};

export function dialectFor(engine: Engine | undefined): SQLDialect {
  return (engine && DIALECTS[engine]) ?? StandardSQL;
}
