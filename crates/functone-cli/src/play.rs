use std::{
    env,
    ffi::OsString,
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};

static ENTRY_SEQUENCE: AtomicU64 = AtomicU64::new(0);
const ENTRY_MARKER: &str = ".functone-play-entry-v1";
const ENTRY_MARKER_CONTENT: &[u8] = b"functone-play-cache-entry-v1\n";
const RENDER_LOCK: &str = ".functone-render-in-progress";

struct PlaybackEntry {
    directory: PathBuf,
    wav: PathBuf,
    render_lock: PathBuf,
    persisted: bool,
}

impl PlaybackEntry {
    fn create(cache_root: &Path) -> Result<Self, String> {
        fs::create_dir_all(cache_root).map_err(|error| {
            format!(
                "cannot create playback cache directory `{}`: {error}",
                cache_root.display()
            )
        })?;
        for _ in 0..128 {
            let sequence = ENTRY_SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let directory = cache_root.join(format!("session-{}-{sequence}", std::process::id()));
            match fs::create_dir(&directory) {
                Ok(()) => {
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        if let Err(error) =
                            fs::set_permissions(&directory, fs::Permissions::from_mode(0o700))
                        {
                            let _ = fs::remove_dir(&directory);
                            return Err(format!(
                                "cannot secure playback cache entry `{}`: {error}",
                                directory.display()
                            ));
                        }
                    }
                    let render_lock = directory.join(RENDER_LOCK);
                    if let Err(error) = OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(&render_lock)
                    {
                        let _ = fs::remove_dir(&directory);
                        return Err(format!("cannot mark active playback render: {error}"));
                    }
                    let marker = directory.join(ENTRY_MARKER);
                    let marker_result = OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(&marker)
                        .and_then(|mut file| file.write_all(ENTRY_MARKER_CONTENT));
                    if let Err(error) = marker_result {
                        let _ = fs::remove_file(&marker);
                        let _ = fs::remove_file(&render_lock);
                        let _ = fs::remove_dir(&directory);
                        return Err(format!("cannot mark playback cache entry: {error}"));
                    }
                    return Ok(Self {
                        wav: directory.join("render.wav"),
                        directory,
                        render_lock,
                        persisted: false,
                    });
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => {
                    return Err(format!(
                        "cannot create unique playback cache entry in `{}`: {error}",
                        cache_root.display()
                    ));
                }
            }
        }
        Err("could not allocate a unique playback cache entry after 128 attempts".into())
    }

    fn keep(&mut self) -> Result<(), String> {
        fs::remove_file(&self.render_lock)
            .map_err(|error| format!("cannot finalize playback cache entry: {error}"))?;
        self.persisted = true;
        Ok(())
    }
}

impl Drop for PlaybackEntry {
    fn drop(&mut self) {
        if self.persisted {
            return;
        }
        let _ = fs::remove_file(&self.wav);
        let _ = fs::remove_file(&self.render_lock);
        let _ = fs::remove_file(self.directory.join(ENTRY_MARKER));
        let _ = fs::remove_dir(&self.directory);
    }
}

fn default_cache_dir() -> Result<PathBuf, String> {
    #[cfg(target_os = "linux")]
    {
        if let Some(xdg) = env::var_os("XDG_CACHE_HOME") {
            let path = PathBuf::from(xdg);
            if path.is_absolute() {
                return Ok(path.join("functone").join("play"));
            }
            return Err("XDG_CACHE_HOME must be an absolute path for playback cache".into());
        }
        let home = env::var_os("HOME").ok_or("HOME is not set; pass --play-cache-dir DIR")?;
        return Ok(PathBuf::from(home).join(".cache/functone/play"));
    }
    #[cfg(target_os = "macos")]
    {
        let home = env::var_os("HOME").ok_or("HOME is not set; pass --play-cache-dir DIR")?;
        return Ok(PathBuf::from(home).join("Library/Caches/functone/play"));
    }
    #[cfg(target_os = "windows")]
    {
        let local = env::var_os("LOCALAPPDATA")
            .ok_or("LOCALAPPDATA is not set; pass --play-cache-dir DIR")?;
        return Ok(PathBuf::from(local).join("functone").join("play"));
    }
    #[allow(unreachable_code)]
    Err("no default user cache directory for this OS; pass --play-cache-dir DIR".into())
}

fn selected_player(explicit: Option<OsString>) -> Result<OsString, String> {
    if let Some(player) = explicit {
        if player.is_empty() {
            return Err("--player requires a non-empty command or executable path".into());
        }
        return Ok(player);
    }
    if let Some(player) = env::var_os("FUNCTONE_PLAYER") {
        if player.is_empty() {
            return Err(
                "FUNCTONE_PLAYER is empty; set it to a player command or use --player".into(),
            );
        }
        return Ok(player);
    }
    if cfg!(target_os = "linux") {
        return Ok("pw-play".into());
    }
    if cfg!(target_os = "macos") {
        return Ok("afplay".into());
    }
    Err("no default audio player is defined for this OS; set FUNCTONE_PLAYER or pass --player COMMAND (for example pw-play or afplay)".into())
}

fn normalize_range(value: &str) -> Result<String, String> {
    let (start, end) = value.split_once(':').ok_or("--range expects START:END")?;
    let endpoint = |raw: &str| {
        if raw.ends_with('s') || raw.ends_with('f') {
            raw.to_owned()
        } else {
            format!("{raw}s")
        }
    };
    Ok(format!("{}:{}", endpoint(start), endpoint(end)))
}

fn owned_entry(directory: &Path) -> bool {
    let Ok(kind) = fs::symlink_metadata(directory).map(|metadata| metadata.file_type()) else {
        return false;
    };
    if !kind.is_dir()
        || directory
            .file_name()
            .is_none_or(|name| !name.to_string_lossy().starts_with("session-"))
    {
        return false;
    }
    let marker = directory.join(ENTRY_MARKER);
    let Ok(metadata) = fs::symlink_metadata(&marker) else {
        return false;
    };
    metadata.file_type().is_file()
        && fs::read(marker).is_ok_and(|content| content == ENTRY_MARKER_CONTENT)
        && fs::symlink_metadata(directory.join(RENDER_LOCK)).is_err()
}

fn entry_wav(directory: &Path) -> Option<PathBuf> {
    let wav = directory.join("render.wav");
    fs::symlink_metadata(&wav)
        .ok()
        .filter(|metadata| metadata.file_type().is_file())
        .map(|_| wav)
}

fn cache_info(cache_root: &Path) -> Result<(), String> {
    let entries = match fs::read_dir(cache_root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            println!(
                "Playback cache: {}\nEntries: 0\nWAV bytes: 0",
                cache_root.display()
            );
            return Ok(());
        }
        Err(error) => return Err(format!("cannot inspect playback cache: {error}")),
    };
    let mut count = 0_u64;
    let mut bytes = 0_u64;
    for entry in entries {
        let entry = entry.map_err(|error| format!("cannot read playback cache entry: {error}"))?;
        let path = entry.path();
        if !owned_entry(&path) {
            continue;
        }
        count += 1;
        if let Some(wav) = entry_wav(&path) {
            bytes = bytes.saturating_add(
                fs::metadata(wav)
                    .map_err(|error| format!("cannot inspect cached WAV: {error}"))?
                    .len(),
            );
        }
    }
    println!(
        "Playback cache: {}\nEntries: {count}\nWAV bytes: {bytes}",
        cache_root.display()
    );
    Ok(())
}

fn cache_clear(cache_root: &Path) -> Result<(), String> {
    let entries = match fs::read_dir(cache_root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            println!("Playback cache does not exist: {}", cache_root.display());
            return Ok(());
        }
        Err(error) => return Err(format!("cannot inspect playback cache: {error}")),
    };
    let mut removed = 0_u64;
    let mut skipped = 0_u64;
    for entry in entries {
        let entry = entry.map_err(|error| format!("cannot read playback cache entry: {error}"))?;
        let path = entry.path();
        if !owned_entry(&path) {
            if path
                .file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with("session-"))
            {
                skipped += 1;
            }
            continue;
        }
        let children = fs::read_dir(&path)
            .map_err(|error| format!("cannot inspect cache entry `{}`: {error}", path.display()))?;
        let mut safe = true;
        let mut files = Vec::new();
        for child in children {
            let child = child.map_err(|error| format!("cannot inspect cache entry: {error}"))?;
            let name = child.file_name();
            let name = name.to_string_lossy();
            let metadata = fs::symlink_metadata(child.path())
                .map_err(|error| format!("cannot inspect cache file: {error}"))?;
            let allowed = name == ENTRY_MARKER
                || name == RENDER_LOCK
                || name == "render.wav"
                || (name.starts_with(".render.wav.functone-") && name.ends_with(".tmp"));
            if !allowed || !metadata.file_type().is_file() {
                safe = false;
                break;
            }
            files.push(child.path());
        }
        if !safe {
            skipped += 1;
            continue;
        }
        for file in files {
            fs::remove_file(&file).map_err(|error| {
                format!(
                    "cannot remove playback cache file `{}`: {error}",
                    file.display()
                )
            })?;
        }
        fs::remove_dir(&path).map_err(|error| {
            format!(
                "cannot remove playback cache entry `{}`: {error}",
                path.display()
            )
        })?;
        removed += 1;
    }
    println!("Removed {removed} playback cache entr(y/ies); skipped {skipped} unsafe entr(y/ies).");
    println!("Warning: clearing can interrupt playback if a Player still has a cached WAV open.");
    Ok(())
}

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let rest = &args[1..];
    if rest.iter().any(|arg| arg == "--help" || arg == "-h") {
        super::print_help("play");
        return Ok(());
    }

    let mut player = None;
    let mut play_cache_dir = None;
    let mut cache_info_requested = false;
    let mut cache_clear_requested = false;
    let mut render_args = Vec::with_capacity(rest.len() + 2);
    render_args.push("render".to_owned());
    let mut index = 0;
    while index < rest.len() {
        match rest[index].as_str() {
            "--player" => {
                let value = rest.get(index + 1).ok_or("missing value for --player")?;
                if player.replace(OsString::from(value)).is_some() {
                    return Err("--player may only be specified once".into());
                }
                index += 2;
            }
            "--play-cache-dir" => {
                let value = rest
                    .get(index + 1)
                    .ok_or("missing value for --play-cache-dir")?;
                if play_cache_dir.replace(PathBuf::from(value)).is_some() {
                    return Err("--play-cache-dir may only be specified once".into());
                }
                index += 2;
            }
            "--cache-info" => {
                if cache_info_requested {
                    return Err("--cache-info may only be specified once".into());
                }
                cache_info_requested = true;
                index += 1;
            }
            "--cache-clear" => {
                if cache_clear_requested {
                    return Err("--cache-clear may only be specified once".into());
                }
                cache_clear_requested = true;
                index += 1;
            }
            "--range" => {
                let value = rest.get(index + 1).ok_or("missing value for --range")?;
                render_args.push("--range".to_owned());
                render_args.push(normalize_range(value)?);
                index += 2;
            }
            "--json" => {
                return Err(
                    "--json is not supported by play; playback uses human-readable render output"
                        .into(),
                );
            }
            "-o" | "--output-file" => {
                return Err(
                    "play owns the cached WAV path; -o/--output-file is not supported".into(),
                );
            }
            option if option.starts_with("--player=") => {
                return Err("use `--player COMMAND`; --player=COMMAND is not supported".into());
            }
            _ => {
                render_args.push(rest[index].clone());
                index += 1;
            }
        }
    }

    if cache_info_requested && cache_clear_requested {
        return Err("choose either --cache-info or --cache-clear".into());
    }
    if cache_info_requested || cache_clear_requested {
        if render_args.len() != 1 || player.is_some() {
            return Err("--cache-info/--cache-clear cannot be combined with Render options".into());
        }
        let cache_root = match play_cache_dir {
            Some(path) => path,
            None => default_cache_dir()?,
        };
        return if cache_info_requested {
            cache_info(&cache_root)
        } else {
            cache_clear(&cache_root)
        };
    }

    let player = selected_player(player)?;
    let cache_root = match play_cache_dir {
        Some(path) => path,
        None => default_cache_dir()?,
    };
    let mut entry = PlaybackEntry::create(&cache_root)?;
    render_args.push("-o".to_owned());
    render_args.push(entry.wav.to_string_lossy().into_owned());

    // The existing project render command owns all parsing, validation,
    // preflight, authorization, cache, range, and DSP behavior.
    super::project_render_command(&render_args, true)?;
    // Keep the successfully published WAV even if the player exits or cannot
    // be launched. Some desktop players hand playback to another process.
    entry.keep()?;

    let status = Command::new(&player)
        .arg(&entry.wav)
        .status()
        .map_err(|error| {
            format!(
                "could not start player `{}`: {error}; the rendered WAV is retained at `{}`; set FUNCTONE_PLAYER or pass --player (for example pw-play on Linux or afplay on macOS)",
                Path::new(&player).display(),
                entry.wav.display()
            )
        })?;
    if !status.success() {
        return Err(format!(
            "player `{}` exited unsuccessfully with {status}; the rendered WAV is retained at `{}`",
            Path::new(&player).display(),
            entry.wav.display()
        ));
    }
    println!("Playback WAV retained at {}", entry.wav.display());
    Ok(())
}
