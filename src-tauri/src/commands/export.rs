use std::fs;
use std::path::{Path, PathBuf};

use tauri::AppHandle;
use tauri_plugin_dialog::DialogExt;

use crate::error::{AppError, AppResult};

const EXTENSIONS: [&str; 3] = ["csv", "json", "sql"];
const FALLBACK_NAME: &str = "export";

fn validate_extension(extension: &str) -> AppResult<&'static str> {
    EXTENSIONS
        .iter()
        .copied()
        .find(|known| *known == extension)
        .ok_or_else(|| AppError::storage(format!("Unsupported export format: {extension}")))
}

fn sanitize_file_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '/' | '\\'))
        .collect::<String>()
        .replace("..", "");
    let trimmed = cleaned.trim().trim_matches('.').trim();
    if trimmed.is_empty() {
        FALLBACK_NAME.to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn write_export(path: Option<PathBuf>, contents: &str) -> AppResult<Option<String>> {
    let Some(path) = path else {
        return Ok(None);
    };
    let tmp = tmp_path(&path)?;
    fs::write(&tmp, contents).map_err(AppError::storage)?;
    if let Err(err) = fs::rename(&tmp, &path) {
        let _ = fs::remove_file(&tmp);
        return Err(AppError::storage(err));
    }
    Ok(Some(path.to_string_lossy().into_owned()))
}

fn tmp_path(path: &Path) -> AppResult<PathBuf> {
    let name = path
        .file_name()
        .ok_or_else(|| AppError::storage("Invalid export path"))?
        .to_string_lossy();
    Ok(path.with_file_name(format!(".{name}.tmp")))
}

#[tauri::command]
pub async fn save_export(
    app: AppHandle,
    suggested_name: String,
    extension: String,
    contents: String,
) -> AppResult<Option<String>> {
    let extension = validate_extension(&extension)?;
    let file_name = format!("{}.{extension}", sanitize_file_name(&suggested_name));
    let chosen = tauri::async_runtime::spawn_blocking(move || {
        app.dialog()
            .file()
            .set_file_name(file_name)
            .add_filter(extension.to_uppercase(), &[extension])
            .blocking_save_file()
    })
    .await
    .map_err(AppError::storage)?;
    let path = match chosen {
        Some(file) => Some(file.into_path().map_err(AppError::storage)?),
        None => None,
    };
    tauri::async_runtime::spawn_blocking(move || write_export(path, &contents))
        .await
        .map_err(AppError::storage)?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_known_extensions_only() {
        assert_eq!(validate_extension("csv").unwrap(), "csv");
        assert_eq!(validate_extension("json").unwrap(), "json");
        assert_eq!(validate_extension("sql").unwrap(), "sql");
        assert!(validate_extension("exe").is_err());
        assert!(validate_extension("CSV").is_err());
        assert!(validate_extension("").is_err());
    }

    #[test]
    fn sanitizes_file_names() {
        assert_eq!(sanitize_file_name("orders"), "orders");
        assert_eq!(sanitize_file_name("../../etc/passwd"), "etcpasswd");
        assert_eq!(sanitize_file_name("a\\b/c"), "abc");
        assert_eq!(sanitize_file_name("..\u{0}"), "export");
        assert_eq!(sanitize_file_name("na\nme\t"), "name");
        assert_eq!(sanitize_file_name("   "), "export");
        assert_eq!(sanitize_file_name(""), "export");
        assert_eq!(sanitize_file_name("dbo.orders"), "dbo.orders");
    }

    #[test]
    fn writes_through_tmp_and_renames() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("out.csv");
        let result = write_export(Some(target.clone()), "a,b\r\n").unwrap();
        assert_eq!(result, Some(target.to_string_lossy().into_owned()));
        assert_eq!(fs::read_to_string(&target).unwrap(), "a,b\r\n");
        let leftovers: Vec<_> = fs::read_dir(dir.path()).unwrap().collect();
        assert_eq!(leftovers.len(), 1);
    }

    #[test]
    fn overwrites_existing_file() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("out.json");
        fs::write(&target, "old").unwrap();
        write_export(Some(target.clone()), "new").unwrap();
        assert_eq!(fs::read_to_string(&target).unwrap(), "new");
    }

    #[test]
    fn cancelled_dialog_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(write_export(None, "data").unwrap(), None);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn failed_write_reports_error() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("missing").join("out.csv");
        assert!(write_export(Some(target), "x").is_err());
    }
}
