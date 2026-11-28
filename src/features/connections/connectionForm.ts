import type { ConnectionConfig, ConnectionInput, Engine, SslMode } from "@/types/ipc";

export const DEFAULT_PORTS: Record<Engine, number> = {
  mysql: 3306,
  mssql: 1433,
  postgres: 5432,
  sqlite: 0,
};

export const ENGINE_OPTIONS: { value: Engine; label: string }[] = [
  { value: "mysql", label: "MySQL / MariaDB" },
  { value: "mssql", label: "SQL Server" },
  { value: "postgres", label: "PostgreSQL" },
  { value: "sqlite", label: "SQLite" },
];

export const SSL_OPTIONS: { value: SslMode; label: string }[] = [
  { value: "disabled", label: "Disabled" },
  { value: "preferred", label: "Preferred" },
  { value: "required", label: "Required" },
];

export function isEngine(value: string): value is Engine {
  return ENGINE_OPTIONS.some((option) => option.value === value);
}

export function isSslMode(value: string): value is SslMode {
  return value === "disabled" || value === "preferred" || value === "required";
}

export interface ConnectionFormState {
  name: string;
  engine: Engine;
  host: string;
  port: string;
  username: string;
  password: string;
  clearPassword: boolean;
  database: string;
  filePath: string;
  sslMode: SslMode;
  trustServerCertificate: boolean;
  production: boolean;
}

export type ConnectionFormAction =
  | {
      type: "set";
      field: "name" | "host" | "port" | "username" | "password" | "database" | "filePath";
      value: string;
    }
  | { type: "setEngine"; engine: Engine }
  | { type: "setSslMode"; sslMode: SslMode }
  | { type: "setTrustCertificate"; value: boolean }
  | { type: "setClearPassword"; value: boolean }
  | { type: "setProduction"; value: boolean };

export function initialFormState(connection: ConnectionConfig | null): ConnectionFormState {
  if (!connection) {
    return {
      name: "",
      engine: "mysql",
      host: "localhost",
      port: String(DEFAULT_PORTS.mysql),
      username: "",
      password: "",
      clearPassword: false,
      database: "",
      filePath: "",
      sslMode: "preferred",
      trustServerCertificate: false,
      production: false,
    };
  }
  return {
    name: connection.name,
    engine: connection.engine,
    host: connection.host,
    port: String(connection.port),
    username: connection.username,
    password: "",
    clearPassword: false,
    database: connection.database ?? "",
    filePath: connection.filePath ?? "",
    sslMode: connection.sslMode,
    trustServerCertificate: connection.trustServerCertificate,
    production: connection.production,
  };
}

export function connectionFormReducer(
  state: ConnectionFormState,
  action: ConnectionFormAction,
): ConnectionFormState {
  switch (action.type) {
    case "set":
      return { ...state, [action.field]: action.value };
    case "setEngine": {
      const portIsDefault = state.port === String(DEFAULT_PORTS[state.engine]);
      return {
        ...state,
        engine: action.engine,
        port: portIsDefault ? String(DEFAULT_PORTS[action.engine]) : state.port,
      };
    }
    case "setSslMode":
      return { ...state, sslMode: action.sslMode };
    case "setTrustCertificate":
      return { ...state, trustServerCertificate: action.value };
    case "setProduction":
      return { ...state, production: action.value };
    case "setClearPassword":
      return {
        ...state,
        clearPassword: action.value,
        password: action.value ? "" : state.password,
      };
  }
}

export function validateForm(state: ConnectionFormState): string | null {
  if (!state.name.trim()) return "Name is required";
  if (state.engine === "sqlite") return state.filePath.trim() ? null : "Database file is required";
  if (!state.host.trim()) return "Host is required";
  if (!state.username.trim()) return "Username is required";
  const port = Number(state.port);
  if (!Number.isInteger(port) || port < 1 || port > 65535) return "Port must be 1-65535";
  return null;
}

function passwordValue(state: ConnectionFormState, editing: boolean): string | null {
  if (state.clearPassword) return "";
  if (editing && state.password === "") return null;
  return state.password;
}

export function toConnectionInput(
  state: ConnectionFormState,
  connection: ConnectionConfig | null,
): ConnectionInput {
  if (state.engine === "sqlite") {
    return {
      id: connection?.id ?? crypto.randomUUID(),
      name: state.name.trim(),
      engine: "sqlite",
      host: "",
      port: 0,
      username: "",
      database: null,
      sslMode: "disabled",
      trustServerCertificate: false,
      production: state.production,
      filePath: state.filePath.trim(),
      password: null,
    };
  }
  const database = state.database.trim();
  return {
    id: connection?.id ?? crypto.randomUUID(),
    name: state.name.trim(),
    engine: state.engine,
    host: state.host.trim(),
    port: Number(state.port),
    username: state.username.trim(),
    database: database === "" ? null : database,
    sslMode: state.sslMode,
    trustServerCertificate: state.trustServerCertificate,
    production: state.production,
    filePath: null,
    password: passwordValue(state, connection !== null),
  };
}

export function engineLabel(engine: Engine): string {
  return ENGINE_OPTIONS.find((option) => option.value === engine)?.label ?? engine;
}
