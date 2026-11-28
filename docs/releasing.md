# Releasing Tabula

Releases are built by GitHub Actions (`.github/workflows/release.yml`) when a tag that starts with `v` is pushed. The workflow builds:

| Platform                                     | Artifacts                 |
| -------------------------------------------- | ------------------------- |
| macOS Apple Silicon (`aarch64-apple-darwin`) | `.app`, `.dmg`            |
| macOS Intel (`x86_64-apple-darwin`)          | `.app`, `.dmg`            |
| Windows x64                                  | `.msi`, NSIS `-setup.exe` |
| Linux x64                                    | `.deb`, `.AppImage`       |

Everything is uploaded to a **draft** release. Review it on GitHub and publish it when it is ready.

## Cutting a release

1. Bump the version in `package.json`, `src-tauri/tauri.conf.json` and `src-tauri/Cargo.toml` (they must match).
2. Commit, then tag and push:

   ```bash
   git tag v0.2.0
   git push origin main v0.2.0
   ```

3. Wait for the workflow, open the draft release, check the artifacts and publish it.

Without any secrets the workflow still succeeds and produces unsigned installers.

## Optional secrets

Add them in **GitHub → Settings → Secrets and variables → Actions**. Each feature turns on only when all of its secrets exist.

### macOS signing and notarization

Requires a paid Apple Developer account and a **Developer ID Application** certificate (an "Apple Development" certificate cannot be used outside the App Store).

| Secret                       | Value                                                                                                                         |
| ---------------------------- | ----------------------------------------------------------------------------------------------------------------------------- |
| `APPLE_CERTIFICATE`          | The Developer ID Application certificate exported from Keychain Access as `.p12`, encoded with `base64 -i cert.p12 \| pbcopy` |
| `APPLE_CERTIFICATE_PASSWORD` | The password used when exporting the `.p12`                                                                                   |
| `APPLE_SIGNING_IDENTITY`     | e.g. `Developer ID Application: Your Name (TEAMID)` (`security find-identity -v -p codesigning`)                              |
| `APPLE_ID`                   | The Apple ID email used for notarization                                                                                      |
| `APPLE_PASSWORD`             | An app-specific password from [appleid.apple.com](https://appleid.apple.com)                                                  |
| `APPLE_TEAM_ID`              | The 10-character team ID from the Apple Developer portal                                                                      |

### Automatic updates

The app checks `https://github.com/lk321/tabula/releases/latest/download/latest.json` on startup and from **Check for Updates…**. Updates are signed with a key pair that you generate once:

```bash
npx tauri signer generate -w ~/.tauri/tabula.key
```

| Secret                               | Value                                                       |
| ------------------------------------ | ----------------------------------------------------------- |
| `TAURI_SIGNING_PRIVATE_KEY`          | Contents of `~/.tauri/tabula.key`                           |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | The password chosen when generating the key (empty if none) |
| `TAURI_UPDATER_PUBKEY`               | Contents of `~/.tauri/tabula.key.pub`                       |

Keep the private key safe: losing it means existing installs can no longer verify new updates. Builds without the public key ship with updates disabled, and **Check for Updates…** says so.

## Continuous integration

`.github/workflows/ci.yml` runs on every push to `main` and on pull requests (Ubuntu and macOS): `npm run check`, Rust unit tests and the SQLite integration tests. It needs no secrets.
