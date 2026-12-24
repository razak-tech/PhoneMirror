use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct ToolPaths {
    pub dir: PathBuf,
    pub adb: PathBuf,
    pub scrcpy: PathBuf,
}

fn validate_dir(dir: &Path) -> Option<ToolPaths> {
    let adb = dir.join("adb.exe");
    let scrcpy = dir.join("scrcpy.exe");
    if adb.is_file() && scrcpy.is_file() {
        Some(ToolPaths {
            dir: dir.to_path_buf(),
            adb,
            scrcpy,
        })
    } else {
        None
    }
}

pub fn resolve_tools(resource_dir: Option<&Path>) -> Result<ToolPaths, String> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Some(res) = resource_dir {
        candidates.push(res.join("resources").join("scrcpy"));
        candidates.push(res.join("scrcpy"));
    }

    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            candidates.push(exe_dir.join("resources").join("scrcpy"));
            candidates.push(exe_dir.join("scrcpy"));
        }
    }

    let manifest_scrcpy = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("resources")
        .join("scrcpy");
    candidates.push(manifest_scrcpy);

    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("src-tauri").join("resources").join("scrcpy"));
        candidates.push(cwd.join("resources").join("scrcpy"));
    }

    for dir in &candidates {
        if let Some(paths) = validate_dir(dir) {
            return Ok(paths);
        }
    }

    let searched = candidates
        .iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join("; ");
    Err(format!(
        "Could not locate bundled adb.exe and scrcpy.exe. Searched: {searched}"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_bundled_scrcpy_and_adb() {
        let paths = resolve_tools(None).expect("bundled tools should resolve");
        assert!(paths.adb.is_file(), "adb.exe missing at {:?}", paths.adb);
        assert!(
            paths.scrcpy.is_file(),
            "scrcpy.exe missing at {:?}",
            paths.scrcpy
        );
        assert!(
            paths.dir.ends_with(Path::new("resources").join("scrcpy")),
            "expected bundled resources/scrcpy dir, got {:?}",
            paths.dir
        );
    }
}
