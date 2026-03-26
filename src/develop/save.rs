use crate::develop::params::DevelopParams;
use color_eyre::eyre::{Result, eyre};
use std::path::{Path, PathBuf};

/// Supported RAW/DNG extensions for saving.
const SUPPORTED_EXTENSIONS: &[&str] = &[
    "dng", "raw", "cr2", "cr3", "nef", "arw", "orf", "rw2", "raf", "pef", "srw", "x3f",
];

/// Return the sidecar path for a RAW/DNG file.
fn sidecar_path(path: &Path) -> PathBuf {
    path.with_extension("genzo")
}

/// Save DevelopParams to a `.genzo` sidecar file beside `path`.
///
/// The sidecar contains a YAML document with a `genzo:` top-level key so
/// additional namespaces can be added in the future without conflicts.
/// Writing is atomic: a temporary file is written first, then renamed.
pub fn save_params_to_dng(path: &Path, params: &DevelopParams) -> Result<()> {
    validate_path(path)?;

    let yaml_value = serde_yaml::to_value(params)
        .map_err(|e| eyre!("failed to serialize params: {}", e))?;

    let mut mapping = serde_yaml::Mapping::new();
    mapping.insert(
        serde_yaml::Value::String("genzo".to_string()),
        yaml_value,
    );
    let doc = serde_yaml::to_string(&mapping)
        .map_err(|e| eyre!("failed to serialize genzo document: {}", e))?;

    let dest = sidecar_path(path);
    let tmp = dest.with_extension("genzo.tmp");

    std::fs::write(&tmp, doc.as_bytes())
        .map_err(|e| eyre!("failed to write temporary sidecar: {}", e))?;

    std::fs::rename(&tmp, &dest)
        .map_err(|e| {
            // Clean up temp file on rename failure (best-effort).
            let _ = std::fs::remove_file(&tmp);
            eyre!("failed to rename sidecar into place: {}", e)
        })?;

    Ok(())
}

/// Load DevelopParams from the `.genzo` sidecar beside `path`.
/// Returns `Ok(None)` if no sidecar exists yet.
pub fn load_params_from_sidecar(path: &Path) -> Result<Option<DevelopParams>> {
    let src = sidecar_path(path);
    if !src.exists() {
        return Ok(None);
    }

    let content = std::fs::read_to_string(&src)
        .map_err(|e| eyre!("failed to read sidecar {}: {}", src.display(), e))?;

    let root: serde_yaml::Value = serde_yaml::from_str(&content)
        .map_err(|e| eyre!("failed to parse sidecar YAML: {}", e))?;

    let genzo = root
        .get("genzo")
        .ok_or_else(|| eyre!("sidecar missing 'genzo' key"))?;

    let params: DevelopParams = serde_yaml::from_value(genzo.clone())
        .map_err(|e| eyre!("failed to deserialize DevelopParams from sidecar: {}", e))?;

    Ok(Some(params))
}

/// Async wrapper — runs save on a blocking thread to avoid blocking the runtime.
pub async fn save_params_to_dng_async(path: PathBuf, params: DevelopParams) -> Result<()> {
    tokio::task::spawn_blocking(move || save_params_to_dng(&path, &params)).await?
}

fn validate_path(path: &Path) -> Result<()> {
    if !path.exists() {
        return Err(eyre!("file not found: {}", path.display()));
    }

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();

    if !SUPPORTED_EXTENSIONS.contains(&ext.as_str()) {
        return Err(eyre!(
            "unsupported file format '{}'; save is only supported for RAW/DNG files",
            ext
        ));
    }

    // Check write permission by attempting to open the parent directory.
    let parent = path.parent().unwrap_or(Path::new("."));
    let md = std::fs::metadata(parent)
        .map_err(|e| eyre!("cannot access parent directory: {}", e))?;
    if md.permissions().readonly() {
        return Err(eyre!("parent directory is read-only"));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::develop::params::WhiteBalance;
    use std::io::Write;
    use tempfile::NamedTempFile;

    fn make_temp_raw() -> NamedTempFile {
        let mut f = tempfile::Builder::new()
            .suffix(".dng")
            .tempfile()
            .expect("tempfile");
        f.write_all(b"dummy DNG content").unwrap();
        f
    }

    #[test]
    fn round_trip_save_and_load() {
        let raw = make_temp_raw();
        let params = DevelopParams {
            exposure: 0.7,
            highlight_recovery: 3,
            white_balance: WhiteBalance { r: 2.46, g1: 1.0, b: 1.74, g2: 1.0 },
            noise_reduction: 50,
        };

        save_params_to_dng(raw.path(), &params).expect("save");
        let loaded = load_params_from_sidecar(raw.path())
            .expect("load")
            .expect("should have sidecar");

        assert_eq!(params, loaded);
    }

    #[test]
    fn no_sidecar_returns_none() {
        let raw = make_temp_raw();
        let result = load_params_from_sidecar(raw.path()).expect("ok");
        assert!(result.is_none());
    }

    #[test]
    fn unsupported_extension_fails() {
        let f = tempfile::Builder::new()
            .suffix(".jpg")
            .tempfile()
            .unwrap();
        let err = save_params_to_dng(f.path(), &DevelopParams::default());
        assert!(err.is_err());
    }

    #[test]
    fn missing_file_fails() {
        let path = Path::new("/nonexistent/path/file.dng");
        let err = save_params_to_dng(path, &DevelopParams::default());
        assert!(err.is_err());
    }

    #[test]
    fn original_dng_bytes_unchanged_after_save() {
        // Copy the real test DNG so we can test on an actual format-valid file.
        let real_dng = std::path::Path::new("tests/assets/img.dng");
        if !real_dng.exists() {
            return;
        }
        let original = std::fs::read(real_dng).expect("read test DNG");
        let mut tmp = tempfile::Builder::new()
            .suffix(".dng")
            .tempfile()
            .expect("tempfile");
        use std::io::Write;
        tmp.write_all(&original).unwrap();

        let before = std::fs::read(tmp.path()).expect("before bytes");
        save_params_to_dng(tmp.path(), &DevelopParams::default()).expect("save");
        let after = std::fs::read(tmp.path()).expect("after bytes");

        assert_eq!(before, after, "original DNG must not be modified");
    }
}
