use std::{fs, path::PathBuf};

use functone_project::{
    JsonLimits,
    reader::{EarlyInspectionSelection, EarlyReferenceKind, inspect_early_project_report},
};

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let Some(command) = args.get(1).map(String::as_str) else {
        return Err(usage());
    };
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!("{}", usage());
        return Ok(());
    }
    let references = command == "references";
    if !references && command != "inspect" {
        return Err(format!(
            "unknown project inspection command `{command}`; {}",
            usage()
        ));
    }
    let mut path = None;
    let mut graph = None;
    let mut node = None;
    let mut sequence = None;
    let mut reference_kind = None;
    let mut reference_id = None;
    let mut json = false;
    let mut index = 2;
    while index < args.len() {
        let arg = args[index].as_str();
        if arg == "--json" {
            json = true;
            index += 1;
            continue;
        }
        if let Some(option_kind) = match arg {
            "--graph" => Some(EarlyReferenceKind::Graph),
            "--node" => Some(EarlyReferenceKind::Node),
            "--sequence" => Some(EarlyReferenceKind::Sequence),
            "--asset" => Some(EarlyReferenceKind::Asset),
            "--tempo-map" => Some(EarlyReferenceKind::TempoMap),
            "--tuning" => Some(EarlyReferenceKind::Tuning),
            _ => None,
        } {
            let value = args
                .get(index + 1)
                .ok_or_else(|| format!("{arg} requires an ID"))?
                .clone();
            if references {
                if reference_kind.replace(option_kind).is_some() {
                    return Err("project references accepts exactly one target selector".into());
                }
                reference_id = Some(value);
            } else {
                match option_kind {
                    EarlyReferenceKind::Graph => {
                        if graph.replace(value).is_some() {
                            return Err("project inspect accepts one --graph selector".into());
                        }
                    }
                    EarlyReferenceKind::Node => {
                        if node.replace(value).is_some() {
                            return Err("project inspect accepts one --node selector".into());
                        }
                    }
                    EarlyReferenceKind::Sequence => {
                        if sequence.replace(value).is_some() {
                            return Err("project inspect accepts one --sequence selector".into());
                        }
                    }
                    _ => return Err(format!("{arg} is only valid with project references")),
                }
            }
            index += 2;
            continue;
        }
        if arg.starts_with('-') {
            return Err(format!("unknown project inspection option `{arg}`"));
        }
        if path.replace(PathBuf::from(arg)).is_some() {
            return Err("project inspection accepts one Project path".into());
        }
        index += 1;
    }
    let path = path.unwrap_or_else(|| PathBuf::from("functone.json"));
    let selection = if references {
        EarlyInspectionSelection::References {
            kind: reference_kind
                .ok_or("project references requires a target selector such as --sequence ID")?,
            id: reference_id.expect("selector has value"),
        }
    } else if let Some(sequence_id) = sequence {
        if graph.is_some() || node.is_some() {
            return Err("--sequence cannot be combined with --graph or --node".into());
        }
        EarlyInspectionSelection::Sequence { sequence_id }
    } else if let Some(graph_id) = graph {
        EarlyInspectionSelection::Graph {
            graph_id,
            node_id: node,
        }
    } else if node.is_some() {
        return Err("--node requires --graph".into());
    } else {
        EarlyInspectionSelection::Project
    };
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) => {
            if json {
                println!(
                    "{{\"inspection_report_version\":1,\"status\":\"failed\",\"renderability\":\"not_assessed\",\"preflight_run\":false,\"diagnostics\":[{{\"code\":\"project_io_error\",\"message\":{}}}]}}",
                    quote(&format!(
                        "cannot read Project `{}`: {error}",
                        path.display()
                    ))
                );
                return Err("Project inspection failed (see JSON report)".into());
            }
            return Err(format!("cannot read Project `{}`: {error}", path.display()));
        }
    };
    match inspect_early_project_report(&bytes, JsonLimits::default(), selection) {
        Ok(report) => {
            if json {
                println!("{}", report.json);
            } else {
                println!(
                    "Read-only Project inspection (Preflight not run; renderability not assessed):"
                );
                println!("{}", report.json);
            }
            Ok(())
        }
        Err(error) => {
            if json {
                let diagnostic = error.diagnostic();
                let source = std::str::from_utf8(&bytes).ok();
                let detail = crate::h1_diagnostic_json(diagnostic, &error.to_string(), source);
                println!(
                    "{{\"inspection_report_version\":1,\"status\":\"failed\",\"renderability\":\"not_assessed\",\"preflight_run\":false,\"diagnostics\":[{}]}}",
                    detail
                );
                Err("Project inspection failed (see JSON report)".into())
            } else {
                Err(error.to_string())
            }
        }
    }
}

fn usage() -> String {
    "Usage: functone project inspect [FILE] [--graph ID [--node ID] | --sequence ID] [--json]\n       functone project references [FILE] (--graph ID | --node ID | --sequence ID | --asset ID | --tempo-map ID | --tuning ID) [--json]".into()
}

fn quote(value: &str) -> String {
    let mut result = String::from("\"");
    for ch in value.chars() {
        match ch {
            '"' => result.push_str("\\\""),
            '\\' => result.push_str("\\\\"),
            '\n' => result.push_str("\\n"),
            '\r' => result.push_str("\\r"),
            '\t' => result.push_str("\\t"),
            c if c < ' ' => result.push_str(&format!("\\u{:04x}", c as u32)),
            c => result.push(c),
        }
    }
    result.push('"');
    result
}
