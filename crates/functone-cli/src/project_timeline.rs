use std::{fs, path::PathBuf};

use functone_project::{JsonLimits, reader::read_early_sequence_composition_project};

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let mut path = None;
    let mut graph = "main".to_owned();
    let mut output = "audio".to_owned();
    let mut renderer = None;
    let mut sequence = None;
    let mut frame_range = None;
    let mut beat_range = None;
    let mut onset = false;
    let mut limit = 256usize;
    let mut include = false;
    let mut json = false;
    let mut profile = crate::resource_limits::ResourceProfile::Standard;
    let mut seen_value_options = std::collections::BTreeSet::new();
    let mut match_option = false;
    let mut index = 2;
    while index < args.len() {
        let arg = args[index].as_str();
        if arg == "--help" || arg == "-h" {
            println!("{}", usage());
            return Ok(());
        }
        if arg == "--json" {
            json = true;
            index += 1;
            continue;
        }
        if arg == "--all" {
            include = true;
            index += 1;
            continue;
        }
        if matches!(arg, "--graph" | "--output" | "--renderer" | "--sequence") {
            if !seen_value_options.insert(arg) {
                return Err(format!("{arg} may be specified once"));
            }
            let value = args
                .get(index + 1)
                .ok_or_else(|| format!("{arg} requires a value"))?
                .clone();
            match arg {
                "--graph" => graph = value,
                "--output" => output = value,
                "--renderer" => {
                    if renderer.replace(value).is_some() {
                        return Err("--renderer may be specified once".into());
                    }
                }
                "--sequence" => {
                    if sequence.replace(value).is_some() {
                        return Err("--sequence may be specified once".into());
                    }
                }
                _ => unreachable!(),
            }
            index += 2;
            continue;
        }
        if matches!(
            arg,
            "--range" | "--beats" | "--match" | "--limit" | "--profile"
        ) {
            if !seen_value_options.insert(arg) {
                return Err(format!("{arg} may be specified once"));
            }
            let value = args
                .get(index + 1)
                .ok_or_else(|| format!("{arg} requires a value"))?;
            match arg {
                "--range" => {
                    if frame_range.replace(value.clone()).is_some() {
                        return Err("--range may be specified once".into());
                    }
                }
                "--beats" => {
                    if beat_range.replace(value.clone()).is_some() {
                        return Err("--beats may be specified once".into());
                    }
                }
                "--match" => match value.as_str() {
                    "overlap" => {
                        onset = false;
                        match_option = true;
                    }
                    "onset" => {
                        onset = true;
                        match_option = true;
                    }
                    _ => return Err("--match expects overlap or onset".into()),
                },
                "--limit" => {
                    include = true;
                    limit = value
                        .parse()
                        .map_err(|_| "--limit must be a positive integer")?;
                    if limit == 0 || limit > 8192 {
                        return Err("--limit must be between 1 and 8192".into());
                    }
                }
                "--profile" => profile = crate::resource_limits::ResourceProfile::parse(value)?,
                _ => unreachable!(),
            }
            index += 2;
            continue;
        }
        if arg.starts_with('-') {
            return Err(format!("unknown project timeline option `{arg}`"));
        }
        if path.replace(PathBuf::from(arg)).is_some() {
            return Err("project timeline accepts one Project path".into());
        }
        index += 1;
    }
    if frame_range.is_some() && beat_range.is_some() {
        return Err("--range and --beats are mutually exclusive".into());
    }
    if match_option && frame_range.is_none() && beat_range.is_none() {
        return Err("--match requires --range or --beats".into());
    }
    let detailed = include
        || frame_range.is_some()
        || beat_range.is_some()
        || renderer.is_some()
        || sequence.is_some();
    let path = path.unwrap_or_else(|| PathBuf::from("functone.json"));
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) => {
            if json {
                println!(
                    "{{\"timeline_report_version\":1,\"status\":\"failed\",\"diagnostics\":[{{\"code\":\"project_io_error\",\"message\":{}}}]}}",
                    crate::main_json_string(&format!("cannot read Project: {error}"))
                );
                return Err("Project timeline failed (see JSON report)".into());
            }
            return Err(format!("cannot read Project `{}`: {error}", path.display()));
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
    let result = (|| {
        let project =
            read_early_sequence_composition_project(&bytes, JsonLimits::default(), &graph, &output)
                .map_err(|error| format!("cannot read Timeline Project: {error}"))?;
        let frames = if let Some(range) = frame_range {
            Some(crate::parse_frame_range(
                &range,
                project.settings.sample_rate,
            )?)
        } else {
            None
        };
        let beats = beat_range.map(|range| parse_beats(&range)).transpose()?;
        crate::sequence_render::timeline_report(
            &bytes,
            &graph,
            &output,
            &limits,
            renderer.as_deref(),
            sequence.as_deref(),
            frames,
            beats,
            onset,
            detailed,
            limit,
        )
    })();
    match result {
        Ok(report) => {
            if json {
                println!("{report}");
            } else {
                println!("Read-only musical Timeline (DSP and Preflight not run):\n{report}");
            }
            Ok(())
        }
        Err(error) => {
            if json {
                println!(
                    "{{\"timeline_report_version\":1,\"status\":\"failed\",\"renderability\":\"not_assessed\",\"preflight_run\":false,\"audio_rendered\":false,\"diagnostics\":[{{\"code\":\"timeline_unavailable\",\"message\":{}}}]}}",
                    crate::main_json_string(&error)
                );
                return Err("Project timeline failed (see JSON report)".into());
            }
            Err(error)
        }
    }
}

fn parse_beats(
    value: &str,
) -> Result<(functone_project::Rational, functone_project::Rational), String> {
    let (start, end) = value
        .split_once(':')
        .ok_or("--beats expects START:END rational beat positions")?;
    let parse = |token: &str| {
        token
            .parse::<i64>()
            .ok()
            .map(|integer| functone_project::Rational::new(integer, 1).expect("denominator is one"))
            .or_else(|| functone_project::parse_rational(token).ok())
            .ok_or_else(|| format!("invalid beat endpoint `{token}`"))
    };
    let start = parse(start)?;
    let end = parse(end)?;
    if start.numerator() < 0 || end.cmp_checked(start).is_le() {
        return Err("--beats must be a non-empty range with 0 <= START < END".into());
    }
    Ok((start, end))
}

fn usage() -> &'static str {
    "Usage: functone project timeline [FILE] [--graph ID] [--output ID] [--renderer ID] [--sequence ID] [--range START:END | --beats START:END] [--match overlap|onset] [--all] [--limit N] [--profile standard|large|native_authoring|native_longform] [--json]\nDefault returns a summary. Range/renderer/sequence selection returns Note occurrences. Frame/second ranges are half-open; Beat ranges use rational quarter-note beats."
}
