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

const MAGIC: &[u8; 8] = b"FQ28SC01";
const VERSION: u32 = 1;
const HEADER_LEN: u64 = 100;
const MAX_CACHE_BYTES: u64 = 1_073_741_824;
const MAX_ENTRY_BYTES: u64 = 536_870_912;
const CHUNK_SAMPLES: usize = 16_384;
static TEMP_ID: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct PersistentCacheStats {
    pub(crate) hits: u64,
    pub(crate) misses: u64,
    pub(crate) skips: u64,
    pub(crate) bytes_read: u64,
    pub(crate) bytes_written: u64,
    pub(crate) miss_reasons: BTreeMap<String, u64>,
}

pub(crate) struct PersistentSequenceCache {
    directory: PathBuf,
    accounted_bytes: u64,
    pub(crate) stats: PersistentCacheStats,
}

impl PersistentSequenceCache {
    pub(crate) fn open(directory: &Path) -> Result<Self, String> {
        fs::create_dir_all(directory).map_err(|error| {
            format!(
                "cannot create persistent Sequence cache `{}`: {error}",
                directory.display()
            )
        })?;
        let mut accounted_bytes = 0_u64;
        let entries = fs::read_dir(directory).map_err(|error| {
            format!(
                "cannot inspect persistent Sequence cache `{}`: {error}",
                directory.display()
            )
        })?;
        for entry in entries {
            let entry = entry.map_err(|error| format!("cannot inspect cache entry: {error}"))?;
            let ty = entry
                .file_type()
                .map_err(|error| format!("cannot inspect cache entry: {error}"))?;
            if ty.is_file() && entry.path().extension().is_some_and(|ext| ext == "fsc") {
                accounted_bytes = accounted_bytes
                    .checked_add(
                        entry
                            .metadata()
                            .map_err(|error| format!("cannot inspect cache entry: {error}"))?
                            .len(),
                    )
                    .ok_or("persistent cache directory size overflow")?;
            }
        }
        Ok(Self {
            directory: directory.to_owned(),
            accounted_bytes,
            stats: PersistentCacheStats::default(),
        })
    }

    pub(crate) fn load(
        &mut self,
        key: AudioHash,
        rate: SampleRate,
        channels: usize,
        frames: u64,
    ) -> Option<PositionedAudio> {
        let path = self.path(key);
        match read_entry(&path, key, rate, channels, frames) {
            Ok(Some((audio, bytes))) => {
                self.stats.hits += 1;
                self.stats.bytes_read = self.stats.bytes_read.saturating_add(bytes);
                Some(audio)
            }
            Ok(None) => {
                self.record_miss("not_found");
                None
            }
            Err(reason) => {
                if reason != "unreadable" {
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
        let lock_path = self.directory.join(".functone-cache-lock");
        let _lock = match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&lock_path)
        {
            Ok(file) => CacheLock {
                path: lock_path,
                _file: file,
            },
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
        if self.accounted_bytes.saturating_add(entry_bytes) > MAX_CACHE_BYTES {
            self.skip("directory_limit");
            return;
        }
        let final_path = self.path(key);
        let id = TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let temp_path = self.directory.join(format!(
            ".tmp-{}-{id}-{}.fsc",
            std::process::id(),
            hex(&key[..8])
        ));
        let result = write_entry(&temp_path, &final_path, key, rate, audio);
        match result {
            Ok(bytes) => {
                self.accounted_bytes = self.accounted_bytes.saturating_add(bytes);
                self.stats.bytes_written = self.stats.bytes_written.saturating_add(bytes);
            }
            Err(reason) => self.skip(reason),
        }
    }

    fn path(&self, key: AudioHash) -> PathBuf {
        self.directory.join(format!("{}.fsc", hex(&key)))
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
    // rename is atomic on the same filesystem. A failed publication leaves
    // the previous complete entry intact and rendering remains successful.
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

impl Drop for CacheLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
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
        let mut cache = PersistentSequenceCache::open(&directory).unwrap();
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
        let mut cache = PersistentSequenceCache::open(&directory).unwrap();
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
        let mut cache = PersistentSequenceCache::open(&directory).unwrap();
        let audio = PositionedAudio::new(
            FramePosition::new(0),
            AudioBuffer::from_channels(vec![vec![Sample::from_raw(19)]]).unwrap(),
        )
        .unwrap();
        cache.store([5; 32], SampleRate::new(48_000).unwrap(), &audio);
        assert_eq!(cache.stats.skips, 1);
        assert_eq!(cache.stats.bytes_written, 0);
        let _ = fs::remove_dir_all(directory);
    }
}
