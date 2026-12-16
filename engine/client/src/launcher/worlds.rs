use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use engine_store::WorldStore;

pub(crate) struct WorldEntry {
    pub(super) path: PathBuf,
    pub(crate) name: String,
    modified: Option<SystemTime>,
}

impl WorldEntry {
    fn read(path: PathBuf) -> Self {
        let name = WorldStore::display_name(&path)
            .ok()
            .flatten()
            .unwrap_or_else(|| fallback_name(&path));
        let modified = path.metadata().and_then(|meta| meta.modified()).ok();
        Self {
            path,
            name,
            modified,
        }
    }

    pub(crate) fn last_saved(&self) -> String {
        let Some(age) = self.modified.and_then(|at| at.elapsed().ok()) else {
            return "暂无保存时间".into();
        };
        let minutes = age.as_secs() / 60;
        match minutes {
            0 => "刚刚保存".into(),
            1..60 => format!("{minutes} 分钟前保存"),
            60..1440 => format!("{} 小时前保存", minutes / 60),
            _ => format!("{} 天前保存", minutes / 1440),
        }
    }
}

fn fallback_name(path: &Path) -> String {
    let file = path.file_stem().unwrap_or_default().to_string_lossy();
    if let Some(id) = file
        .strip_prefix("stone-age-")
        .and_then(|rest| rest.split_once('-'))
        .and_then(|(time, _)| time.parse::<u64>().ok())
    {
        return format!("生存世界 {:04}", id % 10000);
    }
    file.into_owned()
}

pub(super) fn scan(root: &Path, developer: bool) -> std::io::Result<Vec<WorldEntry>> {
    let default = root.join("survival-p2.sqlite3");
    let mut paths = match root.read_dir() {
        Ok(entries) => entries
            .filter_map(Result::ok)
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
            .map(|entry| entry.path())
            .filter(|path| {
                path.extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("sqlite3"))
            })
            .filter(|path| !developer || path != &default)
            .map(WorldEntry::read)
            .collect::<Vec<_>>(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(error) => return Err(error),
    };
    if developer {
        paths.sort_by(|a, b| a.path.cmp(&b.path));
        paths.insert(0, WorldEntry::read(default));
    } else {
        paths.sort_by(|a, b| {
            b.modified
                .cmp(&a.modified)
                .then_with(|| a.path.cmp(&b.path))
        });
    }
    Ok(paths)
}

pub(super) fn stamp() -> Duration {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
}

fn sidecars(path: &Path) -> impl Iterator<Item = PathBuf> + '_ {
    ["-wal", "-shm", "-journal"].into_iter().map(|suffix| {
        let mut name: OsString = path.as_os_str().into();
        name.push(suffix);
        PathBuf::from(name)
    })
}

pub(super) fn remove_world(path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    if !fs::symlink_metadata(path)?.is_file() {
        return Err("a world must be a regular file".into());
    }
    for sidecar in sidecars(path) {
        if sidecar.try_exists()? {
            WorldStore::prepare_delete(path)?;
            break;
        }
    }
    for sidecar in sidecars(path) {
        if sidecar.try_exists()? {
            return Err("SQLite sidecars are still in use".into());
        }
    }
    fs::remove_file(path)?;
    Ok(())
}
