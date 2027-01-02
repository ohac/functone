//! Project v3 Stem rendering entry point.

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!("{}", usage());
        return Ok(());
    }
    if args.get(1).map(String::as_str) != Some("render") {
        return Err("usage: functone stems render PROJECT [OPTIONS]; use `functone stems analyze` for independent Stem Artifact analysis".into());
    }
    crate::project_v3::render_stems(args)
}

pub(crate) fn usage() -> &'static str {
    "Render Project v3 Node Taps as Stems.\nUsage: functone stems render PROJECT [--output-dir DIR] [--node NODE --port PORT]... [--format pcm16|pcm24] [--range START:END] [--plugin-bundle ID=PATH]... [--json]\n       functone stems analyze MANIFEST.json --domain wav|internal|both [OPTIONS]\nProject v1 Stem Requests are retired. Stem Manifest analysis consumes an independent Artifact format."
}
