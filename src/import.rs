//! Import logic: decide which phone files are new and copy them to the PC.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

/// A file as listed on the phone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub size: u32,
    pub time: u32,
}

impl Entry {
    /// Identity of a file: renaming-safe enough for camera output, and a
    /// re-saved or replaced file with the same name gets a new key.
    pub fn key(&self) -> String {
        format!("{}|{}|{}", self.name, self.size, self.time)
    }
}

/// Keys of files already handled for one phone.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct State {
    seen: BTreeSet<String>,
}

impl State {
    pub fn load(path: &Path) -> Result<Option<Self>> {
        match fs::read(path) {
            Ok(bytes) => {
                Ok(Some(serde_json::from_slice(&bytes).with_context(|| {
                    format!("corrupt state file {}", path.display())
                })?))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
        }
    }

    /// Write via a temp file so a crash never leaves a half-written state.
    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.part");
        fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        fs::rename(&tmp, path)?;
        Ok(())
    }

    pub fn mark(&mut self, e: &Entry) {
        self.seen.insert(e.key());
    }

    pub fn contains(&self, e: &Entry) -> bool {
        self.seen.contains(&e.key())
    }
}

/// Files Android is still writing or has trashed start with a dot
/// (`.pending-<ts>-IMG.jpg`, `.trashed-<ts>-IMG.jpg`); never import those.
pub fn is_importable(e: &Entry) -> bool {
    !e.name.starts_with('.')
}

/// New files, oldest first.
pub fn pending(listing: &[Entry], state: &State) -> Vec<Entry> {
    let mut v: Vec<Entry> = listing
        .iter()
        .filter(|e| is_importable(e) && !state.contains(e))
        .cloned()
        .collect();
    v.sort_by(|a, b| a.time.cmp(&b.time).then_with(|| a.name.cmp(&b.name)));
    v
}

/// Importable files not yet present in `dir` with the same name and size,
/// oldest first. Used by "import existing": re-running never duplicates files.
pub fn missing_in(listing: &[Entry], dir: &Path) -> Vec<Entry> {
    let mut v: Vec<Entry> = listing
        .iter()
        .filter(|e| {
            is_importable(e)
                && fs::metadata(dir.join(&e.name)).ok().map(|m| m.len()) != Some(u64::from(e.size))
        })
        .cloned()
        .collect();
    v.sort_by(|a, b| a.time.cmp(&b.time).then_with(|| a.name.cmp(&b.name)));
    v
}

/// Destination path; never overwrites an existing file with different content.
pub fn destination(dir: &Path, e: &Entry) -> PathBuf {
    let first = dir.join(&e.name);
    if !first.exists() {
        return first;
    }
    let p = Path::new(&e.name);
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("file");
    let ext = p.extension().and_then(|s| s.to_str());
    for n in 1.. {
        let name = match ext {
            Some(x) => format!("{stem}_{n}.{x}"),
            None => format!("{stem}_{n}"),
        };
        let c = dir.join(name);
        if !c.exists() {
            return c;
        }
    }
    unreachable!()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(name: &str, size: u32, time: u32) -> Entry {
        Entry {
            name: name.into(),
            size,
            time,
        }
    }

    #[test]
    fn skips_seen_and_dotfiles_and_sorts_oldest_first() {
        let mut st = State::default();
        st.mark(&e("a.jpg", 1, 10));
        let list = [
            e("c.jpg", 3, 30),
            e("a.jpg", 1, 10),
            e(".pending-1-b.jpg", 2, 5),
            e("b.jpg", 2, 20),
        ];
        let got: Vec<_> = pending(&list, &st).into_iter().map(|x| x.name).collect();
        assert_eq!(got, ["b.jpg", "c.jpg"]);
    }

    #[test]
    fn changed_file_with_same_name_is_new() {
        let mut st = State::default();
        st.mark(&e("a.jpg", 1, 10));
        assert_eq!(pending(&[e("a.jpg", 2, 10)], &st).len(), 1);
    }

    #[test]
    fn state_roundtrip_and_missing() {
        let dir = std::env::temp_dir().join(format!("usbsnap-test-state-{}", std::process::id()));
        let path = dir.join("s.json");
        assert!(State::load(&path).unwrap().is_none());
        let mut st = State::default();
        st.mark(&e("a.jpg", 1, 10));
        st.save(&path).unwrap();
        let back = State::load(&path).unwrap().unwrap();
        assert!(back.contains(&e("a.jpg", 1, 10)));
        fs::remove_file(&path).unwrap();
        fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn missing_in_skips_files_already_copied() {
        let dir = std::env::temp_dir().join(format!("usbsnap-test-missing-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("a.jpg"), b"x").unwrap(); // size 1
        fs::write(dir.join("b.jpg"), b"xx").unwrap(); // size 2, phone has 5
        let list = [
            e("a.jpg", 1, 1),
            e("b.jpg", 5, 2),
            e("c.jpg", 3, 3),
            e(".trashed-d.jpg", 1, 4),
        ];
        let got: Vec<_> = missing_in(&list, &dir)
            .into_iter()
            .map(|x| x.name)
            .collect();
        assert_eq!(got, ["b.jpg", "c.jpg"]);
        fs::remove_file(dir.join("a.jpg")).unwrap();
        fs::remove_file(dir.join("b.jpg")).unwrap();
        fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn destination_avoids_overwrite() {
        let dir = std::env::temp_dir().join(format!("usbsnap-test-dest-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("a.jpg"), b"x").unwrap();
        assert_eq!(destination(&dir, &e("a.jpg", 1, 1)), dir.join("a_1.jpg"));
        assert_eq!(destination(&dir, &e("b.jpg", 1, 1)), dir.join("b.jpg"));
        fs::remove_file(dir.join("a.jpg")).unwrap();
        fs::remove_dir(&dir).unwrap();
    }
}
