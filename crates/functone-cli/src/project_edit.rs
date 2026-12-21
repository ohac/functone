use std::{
    fs,
    path::{Path, PathBuf},
};

use functone_project::{
    JsonLimits,
    model::TuningScale,
    reader::{
        apply_early_project_edits, parse_early_project_edit_request,
        read_early_sequence_composition_project,
    },
};
use sha2::{Digest, Sha256};

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let mut input = None::<PathBuf>;
    let mut edits_path = None::<PathBuf>;
    let mut output = None::<PathBuf>;
    let mut graph = "main".to_owned();
    let mut output_id = "audio".to_owned();
    let mut dry_run = false;
    let mut json = false;
    let mut profile = crate::resource_limits::ResourceProfile::Standard;
    let mut seen = std::collections::BTreeSet::new();
    let mut index = 2;
    while index < args.len() {
        let arg = args[index].as_str();
        if arg == "--help" || arg == "-h" {
            println!("{}", usage());
            return Ok(());
        }
        if matches!(
            arg,
            "--edits" | "--output" | "--graph" | "--output-id" | "--profile"
        ) {
            if !seen.insert(arg) {
                return Err(format!("{arg} may be specified once"));
            }
            let value = args
                .get(index + 1)
                .ok_or_else(|| format!("{arg} requires a value"))?;
            match arg {
                "--edits" => edits_path = Some(PathBuf::from(value)),
                "--output" => output = Some(PathBuf::from(value)),
                "--graph" => graph = value.clone(),
                "--output-id" => output_id = value.clone(),
                "--profile" => profile = crate::resource_limits::ResourceProfile::parse(value)?,
                _ => unreachable!(),
            }
            index += 2;
        } else if arg == "--dry-run" {
            if !dry_run {
                dry_run = true;
            } else {
                return Err("--dry-run may be specified once".into());
            }
            index += 1;
        } else if arg == "--json" {
            if !json {
                json = true;
            } else {
                return Err("--json may be specified once".into());
            }
            index += 1;
        } else if arg.starts_with('-') {
            return Err(format!("unknown project edit option `{arg}`"));
        } else {
            if input.replace(PathBuf::from(arg)).is_some() {
                return Err("project edit accepts one Project path".into());
            }
            index += 1;
        }
    }
    let input = input.ok_or("project edit requires an input Project path")?;
    let edits_path = edits_path.ok_or("project edit requires --edits REQUEST.json")?;
    if !dry_run && output.is_none() {
        return Err("project edit requires --output PATH unless --dry-run is used".into());
    }
    if let Some(output) = output.as_ref() {
        if output.exists() {
            return fail_report(
                json,
                "output_exists",
                &format!(
                    "output `{}` already exists; refusing to overwrite it",
                    output.display()
                ),
                &input,
                Some(output),
            );
        }
        if output == &input {
            return fail_report(
                json,
                "same_input_output",
                "output path must differ from input Project",
                &input,
                Some(output),
            );
        }
    }
    let limits = JsonLimits::default();
    let source = match read_limited(&input, limits.max_input_bytes) {
        Ok(source) => source,
        Err(error) => {
            return fail_report(
                json,
                "project_io_error",
                &format!("cannot read Project `{}`: {error}", input.display()),
                &input,
                output.as_deref(),
            );
        }
    };
    let request_bytes = match read_limited(&edits_path, limits.max_input_bytes) {
        Ok(bytes) => bytes,
        Err(error) => {
            return fail_report(
                json,
                "edit_request_io_error",
                &format!(
                    "cannot read Edit Request `{}`: {error}",
                    edits_path.display()
                ),
                &input,
                output.as_deref(),
            );
        }
    };
    let request = match parse_early_project_edit_request(&request_bytes, limits) {
        Ok(request) => request,
        Err(message) => {
            return fail_report(
                json,
                "edit_request_invalid",
                &message,
                &input,
                output.as_deref(),
            );
        }
    };
    let input_hash = hex_sha256(&source);
    if request
        .input_sha256
        .as_ref()
        .is_some_and(|expected| !expected.eq_ignore_ascii_case(&input_hash))
    {
        return fail_report(
            json,
            "input_hash_mismatch",
            "input_sha256 does not match the source Project",
            &input,
            output.as_deref(),
        );
    }
    let project = match read_early_sequence_composition_project(&source, limits, &graph, &output_id)
    {
        Ok(project) => project,
        Err(error) => {
            return fail_report(
                json,
                "project_read_failed",
                &error.to_string(),
                &input,
                output.as_deref(),
            );
        }
    };
    if !project.assets.is_empty()
        && output
            .as_ref()
            .is_some_and(|path| path.parent() != input.parent())
    {
        return fail_report(
            json,
            "asset_path_relocation",
            "Projects with Assets must be written beside the source so relative Asset paths keep their meaning",
            &input,
            output.as_deref(),
        );
    }
    let divisions = match project.tuning.scale {
        TuningScale::EqualDivisions { divisions } => Some(divisions),
        TuningScale::Ratios { .. } => None,
    };
    let (candidate, operations) =
        match apply_early_project_edits(&source, &request, limits, divisions) {
            Ok(result) => result,
            Err(message) => {
                return fail_report(json, "edit_rejected", &message, &input, output.as_deref());
            }
        };
    let limits = match profile {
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
    let input_for_assets = input.to_string_lossy();
    let (preflight, _) = match crate::sequence_render::validate_project_and_samples(
        &candidate,
        &input_for_assets,
        &graph,
        &output_id,
        &limits,
    ) {
        Ok(result) => result,
        Err(message) => {
            return fail_report(
                json,
                "candidate_validation_failed",
                &message,
                &input,
                output.as_deref(),
            );
        }
    };
    let candidate_hash = hex_sha256(&candidate);
    let saved = if dry_run {
        false
    } else {
        let destination = output.as_ref().expect("required above");
        if let Err(message) = crate::output::write_atomic_new(destination, &candidate) {
            return fail_report(
                json,
                "output_write_failed",
                &message,
                &input,
                Some(destination),
            );
        }
        true
    };
    let operation_json = request
        .operations
        .iter()
        .zip(&operations)
        .map(|(requested, operation)| {
            let note_ids = operation
                .note_ids
                .iter()
                .map(|id| q(id))
                .collect::<Vec<_>>()
                .join(",");
            format!(
                "{{\"action\":{},\"target\":{},\"selected_notes\":{},\"note_ids\":[{}],\"changed_notes\":{},\"parameters\":{},\"generated_id\":{}}}",
                q(&operation.action),
                q(&operation.target),
                operation.selected_notes,
                note_ids,
                operation.changed_notes,
                edit_parameters_json(requested),
                operation.generated_id.as_deref().map(q).unwrap_or_else(|| "null".into())
            )
        })
        .collect::<Vec<_>>()
        .join(",");
    let output_json = output
        .as_deref()
        .map(|path| q(&path.to_string_lossy()))
        .unwrap_or_else(|| "null".into());
    let report = format!(
        "{{\"edit_report_version\":1,\"status\":\"success\",\"dry_run\":{dry_run},\"input\":{{\"project\":{},\"sha256\":{}}},\"output\":{{\"path\":{},\"sha256\":{},\"saved\":{saved}}},\"selection_scope\":\"definition\",\"operation_count\":{},\"operations\":[{}],\"validation\":{{\"valid\":true,\"completion\":\"complete\",\"resource_usage\":{}}},\"diagnostics\":[]}}",
        q(&input.to_string_lossy()),
        q(&input_hash),
        output_json,
        q(&candidate_hash),
        operations.len(),
        operation_json,
        crate::resource_usage_summary_json(&preflight, &limits)
    );
    if json {
        println!("{report}");
    } else {
        println!(
            "Semantic edit {}: {} operation(s), candidate SHA-256 {}.",
            if dry_run {
                "validated (dry run)"
            } else {
                "saved"
            },
            operations.len(),
            candidate_hash
        );
        if let Some(path) = output.as_deref().filter(|_| saved) {
            println!("Output: {}", path.display());
        }
        println!("Resource profile: {}", profile.name());
    }
    Ok(())
}

fn read_limited(path: &Path, max_bytes: usize) -> std::io::Result<Vec<u8>> {
    let metadata = fs::metadata(path)?;
    if metadata.len() > max_bytes as u64 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("file is {} bytes; limit is {max_bytes}", metadata.len()),
        ));
    }
    let bytes = fs::read(path)?;
    if bytes.len() > max_bytes {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("file is {} bytes; limit is {max_bytes}", bytes.len()),
        ));
    }
    Ok(bytes)
}

fn edit_parameters_json(edit: &functone_project::reader::EarlyProjectEdit) -> String {
    use functone_project::reader::EarlyProjectEdit;
    match edit {
        EarlyProjectEdit::TransposeNotes { semitones, .. } => {
            format!("{{\"semitones\":{semitones}}}")
        }
        EarlyProjectEdit::ScaleNoteAmplitude { factor, .. } => {
            format!("{{\"factor\":{factor}}}")
        }
        EarlyProjectEdit::SetNotePan { pan, .. } => format!("{{\"pan\":{pan}}}"),
        EarlyProjectEdit::SetNoteReleaseFrames { release_frames, .. } => {
            format!("{{\"release_frames\":{release_frames}}}")
        }
        EarlyProjectEdit::SetNoteAttackFrames { attack_frames, .. } => {
            format!("{{\"attack_frames\":{attack_frames}}}")
        }
        EarlyProjectEdit::ShiftNotes { beats, .. } => format!(
            "{{\"beats\":{}}}",
            q(&format!("{}/{}", beats.numerator(), beats.denominator()))
        ),
        EarlyProjectEdit::CloneSequence {
            new_sequence_id, ..
        } => format!("{{\"new_sequence_id\":{}}}", q(new_sequence_id)),
        EarlyProjectEdit::DetachInstance {
            instance_id,
            new_sequence_id,
            ..
        } => format!(
            "{{\"instance_id\":{},\"new_sequence_id\":{}}}",
            q(instance_id),
            q(new_sequence_id)
        ),
    }
}

fn usage() -> &'static str {
    "Usage: functone project edit FILE --edits REQUEST.json [--dry-run] [--output NEW_FILE] [--graph ID] [--output-id ID] [--profile standard|large|native_authoring|native_longform] [--json]\nA non-dry run requires a new output path. Occurrence edits and Repeat splitting are not supported."
}

fn fail_report(
    json: bool,
    code: &str,
    message: &str,
    input: &Path,
    output: Option<&Path>,
) -> Result<(), String> {
    if json {
        println!(
            "{{\"edit_report_version\":1,\"status\":\"failed\",\"saved\":false,\"input\":{{\"project\":{}}},\"output\":{{\"path\":{},\"saved\":false}},\"diagnostics\":[{{\"code\":{},\"message\":{}}}]}}",
            q(&input.to_string_lossy()),
            output
                .map(|path| q(&path.to_string_lossy()))
                .unwrap_or_else(|| "null".into()),
            q(code),
            q(message)
        );
        Err(format!("{code}: {message}"))
    } else {
        Err(format!("{code}: {message}"))
    }
}

fn hex_sha256(input: &[u8]) -> String {
    let digest = Sha256::digest(input);
    let mut output = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        write!(&mut output, "{byte:02x}").expect("String write");
    }
    output
}

fn q(value: &str) -> String {
    crate::main_json_string(value)
}
