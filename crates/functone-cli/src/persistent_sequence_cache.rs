//! Optional, bounded on-disk cache for complete Sequence Renderer outputs.
//!
//! Files contain the internal planar Q4.28 samples, never encoded PCM. The
//! reader validates the expected plan dimensions before allocating payload
//! buffers and treats every malformed file as a cache miss.

use functone_core::{AudioBuffer, AudioHash, FramePosition, PositionedAudio, Sample, SampleRate};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const MAGIC: &[u8; 8] = b"FQ28SC01";
const VERSION: u32 = 1;
const HEADER_LEN: u64 = 100;
const MAX_CACHE_BYTES: u64 = 1_073_741_824;
const MAX_CONFIG_CACHE_BYTES: u64 = 68_719_476_736;
const MAX_ENTRY_BYTES: u64 = 536_870_912;
const CHUNK_SAMPLES: usize = 16_384;
static TEMP_ID: AtomicU64 = AtomicU64::new(0);

pub(crate) const DEFAULT_MAX_CACHE_BYTES: u64 = MAX_CACHE_BYTES;

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!(
            "Cache management\nUsage: functone cache <info|prune|clear> --cache-dir DIR [--cache-max-bytes N] [--json]\nDefault capacity for info/prune is 1073741824 bytes. clear removes verified regular cache entries only."
        );
        return Ok(());
    }
    let action = args.get(1).map(String::as_str).unwrap_or_default();
    if !matches!(action, "info" | "prune" | "clear") {
        return Err("usage: functone cache <info|prune|clear> --cache-dir DIR [--cache-max-bytes N] [--json]".into());
    }
    let mut directory = None;
    let mut max_bytes = DEFAULT_MAX_CACHE_BYTES;
    let mut json = false;
    let mut seen_capacity = false;
    let mut i = 2;
    while i < args.len() {
        match args[i].as_str() {
            "--cache-dir" | "--cache-max-bytes" => {
                let option = args[i].as_str();
                let value = args
                    .get(i + 1)
                    .ok_or_else(|| format!("{option} requires a value"))?;
                match option {
                    "--cache-dir" => {
                        if directory.replace(PathBuf::from(value)).is_some() {
                            return Err("--cache-dir may only be specified once".into());
                        }
                    }
                    "--cache-max-bytes" => {
                        if seen_capacity {
                            return Err("--cache-max-bytes may only be specified once".into());
                        }
                        max_bytes = value
                            .parse()
                            .map_err(|_| "--cache-max-bytes must be a nonnegative u64 integer")?;
                        validate_configured_capacity(max_bytes)?;
                        seen_capacity = true;
                    }
                    _ => unreachable!(),
                }
                i += 2;
            }
            "--json" if !json => {
                json = true;
                i += 1;
            }
            option => return Err(format!("unknown cache option `{option}`")),
        }
    }
    let directory = directory.ok_or("cache command requires --cache-dir DIR")?;
    match action {
        "info" => {
            let info = directory_info(&directory, max_bytes)?;
            if json {
                println!(
                    "{{\"cache_info_version\":1,\"directory\":{},\"exists\":{},\"entries\":{},\"bytes\":{},\"max_bytes\":{},\"lock_present\":{},\"temporary_files\":{},\"temporary_bytes\":{}}}",
                    crate::json_string(&info.directory),
                    info.exists,
                    info.entry_count,
                    info.entry_bytes,
                    info.max_bytes,
                    info.lock_present,
                    info.temporary_files,
                    info.temporary_bytes
                );
            } else {
                println!(
                    "Directory: {}\nExists: {}\nEntries: {}\nBytes: {}\nCapacity: {}\nLock present: {}\nTemporary files: {}\nTemporary bytes: {}",
                    info.directory,
                    info.exists,
                    info.entry_count,
                    info.entry_bytes,
                    info.max_bytes,
                    info.lock_present,
                    info.temporary_files,
                    info.temporary_bytes
                );
            }
        }
        "prune" => {
            let result = prune(&directory, max_bytes)?;
            println!(
                "Pruned {} entries ({} bytes); remaining .fsc bytes: {} (limit {}).",
                result.entries, result.bytes, result.remaining_bytes, max_bytes
            );
        }
        "clear" => {
            let result = clear(&directory)?;
            println!(
                "Cleared {} verified entries ({} bytes); remaining .fsc bytes: {}.",
                result.entries, result.bytes, result.remaining_bytes
            );
        }
        _ => unreachable!(),
    }
    Ok(())
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct CacheDirectoryInfo {
    pub(crate) directory: String,
    pub(crate) exists: bool,
    pub(crate) entry_count: u64,
    pub(crate) entry_bytes: u64,
    pub(crate) max_bytes: u64,
    pub(crate) lock_present: bool,
    pub(crate) temporary_files: u64,
    pub(crate) temporary_bytes: u64,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct CachePruneResult {
    pub(crate) entries: u64,
    pub(crate) bytes: u64,
    pub(crate) remaining_bytes: u64,
}

pub(crate) fn validate_configured_capacity(max_bytes: u64) -> Result<(), String> {
    if max_bytes > MAX_CONFIG_CACHE_BYTES {
        return Err(format!(
            "cache capacity must not exceed {MAX_CONFIG_CACHE_BYTES} bytes"
        ));
    }
    Ok(())
}

pub(crate) fn directory_info(
    directory: &Path,
    max_bytes: u64,
) -> Result<CacheDirectoryInfo, String> {
    validate_configured_capacity(max_bytes)?;
    let mut entry_count = 0_u64;
    let mut entry_bytes = 0_u64;
    let mut temporary_files = 0_u64;
    let mut temporary_bytes = 0_u64;
    let exists = directory.is_dir();
    if exists {
        for entry in fs::read_dir(directory).map_err(|error| error.to_string())? {
            let entry = entry.map_err(|error| error.to_string())?;
            let kind = entry.file_type().map_err(|error| error.to_string())?;
            let name = entry.file_name();
            if kind.is_file() {
                let length = entry.metadata().map_err(|error| error.to_string())?.len();
                if entry.path().extension().is_some_and(|ext| ext == "fsc") {
                    entry_bytes = entry_bytes
                        .checked_add(length)
                        .ok_or("cache directory size overflow")?;
                    if !name.to_string_lossy().starts_with(".tmp-") {
                        entry_count = entry_count
                            .checked_add(1)
                            .ok_or("cache entry count overflow")?;
                    }
                }
                if name.to_string_lossy().starts_with(".tmp-") {
                    temporary_files = temporary_files
                        .checked_add(1)
                        .ok_or("temporary file count overflow")?;
                    temporary_bytes = temporary_bytes
                        .checked_add(length)
                        .ok_or("temporary file size overflow")?;
                }
            }
        }
    }
    Ok(CacheDirectoryInfo {
        directory: directory.display().to_string(),
        exists,
        entry_count,
        entry_bytes,
        max_bytes,
        lock_present: fs::symlink_metadata(directory.join(".functone-cache-lock")).is_ok(),
        temporary_files,
        temporary_bytes,
    })
}

pub(crate) fn prune(directory: &Path, max_bytes: u64) -> Result<CachePruneResult, String> {
    validate_configured_capacity(max_bytes)?;
    if !directory.is_dir() {
        return Ok(CachePruneResult::default());
    }
    prune_entries(directory, max_bytes)
}

pub(crate) fn clear(directory: &Path) -> Result<CachePruneResult, String> {
    if !directory.is_dir() {
        return Ok(CachePruneResult::default());
    }
    let _lock = CacheLock::acquire(directory).map_err(|_| {
        "cache lock is present or unavailable; ensure no renderer is using this directory before retrying".to_owned()
    })?;
    let entries = canonical_entries(directory)?;
    let mut result = CachePruneResult::default();
    for entry in entries {
        if fs::remove_file(&entry.path).is_ok() {
            result.entries = result.entries.saturating_add(1);
            result.bytes = result.bytes.saturating_add(entry.bytes);
        }
    }
    result.remaining_bytes = directory_payload_bytes(directory)?;
    Ok(result)
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct PersistentCacheStats {
    pub(crate) hits: u64,
    pub(crate) misses: u64,
    pub(crate) skips: u64,
    pub(crate) bytes_read: u64,
    pub(crate) bytes_written: u64,
    pub(crate) evicted_entries: u64,
    pub(crate) evicted_bytes: u64,
    pub(crate) miss_reasons: BTreeMap<String, u64>,
}

pub(crate) struct PersistentSequenceCache {
    directory: PathBuf,
    max_bytes: u64,
    accounted_bytes: u64,
    pub(crate) stats: PersistentCacheStats,
}

impl PersistentSequenceCache {
    pub(crate) fn open(directory: &Path, max_bytes: u64) -> Result<Self, String> {
        if max_bytes > MAX_CONFIG_CACHE_BYTES {
            return Err(format!(
                "cache capacity exceeds implementation limit {MAX_CONFIG_CACHE_BYTES} bytes"
            ));
        }
        fs::create_dir_all(directory).map_err(|error| {
            format!(
                "cannot create persistent Sequence cache `{}`: {error}",
                directory.display()
            )
        })?;
        let initial_prune = prune_entries(directory, max_bytes)?;
        let accounted_bytes = directory_payload_bytes(directory)?;
        Ok(Self {
            directory: directory.to_owned(),
            max_bytes,
            accounted_bytes,
            stats: PersistentCacheStats {
                evicted_entries: initial_prune.entries,
                evicted_bytes: initial_prune.bytes,
                ..PersistentCacheStats::default()
            },
        })
    }

    pub(crate) fn load(
        &mut self,
        key: AudioHash,
        rate: SampleRate,
        channels: usize,
        frames: u64,
    ) -> Option<PositionedAudio> {
        let _lock = match CacheLock::acquire(&self.directory) {
            Ok(lock) => lock,
            Err(_) => {
                self.skip("cache_read_lock_unavailable");
                return None;
            }
        };
        let path = self.path(key);
        if !fs::symlink_metadata(&path).is_ok_and(|metadata| metadata.file_type().is_file()) {
            self.record_miss("not_found");
            return None;
        }
        match read_entry(&path, key, rate, channels, frames) {
            Ok(Some((audio, bytes))) => {
                self.stats.hits += 1;
                self.stats.bytes_read = self.stats.bytes_read.saturating_add(bytes);
                if let Ok(file) = File::open(&path) {
                    if file.set_modified(SystemTime::now()).is_err() {
                        self.skip("lru_touch_failed");
                    }
                }
                Some(audio)
            }
            Ok(None) => {
                self.record_miss("not_found");
                None
            }
            Err(reason) => {
                if recognized_entry_header(&path, key) {
                    let _ = fs::remove_file(&path);
                }
                self.record_miss(reason);
                None
            }
        }
    }

    pub(crate) fn store(&mut self, key: AudioHash, rate: SampleRate, audio: &PositionedAudio) {
        let Some(payload_bytes) = (audio.buffer().frame_count() as u64)
            .checked_mul(audio.buffer().channel_count() as u64)
            .and_then(|samples| samples.checked_mul(4))
        else {
            self.skip("entry_size_overflow");
            return;
        };
        let Some(entry_bytes) = HEADER_LEN.checked_add(payload_bytes) else {
            self.skip("entry_size_overflow");
            return;
        };
        if entry_bytes > MAX_ENTRY_BYTES {
            self.skip("entry_limit");
            return;
        }
        if entry_bytes > self.max_bytes {
            self.skip("configured_entry_limit");
            return;
        }
        let _lock = match CacheLock::acquire(&self.directory) {
            Ok(lock) => lock,
            Err(_) => {
                self.skip("cache_write_lock_unavailable");
                return;
            }
        };
        self.accounted_bytes = match directory_payload_bytes(&self.directory) {
            Ok(bytes) => bytes,
            Err(reason) => {
                self.skip(reason);
                return;
            }
        };
        let final_path = self.path(key);
        if fs::symlink_metadata(&final_path).is_ok() {
            self.skip("entry_already_exists");
            return;
        }
        let Some(needed) = self.accounted_bytes.checked_add(entry_bytes) else {
            self.skip("cache_capacity_accounting_overflow");
            return;
        };
        if needed > self.max_bytes {
            match evict_to_fit(&self.directory, self.max_bytes, entry_bytes) {
                Ok(result) => {
                    self.accounted_bytes = result.remaining_bytes;
                    self.stats.evicted_entries =
                        self.stats.evicted_entries.saturating_add(result.entries);
                    self.stats.evicted_bytes =
                        self.stats.evicted_bytes.saturating_add(result.bytes);
                }
                Err(reason) => {
                    self.skip(reason);
                    return;
                }
            }
        }
        let id = TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let temp_path = self.directory.join(format!(
            ".tmp-{}-{id}-{}.fsc",
            std::process::id(),
            hex(&key[..8])
        ));
        let result = write_entry(&temp_path, &final_path, key, rate, audio);
        match result {
            Ok(bytes) => {
                if let Some(accounted) = self.accounted_bytes.checked_add(bytes) {
                    self.accounted_bytes = accounted;
                } else {
                    self.skip("cache_capacity_accounting_overflow");
                }
                self.stats.bytes_written = self.stats.bytes_written.saturating_add(bytes);
            }
            Err(reason) => self.skip(reason),
        }
    }

    fn path(&self, key: AudioHash) -> PathBuf {
        self.directory.join(format!("{}.fsc", hex(&key)))
    }

    pub(crate) fn max_bytes(&self) -> u64 {
        self.max_bytes
    }

    fn record_miss(&mut self, reason: impl Into<String>) {
        self.stats.misses = self.stats.misses.saturating_add(1);
        *self.stats.miss_reasons.entry(reason.into()).or_default() += 1;
    }

    pub(crate) fn skip(&mut self, reason: impl Into<String>) {
        self.stats.skips = self.stats.skips.saturating_add(1);
        *self.stats.miss_reasons.entry(reason.into()).or_default() += 1;
    }
}

fn recognized_entry_header(path: &Path, expected_key: AudioHash) -> bool {
    let Ok(metadata) = fs::symlink_metadata(path) else {
        return false;
    };
    if !metadata.file_type().is_file() || metadata.len() < HEADER_LEN {
        return false;
    }
    let Ok(mut file) = File::open(path) else {
        return false;
    };
    let mut prefix = [0_u8; 44];
    file.read_exact(&mut prefix).is_ok()
        && &prefix[..8] == MAGIC
        && u32::from_le_bytes(prefix[8..12].try_into().unwrap()) == VERSION
        && prefix[12..44] == expected_key
}

fn read_entry(
    path: &Path,
    expected_key: AudioHash,
    expected_rate: SampleRate,
    expected_channels: usize,
    expected_frames: u64,
) -> Result<Option<(PositionedAudio, u64)>, String> {
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("unreadable".into()),
    };
    let file_len = file.metadata().map_err(|_| "unreadable")?.len();
    let expected_payload = expected_frames
        .checked_mul(u64::try_from(expected_channels).map_err(|_| "expected_size_overflow")?)
        .and_then(|samples| samples.checked_mul(4))
        .ok_or("expected_size_overflow")?;
    let expected_len = HEADER_LEN
        .checked_add(expected_payload)
        .ok_or("expected_size_overflow")?;
    if expected_len > MAX_ENTRY_BYTES || file_len != expected_len {
        return Err("size_mismatch".into());
    }
    let mut header = [0_u8; HEADER_LEN as usize];
    file.read_exact(&mut header)
        .map_err(|_| "truncated_header")?;
    if &header[..8] != MAGIC {
        return Err("bad_magic".into());
    }
    if u32::from_le_bytes(header[8..12].try_into().unwrap()) != VERSION {
        return Err("unsupported_version".into());
    }
    if header[12..44] != expected_key {
        return Err("key_mismatch".into());
    }
    let rate = u32::from_le_bytes(header[44..48].try_into().unwrap());
    let channels = u32::from_le_bytes(header[48..52].try_into().unwrap()) as usize;
    let start = i64::from_le_bytes(header[52..60].try_into().unwrap());
    let frames = u64::from_le_bytes(header[60..68].try_into().unwrap());
    if rate != expected_rate.get()
        || channels != expected_channels
        || start != 0
        || frames != expected_frames
    {
        return Err("dimensions_mismatch".into());
    }
    let expected_payload_hash: AudioHash = header[68..100].try_into().unwrap();
    let frame_len = usize::try_from(frames).map_err(|_| "host_size_overflow")?;
    let mut decoded_channels = Vec::with_capacity(channels);
    let mut hasher = Sha256::new();
    let mut byte_buffer = vec![0_u8; CHUNK_SAMPLES * 4];
    for _ in 0..channels {
        let mut samples = Vec::with_capacity(frame_len);
        while samples.len() < frame_len {
            let count = (frame_len - samples.len()).min(CHUNK_SAMPLES);
            let bytes = &mut byte_buffer[..count * 4];
            file.read_exact(bytes).map_err(|_| "truncated_payload")?;
            hasher.update(&*bytes);
            for raw in bytes.chunks_exact(4) {
                samples.push(Sample::from_raw(i32::from_le_bytes(
                    raw.try_into().unwrap(),
                )));
            }
        }
        decoded_channels.push(samples);
    }
    let actual_hash: AudioHash = hasher.finalize().into();
    if actual_hash != expected_payload_hash {
        return Err("payload_hash_mismatch".into());
    }
    let buffer = AudioBuffer::from_channels(decoded_channels).map_err(|_| "invalid_audio_shape")?;
    let audio = PositionedAudio::new(FramePosition::new(start), buffer).ok_or("extent_overflow")?;
    Ok(Some((audio, file_len)))
}

fn write_entry(
    temp_path: &Path,
    final_path: &Path,
    key: AudioHash,
    rate: SampleRate,
    audio: &PositionedAudio,
) -> Result<u64, String> {
    let channels = audio.buffer().channel_count();
    let frames = audio.buffer().frame_count() as u64;
    let mut hasher = Sha256::new();
    let mut bytes = Vec::with_capacity(CHUNK_SAMPLES * 4);
    for channel in 0..channels {
        let samples = audio
            .buffer()
            .channel(channel)
            .ok_or("invalid_audio_shape")?;
        for chunk in samples.chunks(CHUNK_SAMPLES) {
            bytes.clear();
            for sample in chunk {
                bytes.extend_from_slice(&sample.raw().to_le_bytes());
            }
            hasher.update(&bytes);
        }
    }
    let payload_hash: AudioHash = hasher.finalize().into();
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(temp_path)
        .map_err(|_| "temp_create_failed")?;
    let write_result = (|| -> Result<(), String> {
        file.write_all(MAGIC).map_err(|_| "write_failed")?;
        file.write_all(&VERSION.to_le_bytes())
            .map_err(|_| "write_failed")?;
        file.write_all(&key).map_err(|_| "write_failed")?;
        file.write_all(&rate.get().to_le_bytes())
            .map_err(|_| "write_failed")?;
        file.write_all(&(channels as u32).to_le_bytes())
            .map_err(|_| "write_failed")?;
        file.write_all(&audio.start().get().to_le_bytes())
            .map_err(|_| "write_failed")?;
        file.write_all(&frames.to_le_bytes())
            .map_err(|_| "write_failed")?;
        file.write_all(&payload_hash).map_err(|_| "write_failed")?;
        for channel in 0..channels {
            let samples = audio
                .buffer()
                .channel(channel)
                .ok_or("invalid_audio_shape")?;
            for chunk in samples.chunks(CHUNK_SAMPLES) {
                bytes.clear();
                for sample in chunk {
                    bytes.extend_from_slice(&sample.raw().to_le_bytes());
                }
                file.write_all(&bytes).map_err(|_| "write_failed")?;
            }
        }
        file.sync_all().map_err(|_| "sync_failed")?;
        Ok(())
    })();
    if let Err(reason) = write_result {
        let _ = fs::remove_file(temp_path);
        return Err(reason);
    }
    drop(file);
    // A same-directory hard link publishes without replacing a previous
    // complete entry. A failed publication leaves rendering unaffected.
    if fs::hard_link(temp_path, final_path).is_err() {
        let _ = fs::remove_file(temp_path);
        return Err("publish_failed".into());
    }
    fs::remove_file(temp_path).map_err(|_| "temp_cleanup_failed")?;
    frames
        .checked_mul(u64::try_from(channels).map_err(|_| "entry_size_overflow")?)
        .and_then(|samples| samples.checked_mul(4))
        .and_then(|payload| HEADER_LEN.checked_add(payload))
        .ok_or_else(|| "entry_size_overflow".into())
}

struct CacheLock {
    path: PathBuf,
    _file: File,
}

impl CacheLock {
    fn acquire(directory: &Path) -> Result<Self, std::io::Error> {
        let path = directory.join(".functone-cache-lock");
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        Ok(Self { path, _file: file })
    }
}

impl Drop for CacheLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

#[derive(Clone, Debug)]
struct CacheEntryMetadata {
    path: PathBuf,
    name: String,
    bytes: u64,
    modified: SystemTime,
}

fn prune_entries(directory: &Path, max_bytes: u64) -> Result<CachePruneResult, String> {
    let _lock = CacheLock::acquire(directory).map_err(|_| {
        "cache lock is present or unavailable; ensure no renderer is using this directory before retrying".to_owned()
    })?;
    let total = directory_payload_bytes(directory)?;
    if total <= max_bytes {
        return Ok(CachePruneResult {
            remaining_bytes: total,
            ..CachePruneResult::default()
        });
    }
    evict_to_fit(directory, max_bytes, 0)
}

fn evict_to_fit(
    directory: &Path,
    max_bytes: u64,
    additional_bytes: u64,
) -> Result<CachePruneResult, String> {
    let mut remaining = directory_payload_bytes(directory)?;
    let Some(required) = remaining.checked_add(additional_bytes) else {
        return Err("cache capacity accounting overflow".into());
    };
    if required <= max_bytes {
        return Ok(CachePruneResult {
            remaining_bytes: remaining,
            ..CachePruneResult::default()
        });
    }
    if additional_bytes > max_bytes {
        return Err("entry_exceeds_configured_capacity".into());
    }
    let mut entries = canonical_entries(directory)?;
    let canonical_bytes = entries.iter().try_fold(0_u64, |sum, entry| {
        sum.checked_add(entry.bytes)
            .ok_or("cache capacity accounting overflow")
    })?;
    let fixed_bytes = remaining.saturating_sub(canonical_bytes);
    if fixed_bytes
        .checked_add(additional_bytes)
        .is_none_or(|bytes| bytes > max_bytes)
    {
        return Err("capacity_unavailable_noncanonical_entries_retained".into());
    }
    entries.sort_by(|left, right| {
        left.modified
            .cmp(&right.modified)
            .then_with(|| left.name.cmp(&right.name))
    });
    let mut result = CachePruneResult::default();
    for entry in entries {
        if remaining
            .checked_add(additional_bytes)
            .is_some_and(|bytes| bytes <= max_bytes)
        {
            break;
        }
        if fs::remove_file(&entry.path).is_ok() {
            remaining = remaining.saturating_sub(entry.bytes);
            result.entries = result.entries.saturating_add(1);
            result.bytes = result.bytes.saturating_add(entry.bytes);
        }
    }
    if remaining
        .checked_add(additional_bytes)
        .is_none_or(|bytes| bytes > max_bytes)
    {
        return Err("capacity_unavailable_noncanonical_entries_retained".into());
    }
    result.remaining_bytes = remaining;
    Ok(result)
}

fn canonical_entries(directory: &Path) -> Result<Vec<CacheEntryMetadata>, String> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(directory).map_err(|_| "cache_directory_unreadable")? {
        let entry = entry.map_err(|_| "cache_directory_unreadable")?;
        let kind = entry
            .file_type()
            .map_err(|_| "cache_directory_unreadable")?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if !kind.is_file()
            || entry
                .path()
                .extension()
                .is_none_or(|extension| extension != "fsc")
            || name.starts_with(".tmp-")
        {
            continue;
        }
        if let Ok(metadata) = inspect_entry(&entry.path(), &name) {
            entries.push(metadata);
        }
    }
    Ok(entries)
}

fn inspect_entry(path: &Path, name: &str) -> Result<CacheEntryMetadata, String> {
    let key_text = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .ok_or("bad_entry_name")?;
    if key_text.len() != 64
        || !key_text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err("bad_entry_name".into());
    }
    let file = File::open(path).map_err(|_| "unreadable")?;
    let metadata = file.metadata().map_err(|_| "unreadable")?;
    let bytes = metadata.len();
    if !(HEADER_LEN..=MAX_ENTRY_BYTES).contains(&bytes) {
        return Err("invalid_entry_size".into());
    }
    let mut header = [0_u8; HEADER_LEN as usize];
    let mut file = file;
    file.read_exact(&mut header).map_err(|_| "invalid_header")?;
    if &header[..8] != MAGIC || u32::from_le_bytes(header[8..12].try_into().unwrap()) != VERSION {
        return Err("invalid_header".into());
    }
    let key = &header[12..44];
    if hex(key) != key_text {
        return Err("entry_key_mismatch".into());
    }
    let channels = u32::from_le_bytes(header[48..52].try_into().unwrap()) as u64;
    let start = i64::from_le_bytes(header[52..60].try_into().unwrap());
    let frames = u64::from_le_bytes(header[60..68].try_into().unwrap());
    let payload_bytes = frames
        .checked_mul(channels)
        .and_then(|samples| samples.checked_mul(4))
        .ok_or("entry_size_overflow")?;
    if channels == 0 || start != 0 || HEADER_LEN.checked_add(payload_bytes) != Some(bytes) {
        return Err("invalid_entry_dimensions".into());
    }
    let expected_hash: AudioHash = header[68..100].try_into().unwrap();
    let mut hasher = Sha256::new();
    let mut chunk = [0_u8; 65_536];
    loop {
        let count = file.read(&mut chunk).map_err(|_| "unreadable")?;
        if count == 0 {
            break;
        }
        hasher.update(&chunk[..count]);
    }
    let actual: AudioHash = hasher.finalize().into();
    if actual != expected_hash {
        return Err("payload_hash_mismatch".into());
    }
    Ok(CacheEntryMetadata {
        path: path.to_owned(),
        name: name.to_owned(),
        bytes,
        modified: metadata.modified().unwrap_or(UNIX_EPOCH),
    })
}

fn directory_payload_bytes(directory: &Path) -> Result<u64, String> {
    let mut total = 0_u64;
    let entries = fs::read_dir(directory).map_err(|_| "cache_directory_unreadable")?;
    for entry in entries {
        let entry = entry.map_err(|_| "cache_directory_unreadable")?;
        let file_type = entry
            .file_type()
            .map_err(|_| "cache_directory_unreadable")?;
        if file_type.is_file()
            && entry
                .path()
                .extension()
                .is_some_and(|extension| extension == "fsc")
        {
            total = total
                .checked_add(
                    entry
                        .metadata()
                        .map_err(|_| "cache_directory_unreadable")?
                        .len(),
                )
                .ok_or("cache_directory_size_overflow")?;
        }
    }
    Ok(total)
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut result = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        result.push(DIGITS[(byte >> 4) as usize] as char);
        result.push(DIGITS[(byte & 15) as usize] as char);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir() -> PathBuf {
        let id = TEMP_ID.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!("functone-ai8a-test-{}-{id}", std::process::id()))
    }

    #[test]
    fn round_trip_preserves_planar_q28_and_position() {
        let directory = temp_dir();
        let rate = SampleRate::new(48_000).unwrap();
        let buffer = AudioBuffer::from_channels(vec![
            vec![Sample::from_raw(-9), Sample::from_raw(7)],
            vec![Sample::from_raw(12), Sample::from_raw(-4)],
        ])
        .unwrap();
        let audio = PositionedAudio::new(FramePosition::new(0), buffer).unwrap();
        let key = [42; 32];
        let mut cache = PersistentSequenceCache::open(&directory, DEFAULT_MAX_CACHE_BYTES).unwrap();
        cache.store(key, rate, &audio);
        let loaded = cache.load(key, rate, 2, 2).unwrap();
        assert_eq!(loaded, audio);
        assert_eq!(cache.stats.hits, 1);
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn corrupt_payload_is_a_miss_and_not_returned() {
        let directory = temp_dir();
        let rate = SampleRate::new(48_000).unwrap();
        let audio = PositionedAudio::new(
            FramePosition::new(0),
            AudioBuffer::from_channels(vec![vec![Sample::from_raw(7)]]).unwrap(),
        )
        .unwrap();
        let key = [18; 32];
        let mut cache = PersistentSequenceCache::open(&directory, DEFAULT_MAX_CACHE_BYTES).unwrap();
        cache.store(key, rate, &audio);
        let path = cache.path(key);
        let mut bytes = fs::read(&path).unwrap();
        *bytes.last_mut().unwrap() ^= 1;
        fs::write(path, bytes).unwrap();
        assert!(cache.load(key, rate, 1, 1).is_none());
        assert_eq!(cache.stats.misses, 1);
        assert_eq!(
            cache.stats.miss_reasons.get("payload_hash_mismatch"),
            Some(&1)
        );
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn directory_limit_skips_storage_without_failing_the_render_path() {
        let directory = temp_dir();
        fs::create_dir_all(&directory).unwrap();
        let large_existing = directory.join("existing.fsc");
        let file = File::create(large_existing).unwrap();
        file.set_len(MAX_CACHE_BYTES + 1).unwrap();
        assert!(PersistentSequenceCache::open(&directory, DEFAULT_MAX_CACHE_BYTES).is_err());
        let _ = fs::remove_dir_all(directory);
    }

    fn one_sample(raw: i32) -> PositionedAudio {
        PositionedAudio::new(
            FramePosition::new(0),
            AudioBuffer::from_channels(vec![vec![Sample::from_raw(raw)]]).unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn configured_capacity_evicts_lru_and_preserves_recent_hit() {
        let directory = temp_dir();
        let rate = SampleRate::new(48_000).unwrap();
        let capacity = (HEADER_LEN + 4) * 2;
        let mut cache = PersistentSequenceCache::open(&directory, capacity).unwrap();
        let old_key = [1; 32];
        let recent_key = [2; 32];
        let new_key = [3; 32];
        cache.store(old_key, rate, &one_sample(1));
        cache.store(recent_key, rate, &one_sample(2));
        File::open(cache.path(old_key))
            .unwrap()
            .set_modified(UNIX_EPOCH + std::time::Duration::from_secs(10))
            .unwrap();
        File::open(cache.path(recent_key))
            .unwrap()
            .set_modified(UNIX_EPOCH + std::time::Duration::from_secs(20))
            .unwrap();
        assert!(cache.load(old_key, rate, 1, 1).is_some());
        cache.store(new_key, rate, &one_sample(3));
        assert_eq!(cache.stats.evicted_entries, 1);
        assert!(cache.path(old_key).exists());
        assert!(!cache.path(recent_key).exists());
        assert!(cache.path(new_key).exists());
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn equal_lru_times_use_ascending_entry_name_as_tie_breaker() {
        let directory = temp_dir();
        let rate = SampleRate::new(48_000).unwrap();
        let capacity = (HEADER_LEN + 4) * 2;
        let mut cache = PersistentSequenceCache::open(&directory, capacity).unwrap();
        let first_key = [0x10; 32];
        let second_key = [0x20; 32];
        cache.store(first_key, rate, &one_sample(1));
        cache.store(second_key, rate, &one_sample(2));
        let shared_time = UNIX_EPOCH + std::time::Duration::from_secs(100);
        File::open(cache.path(first_key))
            .unwrap()
            .set_modified(shared_time)
            .unwrap();
        File::open(cache.path(second_key))
            .unwrap()
            .set_modified(shared_time)
            .unwrap();
        cache.store([0x30; 32], rate, &one_sample(3));
        assert!(!cache.path(first_key).exists());
        assert!(cache.path(second_key).exists());
        assert_eq!(cache.stats.evicted_entries, 1);
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn oversized_entry_does_not_evict_existing_entry() {
        let directory = temp_dir();
        let rate = SampleRate::new(48_000).unwrap();
        let capacity = (HEADER_LEN + 4) * 2;
        let mut cache = PersistentSequenceCache::open(&directory, capacity).unwrap();
        let existing_key = [8; 32];
        cache.store(existing_key, rate, &one_sample(8));
        let large = PositionedAudio::new(
            FramePosition::new(0),
            AudioBuffer::from_channels(vec![vec![Sample::from_raw(9); 30]]).unwrap(),
        )
        .unwrap();
        cache.store([9; 32], rate, &large);
        assert!(cache.path(existing_key).exists());
        assert_eq!(cache.stats.evicted_entries, 0);
        assert_eq!(cache.stats.skips, 1);
        assert_eq!(
            cache.stats.miss_reasons.get("configured_entry_limit"),
            Some(&1)
        );
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn clear_removes_only_verified_entries_and_retains_other_files() {
        let directory = temp_dir();
        let rate = SampleRate::new(48_000).unwrap();
        let mut cache = PersistentSequenceCache::open(&directory, DEFAULT_MAX_CACHE_BYTES).unwrap();
        cache.store([11; 32], rate, &one_sample(11));
        fs::write(directory.join("notes.txt"), b"keep").unwrap();
        fs::create_dir(directory.join("subdirectory")).unwrap();
        fs::write(directory.join(format!("{}.fsc", "0".repeat(64))), b"bad").unwrap();
        let result = clear(&directory).unwrap();
        assert_eq!(result.entries, 1);
        assert!(directory.join("notes.txt").exists());
        assert!(directory.join("subdirectory").is_dir());
        assert!(directory.join(format!("{}.fsc", "0".repeat(64))).exists());
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn held_lock_makes_management_fail_without_touching_entries() {
        let directory = temp_dir();
        fs::create_dir_all(&directory).unwrap();
        let lock = File::create(directory.join(".functone-cache-lock")).unwrap();
        assert!(prune(&directory, DEFAULT_MAX_CACHE_BYTES).is_err());
        assert!(clear(&directory).is_err());
        drop(lock);
        assert!(directory.join(".functone-cache-lock").exists());
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn configured_capacity_has_a_finite_checked_ceiling() {
        assert!(validate_configured_capacity(MAX_CONFIG_CACHE_BYTES).is_ok());
        assert!(validate_configured_capacity(MAX_CONFIG_CACHE_BYTES + 1).is_err());
    }
}
