//! Native resolution of the Early CLI's small one-shot WAV Asset subset.

use functone_core::{AudioBuffer, SampleRate, decode_wav};
use functone_project::model::{AssetDefinition, AssetId, FileHash};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::Arc,
};

const MAX_ASSET_BYTES: usize = 64 * 1024 * 1024;

pub(crate) struct ResolvedAsset {
    pub(crate) audio: Arc<AudioBuffer>,
}

/// Reads each referenced file once, verifies and decodes the same byte vector,
/// and returns immutable PCM buffers keyed by Project Asset ID.
pub(crate) fn resolve_assets(
    project_path: &str,
    declarations: &BTreeMap<AssetId, AssetDefinition>,
    referenced: &BTreeSet<AssetId>,
    expected_rate: SampleRate,
) -> Result<BTreeMap<AssetId, ResolvedAsset>, String> {
    if referenced.is_empty() {
        return Ok(BTreeMap::new());
    }
    let project_file = Path::new(project_path);
    let absolute_project = if project_file.is_absolute() {
        project_file.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|error| format!("cannot resolve Project directory: {error}"))?
            .join(project_file)
    };
    let project_dir = absolute_project
        .parent()
        .ok_or_else(|| "Project path has no containing directory".to_owned())?;
    let canonical_root = fs::canonicalize(project_dir).map_err(|error| {
        format!(
            "cannot resolve Project directory `{}`: {error}",
            project_dir.display()
        )
    })?;
    let mut result = BTreeMap::new();
    let mut total_bytes = 0usize;
    for id in referenced {
        let declaration = declarations
            .get(id)
            .ok_or_else(|| format!("Sample references undeclared Asset `{id}`"))?;
        let (path, expected_hash) = match declaration {
            AssetDefinition::Audio {
                path,
                format: functone_project::model::AudioAssetFormat::Wav,
                file_hash,
                ..
            } => (path.as_str(), *file_hash),
        };
        let candidate = canonical_root.join(PathBuf::from(path));
        let canonical_file = fs::canonicalize(&candidate)
            .map_err(|error| format!("cannot resolve Asset `{id}` at `{path}`: {error}"))?;
        if !canonical_file.starts_with(&canonical_root) {
            return Err(format!(
                "Asset `{id}` resolves outside the Project directory"
            ));
        }
        let file = fs::File::open(&canonical_file)
            .map_err(|error| format!("cannot read Asset `{id}` at `{path}`: {error}"))?;
        let mut bytes = Vec::new();
        file.take((MAX_ASSET_BYTES as u64) + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| format!("cannot read Asset `{id}` at `{path}`: {error}"))?;
        if bytes.len() > MAX_ASSET_BYTES {
            return Err(format!(
                "Asset `{id}` exceeds the {MAX_ASSET_BYTES} byte limit"
            ));
        }
        total_bytes = total_bytes
            .checked_add(bytes.len())
            .ok_or("total Asset byte count overflow")?;
        if total_bytes > MAX_ASSET_BYTES {
            return Err(format!(
                "referenced Assets exceed the {MAX_ASSET_BYTES} byte total limit"
            ));
        }
        let hash = FileHash::from_bytes(Sha256::digest(&bytes).into());
        if expected_hash.is_some_and(|expected| expected != hash) {
            return Err(format!("Asset `{id}` SHA-256 does not match file_hash"));
        }
        let (audio, rate, _format) = decode_wav(&bytes).map_err(|error| {
            format!("Asset `{id}` is not a supported PCM16/PCM24 WAV: {error:?}")
        })?;
        if rate != expected_rate {
            return Err(format!(
                "Asset `{id}` sample rate {} Hz does not match Project sample rate {} Hz",
                rate.get(),
                expected_rate.get()
            ));
        }
        if !matches!(audio.channel_count(), 1 | 2) {
            return Err(format!(
                "Asset `{id}` has {} channels; only Mono and Stereo are supported",
                audio.channel_count()
            ));
        }
        if audio.frame_count() == 0 {
            return Err(format!("Asset `{id}` contains no audio frames"));
        }
        result.insert(
            id.clone(),
            ResolvedAsset {
                audio: Arc::new(audio),
            },
        );
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use functone_core::{PcmFormat, Sample, encode_wav};
    use functone_project::model::{AssetPath, AudioAssetFormat};
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT: AtomicUsize = AtomicUsize::new(0);

    #[test]
    fn resolves_pcm16_and_pcm24_from_project_relative_paths() {
        let root = std::env::temp_dir().join(format!(
            "functone-sample-assets-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(root.join("assets")).unwrap();
        let samples = (0..64)
            .map(|index| Sample::from_f64((index as f64 - 32.0) / 64.0).unwrap())
            .collect::<Vec<_>>();
        let buffer = AudioBuffer::from_channels(vec![samples]).unwrap();
        let rate = SampleRate::new(48_000).unwrap();
        let id: AssetId = "sample".parse().unwrap();
        let mut assets = BTreeMap::new();
        let mut referenced = BTreeSet::new();
        referenced.insert(id.clone());
        for format in [PcmFormat::Pcm16, PcmFormat::Pcm24] {
            let wav = encode_wav(&buffer, rate, format).unwrap();
            fs::write(root.join("assets/sample.wav"), &wav).unwrap();
            let hash = FileHash::from_bytes(Sha256::digest(&wav).into());
            assets.insert(
                id.clone(),
                AssetDefinition::Audio {
                    name: None,
                    description: None,
                    path: AssetPath::new("assets/sample.wav").unwrap(),
                    format: AudioAssetFormat::Wav,
                    file_hash: Some(hash),
                },
            );
            let project_path = root.join("song.json");
            let project_path = project_path.to_string_lossy();
            let resolved = resolve_assets(&project_path, &assets, &referenced, rate).unwrap();
            assert_eq!(resolved[&id].audio.frame_count(), 64);
            assert_eq!(resolved[&id].audio.channel_count(), 1);
        }
        fs::remove_dir_all(root).unwrap();
    }
}
