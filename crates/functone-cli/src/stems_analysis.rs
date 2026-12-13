//! Validated batch analysis of completed Stem Manifest artifacts.

use functone_project::{JsonLimits, reader::EarlyStemManifestRecord};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

const MAX_MANIFEST_BYTES: usize = 4 * 1024 * 1024;
const MAX_WAV_BYTES: usize = 64 * 1024 * 1024;
const MAX_ANALYSIS_BYTES: u64 = 32 * 1024 * 1024;
const MAX_BATCH_SPECTRAL_WORK: u64 = 1_000_000_000;
const MAX_BATCH_SPECTRUM_BINS: u64 = 65_536;
static NEXT_STAGE: AtomicU64 = AtomicU64::new(0);

struct OutputDir {
    path: PathBuf,
    files: Vec<String>,
    keep: bool,
}
impl OutputDir {
    fn create(path: PathBuf) -> Result<Self, String> {
        fs::create_dir(&path).map_err(|e| {
            format!(
                "cannot create new output directory `{}`: {e}",
                path.display()
            )
        })?;
        Ok(Self {
            path,
            files: Vec::new(),
            keep: false,
        })
    }
    fn track(&mut self, file: String) {
        self.files.push(file);
    }
    fn publish(&mut self) {
        self.keep = true;
    }
}
impl Drop for OutputDir {
    fn drop(&mut self) {
        if self.keep {
            return;
        }
        for name in &self.files {
            let path = self.path.join(name);
            if fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_file()) {
                let _ = fs::remove_file(path);
            }
        }
        let _ = fs::remove_dir(&self.path);
    }
}

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!(
            "Analyze WAV artifacts described by a Stem Manifest v1.\nUsage: functone stems analyze DIRECTORY/manifest.json --output-dir NEW_DIRECTORY [--stem ID ...] [--range START:END] [existing analyze options] [--json]\nUnselected WAVs are not opened or hash-verified. The Analysis Manifest is the completion marker."
        );
        return Ok(());
    }
    match run_inner(args) {
        Ok(report) => {
            println!("{report}");
            Ok(())
        }
        Err(error) => {
            if args.iter().any(|arg| arg == "--json") {
                println!(
                    "{{\"stems_analysis_report_version\":1,\"status\":\"failed\",\"diagnostics\":[{{\"code\":{},\"severity\":\"error\",\"message\":{}}}]}}",
                    q(if error.starts_with("Resource limit exceeded") {
                        "resource_limit_exceeded"
                    } else {
                        "stems_analysis_failed"
                    }),
                    q(&error)
                );
                Err("Stem analysis failed; see JSON report".into())
            } else {
                Err(error)
            }
        }
    }
}

fn run_inner(args: &[String]) -> Result<String, String> {
    let mut manifest_path = None;
    let mut output_path = None;
    let mut selected = Vec::<String>::new();
    let mut options = Vec::<String>::new();
    let mut seen = BTreeSet::<String>::new();
    let mut i = 2;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--output-dir" => {
                unique(&mut seen, arg)?;
                output_path = Some(PathBuf::from(value(args, i, arg)?));
                i += 2;
            }
            "--stem" => {
                let id = value(args, i, arg)?.to_owned();
                if selected.contains(&id) {
                    return Err(format!("Stem `{id}` selected more than once"));
                }
                selected.push(id);
                i += 2;
            }
            "--json" => {
                unique(&mut seen, arg)?;
                i += 1;
            }
            "--range"
            | "--window"
            | "--silence-threshold-dbfs"
            | "--min-silence-duration"
            | "--fft-size"
            | "--fft-hop"
            | "--spectral-peaks"
            | "--spectral-window"
            | "--spectral-detail"
            | "--loudness-step" => {
                options.push(arg.to_owned());
                options.push(value(args, i, arg)?.to_owned());
                i += 2;
            }
            "--spectral"
            | "--spectrum-bins"
            | "--spectral-features"
            | "--loudness"
            | "--true-peak" => {
                options.push(arg.to_owned());
                i += 1;
            }
            other if other.starts_with('-') => {
                return Err(format!("unknown stems analyze option `{other}`"));
            }
            other => {
                if manifest_path.replace(PathBuf::from(other)).is_some() {
                    return Err("stems analyze accepts one Manifest path".into());
                }
                i += 1;
            }
        }
    }
    let manifest_path = manifest_path.ok_or("stems analyze requires a Stem Manifest path")?;
    let output_path = output_path.ok_or("stems analyze requires --output-dir NEW_DIRECTORY")?;
    let bytes = read_bounded(&manifest_path, MAX_MANIFEST_BYTES)?;
    let parsed = functone_project::reader::parse_early_stem_manifest(
        &bytes,
        JsonLimits {
            max_input_bytes: MAX_MANIFEST_BYTES,
            max_nodes: 200_000,
            ..JsonLimits::default()
        },
    )?;
    let manifest_sha = sha(&bytes);
    if selected.is_empty() {
        selected.extend(parsed.stems.iter().map(|s| s.id.clone()));
    } else {
        let requested = selected.into_iter().collect::<BTreeSet<_>>();
        for id in &requested {
            if !parsed.stems.iter().any(|stem| &stem.id == id) {
                return Err(format!("unknown Stem ID `{id}`"));
            }
        }
        selected = parsed
            .stems
            .iter()
            .filter(|stem| requested.contains(&stem.id))
            .map(|stem| stem.id.clone())
            .collect();
    }
    if selected.len() > 32 {
        return Err("Resource limit exceeded: stems requires more than 32 (limit 32)".into());
    }
    let base = fs::canonicalize(manifest_path.parent().unwrap_or(Path::new(".")))
        .map_err(|e| format!("cannot resolve Manifest directory: {e}"))?;
    let parent = output_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    if !parent.is_dir() {
        return Err(format!(
            "output parent `{}` is not a directory",
            parent.display()
        ));
    }
    if fs::symlink_metadata(&output_path).is_ok() {
        return Err(format!(
            "output directory `{}` already exists; refusing to replace it",
            output_path.display()
        ));
    }
    let stage_path = stage_path(parent)?;
    let mut stage = OutputDir {
        path: stage_path,
        files: Vec::new(),
        keep: false,
    };
    let mut records = Vec::new();
    let mut summary_rows = Vec::new();
    let mut report_bytes = 0_u64;
    let mut channel_frames = 0_u64;
    let mut spectral_work = 0_u64;
    let mut spectrum_bins = 0_u64;
    let mut folded_ids = BTreeSet::new();
    for stem in &parsed.stems {
        validate_record(stem)?;
        if !folded_ids.insert(stem.id.to_ascii_lowercase()) {
            return Err(format!(
                "Stem IDs collide on a case-insensitive filesystem: `{}`",
                stem.id
            ));
        }
    }
    for id in selected {
        let stem = parsed
            .stems
            .iter()
            .find(|s| s.id == id)
            .ok_or_else(|| format!("unknown Stem ID `{id}`"))?;
        validate_record(stem)?;
        let local_range = if let Some(spec) = options
            .windows(2)
            .find(|pair| pair[0] == "--range")
            .map(|pair| pair[1].as_str())
        {
            let range = crate::parse_frame_range(spec, stem.sample_rate)?;
            if range.end > stem.output_frames {
                return Err(format!(
                    "Range ends at frame {} beyond Stem `{}` length {}",
                    range.end, stem.id, stem.output_frames
                ));
            }
            range.start..range.end
        } else {
            0..stem.output_frames
        };
        let wav_path = base.join(&stem.file);
        let meta = fs::symlink_metadata(&wav_path)
            .map_err(|e| format!("cannot inspect Stem `{}` WAV: {e}", stem.id))?;
        if !meta.file_type().is_file() {
            return Err(format!(
                "Stem `{}` WAV must be a regular non-symlink file",
                stem.id
            ));
        }
        if meta.len() != stem.file_size_bytes {
            return Err(format!(
                "Stem `{}` file size does not match Manifest",
                stem.id
            ));
        }
        let wav = read_bounded(&wav_path, MAX_WAV_BYTES)?;
        if sha(&wav) != stem.wav_sha256 {
            return Err(format!(
                "Stem `{}` WAV SHA-256 does not match Manifest",
                stem.id
            ));
        }
        let info = functone_core::inspect_wav(&wav)
            .map_err(|e| format!("invalid WAV for Stem `{}`: {e:?}", stem.id))?;
        let expected_bits = if parsed.pcm_encoding == "pcm16" {
            16
        } else {
            24
        };
        if info.sample_rate.get() != stem.sample_rate
            || info.channels != stem.channels
            || info.frames as u64 != stem.output_frames
            || info.format.bits_per_sample() != expected_bits
        {
            return Err(format!(
                "Stem `{}` WAV shape or encoding does not match Manifest",
                stem.id
            ));
        }
        if let Some((work, bins)) = crate::analyze::spectral_batch_cost(
            local_range.end - local_range.start,
            stem.sample_rate,
            stem.channels,
            &options,
        )? {
            spectral_work = spectral_work
                .checked_add(work)
                .ok_or("Spectral work estimate overflow")?;
            if spectral_work > MAX_BATCH_SPECTRAL_WORK {
                return Err(format!(
                    "Resource limit exceeded: cumulative_spectral_work requires {spectral_work} (limit {MAX_BATCH_SPECTRAL_WORK})"
                ));
            }
            spectrum_bins = spectrum_bins
                .checked_add(bins)
                .ok_or("Spectrum output-bin estimate overflow")?;
            if spectrum_bins > MAX_BATCH_SPECTRUM_BINS {
                return Err(format!(
                    "Resource limit exceeded: cumulative_spectrum_bins requires {spectrum_bins} (limit {MAX_BATCH_SPECTRUM_BINS})"
                ));
            }
        }
        channel_frames = channel_frames
            .checked_add(
                (local_range.end - local_range.start)
                    .checked_mul(stem.channels as u64)
                    .ok_or("Analyzed channel-frame count overflow")?,
            )
            .ok_or("Analyzed channel-frame count overflow")?;
        if channel_frames > 64_000_000 {
            return Err(format!(
                "Resource limit exceeded: analyzed_channel_frames requires {channel_frames} (limit 64000000)"
            ));
        }
        let node_start_frame = stem
            .origin_frame
            .checked_add(stem.start_frame)
            .and_then(|frame| frame.checked_add(local_range.start))
            .ok_or("Stem Node-local start-frame mapping overflow")?;
        let node_end_frame = stem
            .origin_frame
            .checked_add(stem.start_frame)
            .and_then(|frame| frame.checked_add(local_range.end))
            .ok_or("Stem Node-local end-frame mapping overflow")?;
        let mut report = crate::analyze::analyze_wav_bytes(&wav_path, &wav, &options)?;
        annotate_report(
            &mut report,
            &stem.id,
            &stem.node_id,
            &stem.port_id,
            &manifest_sha,
            node_start_frame,
            node_end_frame,
        );
        let report_name = format!("{}.wav-analysis.json", stem.id);
        report_bytes = report_bytes
            .checked_add(report.len() as u64)
            .ok_or("Analysis report bytes overflow")?;
        if report_bytes > MAX_ANALYSIS_BYTES {
            return Err(format!(
                "Resource limit exceeded: analysis_json_bytes requires {report_bytes} (limit {MAX_ANALYSIS_BYTES})"
            ));
        }
        write_new(&stage.path.join(&report_name), report.as_bytes())?;
        stage.track(report_name.clone());
        let summary = summary_json(&report);
        summary_rows.push(format!("{{\"stem_id\":{},\"node_id\":{},\"port_id\":{},\"domain\":\"pcm_wav\",\"sample_rate\":{},\"channels\":{},\"frame_count\":{},\"pcm_out_of_range_count\":{},\"measurements\":{}}}", q(&stem.id), q(&stem.node_id), q(&stem.port_id), stem.sample_rate, stem.channels, local_range.end-local_range.start, stem.pcm_out_of_range_count, summary));
        records.push(Record {
            id: stem.id.clone(),
            node: stem.node_id.clone(),
            port: stem.port_id.clone(),
            hash: sha(report.as_bytes()),
            source_wav_hash: stem.wav_sha256.clone(),
            path: report_name,
            bytes: report.len() as u64,
            rate: stem.sample_rate,
            channels: stem.channels,
            frames: local_range.end - local_range.start,
            start: local_range.start,
            end: local_range.end,
            node_start: node_start_frame,
            node_end: node_end_frame,
        });
    }
    let selection = records
        .iter()
        .map(|r| q(&r.id))
        .collect::<Vec<_>>()
        .join(",");
    let record_json = records
        .iter()
        .map(Record::json)
        .collect::<Vec<_>>()
        .join(",");
    let summary = format!(
        "{{\"columns\":[\"stem_id\",\"node_id\",\"port_id\",\"domain\",\"sample_rate\",\"channels\",\"frame_count\",\"pcm_out_of_range_count\",\"measurements\"],\"rows\":[{}]}}",
        summary_rows.join(",")
    );
    let analysis_manifest = format!(
        "{{\"stem_analysis_manifest_version\":1,\"source_stem_manifest_sha256\":{},\"source_project_sha256_recorded\":{},\"graph_id\":{},\"analysis_domain\":\"pcm_wav\",\"analysis_settings\":{{\"options\":[{}]}},\"stem_selection\":[{}],\"analysis_range\":{},\"timeline_mapping\":\"WAV-local frames map to Node-local frames by the source Manifest start_frame; Effect delay/tail is not note timing\",\"records\":[{}],\"summary\":{},\"resource_summary\":{{\"analyzed_channel_frames\":{},\"spectral_work_estimate\":{},\"spectrum_output_bins\":{},\"analysis_report_bytes\":{}}},\"diagnostics\":[]}}",
        q(&manifest_sha),
        q(&parsed.project_sha256),
        q(&parsed.graph_id),
        options.iter().map(|s| q(s)).collect::<Vec<_>>().join(","),
        selection,
        options
            .windows(2)
            .find(|p| p[0] == "--range")
            .map(|p| q(&p[1]))
            .unwrap_or_else(|| "null".into()),
        record_json,
        summary,
        channel_frames,
        spectral_work,
        spectrum_bins,
        report_bytes
    );
    let total_analysis_bytes = report_bytes
        .checked_add(analysis_manifest.len() as u64)
        .ok_or("Analysis artifact byte count overflow")?;
    if total_analysis_bytes > MAX_ANALYSIS_BYTES {
        return Err(format!(
            "Resource limit exceeded: analysis_json_bytes requires {total_analysis_bytes} (limit {MAX_ANALYSIS_BYTES})"
        ));
    }
    let analysis_manifest_hash = sha(analysis_manifest.as_bytes());
    write_new(
        &stage.path.join("analysis-manifest.json"),
        analysis_manifest.as_bytes(),
    )?;
    stage.track("analysis-manifest.json".into());
    let mut output = OutputDir::create(output_path.clone())?;
    for record in &records {
        publish(&stage.path, &mut output, &record.path)?;
    }
    publish(&stage.path, &mut output, "analysis-manifest.json")?;
    output.publish();
    for name in &stage.files {
        let path = stage.path.join(name);
        if fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_file()) {
            let _ = fs::remove_file(path);
        }
    }
    stage.files.clear();
    let _ = fs::remove_dir(&stage.path);
    stage.publish();
    Ok(format!(
        "{{\"stems_analysis_report_version\":1,\"status\":\"success\",\"source_manifest_path\":{},\"source_manifest_sha256\":{},\"analysis_manifest_path\":{},\"analysis_manifest_sha256\":{},\"stem_count\":{},\"analysis_report_count\":{},\"analysis_domain\":\"pcm_wav\",\"output_total_bytes\":{},\"summary\":{},\"resource_summary\":{{\"analyzed_channel_frames\":{},\"analysis_report_bytes\":{}}},\"diagnostics\":[]}}",
        q(&manifest_path.to_string_lossy()),
        q(&manifest_sha),
        q(&output_path.join("analysis-manifest.json").to_string_lossy()),
        q(&analysis_manifest_hash),
        records.len(),
        records.len(),
        total_analysis_bytes,
        summary,
        channel_frames,
        report_bytes
    ))
}

struct Record {
    id: String,
    node: String,
    port: String,
    hash: String,
    source_wav_hash: String,
    path: String,
    bytes: u64,
    rate: u32,
    channels: usize,
    frames: u64,
    start: u64,
    end: u64,
    node_start: u64,
    node_end: u64,
}
impl Record {
    fn json(&self) -> String {
        format!(
            "{{\"stem_id\":{},\"node_id\":{},\"port_id\":{},\"domain\":\"pcm_wav\",\"source_wav_sha256\":{},\"analysis_report_path\":{},\"analysis_report_sha256\":{},\"file_size_bytes\":{},\"sample_rate\":{},\"channels\":{},\"frame_count\":{},\"range\":{{\"start_frame\":{},\"end_frame\":{},\"half_open\":true}},\"timeline_mapping\":{{\"node_start_frame\":{},\"node_end_frame\":{}}}}}",
            q(&self.id),
            q(&self.node),
            q(&self.port),
            q(&self.source_wav_hash),
            q(&self.path),
            q(&self.hash),
            self.bytes,
            self.rate,
            self.channels,
            self.frames,
            self.start,
            self.end,
            self.node_start,
            self.node_end
        )
    }
}

fn validate_record(stem: &EarlyStemManifestRecord) -> Result<(), String> {
    if stem.file != format!("{}.wav", stem.id) {
        return Err(format!(
            "Stem `{}` Manifest path must be exactly `{}.wav`",
            stem.id, stem.id
        ));
    }
    if stem.id.is_empty()
        || stem.id.len() > 64
        || !stem.id.is_ascii()
        || !stem
            .id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err(format!("invalid Manifest Stem ID `{}`", stem.id));
    }
    if stem.start_frame >= stem.end_frame {
        return Err(format!(
            "Stem `{}` has an empty or invalid output range",
            stem.id
        ));
    }
    Ok(())
}
fn read_bounded(path: &Path, limit: usize) -> Result<Vec<u8>, String> {
    let f = fs::File::open(path).map_err(|e| format!("cannot read `{}`: {e}", path.display()))?;
    let len = f.metadata().map_err(|e| e.to_string())?.len();
    if len > limit as u64 {
        return Err(format!(
            "Resource limit exceeded: input_bytes requires {len} (limit {limit})"
        ));
    }
    let mut b = Vec::with_capacity(len as usize);
    f.take(limit as u64 + 1)
        .read_to_end(&mut b)
        .map_err(|e| format!("cannot read `{}`: {e}", path.display()))?;
    if b.len() > limit {
        return Err(format!(
            "Resource limit exceeded: input_bytes exceeds {limit}"
        ));
    }
    Ok(b)
}
fn stage_path(parent: &Path) -> Result<PathBuf, String> {
    for _ in 0..32 {
        let n = NEXT_STAGE.fetch_add(1, Ordering::Relaxed);
        let p = parent.join(format!(
            ".functone-analysis-stage-{}-{n}",
            std::process::id()
        ));
        match fs::create_dir(&p) {
            Ok(()) => return Ok(p),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("cannot create staging directory: {e}")),
        }
    }
    Err("cannot allocate staging directory".into())
}
fn write_new(path: &Path, data: &[u8]) -> Result<(), String> {
    crate::output::write_atomic_new(path, data)
}
fn publish(stage: &Path, out: &mut OutputDir, name: &str) -> Result<(), String> {
    fs::hard_link(stage.join(name), out.path.join(name))
        .map_err(|e| format!("cannot publish `{name}` without replacement: {e}"))?;
    out.track(name.into());
    Ok(())
}
fn unique(seen: &mut BTreeSet<String>, key: &str) -> Result<(), String> {
    if seen.insert(key.to_owned()) {
        Ok(())
    } else {
        Err(format!("{key} may only be specified once"))
    }
}
fn value<'a>(args: &'a [String], i: usize, name: &str) -> Result<&'a str, String> {
    args.get(i + 1)
        .map(String::as_str)
        .ok_or_else(|| format!("{name} requires a value"))
}
fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn q(s: &str) -> String {
    crate::main_json_string(s)
}

pub(crate) fn summary_json(report: &str) -> String {
    let mut fields = Vec::new();
    if let Some(value) = top_level_value(report, "summary") {
        fields.push(format!("\"time_domain\":{value}"));
    }
    if let Some(spectral) = top_level_value(report, "spectral") {
        let mut spectral_fields = Vec::new();
        if let Some(value) = top_level_value(&spectral, "summary") {
            spectral_fields.push(format!("\"spectrum\":{value}"));
        }
        if let Some(features) = top_level_value(&spectral, "features") {
            if let Some(value) = top_level_value(&features, "summary") {
                spectral_fields.push(format!("\"features\":{value}"));
            }
        }
        if !spectral_fields.is_empty() {
            fields.push(format!("\"spectral\":{{{}}}", spectral_fields.join(",")));
        }
    }
    for key in ["loudness", "true_peak"] {
        if let Some(section) = top_level_value(report, key) {
            let summary = top_level_value(&section, "summary").unwrap_or(section);
            fields.push(format!("{}:{summary}", q(key)));
        }
    }
    format!("{{{}}}", fields.join(","))
}

pub(crate) fn annotate_report(
    report: &mut String,
    stem_id: &str,
    node_id: &str,
    port_id: &str,
    manifest_hash: &str,
    node_start_frame: u64,
    node_end_frame: u64,
) {
    if report.starts_with('{') {
        let prefix = format!(
            "{{\"analysis_domain\":\"pcm_wav\",\"stem\":{{\"id\":{},\"node_id\":{},\"port_id\":{}}},\"source_stem_manifest_sha256\":{},\"timeline_mapping\":{{\"node_start_frame\":{},\"node_end_frame\":{},\"coordinate_note\":\"analysis frame fields remain WAV-local\"}},",
            q(stem_id),
            q(node_id),
            q(port_id),
            q(manifest_hash),
            node_start_frame,
            node_end_frame
        );
        report.replace_range(..1, &prefix);
    }
}
fn top_level_value(input: &str, key: &str) -> Option<String> {
    let b = input.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'"' {
            i += 1;
            continue;
        }
        let ks = i + 1;
        i += 1;
        let mut esc = false;
        while i < b.len() {
            if esc {
                esc = false;
            } else if b[i] == b'\\' {
                esc = true;
            } else if b[i] == b'"' {
                break;
            }
            i += 1;
        }
        if i >= b.len() {
            return None;
        }
        let matches = &input[ks..i] == key;
        i += 1;
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if !matches || b.get(i) != Some(&b':') {
            continue;
        }
        i += 1;
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        let start = i;
        if i >= b.len() {
            return None;
        }
        if matches!(b[i], b'{' | b'[') {
            let mut depth = 0i32;
            let mut quoted = false;
            let mut escaped = false;
            while i < b.len() {
                let c = b[i];
                if quoted {
                    if escaped {
                        escaped = false;
                    } else if c == b'\\' {
                        escaped = true;
                    } else if c == b'"' {
                        quoted = false;
                    }
                } else if c == b'"' {
                    quoted = true;
                } else if matches!(c, b'{' | b'[') {
                    depth += 1;
                } else if matches!(c, b'}' | b']') {
                    depth -= 1;
                    if depth == 0 {
                        i += 1;
                        break;
                    }
                }
                i += 1;
            }
        } else {
            while i < b.len() && !matches!(b[i], b',' | b'}') {
                i += 1;
            }
        }
        return input.get(start..i).map(str::to_owned);
    }
    None
}
