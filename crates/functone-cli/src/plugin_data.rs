//! Secure, bounded reads for explicitly authorized Plugin static-data files.

use std::path::{Component, Path};

#[cfg(unix)]
use std::{fs::File, io::Read};

pub(crate) fn validate_relative_data_path(path: &str) -> Result<(), String> {
    if path.is_empty() || path.len() > 4096 || path.contains('\\') || path.contains('\0') {
        return Err(
            "data file path must be a nonempty portable relative path under 4096 bytes".into(),
        );
    }
    let parsed = Path::new(path);
    if parsed.is_absolute()
        || parsed
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
        || path
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == ".." || part.contains(':'))
    {
        return Err("data file path must contain only normal relative path components".into());
    }
    Ok(())
}

/// Opens each path component relative to an already-authorized directory
/// descriptor. No path component is followed through a symlink. The final
/// descriptor is checked for a regular file before any bytes are read.
#[cfg(unix)]
pub(crate) fn read_bounded_regular_file(
    root: &Path,
    relative: &str,
    max_bytes: usize,
) -> Result<Vec<u8>, String> {
    use rustix::fs::{AtFlags, FileType, Mode, OFlags, open, openat, statat};
    use std::os::fd::AsFd;

    validate_relative_data_path(relative)?;
    let root_fd = open(
        root,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|error| format!("cannot open authorized data root: {error}"))?;
    let components = relative.split('/').collect::<Vec<_>>();
    let mut directory = root_fd;
    for component in &components[..components.len() - 1] {
        directory = openat(
            directory.as_fd(),
            *component,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .map_err(|error| {
            format!("cannot open data path component without following links: {error}")
        })?;
    }
    let leaf = components[components.len() - 1];
    let candidate = statat(directory.as_fd(), leaf, AtFlags::SYMLINK_NOFOLLOW)
        .map_err(|error| format!("cannot inspect data file without following links: {error}"))?;
    if FileType::from_raw_mode(candidate.st_mode) != FileType::RegularFile {
        return Err("data source is not a regular file".into());
    }
    let candidate_length =
        u64::try_from(candidate.st_size).map_err(|_| "data file reported an invalid size")?;
    let max_bytes_u64 = u64::try_from(max_bytes).map_err(|_| "data file limit overflow")?;
    if candidate_length > max_bytes_u64 {
        return Err(format!("data file exceeds its {max_bytes} byte limit"));
    }
    let fd = openat(
        directory.as_fd(),
        leaf,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|error| format!("cannot open data file without following links: {error}"))?;
    let file = File::from(fd);
    let before = file
        .metadata()
        .map_err(|error| format!("cannot inspect opened data file: {error}"))?;
    if !before.is_file() {
        return Err("data source is not a regular file".into());
    }
    use std::os::unix::fs::MetadataExt;
    if before.dev() != candidate.st_dev || before.ino() != candidate.st_ino {
        return Err("data file changed between authorization and open".into());
    }
    let length = usize::try_from(before.len()).map_err(|_| "data file size overflow")?;
    if length > max_bytes {
        return Err(format!("data file exceeds its {max_bytes} byte limit"));
    }
    let mut bytes = Vec::with_capacity(length);
    file.try_clone()
        .map_err(|error| format!("cannot duplicate opened data file handle: {error}"))?
        .take(
            u64::try_from(max_bytes)
                .map_err(|_| "data file limit overflow")?
                .checked_add(1)
                .ok_or("data file read limit overflow")?,
        )
        .read_to_end(&mut bytes)
        .map_err(|error| format!("cannot read opened data file: {error}"))?;
    let after = file
        .metadata()
        .map_err(|error| format!("cannot recheck opened data file: {error}"))?;
    if bytes.len() > max_bytes {
        return Err(format!(
            "data file grew beyond its {max_bytes} byte limit while being read"
        ));
    }
    if before.len() != after.len()
        || before.modified().ok() != after.modified().ok()
        || before.ctime() != after.ctime()
        || before.ctime_nsec() != after.ctime_nsec()
    {
        return Err("data file changed while it was being resolved".into());
    }
    if bytes.len() as u64 != after.len() {
        return Err("data file length changed while it was being resolved".into());
    }
    Ok(bytes)
}

#[cfg(not(unix))]
pub(crate) fn read_bounded_regular_file(
    _root: &Path,
    _relative: &str,
    _max_bytes: usize,
) -> Result<Vec<u8>, String> {
    Err("secure Plugin data file resolution is currently supported only on Unix".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        sync::atomic::{AtomicU64, Ordering},
    };

    static NEXT: AtomicU64 = AtomicU64::new(0);

    fn root() -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "functone-plugin-data-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ))
    }

    #[test]
    fn relative_paths_reject_traversal_roots_and_ambiguous_components() {
        for path in [
            "",
            "/tmp/a",
            "../a",
            "a/../b",
            "a//b",
            "a/./b",
            "a\\b",
            "C:/outside",
            "https://host/file",
        ] {
            assert!(
                validate_relative_data_path(path).is_err(),
                "accepted {path:?}"
            );
        }
        assert!(validate_relative_data_path("patches/fm.bin").is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn opens_only_bounded_regular_files_without_following_any_link() {
        use rustix::fs::{Mode, OFlags, mkfifoat, open};
        use std::os::fd::AsFd;
        use std::os::unix::fs::symlink;

        let root = root();
        fs::create_dir_all(root.join("nested")).unwrap();
        fs::write(root.join("nested/patch.bin"), b"patch").unwrap();
        assert_eq!(
            read_bounded_regular_file(&root, "nested/patch.bin", 5).unwrap(),
            b"patch"
        );
        assert!(read_bounded_regular_file(&root, "nested/patch.bin", 4).is_err());
        fs::write(root.join("outside"), b"outside").unwrap();
        symlink(root.join("outside"), root.join("link")).unwrap();
        assert!(read_bounded_regular_file(&root, "link", 100).is_err());
        symlink(root.join("nested"), root.join("dir-link")).unwrap();
        assert!(read_bounded_regular_file(&root, "dir-link/patch.bin", 100).is_err());
        assert!(read_bounded_regular_file(&root, "nested", 100).is_err());
        let root_fd = open(
            &root,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW,
            Mode::empty(),
        )
        .unwrap();
        mkfifoat(root_fd.as_fd(), "pipe", Mode::RUSR | Mode::WUSR).unwrap();
        assert!(read_bounded_regular_file(&root, "pipe", 100).is_err());
        let socket = std::os::unix::net::UnixListener::bind(root.join("socket")).unwrap();
        assert!(read_bounded_regular_file(&root, "socket", 100).is_err());
        drop(socket);
        fs::remove_dir_all(root).unwrap();
    }
}
