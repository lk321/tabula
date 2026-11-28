<p align="center">
  <img src="src-tauri/icons/128x128@2x.png" width="128" height="128" alt="Tabula icon" />
</p>

<h1 align="center">Tabula</h1>

<p align="center">
  A fast, keyboard-first desktop database client for MySQL, MariaDB, SQL Server, PostgreSQL, SQLite and MongoDB.<br />
  Built with Tauri 2, Rust and React.
</p>

---

## Features

**Connections**

- MySQL / MariaDB, Microsoft SQL Server, PostgreSQL, SQLite (open or create a file) and MongoDB (connection string or fields).
- Passwords and SSH secrets stored in the OS keychain, never in plain files.
- SSH tunnels (password, private key or ssh-agent) with trust-on-first-use host keys: the first fingerprint must be confirmed, a changed key is blocked.
- Client SSL certificates (CA, client certificate and key).
- Production flag (every write asks for confirmation) and a colour per connection.

**Explorer**

- Sidebar tree: connections → databases → tables, views, routines → columns, with instant filtering.
- Global search palette (`⌘P`) across connections, databases, objects, saved queries and history.
- Table structure tab: columns, indexes, foreign keys (click to navigate) and DDL.

**Query editor**

- CodeMirror editor with schema-aware autocomplete (tables after `FROM`/`JOIN`, columns by alias), uppercase keywords on completion.
- Run the statement under the cursor (`⌘↵`), run all (`⌘⇧↵`) and stop a running query (`⌘.`), cancelled on the server.
- Safety guards: `DELETE`/`UPDATE` without `WHERE`, `DROP`, `TRUNCATE`, `ALTER` and (on production connections) any write ask for confirmation before running.
- Manual transactions per tab (Auto / Manual) with Commit and Rollback.
- MongoDB tabs speak mongosh syntax: `db.users.find({ age: { $gt: 30 } }).sort({ name: 1 })`, `aggregate`, inserts, updates, deletes, indexes and `runCommand`, with their own guards.
- Saved queries per connection (`⌘S`), persistent query history (`⌘Y`) and session restore on restart.

**Data**

- Virtualized grid for large results, `NULL` display, cell copy and a JSON view for documents.
- Edit table data in place: change cells, add, duplicate or delete rows, review the exact SQL and apply everything in one transaction (all or nothing). Tables need a primary key; MongoDB documents are edited as JSON without changing the types of untouched fields.
- Table data views with a filter builder or a raw `WHERE`, header sort, paging and on-demand row counts; MongoDB collections have a filter / projection / sort bar with completion.
- Export results to CSV, JSON or SQL `INSERT` statements (file or clipboard).

**App**

- Command palette (`⌘⇧P`) and native macOS menu; every action has a command.
- Liquid Glass app icon on macOS 26+, automatic updates when configured.

## Keyboard shortcuts

| Action                                 | macOS         | Windows / Linux                   |
| -------------------------------------- | ------------- | --------------------------------- |
| New query                              | `⌘T`          | `Ctrl+T`                          |
| Close tab                              | `⌘W`          | `Ctrl+W`                          |
| Go to tab 1–9                          | `⌘1`…`⌘9`     | `Ctrl+1`…`Ctrl+9`                 |
| Next / previous tab                    | `⌃⇥` / `⌃⇧⇥`  | `Ctrl+Tab` / `Ctrl+Shift+Tab`     |
| Command palette                        | `⌘⇧P`         | `Ctrl+Shift+P`                    |
| Search objects                         | `⌘P` / `⌘K`   | `Ctrl+P` / `Ctrl+K`               |
| Run statement / run all                | `⌘↵` / `⌘⇧↵`  | `Ctrl+Enter` / `Ctrl+Shift+Enter` |
| Stop query                             | `⌘.`          | `Ctrl+.`                          |
| Save query / save as                   | `⌘S` / `⌘⇧S`  | `Ctrl+S` / `Ctrl+Shift+S`         |
| Query history                          | `⌘Y`          | `Ctrl+Y`                          |
| Commit / rollback (manual transaction) | `⌘⇧C` / `⌘⇧R` | `Ctrl+Shift+C` / `Ctrl+Shift+R`   |
| Toggle sidebar                         | `⌘B`          | `Ctrl+B`                          |
| New connection                         | `⌘N`          | `Ctrl+N`                          |

## Install

Download the installer for your platform from the [Releases](https://github.com/lk321/tabula/releases) page:

- **macOS**: `.dmg` (Apple Silicon or Intel)
- **Windows**: `.msi` or `-setup.exe`
- **Linux**: `.deb` or `.AppImage`

Builds that are not signed will show an operating-system warning on first launch (on macOS: right-click the app → Open).

## Build from source

### Requirements

- [Node.js](https://nodejs.org/) 20 or newer
- [Rust](https://rustup.rs/) 1.89 or newer
- Platform prerequisites for Tauri 2: [tauri.app/start/prerequisites](https://tauri.app/start/prerequisites/)
  - macOS: Xcode (the Liquid Glass icon is compiled with `actool`)
  - Linux: `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev patchelf libdbus-1-dev libssl-dev build-essential pkg-config`

### Run in development

```bash
npm install
npm run tauri dev
```

### Build installers

```bash
npm run tauri build
```

Installers are written to `src-tauri/target/release/bundle/`.

### Checks and tests

```bash
npm run check                    # typecheck, ESLint, Prettier, Vitest, Clippy
cd src-tauri && cargo test --lib # Rust unit tests
cargo test --test sqlite         # SQLite integration tests (no server needed)
```

Integration tests for the other engines run against the containers in `docker-compose.yml` and are skipped unless their URL is set:

```bash
docker compose up -d mysql mssql postgres mongo
cd src-tauri
TABULA_MYSQL_URL=mysql://root:tabula@127.0.0.1:3307/tabula_test cargo test --test mysql
TABULA_MSSQL_URL='server=tcp:127.0.0.1,1433;user=sa;password=Tabula_Str0ng!;TrustServerCertificate=true' cargo test --test mssql
TABULA_PG_URL=postgres://postgres:tabula@127.0.0.1:5434/tabula_test cargo test --test postgres
TABULA_MONGO_URL='mongodb://root:tabula@127.0.0.1:27018/?authSource=admin' cargo test --test mongo
```

SSH tunnel tests use the `openssh` service: `TABULA_SSH_TEST=1` plus the URLs above, `cargo test --test ssh`.

### App icon

The macOS icon is an Icon Composer document (`src-tauri/icons/Tabula.icon`). After editing it, regenerate the compiled catalog with:

```bash
npm run icon:compile
```

## Releasing

Pushing a tag `v*` runs the release workflow, which builds macOS (Apple Silicon and Intel), Windows and Linux installers into a draft GitHub release. Signing, notarization and auto-updates turn on when their secrets are configured. See [docs/releasing.md](docs/releasing.md).

## Architecture

```
src/                 React + TypeScript frontend (Vite, Tailwind, shadcn/ui, CodeMirror, TanStack)
  features/          one folder per feature: explorer, sql-editor, data-view, result-grid, ...
src-tauri/src/
  db/driver.rs       DatabaseDriver trait: the only contract the commands use
  db/{mysql,mssql,postgres,sqlite,mongo}/   one adapter per engine
  guard.rs           statement analysis for the safety guards
  ssh/               SSH tunnels and known hosts
  commands/          Tauri commands exposed to the frontend
```

The frontend never branches on the database engine for the grid or the tree: every engine returns the same result and metadata structures, and engine-specific behaviour is described by a capabilities object.
