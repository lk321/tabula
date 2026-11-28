import type {
  ConnectionColor,
  ConnectionConfig,
  ConnectionInput,
  Engine,
  SshAuth,
  SshConfig,
  SslFiles,
  SslMode,
} from "@/types/ipc";

export const DEFAULT_PORTS: Record<Engine, number> = {
  mysql: 3306,
  mssql: 1433,
  postgres: 5432,
  sqlite: 0,
  mongo: 27017,
};

export const ENGINE_OPTIONS: { value: Engine; label: string }[] = [
  { value: "mysql", label: "MySQL / MariaDB" },
  { value: "mssql", label: "SQL Server" },
  { value: "postgres", label: "PostgreSQL" },
  { value: "sqlite", label: "SQLite" },
  { value: "mongo", label: "MongoDB" },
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

export const SSH_AUTH_OPTIONS: { value: SshAuth; label: string }[] = [
  { value: "password", label: "Password" },
  { value: "key", label: "Private key file" },
  { value: "agent", label: "SSH agent" },
];

export function isSshAuth(value: string): value is SshAuth {
  return value === "password" || value === "key" || value === "agent";
}

export type MongoMode = "string" | "fields";

export function isMongoMode(value: string): value is MongoMode {
  return value === "string" || value === "fields";
}

export const SSH_NEEDS_FIELDS = "SSH tunnels need the Fields mode (host and port)";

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
  mongoMode: MongoMode;
  connectionString: string;
  authSource: string;
  replicaSet: string;
  directConnection: boolean;
  sslMode: SslMode;
  trustServerCertificate: boolean;
  production: boolean;
  color: ConnectionColor | null;
  sshEnabled: boolean;
  sshHost: string;
  sshPort: string;
  sshUsername: string;
  sshAuth: SshAuth;
  sshKeyPath: string;
  sshSecret: string;
  caPath: string;
  certPath: string;
  keyPath: string;
}

export type FormTextField =
  | "name"
  | "host"
  | "port"
  | "username"
  | "password"
  | "database"
  | "filePath"
  | "connectionString"
  | "authSource"
  | "replicaSet"
  | "sshHost"
  | "sshPort"
  | "sshUsername"
  | "sshKeyPath"
  | "sshSecret"
  | "caPath"
  | "certPath"
  | "keyPath";

export type ConnectionFormAction =
  | { type: "set"; field: FormTextField; value: string }
  | { type: "setColor"; color: ConnectionColor | null }
  | { type: "setSshEnabled"; value: boolean }
  | { type: "setSshAuth"; auth: SshAuth }
  | { type: "setEngine"; engine: Engine }
  | { type: "setMongoMode"; mode: MongoMode }
  | { type: "setDirectConnection"; value: boolean }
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
      mongoMode: "string",
      connectionString: "",
      authSource: "",
      replicaSet: "",
      directConnection: false,
      sslMode: "preferred",
      trustServerCertificate: false,
      production: false,
      color: null,
      sshEnabled: false,
      sshHost: "",
      sshPort: "22",
      sshUsername: "",
      sshAuth: "password",
      sshKeyPath: "",
      sshSecret: "",
      caPath: "",
      certPath: "",
      keyPath: "",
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
    mongoMode: connection.connectionString ? "string" : "fields",
    connectionString: connection.connectionString ?? "",
    authSource: connection.authSource ?? "",
    replicaSet: connection.replicaSet ?? "",
    directConnection: connection.directConnection ?? false,
    sslMode: connection.sslMode,
    trustServerCertificate: connection.trustServerCertificate,
    production: connection.production,
    color: connection.color ?? null,
    sshEnabled: Boolean(connection.ssh),
    sshHost: connection.ssh?.host ?? "",
    sshPort: String(connection.ssh?.port ?? 22),
    sshUsername: connection.ssh?.username ?? "",
    sshAuth: connection.ssh?.auth ?? "password",
    sshKeyPath: connection.ssh?.keyPath ?? "",
    sshSecret: "",
    caPath: connection.ssl?.caPath ?? "",
    certPath: connection.ssl?.certPath ?? "",
    keyPath: connection.ssl?.keyPath ?? "",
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
    case "setMongoMode":
      return { ...state, mongoMode: action.mode };
    case "setDirectConnection":
      return { ...state, directConnection: action.value };
    case "setSslMode":
      return { ...state, sslMode: action.sslMode };
    case "setTrustCertificate":
      return { ...state, trustServerCertificate: action.value };
    case "setProduction":
      return { ...state, production: action.value };
    case "setColor":
      return { ...state, color: action.color };
    case "setSshEnabled":
      return { ...state, sshEnabled: action.value };
    case "setSshAuth":
      return { ...state, sshAuth: action.auth, sshSecret: "" };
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
  if (state.engine === "mongo")
    return validateMongo(state) ?? validateSsh(state) ?? validateSsl(state);
  if (!state.host.trim()) return "Host is required";
  if (!state.username.trim()) return "Username is required";
  const port = Number(state.port);
  if (!Number.isInteger(port) || port < 1 || port > 65535) return "Port must be 1-65535";
  return validateSsh(state) ?? validateSsl(state);
}

function validateMongo(state: ConnectionFormState): string | null {
  if (state.mongoMode === "string") {
    const uri = state.connectionString.trim();
    if (!uri) return "Connection string is required";
    if (!uri.startsWith("mongodb://") && !uri.startsWith("mongodb+srv://"))
      return "Connection string must start with mongodb:// or mongodb+srv://";
    if (state.sshEnabled) return SSH_NEEDS_FIELDS;
    return null;
  }
  if (!state.host.trim()) return "Host is required";
  const port = Number(state.port);
  if (!Number.isInteger(port) || port < 1 || port > 65535) return "Port must be 1-65535";
  return null;
}

function validateSsh(state: ConnectionFormState): string | null {
  if (!state.sshEnabled) return null;
  if (!state.sshHost.trim()) return "SSH host is required";
  if (!state.sshUsername.trim()) return "SSH username is required";
  const port = Number(state.sshPort);
  if (!Number.isInteger(port) || port < 1 || port > 65535) return "SSH port must be 1-65535";
  if (state.sshAuth === "key" && !state.sshKeyPath.trim())
    return "SSH private key file is required";
  return null;
}

function validateSsl(state: ConnectionFormState): string | null {
  if (state.engine === "mongo") return null;
  const hasCert = state.certPath.trim() !== "";
  const hasKey = state.keyPath.trim() !== "";
  return hasCert === hasKey ? null : "Client certificate and key must be set together";
}

function nonEmpty(value: string): string | null {
  const trimmed = value.trim();
  return trimmed === "" ? null : trimmed;
}

export function sshConfigOf(state: ConnectionFormState): SshConfig | null {
  if (!state.sshEnabled) return null;
  return {
    host: state.sshHost.trim(),
    port: Number(state.sshPort),
    username: state.sshUsername.trim(),
    auth: state.sshAuth,
    keyPath: state.sshAuth === "key" ? nonEmpty(state.sshKeyPath) : null,
  };
}

export function sslFilesOf(state: ConnectionFormState): SslFiles | null {
  const certPath = nonEmpty(state.certPath);
  const files = {
    caPath: nonEmpty(state.caPath),
    certPath,
    keyPath: state.engine === "mongo" ? certPath : nonEmpty(state.keyPath),
  };
  return files.caPath === null && files.certPath === null && files.keyPath === null ? null : files;
}

export function sshSecretValue(state: ConnectionFormState, editing: boolean): string | null {
  if (!state.sshEnabled || state.sshAuth === "agent") return null;
  if (editing && state.sshSecret === "") return null;
  return state.sshSecret;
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
      ssh: null,
      ssl: null,
      color: state.color,
      sshSecret: null,
    };
  }
  const database = state.database.trim();
  const mongo = state.engine === "mongo" ? mongoFieldsOf(state) : null;
  return {
    id: connection?.id ?? crypto.randomUUID(),
    name: state.name.trim(),
    engine: state.engine,
    host: mongo?.host ?? state.host.trim(),
    port: mongo?.port ?? Number(state.port),
    username: mongo?.username ?? state.username.trim(),
    ...mongo?.extra,
    database: database === "" ? null : database,
    sslMode: state.sslMode,
    trustServerCertificate: state.trustServerCertificate,
    production: state.production,
    filePath: null,
    password: passwordValue(state, connection !== null),
    ssh: sshConfigOf(state),
    ssl: sslFilesOf(state),
    color: state.color,
    sshSecret: sshSecretValue(state, connection !== null),
  };
}

interface MongoFields {
  host: string;
  port: number;
  username: string;
  extra: Pick<
    ConnectionConfig,
    "connectionString" | "authSource" | "replicaSet" | "directConnection"
  >;
}

function mongoFieldsOf(state: ConnectionFormState): MongoFields {
  if (state.mongoMode === "string") {
    return {
      host: "",
      port: DEFAULT_PORTS.mongo,
      username: "",
      extra: {
        connectionString: state.connectionString.trim(),
        authSource: null,
        replicaSet: null,
        directConnection: false,
      },
    };
  }
  return {
    host: state.host.trim(),
    port: Number(state.port),
    username: state.username.trim(),
    extra: {
      connectionString: null,
      authSource: nonEmpty(state.authSource),
      replicaSet: nonEmpty(state.replicaSet),
      directConnection: state.directConnection,
    },
  };
}

export function engineLabel(engine: Engine): string {
  return ENGINE_OPTIONS.find((option) => option.value === engine)?.label ?? engine;
}
