// SPDX-License-Identifier: GPL-3.0-only
//! Where DateCtrl keeps its own things (never events: those are Evolution Data Server's). Private
//! state in ~/.local/share/datectrl (the app lock's state, waiting snoozes), settings in
//! ~/.config/datectrl.

use std::path::{Path, PathBuf};

fn ensure(p: PathBuf) -> PathBuf {
    let _ = std::fs::create_dir_all(&p);
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o700));
    p
}

/// Private app storage. DATECTRL_DATA points it elsewhere (tests and checks on a device).
pub fn files_dir() -> PathBuf {
    if let Ok(d) = crate::test_env("DATECTRL_DATA") {
        return ensure(PathBuf::from(d));
    }
    ensure(gtk::glib::user_data_dir().join("datectrl"))
}

pub fn config_dir() -> PathBuf {
    if let Ok(d) = crate::test_env("DATECTRL_DATA") {
        return ensure(PathBuf::from(d).join("config"));
    }
    ensure(gtk::glib::user_config_dir().join("datectrl"))
}

/// Writes through a temporary file, sync and a rename, so a crash never leaves half a file.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let tmp = path.with_file_name(format!("{}.tmp", path.file_name().and_then(|n| n.to_str()).unwrap_or("file")));
    {
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, path)?;
    if let Some(d) = path.parent() {
        if let Ok(f) = std::fs::File::open(d) {
            let _ = f.sync_all();
        }
    }
    Ok(())
}

