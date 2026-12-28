//! The GUI and the separate stdio executable share only this per-user opt-in.
//! No permission is inferred from a client configuration or imported settings.
use std::{
    io::Read,
    path::{Path, PathBuf},
};

const GRANT: &[u8] = b"inspect_hid:v1\n";

fn path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .map(|path| path.join("rog-mouse-ctl").join("mcp-access.txt"))
}

fn granted(path: &Path) -> bool {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(GRANT.len() as u64 + 1).read_to_end(&mut bytes))
        .is_ok()
        && bytes == GRANT
}

pub(crate) fn enabled() -> bool {
    path().is_some_and(|p| granted(&p))
}

pub(crate) fn set(enabled: bool) -> Result<(), String> {
    let path = path().ok_or("LOCALAPPDATA unavailable")?;
    crate::paths::write_atomic(&path, if enabled { GRANT } else { b"off\n" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_explicit_current_grant_allows_inspection() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let file = std::env::temp_dir().join(format!("xb-mcp-{}-{stamp}.txt", std::process::id()));
        assert!(!granted(&file));
        for value in [
            b"".as_slice(),
            b"true",
            b"inspect_hid:v2\n",
            b"inspect_hid:v1\nextra",
            GRANT,
            b"off\n",
        ] {
            crate::paths::write_atomic(&file, value).unwrap();
            assert_eq!(granted(&file), value == GRANT);
        }
        std::fs::remove_file(file).unwrap();
    }
}
