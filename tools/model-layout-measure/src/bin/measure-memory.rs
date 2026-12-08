#![deny(unsafe_code)]
#![forbid(unsafe_op_in_unsafe_fn)]

use std::process::ExitCode;

use functone_model_layout_measure::{
    AllocationSnapshot, MeasurementMode, architecture_smoke_check,
};

#[allow(unsafe_code)]
#[path = "support/counting_allocator.rs"]
mod counting_allocator;

fn snapshot_is_consistent(snapshot: AllocationSnapshot) -> bool {
    !snapshot.accounting_error
        && snapshot
            .cumulative_requested_bytes
            .checked_sub(snapshot.cumulative_released_bytes)
            == Some(snapshot.live_bytes)
}

fn interval_is_empty(interval: functone_model_layout_measure::AllocationInterval) -> bool {
    interval.alloc_count() == 0
        && interval.alloc_zeroed_count() == 0
        && interval.realloc_count() == 0
        && interval.dealloc_count() == 0
        && interval.alloc_failed_count() == 0
        && interval.alloc_zeroed_failed_count() == 0
        && interval.realloc_failed_count() == 0
        && interval.requested_bytes() == 0
        && interval.released_bytes() == 0
        && interval.baseline_live_bytes() == interval.final_live_bytes()
        && interval.baseline_live_bytes() == interval.peak_live_bytes()
        && interval.net_live_change() == 0
        && interval.peak_increase() == 0
}

fn fail(message: &'static str) -> ExitCode {
    eprintln!("mode=memory\nallocator_smoke=failed\nreason={message}");
    ExitCode::FAILURE
}

fn main() -> ExitCode {
    let mode = MeasurementMode::Memory;
    if !architecture_smoke_check() {
        eprintln!("mode={}\narchitecture_smoke=failed", mode.as_str());
        return ExitCode::FAILURE;
    }

    let accounting = counting_allocator::GLOBAL.accounting();
    if !snapshot_is_consistent(accounting.snapshot()) {
        return fail("accounting_invalid_before_interval");
    }

    let token = match accounting.begin_interval() {
        Ok(token) => token,
        Err(_) => return fail("empty_interval_start_failed"),
    };
    let interval = match token.finish() {
        Ok(interval) => interval,
        Err(_) => return fail("empty_interval_finish_failed"),
    };
    if !interval_is_empty(interval) || !snapshot_is_consistent(accounting.snapshot()) {
        return fail("empty_interval_inconsistent");
    }

    println!(
        "mode={}\narchitecture_smoke=ok\nmeasurement=not_implemented",
        mode.as_str()
    );

    // Printing occurs outside the empty interval and may itself allocate.
    // Check the sticky state again so an output-time accounting error is not
    // reported as a successful smoke run.
    if !snapshot_is_consistent(accounting.snapshot()) {
        return fail("accounting_invalid_after_output");
    }
    ExitCode::SUCCESS
}
