#![forbid(unsafe_code)]
#![forbid(unsafe_op_in_unsafe_fn)]

use std::process::ExitCode;

use functone_model_layout_measure::{MeasurementMode, architecture_smoke_check};

fn main() -> ExitCode {
    let mode = MeasurementMode::Time;
    if !architecture_smoke_check() {
        eprintln!("mode={}\narchitecture_smoke=failed", mode.as_str());
        return ExitCode::FAILURE;
    }

    println!(
        "mode={}\narchitecture_smoke=ok\nmeasurement=not_implemented",
        mode.as_str()
    );
    ExitCode::SUCCESS
}
