export type Engine = "mysql" | "mssql" | "postgres" | "sqlite" | "mongo";

export type SslMode = "disabled" | "preferred" | "required";

export const CONNECTION_COLORS = [
  "blue",
  "green",
  "yellow",
  "orange",
  "purple",
  "pink",
  "teal",
  "gray",
] as const;

export type ConnectionColor = (typeof CONNECTION_COLORS)[number];

export type SshAuth = "password" | "key" | "agent";

export interface SshConfig {
  host: string;
  port: number;
  username: string;
  auth: SshAuth;
  keyPath: string | null;
}

export interface SslFiles {
  caPath: string | null;
  certPath: string | null;
  keyPath: string | null;
}

export interface KnownHost {
  host: string;
  port: number;
  fingerprint: string;
}

export interface ConnectionConfig {
  id: string;
  name: string;
  engine: Engine;
  host: string;
  port: number;
  username: string;
  database: string | null;
  sslMode: SslMode;
  trustServerCertificate: boolean;
  production: boolean;
  filePath?: string | null;
  connectionString?: string | null;
  authSource?: string | null;
  replicaSet?: string | null;
  directConnection?: boolean;
  ssh?: SshConfig | null;
  ssl?: SslFiles | null;
  color?: ConnectionColor | null;
}

export interface ConnectionInput extends ConnectionConfig {
  password: string | null;
  sshSecret?: string | null;
}

export interface ServerInfo {
  product: string;
  version: string;
}

export interface DatabaseInfo {
  name: string;
  isSystem: boolean;
}

export type ObjectKind = "table" | "view" | "procedure" | "function";

export interface ObjectRef {
  database: string;
  schema: string | null;
  name: string;
}

export interface DbObject extends ObjectRef {
  kind: ObjectKind;
}

export type ColumnKind =
  | "bool"
  | "integer"
  | "float"
  | "decimal"
  | "text"
  | "json"
  | "binary"
  | "date"
  | "time"
  | "dateTime"
  | "dateTimeTz"
  | "uuid"
  | "other";

export interface ColumnInfo {
  name: string;
  dataType: string;
  kind: ColumnKind;
  nullable: boolean;
  primaryKey: boolean;
}

export interface IndexInfo {
  name: string;
  columns: string[];
  unique: boolean;
  primary: boolean;
}

export interface ForeignKeyInfo {
  name: string;
  columns: string[];
  referenced: ObjectRef;
  referencedColumns: string[];
  onUpdate: string | null;
  onDelete: string | null;
}

export interface TableStructure {
  object: ObjectRef;
  kind: ObjectKind;
  columns: ColumnInfo[];
  indexes: IndexInfo[];
  foreignKeys: ForeignKeyInfo[];
  ddl: string | null;
}

export interface ResultColumn {
  name: string;
  dataType: string;
  kind: ColumnKind;
}

export type CellValue = string | number | boolean | null;

export type JsonValue =
  string | number | boolean | null | JsonValue[] | { [key: string]: JsonValue };

export interface ResultSet {
  columns: ResultColumn[];
  rows: CellValue[][];
  rowsAffected: number | null;
  hasMore: boolean;
  documents?: JsonValue[];
}

export type QueryLanguage = "sql" | "mongo";

export interface Capabilities {
  queryLanguage: QueryLanguage;
  filterBar: boolean;
  structure: boolean;
  transactions: boolean;
}

export interface DocumentQuery {
  filter?: string | null;
  projection?: string | null;
  sort?: string | null;
}

export type TransactionState = "open" | "aborted" | "closed";

export interface TransactionInfo {
  id: string;
  state: TransactionState;
  statements: number;
}

export interface SelectSource {
  table: string[];
  wildcard: boolean;
  columns: string[];
  aliases: string[];
}

export interface QueryOutcome {
  results: ResultSet[];
  elapsedMs: number;
  transaction?: TransactionInfo | null;
  source?: SelectSource | null;
}

export interface QueryOptions {
  database: string | null;
  maxRows: number;
  queryId: string;
  confirmed: boolean;
  transactionId?: string | null;
}

export type GuardKind =
  | "deleteWithoutWhere"
  | "updateWithoutWhere"
  | "drop"
  | "truncate"
  | "alter"
  | "productionWrite"
  | "unanalyzable";

export interface GuardWarning {
  kind: GuardKind;
  statement: string;
  message: string;
}

export interface Page {
  offset: number;
  limit: number;
}

export type FilterOp =
  | "eq"
  | "ne"
  | "lt"
  | "le"
  | "gt"
  | "ge"
  | "like"
  | "notLike"
  | "in"
  | "notIn"
  | "isNull"
  | "isNotNull"
  | "between";

export interface RowFilter {
  column: string;
  op: FilterOp;
  values: CellValue[];
}

export interface SortKey {
  column: string;
  descending: boolean;
}

export interface RowQuery {
  filters: RowFilter[];
  rawWhere: string | null;
  sort: SortKey[];
}

export type AppErrorKind =
  | "connection"
  | "query"
  | "notFound"
  | "storage"
  | "cancelled"
  | "guard"
  | "hostKeyUnknown"
  | "hostKeyChanged";

export interface AppError {
  kind: AppErrorKind;
  message: string;
  host?: string;
  port?: number;
  fingerprint?: string;
}

export interface SavedQuery {
  id: string;
  connectionId: string;
  database: string | null;
  name: string;
  sql: string;
  updatedAt: string;
}

export interface SavedQueryInput {
  id: string;
  connectionId: string;
  database: string | null;
  name: string;
  sql: string;
}

export interface SessionSqlTab {
  kind: "sql";
  id: string;
  connectionId: string;
  database: string | null;
  title: string;
  savedQueryId: string | null;
  text: string;
  dirty: boolean;
}

export interface SessionDataTab {
  kind: "data";
  id: string;
  connectionId: string;
  object: ObjectRef;
}

export interface SessionStructureTab {
  kind: "structure";
  id: string;
  connectionId: string;
  object: ObjectRef;
}

export type SessionTab = SessionSqlTab | SessionDataTab | SessionStructureTab;

export interface SessionSnapshot {
  version: 1;
  activeId: string | null;
  tabs: SessionTab[];
  historyOpen: Record<string, boolean>;
}

export type HistoryStatus = "ok" | "error" | "cancelled";

export interface HistoryEntry {
  id: string;
  connectionId: string;
  database: string | null;
  sql: string;
  truncated: boolean;
  executedAt: string;
  elapsedMs: number;
  rows: number;
  status: HistoryStatus;
  error: string | null;
}

export interface ColumnValue {
  column: string;
  value: JsonValue;
}

export type RowChange =
  | { kind: "update"; key: ColumnValue[]; set: ColumnValue[] }
  | { kind: "insert"; values: ColumnValue[] }
  | { kind: "delete"; key: ColumnValue[] }
  | { kind: "replace"; key: ColumnValue[]; original: string; document: string }
  | { kind: "insertDocument"; document: string };

export interface ChangeSet {
  object: ObjectRef;
  keyColumns: string[];
  changes: RowChange[];
}

export interface ApplyResult {
  applied: number;
}
