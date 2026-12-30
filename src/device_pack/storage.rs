use super::*;
use serde::Serialize;
use std::{
    io::Read,
    path::{Path, PathBuf},
};

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
struct Slot {
    revision: u32,
    hash: String,
}
#[derive(Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct Index {
    current: Option<Slot>,
    previous: Option<Slot>,
}

pub(super) struct Repository<'a> {
    pub(super) channel: Channel,
    pub(super) dir: PathBuf,
    pub(super) key: &'a str,
    pub(super) app: &'a str,
}

pub(super) fn read_file(path: &Path, limit: usize) -> Result<Vec<u8>, Error> {
    let mut data = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(limit as u64 + 1).read_to_end(&mut data))
        .map_err(|_| Error::Disk)?;
    if data.len() > limit {
        return Err(Error::Invalid);
    }
    Ok(data)
}

impl Repository<'_> {
    fn index_path(&self) -> PathBuf {
        self.dir.join("active.json")
    }
    fn index(&self) -> Result<Index, Error> {
        let path = self.index_path();
        if !path.try_exists().map_err(|_| Error::Disk)? {
            return Ok(Index::default());
        }
        let index: Index =
            serde_json::from_slice(&read_file(&path, 1024)?).map_err(|_| Error::Disk)?;
        let now = index.current.as_ref().ok_or(Error::Disk)?;
        if now.revision <= BASE
            || index
                .previous
                .as_ref()
                .is_some_and(|old| old.revision >= now.revision)
        {
            return Err(Error::Disk);
        }
        Ok(index)
    }
    fn path(&self, slot: &Slot) -> Result<PathBuf, Error> {
        if slot.hash.len() != 64 || !slot.hash.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err(Error::Disk);
        }
        Ok(self.dir.join(format!("{}.json", slot.hash)))
    }
    fn load(&self, slot: &Slot) -> Result<Catalog, Error> {
        let raw = read_file(&self.path(slot)?, verify::LIMIT)?;
        if verify::hash(&raw)? != slot.hash {
            return Err(Error::Invalid);
        }
        let pack = verify::verify_for(&raw, self.key, self.app, self.channel)?;
        if pack.revision != slot.revision {
            return Err(Error::Invalid);
        }
        Ok(pack)
    }
    fn select(&self, index: &Index) -> (Catalog, Option<Slot>) {
        for slot in index.current.iter().chain(&index.previous) {
            if let Ok(mut cat) = self.load(slot) {
                cat.fallback = index
                    .current
                    .as_ref()
                    .is_some_and(|s| s.revision != cat.revision);
                return (cat, Some(slot.clone()));
            }
        }
        (Catalog::builtin(index.current.is_some()), None)
    }
    pub(super) fn startup(&self) -> Catalog {
        self.index()
            .map(|index| self.select(&index).0)
            .unwrap_or_else(|_| Catalog::builtin(true))
    }

    // Never replace an existing model in place. Older scans remain valid after the swap.
    pub(super) fn check(&self, bytes: &[u8], live: &Catalog) -> Result<Option<Catalog>, Error> {
        self.prepare(bytes, live).map(|p| p.map(|(cat, _, _)| cat))
    }

    // Keep one verified disk snapshot for conflict checks and rollback selection.
    // Installation always calls this again while holding the cross-process lock.
    fn prepare(
        &self,
        bytes: &[u8],
        live: &Catalog,
    ) -> Result<Option<(Catalog, Index, Option<Slot>)>, Error> {
        let candidate = verify::verify_for(bytes, self.key, self.app, self.channel)?;
        let index = self.index()?;
        let high = index
            .current
            .as_ref()
            .map_or(BASE, |s| s.revision)
            .max(live.revision);
        if candidate.revision < high {
            return Err(Error::Older);
        }
        if candidate.revision == high {
            if high == BASE {
                return Ok(None);
            }
            let digest = verify::hash(bytes)?;
            if !index.current.as_ref().is_some_and(|s| s.hash == digest) {
                return Err(Error::Conflict);
            }
        }
        let (disk, previous) = self.select(&index);
        if candidate.revision == high
            && !live.fallback
            && live.revision == high
            && disk.revision == high
        {
            return Ok(None);
        }
        if !candidate.rules.extends(&live.rules) || !candidate.rules.extends(&disk.rules) {
            return Err(Error::Conflict);
        }
        Ok(Some((candidate, index, previous)))
    }

    fn lock(&self) -> Result<std::fs::File, Error> {
        use std::os::windows::fs::OpenOptionsExt;
        crate::paths::ensure_dir(&self.dir).map_err(|_| Error::Disk)?;
        // Serialize writers even when two Windows sessions share the profile.
        std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .share_mode(0)
            .open(self.dir.join("install.lock"))
            .map_err(|_| Error::Disk)
    }

    pub(super) fn uninstall_extension(&self) -> Result<(), Error> {
        if self.channel != Channel::BatteryHub { return Err(Error::Invalid); }
        let _lock = self.lock()?;
        // Remove the activation pointer first. Even a crash during cleanup
        // cannot resurrect an older extension on next startup.
        match std::fs::remove_file(self.index_path()) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(Error::Disk),
            _ => {}
        }
        if let Ok(files) = std::fs::read_dir(&self.dir) {
            for file in files.flatten() {
                if file.file_name().to_str().and_then(|s| s.strip_suffix(".json"))
                    .is_some_and(|s| s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit())) {
                    let _ = std::fs::remove_file(file.path());
                }
            }
        }
        Ok(())
    }

    pub(super) fn install(&self, bytes: &[u8], live: &Catalog) -> Result<Catalog, Error> {
        let _lock = self.lock()?;
        let (candidate, index, mut previous) = self.prepare(bytes, live)?.ok_or(Error::Older)?;
        let next = Slot {
            revision: candidate.revision,
            hash: verify::hash(bytes)?,
        };
        // The staged bytes will be independently verified. Do not hold two
        // copies of a large parsed catalog during that readback.
        drop(candidate);
        if previous
            .as_ref()
            .is_some_and(|s| s.revision == next.revision)
        {
            previous = index.previous.clone();
        }
        let path = self.path(&next)?;
        crate::paths::write_atomic(&path, bytes).map_err(|_| Error::Disk)?;
        // Read back the staged file before committing the pointer. A crash before
        // the pointer swap leaves the old generation active.
        let installed = self.load(&next)?;
        let updated = Index {
            current: Some(next),
            previous,
        };
        let encoded = serde_json::to_vec(&updated).map_err(|_| Error::Disk)?;
        crate::paths::write_atomic(&self.index_path(), &encoded).map_err(|_| Error::Disk)?;
        for slot in index.current.iter().chain(&index.previous) {
            if !updated
                .current
                .iter()
                .chain(&updated.previous)
                .any(|s| s.hash == slot.hash)
            {
                if let Ok(old) = self.path(slot) {
                    let _ = std::fs::remove_file(old);
                }
            }
        }
        Ok(installed)
    }
}
