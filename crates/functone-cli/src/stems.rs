//! Bounded multi-output Node Tap rendering for native CLI users.

use std::{
    collections::BTreeSet,
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use functone_core::PcmFormat;
use functone_project::{JsonLimits, reader::parse_early_stem_request};
use sha2::{Digest, Sha256};

const MAX_REQUEST_BYTES: usize = 1024 * 1024;
const MAX_STEMS: usize = 32;
const MAX_ID_BYTES: usize = 64;
const MAX_OUTPUT_CHANNEL_FRAMES: u64 = 64_000_000;
const MAX_OUTPUT_BYTES: u64 = 256 * 1024 * 1024;
static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

struct StemOptions {
    project: PathBuf,
    request: PathBuf,
    output_dir: PathBuf,
    cache_dir: Option<PathBuf>,
    cache_max_bytes: Option<u64>,
    plugin_bundles: std::collections::BTreeMap<String, PathBuf>,
    plugin_fuel_policy: functone_plugin_host::PluginFuelPolicy,
    profile: crate::resource_limits::ResourceProfile,
    format: PcmFormat,
    range: Option<String>,
    stats: bool,
    json: bool,
    analyze: bool,
    analysis_domain: String,
    analysis_args: Vec<String>,
}

#[derive(Clone)]
struct StemRecord {
    id: String,
    node_id: String,
    port_id: String,
    node_kind: &'static str,
    operation_id: Option<String>,
    file: String,
    wav_sha256: String,
    file_size_bytes: u64,
    sample_rate: u32,
    channels: usize,
    native_frames: u64,
    start_frame: u64,
    end_frame: u64,
    internal_sample_peak: f64,
    pcm_out_of_range_count: u64,
    statistics: Option<String>,
}

struct StemAnalysisRecord {
    stem_id: String,
    node_id: String,
    port_id: String,
    domain: &'static str,
    file: String,
    sha256: String,
    bytes: u64,
    measurements: String,
    start_frame: u64,
    end_frame: u64,
    sample_rate: u32,
    channels: usize,
}

const MAX_STEM_ANALYSIS_JSON_BYTES: u64 = 32 * 1024 * 1024;
const MAX_STEM_ANALYSIS_CHANNEL_FRAMES: u64 = 64_000_000;
const MAX_STEM_ANALYSIS_SPECTRAL_WORK: u64 = 1_000_000_000;
const MAX_STEM_ANALYSIS_SPECTRUM_BINS: u64 = 65_536;

struct CreatedDirectory {
    path: PathBuf,
    files: Vec<String>,
    keep: bool,
}

impl CreatedDirectory {
    fn new(path: PathBuf) -> Result<Self, String> {
        fs::create_dir(&path).map_err(|error| {
            format!(
                "cannot create new output directory `{}`: {error}",
                path.display()
            )
        })?;
        Ok(Self {
            path,
            files: Vec::new(),
            keep: false,
        })
    }

    fn track(&mut self, name: String) {
        self.files.push(name);
    }

    fn preserve(&mut self) {
        self.keep = true;
    }
}

impl Drop for CreatedDirectory {
    fn drop(&mut self) {
        if self.keep {
            return;
        }
        for name in &self.files {
            let path = self.path.join(name);
            if fs::symlink_metadata(&path).is_ok_and(|metadata| metadata.file_type().is_file()) {
                let _ = fs::remove_file(path);
            }
        }
        let _ = fs::remove_dir(&self.path);
    }
}

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!("{}", usage());
        return Ok(());
    }
    if args.get(1).map(String::as_str) != Some("render") {
        return Err("usage: functone stems <render|analyze> ...".into());
    }
    if crate::project_v2::render_stems_if_v2(args)?.is_some() {
        return Ok(());
    }
    let options = match parse_options(args) {
        Ok(options) => options,
        Err(error) => {
            if args.iter().any(|arg| arg == "--json") {
                println!("{}", failure_report(None, None, &error));
                return Err("Stem render failed; see JSON report".into());
            }
            return Err(error);
        }
    };
    match render(options) {
        Ok(()) => Ok(()),
        Err((message, json, project, output)) => {
            if json {
                println!(
                    "{}",
                    failure_report(project.as_deref(), output.as_deref(), &message)
                );
                Err("Stem render failed; see JSON report".into())
            } else {
                Err(message)
            }
        }
    }
}

fn parse_options(args: &[String]) -> Result<StemOptions, String> {
    let mut project = None;
    let mut request = None;
    let mut output_dir = None;
    let mut cache_dir = None;
    let mut cache_max_bytes = None;
    let mut plugin_bundles = std::collections::BTreeMap::new();
    let mut plugin_fuel_policy = functone_plugin_host::PluginFuelPolicy::default();
    let mut profile = crate::resource_limits::ResourceProfile::Standard;
    let mut format = PcmFormat::Pcm24;
    let mut range = None;
    let mut stats = false;
    let mut analyze = false;
    let mut analysis_domain = "wav".to_owned();
    let mut analysis_args = Vec::new();
    let mut json = false;
    let mut seen = BTreeSet::new();
    let mut i = 2;
    while i < args.len() {
        let arg = args[i].as_str();
        if matches!(
            arg,
            "--request"
                | "--output-dir"
                | "--range"
                | "--format"
                | "--profile"
                | "--cache-dir"
                | "--cache-max-bytes"
                | "--analysis-domain"
                | "--plugin-bundle"
                | "--plugin-fuel-per-call"
                | "--plugin-fuel-per-note"
                | "--plugin-fuel-total"
        ) {
            if arg != "--plugin-bundle" && !seen.insert(arg) {
                return Err(format!("{arg} may only be specified once"));
            }
            let value = args
                .get(i + 1)
                .ok_or_else(|| format!("{arg} requires a value"))?;
            match arg {
                "--request" => request = Some(PathBuf::from(value)),
                "--output-dir" => output_dir = Some(PathBuf::from(value)),
                "--range" => range = Some(value.clone()),
                "--format" => {
                    format = match value.as_str() {
                        "pcm16" => PcmFormat::Pcm16,
                        "pcm24" => PcmFormat::Pcm24,
                        _ => return Err("--format must be pcm16 or pcm24".into()),
                    }
                }
                "--profile" => {
                    profile = crate::resource_limits::ResourceProfile::parse(value)?;
                }
                "--cache-dir" => cache_dir = Some(PathBuf::from(value)),
                "--cache-max-bytes" => {
                    let parsed = value.parse::<u64>().map_err(|_| {
                        "--cache-max-bytes must be a nonnegative u64 integer".to_owned()
                    })?;
                    crate::persistent_sequence_cache::validate_configured_capacity(parsed)?;
                    cache_max_bytes = Some(parsed);
                }
                "--analysis-domain" => {
                    analysis_domain = value.clone();
                    if !matches!(analysis_domain.as_str(), "wav" | "internal" | "both") {
                        return Err("--analysis-domain must be wav, internal, or both".into());
                    }
                }
                "--plugin-bundle" => {
                    let (id, path) = value
                        .split_once('=')
                        .ok_or("--plugin-bundle expects PLUGIN_ID=PATH")?;
                    if id.is_empty() || path.is_empty() {
                        return Err("--plugin-bundle expects non-empty PLUGIN_ID=PATH".into());
                    }
                    if plugin_bundles
                        .insert(id.to_owned(), PathBuf::from(path))
                        .is_some()
                    {
                        return Err(format!(
                            "--plugin-bundle for `{id}` was specified more than once"
                        ));
                    }
                }
                "--plugin-fuel-per-call" | "--plugin-fuel-per-note" | "--plugin-fuel-total" => {
                    let fuel = value
                        .parse::<u64>()
                        .map_err(|_| format!("{arg} must be a positive u64 integer"))?;
                    match arg {
                        "--plugin-fuel-per-call" => plugin_fuel_policy.per_call = fuel,
                        "--plugin-fuel-per-note" => plugin_fuel_policy.per_note = fuel,
                        _ => plugin_fuel_policy.per_project = fuel,
                    }
                }
                _ => unreachable!(),
            }
            i += 2;
        } else if arg == "--stats" {
            if stats {
                return Err("--stats may only be specified once".into());
            }
            stats = true;
            i += 1;
        } else if arg == "--analyze" {
            if analyze {
                return Err("--analyze may only be specified once".into());
            }
            analyze = true;
            i += 1;
        } else if matches!(
            arg,
            "--window"
                | "--silence-threshold-dbfs"
                | "--min-silence-duration"
                | "--fft-size"
                | "--fft-hop"
                | "--spectral-peaks"
                | "--spectral-window"
                | "--spectral-detail"
                | "--loudness-step"
        ) {
            let value = args
                .get(i + 1)
                .ok_or_else(|| format!("{arg} requires a value"))?;
            analysis_args.extend([arg.to_owned(), value.clone()]);
            i += 2;
        } else if matches!(
            arg,
            "--spectral" | "--spectrum-bins" | "--spectral-features" | "--loudness" | "--true-peak"
        ) {
            analysis_args.push(arg.to_owned());
            i += 1;
        } else if arg == "--preview" {
            return Err(
                "stems render does not support --preview; use --range for an Exact Range".into(),
            );
        } else if arg == "--json" {
            if json {
                return Err("--json may only be specified once".into());
            }
            json = true;
            i += 1;
        } else if arg.starts_with('-') {
            return Err(format!("unknown stems render option `{arg}`"));
        } else {
            if project.replace(PathBuf::from(arg)).is_some() {
                return Err("stems render accepts one Project path".into());
            }
            i += 1;
        }
    }
    if !analyze && (!analysis_args.is_empty() || seen.contains("--analysis-domain")) {
        return Err("analysis options and --analysis-domain require --analyze".into());
    }
    if cache_max_bytes.is_some() && cache_dir.is_none() {
        return Err("--cache-max-bytes requires --cache-dir".into());
    }
    plugin_fuel_policy
        .validate()
        .map_err(|error| error.to_string())?;
    Ok(StemOptions {
        project: project.ok_or("stems render requires an input Project path")?,
        request: request.ok_or("stems render requires --request REQUEST.json")?,
        output_dir: output_dir.ok_or("stems render requires --output-dir DIRECTORY")?,
        cache_dir,
        cache_max_bytes,
        plugin_bundles,
        plugin_fuel_policy,
        profile,
        format,
        range,
        stats,
        json,
        analyze,
        analysis_domain,
        analysis_args,
    })
}

fn render(options: StemOptions) -> Result<(), (String, bool, Option<PathBuf>, Option<PathBuf>)> {
    let fail = |error: String| {
        Err((
            error,
            options.json,
            Some(options.project.clone()),
            Some(options.output_dir.clone()),
        ))
    };
    if fs::symlink_metadata(&options.output_dir).is_ok() {
        return fail(format!(
            "output directory `{}` already exists; refusing to replace it",
            options.output_dir.display()
        ));
    }
    let parent = options
        .output_dir
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    if !parent.is_dir() {
        return fail(format!(
            "output parent `{}` is not a directory",
            parent.display()
        ));
    }
    let request_bytes = match read_limited(&options.request, MAX_REQUEST_BYTES) {
        Ok(bytes) => bytes,
        Err(error) => return fail(error),
    };
    let request = match parse_early_stem_request(
        &request_bytes,
        JsonLimits {
            max_input_bytes: MAX_REQUEST_BYTES,
            ..JsonLimits::default()
        },
    ) {
        Ok(request) => request,
        Err(error) => return fail(format!("invalid Stem Request: {error}")),
    };
    if request.stems.len() > MAX_STEMS {
        return fail("Resource limit exceeded: stems requires more than 32 (limit 32)".into());
    }
    if let Err(error) = validate_stem_ids(&request.stems) {
        return fail(error);
    }
    let project_bytes = match read_limited(&options.project, JsonLimits::default().max_input_bytes)
    {
        Ok(bytes) => bytes,
        Err(error) => return fail(error),
    };
    let project_hash = sha256(&project_bytes);
    let request_hash = sha256(&request_bytes);
    let summary = match functone_project::reader::inspect_early_project(
        &project_bytes,
        JsonLimits::default(),
    ) {
        Ok(summary) => summary,
        Err(error) => return fail(format!("cannot inspect Project: {error}")),
    };
    let plugin_authorization = match crate::plugin::authorize_project_with_policy(
        &project_bytes,
        &request.graph_id,
        "audio",
        &options.plugin_bundles,
        options.plugin_fuel_policy,
    ) {
        Ok(authorization) => authorization,
        Err(error) => return fail(error),
    };
    let Some(sample_rate) = summary.sample_rate else {
        return fail("Project sample rate is unavailable".into());
    };
    let range = match options
        .range
        .as_deref()
        .map(|range| crate::parse_frame_range(range, sample_rate))
        .transpose()
    {
        Ok(range) => range,
        Err(error) => return fail(error),
    };
    let selections = request
        .stems
        .iter()
        .map(|stem| (stem.node_id.clone(), stem.port_id.clone()))
        .collect::<Vec<_>>();
    let limits = match options.profile {
        crate::resource_limits::ResourceProfile::Standard => {
            crate::resource_limits::ResourceLimits::standard()
        }
        crate::resource_limits::ResourceProfile::Large => {
            crate::resource_limits::ResourceLimits::large()
        }
        crate::resource_limits::ResourceProfile::NativeAuthoring => {
            crate::resource_limits::ResourceLimits::native_authoring()
        }
        crate::resource_limits::ResourceProfile::NativeLongform => {
            crate::resource_limits::ResourceLimits::native_longform()
        }
    };
    let stage_path = match create_unique_sibling(parent, "functone-stems-stage") {
        Ok(path) => path,
        Err(error) => return fail(error),
    };
    let mut stage = CreatedDirectory {
        path: stage_path,
        files: Vec::new(),
        keep: false,
    };
    let mut records = Vec::with_capacity(request.stems.len());
    let mut total_channel_frames = 0_u64;
    let mut total_file_bytes = 0_u64;
    let mut analysis_records = Vec::<StemAnalysisRecord>::new();
    let mut total_analysis_bytes = 0_u64;
    let mut total_analysis_channel_frames = 0_u64;
    let mut total_spectral_work = 0_u64;
    let mut total_spectrum_bins = 0_u64;
    let (plan, cache_stats) = match crate::project_render::render_node_outputs(
        crate::project_render::NodeOutputsRequest {
            input: &project_bytes,
            input_path: &options.project.to_string_lossy(),
            graph_name: &request.graph_id,
            output_name: "audio",
            selections: &selections,
            limits: &limits,
            format: options.format,
            range,
            cache_dir: options.cache_dir.clone(),
            cache_max_bytes: options.cache_max_bytes,
            plugin_authorization: plugin_authorization.clone(),
        },
        |wav, node, internal_audio| {
            let stem = &request.stems[records.len()];
            let out_frames = node.end_frame - node.start_frame;
            let channel_frames = out_frames
                .checked_mul(node.channels as u64)
                .ok_or("Resource limit exceeded: output_channel_frames overflows u64")?;
            total_channel_frames = total_channel_frames
                .checked_add(channel_frames)
                .ok_or("Resource limit exceeded: output_channel_frames overflows u64")?;
            if total_channel_frames > MAX_OUTPUT_CHANNEL_FRAMES {
                return Err(format!(
                    "Resource limit exceeded: output_channel_frames requires {total_channel_frames} (limit {MAX_OUTPUT_CHANNEL_FRAMES})"
                ));
            }
            let size = u64::try_from(wav.len()).map_err(|_| "WAV size exceeds u64")?;
            total_file_bytes = total_file_bytes
                .checked_add(size)
                .ok_or("Resource limit exceeded: output_wav_bytes overflows u64")?;
            if total_file_bytes > MAX_OUTPUT_BYTES {
                return Err(format!(
                    "Resource limit exceeded: output_wav_bytes requires {total_file_bytes} (limit {MAX_OUTPUT_BYTES})"
                ));
            }
            let file = format!("{}.wav", stem.id);
            let path = stage.path.join(&file);
            crate::output::write_atomic_new(&path, &wav)?;
            stage.track(file.clone());
            let (hash, stats_json) = if options.stats {
                let (_, _, stats) =
                    crate::stats_for_wav_bytes(&wav, &path).map_err(|error| error.to_string())?;
                (sha256(&wav), Some(stats))
            } else {
                (sha256(&wav), None)
            };
            if options.analyze {
                let domain_count = analysis_domains(&options.analysis_domain).len() as u64;
                let analysis_frames = channel_frames
                    .checked_mul(domain_count)
                    .ok_or("Resource limit exceeded: analysis_channel_frames overflows u64")?;
                total_analysis_channel_frames = total_analysis_channel_frames
                    .checked_add(analysis_frames)
                    .ok_or("Resource limit exceeded: analysis_channel_frames overflows u64")?;
                if total_analysis_channel_frames > MAX_STEM_ANALYSIS_CHANNEL_FRAMES {
                    return Err(format!(
                        "Resource limit exceeded: analysis_channel_frames requires {total_analysis_channel_frames} (limit {MAX_STEM_ANALYSIS_CHANNEL_FRAMES})"
                    ));
                }
                if let Some((work, bins)) = crate::analyze::spectral_batch_cost(
                    out_frames,
                    node.sample_rate,
                    node.channels,
                    &options.analysis_args,
                )? {
                    let multiplied_work = work
                        .checked_mul(domain_count)
                        .ok_or("Resource limit exceeded: spectral_work_estimate overflows u64")?;
                    total_spectral_work = total_spectral_work
                        .checked_add(multiplied_work)
                        .ok_or("Resource limit exceeded: spectral_work_estimate overflows u64")?;
                    if total_spectral_work > MAX_STEM_ANALYSIS_SPECTRAL_WORK {
                        return Err(format!(
                            "Resource limit exceeded: cumulative_spectral_work requires {total_spectral_work} (limit {MAX_STEM_ANALYSIS_SPECTRAL_WORK})"
                        ));
                    }
                    total_spectrum_bins =
                        total_spectrum_bins
                            .checked_add(bins.checked_mul(domain_count).ok_or(
                                "Resource limit exceeded: spectrum_output_bins overflows u64",
                            )?)
                            .ok_or("Resource limit exceeded: spectrum_output_bins overflows u64")?;
                    if total_spectrum_bins > MAX_STEM_ANALYSIS_SPECTRUM_BINS {
                        return Err(format!(
                            "Resource limit exceeded: cumulative_spectrum_bins requires {total_spectrum_bins} (limit {MAX_STEM_ANALYSIS_SPECTRUM_BINS})"
                        ));
                    }
                }
                for domain in analysis_domains(&options.analysis_domain) {
                    let mut analysis = match domain {
                        "wav" => {
                            crate::analyze::analyze_wav_bytes(&path, &wav, &options.analysis_args)?
                        }
                        "internal" => crate::analyze::analyze_internal_buffer(
                            internal_audio,
                            node.sample_rate,
                            0,
                            node.start_frame..node.end_frame,
                            &options.analysis_args,
                        )?,
                        _ => unreachable!(),
                    };
                    decorate_render_analysis(
                        &mut analysis,
                        domain,
                        &stem.id,
                        &stem.node_id,
                        &stem.port_id,
                        &project_hash,
                        &request_hash,
                    );
                    total_analysis_bytes = total_analysis_bytes
                        .checked_add(analysis.len() as u64)
                        .ok_or("Analysis report byte count overflow")?;
                    if total_analysis_bytes > MAX_STEM_ANALYSIS_JSON_BYTES {
                        return Err(format!(
                            "Resource limit exceeded: analysis_json_bytes requires {total_analysis_bytes} (limit {MAX_STEM_ANALYSIS_JSON_BYTES})"
                        ));
                    }
                    let suffix = if domain == "wav" {
                        "wav-analysis"
                    } else {
                        "internal-analysis"
                    };
                    let analysis_file = format!("{}.{}.json", stem.id, suffix);
                    crate::output::write_atomic_new(
                        &stage.path.join(&analysis_file),
                        analysis.as_bytes(),
                    )?;
                    stage.track(analysis_file.clone());
                    analysis_records.push(StemAnalysisRecord {
                        stem_id: stem.id.clone(),
                        node_id: stem.node_id.clone(),
                        port_id: stem.port_id.clone(),
                        domain: if domain == "wav" {
                            "pcm_wav"
                        } else {
                            "internal_q4_28"
                        },
                        file: analysis_file,
                        sha256: sha256(analysis.as_bytes()),
                        bytes: analysis.len() as u64,
                        measurements: crate::stems_analysis::summary_json(&analysis),
                        start_frame: node.start_frame,
                        end_frame: node.end_frame,
                        sample_rate: node.sample_rate,
                        channels: node.channels,
                    });
                }
            }
            records.push(StemRecord {
                id: stem.id.clone(),
                node_id: stem.node_id.clone(),
                port_id: stem.port_id.clone(),
                node_kind: node.node_kind,
                operation_id: node.operation_id,
                file,
                wav_sha256: hash,
                file_size_bytes: size,
                sample_rate: node.sample_rate,
                channels: node.channels,
                native_frames: node.native_frames,
                start_frame: node.start_frame,
                end_frame: node.end_frame,
                internal_sample_peak: node.internal_sample_peak,
                pcm_out_of_range_count: node.pcm_out_of_range_count,
                statistics: stats_json,
            });
            Ok(())
        },
    ) {
        Ok(result) => result,
        Err(error) => return fail(error),
    };
    if records.len() != request.stems.len() {
        return fail("multi-output render did not produce every requested artifact".into());
    }
    let resources = crate::resource_usage_summary_json(&plan, &limits);
    let plugin_fuel = plugin_fuel_usage_json(&plugin_authorization.fuel_usage());
    let manifest = manifest_json(ManifestInput {
        project_hash: &project_hash,
        request_hash: &request_hash,
        graph_id: &request.graph_id,
        options: &options,
        range,
        records: &records,
        resources: &resources,
        cache: cache_stats,
        plugin_fuel: &plugin_fuel,
    });
    let manifest_hash = sha256(manifest.as_bytes());
    if let Err(error) =
        crate::output::write_atomic_new(&stage.path.join("manifest.json"), manifest.as_bytes())
    {
        return fail(error);
    }
    stage.track("manifest.json".into());
    let analysis_manifest = if options.analyze {
        let report_records = analysis_records.iter().map(|record| format!("{{\"stem_id\":{},\"node_id\":{},\"port_id\":{},\"domain\":{},\"source_wav_sha256\":{},\"analysis_report_path\":{},\"analysis_report_sha256\":{},\"file_size_bytes\":{},\"sample_rate\":{},\"channels\":{},\"frame_count\":{},\"range\":{{\"start_frame\":{},\"end_frame\":{},\"half_open\":true}},\"timeline_mapping\":{{\"node_start_frame\":{},\"node_end_frame\":{}}}}}", q(&record.stem_id), q(&record.node_id), q(&record.port_id), q(record.domain), if record.domain == "pcm_wav" { q(records.iter().find(|stem| stem.id == record.stem_id).map(|stem| stem.wav_sha256.as_str()).unwrap_or("")) } else { "null".to_owned() }, q(&record.file), q(&record.sha256), record.bytes, record.sample_rate, record.channels, record.end_frame-record.start_frame, record.start_frame, record.end_frame, record.start_frame, record.end_frame)).collect::<Vec<_>>().join(",");
        let summary_records = analysis_records.iter().map(|record| format!("{{\"stem_id\":{},\"node_id\":{},\"port_id\":{},\"domain\":{},\"measurements\":{}}}", q(&record.stem_id), q(&record.node_id), q(&record.port_id), q(record.domain), record.measurements)).collect::<Vec<_>>().join(",");
        let stem_selection = request
            .stems
            .iter()
            .map(|stem| q(&stem.id))
            .collect::<Vec<_>>()
            .join(",");
        let manifest = format!(
            "{{\"stem_analysis_manifest_version\":1,\"source_stem_manifest_sha256\":{},\"source_project_sha256_recorded\":{},\"graph_id\":{},\"analysis_domain\":{},\"analysis_settings\":{{\"options\":[{}]}},\"stem_selection\":[{}],\"analysis_range\":{{\"coordinate\":\"node_local_frames\",\"basis\":\"each emitted Stem range\"}},\"timeline_mapping\":\"Each Report is WAV-local for pcm_wav and Node-local for internal_q4_28; Effect delay/tail is not Note timing\",\"records\":[{}],\"summary\":{{\"records\":[{}]}},\"resource_summary\":{{\"analyzed_channel_frames\":{},\"spectral_work_estimate\":{},\"spectrum_output_bins\":{},\"analysis_report_bytes\":{}}},\"diagnostics\":[]}}",
            q(&manifest_hash),
            q(&project_hash),
            q(&request.graph_id),
            q(analysis_domain_id(&options.analysis_domain)),
            options
                .analysis_args
                .iter()
                .map(|arg| q(arg))
                .collect::<Vec<_>>()
                .join(","),
            stem_selection,
            report_records,
            summary_records,
            total_analysis_channel_frames,
            total_spectral_work,
            total_spectrum_bins,
            total_analysis_bytes
        );
        let Some(analysis_bytes) = total_analysis_bytes.checked_add(manifest.len() as u64) else {
            return fail("Analysis artifact byte count overflow".into());
        };
        if analysis_bytes > MAX_STEM_ANALYSIS_JSON_BYTES {
            return fail(format!(
                "Resource limit exceeded: analysis_json_bytes requires {analysis_bytes} (limit {MAX_STEM_ANALYSIS_JSON_BYTES})"
            ));
        }
        if let Err(error) = crate::output::write_atomic_new(
            &stage.path.join("analysis-manifest.json"),
            manifest.as_bytes(),
        ) {
            return fail(error);
        }
        stage.track("analysis-manifest.json".into());
        Some((sha256(manifest.as_bytes()), analysis_bytes))
    } else {
        None
    };

    // Exclusive directory creation prevents replacing an existing destination.
    // WAV and reports are published first; Manifest is the completion marker.
    let mut publication = match CreatedDirectory::new(options.output_dir.clone()) {
        Ok(directory) => directory,
        Err(error) => return fail(error),
    };
    for record in &records {
        if let Err(error) = publish_link(&stage.path, &mut publication, &record.file) {
            return fail(error);
        }
    }
    for record in &analysis_records {
        if let Err(error) = publish_link(&stage.path, &mut publication, &record.file) {
            return fail(error);
        }
    }
    if analysis_manifest.is_some() {
        if let Err(error) = publish_link(&stage.path, &mut publication, "analysis-manifest.json") {
            return fail(error);
        }
    }
    if let Err(error) = publish_link(&stage.path, &mut publication, "manifest.json") {
        return fail(error);
    }
    publication.preserve();
    stage.preserve();
    cleanup_stage(&mut stage);

    let report = success_report(
        &options,
        &manifest_hash,
        total_file_bytes
            .saturating_add(manifest.len() as u64)
            .saturating_add(total_analysis_bytes)
            .saturating_add(analysis_manifest.as_ref().map_or(0, |(_, bytes)| *bytes)),
        &records,
        &crate::resource_usage_summary_json(&plan, &limits),
        cache_stats,
        analysis_manifest
            .as_ref()
            .map(|(hash, bytes)| (hash.as_str(), *bytes, analysis_records.len())),
    );
    if options.json {
        println!("{report}");
    } else {
        println!(
            "Rendered {} Node Tap(s) into {} ({} WAV bytes, Manifest SHA-256 {})",
            records.len(),
            options.output_dir.display(),
            total_file_bytes,
            manifest_hash
        );
        if options.stats {
            for record in &records {
                println!(
                    "{}: {}",
                    record.id,
                    record.statistics.as_deref().unwrap_or("stats unavailable")
                );
            }
        }
    }
    Ok(())
}

fn publish_link(stage: &Path, output: &mut CreatedDirectory, name: &str) -> Result<(), String> {
    fs::hard_link(stage.join(name), output.path.join(name)).map_err(|error| {
        format!("cannot publish `{name}` without replacing an existing file: {error}")
    })?;
    output.track(name.to_owned());
    Ok(())
}

fn cleanup_stage(stage: &mut CreatedDirectory) {
    for name in &stage.files {
        let path = stage.path.join(name);
        if fs::symlink_metadata(&path).is_ok_and(|metadata| metadata.file_type().is_file()) {
            let _ = fs::remove_file(path);
        }
    }
    stage.files.clear();
    let _ = fs::remove_dir(&stage.path);
    stage.keep = true;
}

fn create_unique_sibling(parent: &Path, prefix: &str) -> Result<PathBuf, String> {
    for _ in 0..32 {
        let id = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
        let candidate = parent.join(format!(".{prefix}-{}-{id}", std::process::id()));
        match fs::create_dir(&candidate) {
            Ok(()) => return Ok(candidate),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(format!("cannot create temporary render directory: {error}")),
        }
    }
    Err("could not allocate a unique temporary render directory".into())
}

fn validate_stem_ids(stems: &[functone_project::reader::EarlyStemSelection]) -> Result<(), String> {
    if stems.is_empty() {
        return Err("stems must not be empty".into());
    }
    if stems.len() > MAX_STEMS {
        return Err("Resource limit exceeded: stems requires 33 (limit 32)".into());
    }
    let mut ids = BTreeSet::new();
    let mut folded = BTreeSet::new();
    for stem in stems {
        let id = stem.id.as_str();
        if id.is_empty()
            || id.len() > MAX_ID_BYTES
            || !id.is_ascii()
            || !id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
        {
            return Err(format!(
                "invalid Stem ID `{id}`: use 1..={MAX_ID_BYTES} ASCII letters, digits, `_`, or `-`"
            ));
        }
        if !ids.insert(id) {
            return Err(format!("duplicate Stem ID `{id}`"));
        }
        if !folded.insert(id.to_ascii_lowercase()) {
            return Err(format!(
                "Stem IDs collide on a case-insensitive filesystem: `{id}`"
            ));
        }
        let upper = id.to_ascii_uppercase();
        if matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || (upper.len() == 4
                && (upper.starts_with("COM") || upper.starts_with("LPT"))
                && matches!(upper.as_bytes()[3], b'1'..=b'9'))
        {
            return Err(format!("Stem ID `{id}` is a reserved Windows device name"));
        }
    }
    Ok(())
}

fn read_limited(path: &Path, limit: usize) -> Result<Vec<u8>, String> {
    let file = fs::File::open(path)
        .map_err(|error| format!("cannot read `{}`: {error}", path.display()))?;
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("cannot read `{}`: {error}", path.display()))?;
    if bytes.len() > limit {
        return Err(format!(
            "Resource limit exceeded: input_bytes requires more than {limit} (limit {limit}); input `{}`",
            path.display()
        ));
    }
    Ok(bytes)
}

fn sha256(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut output = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        write!(&mut output, "{byte:02x}").expect("String write");
    }
    output
}

struct ManifestInput<'a> {
    project_hash: &'a str,
    request_hash: &'a str,
    graph_id: &'a str,
    options: &'a StemOptions,
    range: Option<crate::sequence_render::FrameRange>,
    records: &'a [StemRecord],
    resources: &'a str,
    cache: functone_dsp::CacheStats,
    plugin_fuel: &'a str,
}

fn manifest_json(input: ManifestInput<'_>) -> String {
    let ManifestInput {
        project_hash,
        request_hash,
        graph_id,
        options,
        range,
        records,
        resources,
        cache,
        plugin_fuel,
    } = input;
    let stems = records.iter().map(|record| {
        format!(
            "{{\"id\":{},\"kind\":\"node_tap\",\"node_id\":{},\"port_id\":{},\"node_kind\":{},\"operation_id\":{},\"file\":{},\"wav_sha256\":{},\"file_size_bytes\":{},\"sample_rate\":{},\"channels\":{},\"native_frames\":{},\"origin_frame\":0,\"start_frame\":{},\"end_frame\":{},\"output_frames\":{},\"internal_sample_peak\":{},\"pcm_out_of_range_count\":{},\"statistics\":{}}}",
            q(&record.id), q(&record.node_id), q(&record.port_id), q(record.node_kind),
            record.operation_id.as_deref().map(q).unwrap_or_else(|| "null".into()),
            q(&record.file), q(&record.wav_sha256), record.file_size_bytes, record.sample_rate,
            record.channels, record.native_frames, record.start_frame, record.end_frame,
            record.end_frame - record.start_frame, record.internal_sample_peak,
            record.pcm_out_of_range_count, record.statistics.as_deref().unwrap_or("null")
        )
    }).collect::<Vec<_>>().join(",");
    format!(
        "{{\"stem_manifest_version\":1,\"project_sha256\":{},\"request_sha256\":{},\"graph_id\":{},\"render_mode\":{},\"resource_profile\":{},\"pcm_encoding\":{},\"range\":{},\"stems\":[{}],\"resource_usage\":{},\"plugin_fuel\":{},\"evaluation\":{{\"graph_lowerings\":1,\"cache_hits\":{},\"cache_misses\":{},\"cache_renders\":{}}},\"reconstruction\":{{\"status\":\"not_guaranteed\",\"reason\":\"arbitrary_node_taps\"}},\"diagnostics\":[],\"constraints\":[\"node_tap is not Solo Render or Mix Contribution\",\"Project hash does not identify external Asset contents\",\"WAV outputs may not be additively reconstructible\"]}}",
        q(project_hash),
        q(request_hash),
        q(graph_id),
        q(if range.is_some() {
            "exact_range"
        } else {
            "full"
        }),
        q(options.profile.name()),
        q(match options.format {
            PcmFormat::Pcm16 => "pcm16",
            PcmFormat::Pcm24 => "pcm24",
        }),
        range.map_or_else(
            || "null".into(),
            |range| format!(
                "{{\"start_frame\":{},\"end_frame\":{},\"half_open\":true}}",
                range.start, range.end
            )
        ),
        stems,
        resources,
        plugin_fuel,
        cache.hits,
        cache.misses,
        cache.renders
    )
}

fn plugin_fuel_usage_json(usage: &functone_plugin_host::PluginFuelUsage) -> String {
    format!(
        "{{\"total_consumed\":{},\"guest_call_count\":{},\"process_call_count\":{},\"instance_count\":{},\"create_fuel\":{},\"process_fuel\":{},\"reset_fuel\":{},\"destroy_fuel\":{},\"allocation_fuel\":{},\"other_fuel\":{},\"engine_creation_nanoseconds\":{},\"module_compile_nanoseconds\":{},\"instance_initialization_nanoseconds\":{},\"engine_creation_count\":{},\"module_compile_count\":{},\"module_cache_hits\":{},\"module_cache_misses\":{},\"module_cache_evictions\":{},\"module_cache_entries\":{},\"module_cache_bytes\":{}}}",
        usage.total_consumed,
        usage.guest_call_count,
        usage.process_call_count,
        usage.instance_count,
        usage.create_fuel,
        usage.process_fuel,
        usage.reset_fuel,
        usage.destroy_fuel,
        usage.allocation_fuel,
        usage.other_fuel,
        usage.engine_creation_nanoseconds,
        usage.module_compile_nanoseconds,
        usage.instance_initialization_nanoseconds,
        usage.engine_creation_count,
        usage.module_compile_count,
        usage.module_cache_hits,
        usage.module_cache_misses,
        usage.module_cache_evictions,
        usage.module_cache_entries,
        usage.module_cache_bytes
    )
}

fn success_report(
    options: &StemOptions,
    manifest_hash: &str,
    bytes: u64,
    records: &[StemRecord],
    resources: &str,
    cache: functone_dsp::CacheStats,
    analysis: Option<(&str, u64, usize)>,
) -> String {
    let outputs = records.iter().map(|r| format!("{{\"id\":{},\"file\":{},\"wav_sha256\":{},\"file_size_bytes\":{},\"statistics\":{}}}", q(&r.id), q(&r.file), q(&r.wav_sha256), r.file_size_bytes, r.statistics.as_deref().unwrap_or("null"))).collect::<Vec<_>>().join(",");
    let analysis_json = analysis.map_or_else(String::new, |(hash, bytes, count)| format!(",\"analysis\":{{\"analysis_manifest_path\":{},\"analysis_manifest_sha256\":{},\"analysis_report_count\":{},\"analysis_artifact_bytes\":{}}}", q(&options.output_dir.join("analysis-manifest.json").to_string_lossy()), q(hash), count, bytes));
    format!(
        "{{\"stems_render_report_version\":1,\"status\":\"success\",\"output_dir\":{},\"manifest_path\":{},\"manifest_sha256\":{},\"stem_count\":{},\"artifact_output_total_bytes\":{},\"outputs\":[{}],\"resource_usage\":{},\"evaluation\":{{\"graph_lowerings\":1,\"cache_hits\":{},\"cache_misses\":{},\"cache_renders\":{}}},\"diagnostics\":[]{} }}",
        q(&options.output_dir.to_string_lossy()),
        q(&options.output_dir.join("manifest.json").to_string_lossy()),
        q(manifest_hash),
        records.len(),
        bytes,
        outputs,
        resources,
        cache.hits,
        cache.misses,
        cache.renders,
        analysis_json
    )
}

fn failure_report(project: Option<&Path>, output: Option<&Path>, message: &str) -> String {
    let (code, fields) = if let Some(details) = plugin_fuel_diagnostic_json(message) {
        ("plugin_fuel_exhausted", format!(",\"details\":{details}"))
    } else if let Some(detail) = message.strip_prefix("Resource limit exceeded: ") {
        let resource = detail
            .split_whitespace()
            .next()
            .unwrap_or("resource")
            .trim_end_matches(':');
        let required = detail
            .split_once("requires ")
            .map(|(_, tail)| tail)
            .unwrap_or("");
        if let Some((used, rest)) = required.split_once(" (limit ") {
            let used = used
                .split_whitespace()
                .next()
                .unwrap_or(used)
                .parse::<u64>()
                .ok();
            let limit = rest
                .split(')')
                .next()
                .and_then(|value| value.parse::<u64>().ok());
            (
                "resource_limit_exceeded",
                format!(
                    ",\"resource\":{},\"used\":{},\"limit\":{}",
                    q(resource),
                    used.map_or_else(|| "null".into(), |v| v.to_string()),
                    limit.map_or_else(|| "null".into(), |v| v.to_string())
                ),
            )
        } else {
            (
                "resource_limit_exceeded",
                format!(",\"resource\":{}", q(resource)),
            )
        }
    } else if message.contains("already exists") || message.contains("without replacing") {
        ("output_conflict", String::new())
    } else if message.starts_with("invalid Stem Request")
        || message.starts_with("unsupported Stem Request")
        || message.starts_with("unknown Stem Request")
        || message.contains("Stem ID")
        || message.contains("stems must")
    {
        ("invalid_stem_request", String::new())
    } else if message.contains("does not exist")
        || message.contains("has no Node")
        || message.contains("Node Output Port")
        || message.contains("not supported by the primitive Graph renderer")
    {
        ("invalid_node_output_selection", String::new())
    } else {
        ("stem_render_failed", String::new())
    };
    format!(
        "{{\"stems_render_report_version\":1,\"status\":\"failed\",\"input_project\":{},\"output_dir\":{},\"manifest_path\":null,\"stem_count\":0,\"artifact_output_total_bytes\":0,\"diagnostics\":[{{\"code\":{},\"severity\":\"error\",\"message\":{}{}}}]}}",
        project.map_or_else(|| "null".into(), |path| q(&path.to_string_lossy())),
        output.map_or_else(|| "null".into(), |path| q(&path.to_string_lossy())),
        q(code),
        q(message),
        fields
    )
}

fn plugin_fuel_diagnostic_json(message: &str) -> Option<String> {
    let marker = "PLUGIN_FUEL_DIAGNOSTIC=";
    let start = message.find(marker)? + marker.len();
    let value: serde_json::Value = serde_json::from_str(message[start..].trim()).ok()?;
    (value.get("code")?.as_str()? == "plugin_fuel_exhausted").then(|| value.to_string())
}

fn q(value: &str) -> String {
    crate::main_json_string(value)
}

fn analysis_domains(value: &str) -> Vec<&'static str> {
    match value {
        "wav" => vec!["wav"],
        "internal" => vec!["internal"],
        "both" => vec!["wav", "internal"],
        _ => Vec::new(),
    }
}

fn analysis_domain_id(value: &str) -> &'static str {
    match value {
        "wav" => "pcm_wav",
        "internal" => "internal_q4_28",
        "both" => "both",
        _ => "unknown",
    }
}

fn decorate_render_analysis(
    report: &mut String,
    domain: &str,
    stem_id: &str,
    node_id: &str,
    port_id: &str,
    project_hash: &str,
    request_hash: &str,
) {
    if !report.starts_with('{') {
        return;
    }
    let domain_field = if domain == "internal" {
        String::new()
    } else {
        "\"analysis_domain\":\"pcm_wav\",".to_owned()
    };
    let prefix = format!(
        "{{{domain_field}\"stem\":{{\"id\":{},\"node_id\":{},\"port_id\":{}}},\"render_provenance\":{{\"project_sha256\":{},\"request_sha256\":{},\"kind\":\"node_tap\"}},",
        q(stem_id),
        q(node_id),
        q(port_id),
        q(project_hash),
        q(request_hash)
    );
    report.replace_range(..1, &prefix);
}

pub(crate) fn usage() -> &'static str {
    "Render and analyze several top-level Audio Node Taps with shared Project preparation and Runtime Cache.\nUsage: functone stems render FILE --request REQUEST.json --output-dir NEW_DIRECTORY [--range START:END] [--format pcm16|pcm24] [--profile standard|large|native_authoring|native_longform] [--cache-dir DIR] [--cache-max-bytes N] [--plugin-block-frames 256|512|1024|2048|4096] [--plugin-data-root DIR] [--plugin-diagnostics] [--plugin-bundle ID=PATH]... [--plugin-fuel-per-call N] [--plugin-fuel-per-note N] [--plugin-fuel-total N] [--stats] [--analyze [--analysis-domain wav|internal|both] [analysis options]] [--json]\nFull render is default. --range is a common exact half-open frame range: full DSP history is rendered and only the selected Q4.28 range is encoded. Preview is unsupported. ABI v1 per-call Fuel remains fixed at 10,000,000 by default. ABI v2 Create/Reset/Destroy/Alloc use 10,000,000; Process uses a block-aware default of 10,000,000 plus 2,500,000 per actual Process frame, capped at 1,000,000,000. Explicit --plugin-fuel-per-call selects a fixed budget for every ABI v2 Guest call. Instance and Project totals remain finite. Stateful Project uses one common block ceiling across each selected dependency closure; Manifest caps may lower the effective size. --json reports requested/effective block frames and Fuel policy. Project v2 Audio Graph Stems may be Mono or Stereo as declared by each target Manifest; each target has independent persistent Guest state. Project v3 also accepts Manifest v3 static Data: inline UTF-8/Base64, explicitly authorized local files via --plugin-data-root, and Manifest-declared SHA-256-pinned Bundle files. File bytes are resolved once before Create and reused for the Render. `--plugin-diagnostics` opts into bounded Fuel percentiles and Host-observed Guest Linear Memory and emits JSON. Fuel is not a wall-clock timeout. --cache-dir reuses eligible Sequence Renderer Q4.28 outputs shared with full and Node Output renders; --cache-max-bytes defaults to 1 GiB. --plugin-bundle explicitly authorizes referenced Plugin Sources and requires a Native build with plugin-wasmtime. Outputs are node_tap observations, not Solo Render or Mix Contribution. --analyze is opt-in; wav is the default domain. Internal Loudness/True Peak currently return an explicit unsupported error. The directory is new-only; manifests are completion markers."
}
