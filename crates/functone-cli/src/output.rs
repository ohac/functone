use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let _phase = crate::profile::scope_units("wav_write_and_sync", bytes.len() as u64);
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let name = path
        .file_name()
        .ok_or("output path must name a file")?
        .to_string_lossy();
    let mut temp = None::<(PathBuf, std::fs::File)>;
    for _ in 0..32 {
        let id = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
        let candidate = parent.join(format!(".{name}.functone-{}-{id}.tmp", std::process::id()));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => {
                temp = Some((candidate, file));
                break;
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(format!(
                    "cannot create temporary output beside `{}`: {error}",
                    path.display()
                ));
            }
        }
    }
    let (temp_path, mut file) = temp.ok_or("could not allocate a unique temporary output name")?;
    let result = file.write_all(bytes).and_then(|_| file.sync_all());
    drop(file);
    if let Err(error) = result {
        let _ = fs::remove_file(&temp_path);
        return Err(format!(
            "cannot write temporary output for `{}`: {error}",
            path.display()
        ));
    }
    if let Err(error) = fs::rename(&temp_path, path) {
        let _ = fs::remove_file(&temp_path);
        return Err(format!(
            "cannot publish output `{}`: {error}",
            path.display()
        ));
    }
    Ok(())
}

/// Publish a complete file without replacing an existing destination.
/// The temporary file is created beside the destination; a hard link makes
/// publication atomic and fails if another process created the path first.
pub(crate) fn write_atomic_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let _phase = crate::profile::scope_units("artifact_write_and_sync", bytes.len() as u64);
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let name = path
        .file_name()
        .ok_or("output path must name a file")?
        .to_string_lossy();
    let mut temp = None::<(PathBuf, std::fs::File)>;
    for _ in 0..32 {
        let id = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
        let candidate = parent.join(format!(".{name}.functone-{}-{id}.tmp", std::process::id()));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => {
                temp = Some((candidate, file));
                break;
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(format!(
                    "cannot create temporary output beside `{}`: {error}",
                    path.display()
                ));
            }
        }
    }
    let (temp_path, mut file) = temp.ok_or("could not allocate a unique temporary output name")?;
    let result = file.write_all(bytes).and_then(|_| file.sync_all());
    drop(file);
    if let Err(error) = result {
        let _ = fs::remove_file(&temp_path);
        return Err(format!(
            "cannot write temporary output for `{}`: {error}",
            path.display()
        ));
    }
    let publish = fs::hard_link(&temp_path, path);
    let _ = fs::remove_file(&temp_path);
    match publish {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => Err(format!(
            "output `{}` already exists; refusing to overwrite it",
            path.display()
        )),
        Err(error) => Err(format!(
            "cannot publish new output `{}`: {error}",
            path.display()
        )),
    }
}
