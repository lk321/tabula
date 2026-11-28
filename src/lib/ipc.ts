import { invoke } from "@tauri-apps/api/core";

import type {
  AppError,
  ApplyResult,
  ChangeSet,
  Capabilities,
  ColumnInfo,
  ConnectionConfig,
  ConnectionInput,
  DatabaseInfo,
  DbObject,
  DocumentQuery,
  GuardWarning,
  HistoryEntry,
  KnownHost,
  ObjectRef,
  Page,
  QueryOptions,
  QueryOutcome,
  RowQuery,
  ResultSet,
  SavedQuery,
  SavedQueryInput,
  ServerInfo,
  SessionSnapshot,
  TableStructure,
  TransactionInfo,
} from "@/types/ipc";

export const ipc = {
  listConnections: () => invoke<ConnectionConfig[]>("list_connections"),
  saveConnection: (input: ConnectionInput) =>
    invoke<ConnectionConfig>("save_connection", { input }),
  deleteConnection: (id: string) => invoke<null>("delete_connection", { id }),
  testConnection: (input: ConnectionInput) => invoke<ServerInfo>("test_connection", { input }),
  disconnect: (id: string) => invoke<null>("disconnect", { id }),
  trustHostKey: (host: string, port: number, fingerprint: string) =>
    invoke<null>("trust_host_key", { host, port, fingerprint }),
  listKnownHosts: () => invoke<KnownHost[]>("list_known_hosts"),
  removeKnownHost: (host: string, port: number) =>
    invoke<null>("remove_known_host", { host, port }),
  getDatabases: (connectionId: string) => invoke<DatabaseInfo[]>("get_databases", { connectionId }),
  getTables: (connectionId: string, database: string) =>
    invoke<DbObject[]>("get_tables", { connectionId, database }),
  getColumns: (connectionId: string, object: ObjectRef) =>
    invoke<ColumnInfo[]>("get_columns", { connectionId, object }),
  getStructure: (connectionId: string, object: ObjectRef) =>
    invoke<TableStructure>("get_structure", { connectionId, object }),
  executeQuery: (connectionId: string, sql: string, options: QueryOptions) =>
    invoke<QueryOutcome>("execute_query", { connectionId, sql, options }),
  fetchRows: (connectionId: string, object: ObjectRef, page: Page, query?: RowQuery) =>
    invoke<ResultSet>("fetch_rows", { connectionId, object, page, query }),
  countRows: (connectionId: string, object: ObjectRef, query?: RowQuery) =>
    invoke<number>("count_rows", { connectionId, object, query }),
  fetchDocuments: (connectionId: string, object: ObjectRef, spec: DocumentQuery, page: Page) =>
    invoke<ResultSet>("fetch_documents", { connectionId, object, spec, page }),
  previewChanges: (connectionId: string, changeSet: ChangeSet) =>
    invoke<string[]>("preview_changes", { connectionId, changeSet }),
  applyChanges: (connectionId: string, changeSet: ChangeSet, confirmed: boolean) =>
    invoke<ApplyResult>("apply_changes", { connectionId, changeSet, confirmed }),
  getDocumentText: (connectionId: string, object: ObjectRef, idJson: string) =>
    invoke<string>("get_document_text", { connectionId, object, idJson }),
  getCapabilities: (connectionId: string) =>
    invoke<Capabilities>("get_capabilities", { connectionId }),
  checkQuery: (connectionId: string, sql: string) =>
    invoke<GuardWarning[]>("check_query", { connectionId, sql }),
  cancelQuery: (queryId: string) => invoke<null>("cancel_query", { queryId }),
  beginTransaction: (connectionId: string, database: string | null) =>
    invoke<TransactionInfo>("begin_transaction", { connectionId, database }),
  commitTransaction: (id: string) => invoke<TransactionInfo>("commit_transaction", { id }),
  rollbackTransaction: (id: string) => invoke<TransactionInfo>("rollback_transaction", { id }),
  transactionStatus: (id: string) => invoke<TransactionInfo>("transaction_status", { id }),
  searchObjects: (connectionId: string, term: string, limit: number) =>
    invoke<DbObject[]>("search_objects", { connectionId, term, limit }),
  listSavedQueries: () => invoke<SavedQuery[]>("list_saved_queries"),
  saveSavedQuery: (input: SavedQueryInput) => invoke<SavedQuery>("save_saved_query", { input }),
  loadSession: () => invoke<Record<string, unknown> | null>("load_session"),
  saveSession: (session: SessionSnapshot) => invoke<null>("save_session", { session }),
  deleteSavedQuery: (id: string) => invoke<null>("delete_saved_query", { id }),
  listHistory: (connectionId: string, term: string, limit?: number) =>
    invoke<HistoryEntry[]>("list_history", {
      connectionId,
      term: term.trim() === "" ? null : term,
      limit,
    }),
  clearHistory: (connectionId: string) => invoke<null>("clear_history", { connectionId }),
  saveExport: (suggestedName: string, extension: string, contents: string) =>
    invoke<string | null>("save_export", { suggestedName, extension, contents }),
};

const ERROR_KINDS = new Set<unknown>([
  "connection",
  "query",
  "notFound",
  "storage",
  "cancelled",
  "guard",
  "hostKeyUnknown",
  "hostKeyChanged",
]);

export function isAppError(error: unknown): error is AppError {
  return (
    typeof error === "object" &&
    error !== null &&
    "kind" in error &&
    "message" in error &&
    ERROR_KINDS.has(error.kind) &&
    typeof error.message === "string"
  );
}

export interface HostKeyIssue {
  kind: "hostKeyUnknown" | "hostKeyChanged";
  host: string;
  port: number;
  fingerprint: string;
}

export function hostKeyIssue(error: unknown): HostKeyIssue | null {
  if (!isAppError(error)) return null;
  if (error.kind !== "hostKeyUnknown" && error.kind !== "hostKeyChanged") return null;
  const { host, port, fingerprint } = error;
  if (host === undefined || port === undefined || fingerprint === undefined) return null;
  return { kind: error.kind, host, port, fingerprint };
}

export function errorMessage(error: unknown): string {
  if (isAppError(error)) return error.message;
  if (error instanceof Error) return error.message;
  return String(error);
}

export const queryKeys = {
  connections: ["connections"] as const,
  knownHosts: ["knownHosts"] as const,
  savedQueries: ["savedQueries"] as const,
  session: ["session"] as const,
  history: (connectionId: string, term: string) => ["history", connectionId, term] as const,
  historyOf: (connectionId: string) => ["history", connectionId] as const,
  connection: (connectionId: string) => ["connection", connectionId] as const,
  capabilities: (connectionId: string) => ["connection", connectionId, "capabilities"] as const,
  databases: (connectionId: string) => ["connection", connectionId, "databases"] as const,
  tables: (connectionId: string, database: string) =>
    ["connection", connectionId, "tables", database] as const,
  columns: (connectionId: string, object: ObjectRef) =>
    ["connection", connectionId, "columns", object.database, object.schema, object.name] as const,
  structure: (connectionId: string, object: ObjectRef) =>
    ["connection", connectionId, "structure", object.database, object.schema, object.name] as const,
  documents: (connectionId: string, object: ObjectRef, spec: DocumentQuery, page: Page) =>
    [
      "connection",
      connectionId,
      "documents",
      object.database,
      object.schema,
      object.name,
      spec,
      page,
    ] as const,
  search: (connectionId: string, term: string) =>
    ["connection", connectionId, "search", term] as const,
  rowCount: (connectionId: string, object: ObjectRef, query: RowQuery) =>
    [
      "connection",
      connectionId,
      "rowCount",
      object.database,
      object.schema,
      object.name,
      query,
    ] as const,
  rows: (connectionId: string, object: ObjectRef, page: Page, query?: RowQuery) =>
    [
      "connection",
      connectionId,
      "rows",
      object.database,
      object.schema,
      object.name,
      page.offset,
      page.limit,
      query ?? null,
    ] as const,
};
