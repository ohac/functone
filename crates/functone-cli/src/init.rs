use std::{fs::OpenOptions, io::Write, path::Path};

pub(crate) const MINIMAL: &str = r#"{
  "format_version": 1,
  "metadata": { "name": "New Functone Project", "description": "A short C major Sine melody." },
  "settings": { "sample_rate": 48000 },
  "tunings": { "twelve_tet": { "kind": "equal_divisions", "name": "12-TET A440", "reference_hz": 440, "reference_degree": "69", "period_ratio": { "kind": "rational", "value": "2/1" }, "divisions": 12 } },
  "tempo_maps": { "tempo": { "base_bpm": "120/1", "changes": [] } },
  "sequences": { "melody": { "length": "4/1", "notes": [
    { "id": "c4", "start": "0/1", "duration": "1/1", "gate": "9/10", "pitch": { "kind": "degree", "value": "60" }, "amplitude": 0.25 },
    { "id": "e4", "start": "1/1", "duration": "1/1", "gate": "9/10", "pitch": { "kind": "degree", "value": "64" }, "amplitude": 0.25 },
    { "id": "g4", "start": "2/1", "duration": "1/1", "gate": "9/10", "pitch": { "kind": "degree", "value": "67" }, "amplitude": 0.25 },
    { "id": "c5", "start": "3/1", "duration": "1/1", "gate": "9/10", "pitch": { "kind": "degree", "value": "72" }, "amplitude": 0.25 }
  ], "instances": [] } },
  "graphs": {
    "main": { "parameters": {}, "inputs": {}, "nodes": { "melody": { "kind": "sequence_renderer", "mode": "per_note", "sequence": { "kind": "literal", "value": "melody" }, "tuning": { "kind": "literal", "value": "twelve_tet" }, "tempo_map": { "kind": "literal", "value": "tempo" }, "output_channels": { "kind": "literal", "value": 1 }, "voice": { "graph": "sine_voice", "output": "audio", "arguments": { "frequency_hz": { "kind": "note_field", "field": "frequency_hz" }, "amplitude": { "kind": "note_field", "field": "amplitude" }, "frames": { "kind": "note_field", "field": "gate_frames" } }, "inputs": {} } } }, "outputs": { "audio": { "type": { "kind": "audio" }, "source": { "kind": "node_output", "node": "melody", "port": "audio" } } } },
    "sine_voice": { "parameters": { "frequency_hz": { "type": { "kind": "f64" } }, "amplitude": { "type": { "kind": "f64" } }, "frames": { "type": { "kind": "frame_count" } } }, "inputs": {}, "nodes": { "tone": { "kind": "primitive", "op": "sine", "parameters": { "frequency_hz": { "kind": "parameter", "parameter": "frequency_hz" }, "amplitude": { "kind": "parameter", "parameter": "amplitude" }, "frames": { "kind": "parameter", "parameter": "frames" } }, "inputs": {} } }, "outputs": { "audio": { "type": { "kind": "audio" }, "source": { "kind": "node_output", "node": "tone", "port": "audio" } } } }
  }
}"#;

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!(
            "Create a renderable Project Format v1 file.\nUsage: functone init [--template minimal|piano|jazz]\nDefault: ./functone.json, minimal. Existing files are never overwritten."
        );
        return Ok(());
    }
    let mut template = "minimal";
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--template" => {
                template = args.get(i + 1).ok_or("missing value for --template")?;
                i += 2;
            }
            option => return Err(format!("unknown init option: {option}")),
        }
    }
    let piano = MINIMAL
        .replace(
            "\"op\": \"sine\", \"parameters\": {",
            "\"op\": \"gm_instrument\", \"parameters\": { \"program_number\": {\"kind\":\"literal\",\"value\":1}, \"velocity\": {\"kind\":\"parameter\",\"parameter\":\"amplitude\"},",
        )
        .replace(
            "\"amplitude\": { \"kind\": \"parameter\", \"parameter\": \"amplitude\" },",
            "",
        );
    let (name, content) = match template {
        "minimal" => ("minimal", MINIMAL.to_owned()),
        "piano" => ("piano", piano),
        "jazz" => (
            "jazz",
            include_str!("../../../examples/early_cli/jazz_demo_project.json").to_owned(),
        ),
        _ => {
            return Err(format!(
                "unknown template `{template}`; choose minimal, piano, or jazz"
            ));
        }
    };
    let path = Path::new("functone.json");
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::AlreadyExists {
                "functone.json already exists; refusing to overwrite".to_owned()
            } else {
                format!("cannot create functone.json: {error}")
            }
        })?;
    file.write_all(content.as_bytes())
        .map_err(|error| format!("could not write functone.json: {error}"))?;
    println!("Created functone.json from the {name} template.");
    Ok(())
}
