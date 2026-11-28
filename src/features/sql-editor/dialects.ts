import { MSSQL, MySQL, PostgreSQL, SQLite, type SQLDialect } from "@codemirror/lang-sql";

import type { Engine } from "@/types/ipc";

export const DIALECTS: Record<Engine, SQLDialect> = {
  mysql: MySQL,
  mssql: MSSQL,
  postgres: PostgreSQL,
  sqlite: SQLite,
};
