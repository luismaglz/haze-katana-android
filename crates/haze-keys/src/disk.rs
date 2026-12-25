//! Small JSON files: never half written, a damaged one is kept.

use serde::{de::DeserializeOwned, Serialize};
use std::path::Path;

/// A damaged file is kept beside the new one, not overwritten.
pub fn load<T: DeserializeOwned + Default>(path: &Path) -> T {
    match std::fs::read(path) {
        Ok(b) => serde_json::from_slice(&b).unwrap_or_else(|e| {
            eprintln!("{}: {e}", path.display());
            let _ = std::fs::rename(path, path.with_extension("json.bad"));
            T::default()
        }),
        Err(_) => T::default(),
    }
}

pub fn save<T: Serialize>(path: Option<&Path>, value: &T) {
    let Some(path) = path else { return };
    let write = || -> std::io::Result<()> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(value)?)?;
        std::fs::rename(tmp, path)
    };
    if let Err(e) = write() {
        eprintln!("{}: {e}", path.display());
    }
}
