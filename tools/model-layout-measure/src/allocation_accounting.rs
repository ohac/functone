//! Safe, allocator-independent accounting for requested allocation events.
//!
//! This module records synthetic events only. It does not allocate or free
//! memory and does not install a global allocator. A later adapter may call
//! these methods from an allocator hook.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// A heap-free point-in-time read of the accounting counters.
///
/// When accounting events are concurrent, fields may reflect different
/// instants. For an exact measurement, snapshot only when no event is running.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AllocationSnapshot {
    /// Successful `alloc` events.
    pub alloc_count: u64,
    /// Successful `alloc_zeroed` events.
    pub alloc_zeroed_count: u64,
    /// Successful `realloc` events.
    pub realloc_count: u64,
    /// `dealloc` events.
    pub dealloc_count: u64,
    /// Failed `alloc` events.
    pub alloc_failed_count: u64,
    /// Failed `alloc_zeroed` events.
    pub alloc_zeroed_failed_count: u64,
    /// Failed `realloc` events.
    pub realloc_failed_count: u64,
    /// Cumulative successful requested sizes, including successful realloc new sizes.
    pub cumulative_requested_bytes: u64,
    /// Cumulative logical released sizes, including successful realloc old sizes.
    pub cumulative_released_bytes: u64,
    /// Currently live logically requested bytes.
    pub live_bytes: u64,
    /// Peak live bytes from the most recently begun interval, or zero before
    /// the first interval. This is not a process lifetime peak.
    pub interval_peak_live_bytes: u64,
    /// Sticky indication that the accounting state is invalid.
    pub accounting_error: bool,
}

/// Errors that prevent a valid allocation accounting interval result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountingError {
    /// An interval is already active for this accounting state.
    IntervalAlreadyActive,
    /// A prior arithmetic error invalidated this accounting state.
    AccountingInvalid,
    /// Counter deltas or snapshots violated an accounting invariant.
    InconsistentSnapshot,
}

/// Validated differences for one completed measurement interval.
///
/// Fields are private so callers cannot construct a result whose peak is
/// below its baseline. Access values through the read-only getters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AllocationInterval {
    alloc_count: u64,
    alloc_zeroed_count: u64,
    realloc_count: u64,
    dealloc_count: u64,
    alloc_failed_count: u64,
    alloc_zeroed_failed_count: u64,
    realloc_failed_count: u64,
    requested_bytes: u64,
    released_bytes: u64,
    baseline_live_bytes: u64,
    final_live_bytes: u64,
    peak_live_bytes: u64,
}

impl AllocationInterval {
    /// Successful `alloc` events during the interval.
    pub const fn alloc_count(&self) -> u64 {
        self.alloc_count
    }

    /// Successful `alloc_zeroed` events during the interval.
    pub const fn alloc_zeroed_count(&self) -> u64 {
        self.alloc_zeroed_count
    }

    /// Successful `realloc` events during the interval.
    pub const fn realloc_count(&self) -> u64 {
        self.realloc_count
    }

    /// `dealloc` events during the interval.
    pub const fn dealloc_count(&self) -> u64 {
        self.dealloc_count
    }

    /// Failed `alloc` events during the interval.
    pub const fn alloc_failed_count(&self) -> u64 {
        self.alloc_failed_count
    }

    /// Failed `alloc_zeroed` events during the interval.
    pub const fn alloc_zeroed_failed_count(&self) -> u64 {
        self.alloc_zeroed_failed_count
    }

    /// Failed `realloc` events during the interval.
    pub const fn realloc_failed_count(&self) -> u64 {
        self.realloc_failed_count
    }

    /// Successful requested bytes during the interval.
    pub const fn requested_bytes(&self) -> u64 {
        self.requested_bytes
    }

    /// Logical released bytes during the interval.
    pub const fn released_bytes(&self) -> u64 {
        self.released_bytes
    }

    /// Live bytes at interval start.
    pub const fn baseline_live_bytes(&self) -> u64 {
        self.baseline_live_bytes
    }

    /// Live bytes at interval end.
    pub const fn final_live_bytes(&self) -> u64 {
        self.final_live_bytes
    }

    /// Peak live bytes observed during the interval.
    pub const fn peak_live_bytes(&self) -> u64 {
        self.peak_live_bytes
    }

    /// Signed live-byte change over the interval.
    pub fn net_live_change(&self) -> i128 {
        i128::from(self.final_live_bytes) - i128::from(self.baseline_live_bytes)
    }

    /// Increase in peak live bytes over the interval baseline.
    pub fn peak_increase(&self) -> u64 {
        // Construction validates peak_live_bytes >= baseline_live_bytes.
        self.peak_live_bytes - self.baseline_live_bytes
    }
}

/// Allocation counters and interval state, independent of any allocator.
///
/// All mutation methods use fixed-size atomics and do not allocate, log,
/// format, or panic. Exact interval boundaries and consistent snapshots
/// require the harness to ensure no allocation-accounting event is concurrent
/// with begin/finish/snapshot operations.
pub struct AllocationAccounting {
    alloc_count: AtomicU64,
    alloc_zeroed_count: AtomicU64,
    realloc_count: AtomicU64,
    dealloc_count: AtomicU64,
    alloc_failed_count: AtomicU64,
    alloc_zeroed_failed_count: AtomicU64,
    realloc_failed_count: AtomicU64,
    cumulative_requested_bytes: AtomicU64,
    cumulative_released_bytes: AtomicU64,
    live_bytes: AtomicU64,
    interval_peak_live_bytes: AtomicU64,
    interval_active: AtomicBool,
    accounting_error: AtomicBool,
}

impl AllocationAccounting {
    /// Creates an empty accounting state suitable for static initialization.
    pub const fn new() -> Self {
        Self {
            alloc_count: AtomicU64::new(0),
            alloc_zeroed_count: AtomicU64::new(0),
            realloc_count: AtomicU64::new(0),
            dealloc_count: AtomicU64::new(0),
            alloc_failed_count: AtomicU64::new(0),
            alloc_zeroed_failed_count: AtomicU64::new(0),
            realloc_failed_count: AtomicU64::new(0),
            cumulative_requested_bytes: AtomicU64::new(0),
            cumulative_released_bytes: AtomicU64::new(0),
            live_bytes: AtomicU64::new(0),
            interval_peak_live_bytes: AtomicU64::new(0),
            interval_active: AtomicBool::new(false),
            accounting_error: AtomicBool::new(false),
        }
    }

    /// Reads all counters without changing them.
    ///
    /// Relaxed loads make each field race-free but do not provide a
    /// transactionally consistent multi-counter snapshot during concurrent
    /// updates. The harness must take exact snapshots while events are idle.
    pub fn snapshot(&self) -> AllocationSnapshot {
        AllocationSnapshot {
            alloc_count: self.alloc_count.load(Ordering::Relaxed),
            alloc_zeroed_count: self.alloc_zeroed_count.load(Ordering::Relaxed),
            realloc_count: self.realloc_count.load(Ordering::Relaxed),
            dealloc_count: self.dealloc_count.load(Ordering::Relaxed),
            alloc_failed_count: self.alloc_failed_count.load(Ordering::Relaxed),
            alloc_zeroed_failed_count: self.alloc_zeroed_failed_count.load(Ordering::Relaxed),
            realloc_failed_count: self.realloc_failed_count.load(Ordering::Relaxed),
            cumulative_requested_bytes: self.cumulative_requested_bytes.load(Ordering::Relaxed),
            cumulative_released_bytes: self.cumulative_released_bytes.load(Ordering::Relaxed),
            live_bytes: self.live_bytes.load(Ordering::Relaxed),
            interval_peak_live_bytes: self.interval_peak_live_bytes.load(Ordering::Relaxed),
            accounting_error: self.accounting_error.load(Ordering::Acquire),
        }
    }

    /// Records a successful `alloc` request.
    pub fn record_alloc_success(&self, size: u64) {
        if self.is_invalid()
            || !self.increment(&self.alloc_count, 1)
            || !self.increment(&self.cumulative_requested_bytes, size)
        {
            return;
        }
        self.update_live(|live| live.checked_add(size));
    }

    /// Records a failed `alloc` request.
    pub fn record_alloc_failure(&self) {
        self.record_failure(&self.alloc_failed_count);
    }

    /// Records a successful `alloc_zeroed` request.
    pub fn record_alloc_zeroed_success(&self, size: u64) {
        if self.is_invalid()
            || !self.increment(&self.alloc_zeroed_count, 1)
            || !self.increment(&self.cumulative_requested_bytes, size)
        {
            return;
        }
        self.update_live(|live| live.checked_add(size));
    }

    /// Records a failed `alloc_zeroed` request.
    pub fn record_alloc_zeroed_failure(&self) {
        self.record_failure(&self.alloc_zeroed_failed_count);
    }

    /// Records a successful `realloc`, counting new requested and old
    /// logically released sizes and atomically applying the checked Live delta.
    pub fn record_realloc_success(&self, old_size: u64, new_size: u64) {
        if self.is_invalid()
            || !self.increment(&self.realloc_count, 1)
            || !self.increment(&self.cumulative_requested_bytes, new_size)
            || !self.increment(&self.cumulative_released_bytes, old_size)
        {
            return;
        }
        let mut resulting_live = None;
        let updated = self
            .live_bytes
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |live| {
                let next = live
                    .checked_sub(old_size)
                    .and_then(|remaining| remaining.checked_add(new_size));
                resulting_live = next;
                next
            });
        match (updated, resulting_live) {
            (Ok(_), Some(live)) => self.update_peak(live),
            (Err(_), _) => self.mark_invalid(),
            // A successful fetch_update necessarily ran a Some-producing
            // closure and stored that value.
            (Ok(_), None) => self.mark_invalid(),
        }
    }

    /// Records a failed `realloc` request without changing Live Bytes.
    pub fn record_realloc_failure(&self) {
        self.record_failure(&self.realloc_failed_count);
    }

    /// Records a logical deallocation.
    pub fn record_dealloc(&self, size: u64) {
        if self.is_invalid()
            || !self.increment(&self.dealloc_count, 1)
            || !self.increment(&self.cumulative_released_bytes, size)
        {
            return;
        }
        self.decrement(&self.live_bytes, size);
        // Deallocation cannot increase the peak.
    }

    /// Begins a non-nested measurement interval.
    pub fn begin_interval(&self) -> Result<AllocationIntervalToken<'_>, AccountingError> {
        if self.is_invalid() {
            return Err(AccountingError::AccountingInvalid);
        }
        if self
            .interval_active
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Err(AccountingError::IntervalAlreadyActive);
        }

        let start = self.snapshot();
        if start.accounting_error {
            self.interval_active.store(false, Ordering::Release);
            return Err(AccountingError::AccountingInvalid);
        }
        if !snapshot_is_consistent(start) {
            self.mark_invalid();
            self.interval_active.store(false, Ordering::Release);
            return Err(AccountingError::InconsistentSnapshot);
        }

        // Interval boundaries are a single-measurement-thread operation;
        // no event may race this baseline/peak initialization.
        self.interval_peak_live_bytes
            .store(start.live_bytes, Ordering::Relaxed);
        Ok(AllocationIntervalToken {
            accounting: self,
            start,
            active: true,
        })
    }

    fn is_invalid(&self) -> bool {
        self.accounting_error.load(Ordering::Acquire)
    }

    fn mark_invalid(&self) {
        // Monotonic sticky state; Release pairs with Acquire checks.
        self.accounting_error.store(true, Ordering::Release);
    }

    fn increment(&self, counter: &AtomicU64, amount: u64) -> bool {
        let result = counter.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |value| {
            value.checked_add(amount)
        });
        if result.is_err() {
            self.mark_invalid();
            false
        } else {
            true
        }
    }

    fn decrement(&self, counter: &AtomicU64, amount: u64) -> bool {
        let result = counter.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |value| {
            value.checked_sub(amount)
        });
        if result.is_err() {
            self.mark_invalid();
            false
        } else {
            true
        }
    }

    fn update_live(&self, update: impl Fn(u64) -> Option<u64>) {
        let mut resulting_live = None;
        let result = self
            .live_bytes
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |live| {
                let next = update(live);
                resulting_live = next;
                next
            });
        match (result, resulting_live) {
            (Ok(_), Some(live)) => self.update_peak(live),
            (Err(_), _) => self.mark_invalid(),
            (Ok(_), None) => self.mark_invalid(),
        }
    }

    fn update_peak(&self, live_bytes: u64) {
        if self.interval_active.load(Ordering::Acquire) {
            self.interval_peak_live_bytes
                .fetch_max(live_bytes, Ordering::Relaxed);
        }
    }

    fn record_failure(&self, counter: &AtomicU64) {
        if !self.is_invalid() {
            self.increment(counter, 1);
        }
    }
}

impl Default for AllocationAccounting {
    fn default() -> Self {
        Self::new()
    }
}

/// Owns one active interval until it is finished or dropped to cancel it.
///
/// The token is deliberately neither Clone nor Copy, and its private
/// accounting reference prevents it from ending another instance's interval.
pub struct AllocationIntervalToken<'a> {
    accounting: &'a AllocationAccounting,
    start: AllocationSnapshot,
    active: bool,
}

impl AllocationIntervalToken<'_> {
    /// Finishes this interval and returns validated counter deltas.
    pub fn finish(mut self) -> Result<AllocationInterval, AccountingError> {
        let result = self.finish_inner();
        self.deactivate();
        result
    }

    fn finish_inner(&self) -> Result<AllocationInterval, AccountingError> {
        let end = self.accounting.snapshot();
        if end.accounting_error {
            return Err(AccountingError::AccountingInvalid);
        }
        if !snapshot_is_consistent(self.start) || !snapshot_is_consistent(end) {
            self.accounting.mark_invalid();
            return Err(AccountingError::InconsistentSnapshot);
        }

        let peak = end.interval_peak_live_bytes;
        if peak < self.start.live_bytes || peak < end.live_bytes {
            self.accounting.mark_invalid();
            return Err(AccountingError::InconsistentSnapshot);
        }

        let interval_result = (|| {
            Ok(AllocationInterval {
                alloc_count: delta(end.alloc_count, self.start.alloc_count)?,
                alloc_zeroed_count: delta(end.alloc_zeroed_count, self.start.alloc_zeroed_count)?,
                realloc_count: delta(end.realloc_count, self.start.realloc_count)?,
                dealloc_count: delta(end.dealloc_count, self.start.dealloc_count)?,
                alloc_failed_count: delta(end.alloc_failed_count, self.start.alloc_failed_count)?,
                alloc_zeroed_failed_count: delta(
                    end.alloc_zeroed_failed_count,
                    self.start.alloc_zeroed_failed_count,
                )?,
                realloc_failed_count: delta(
                    end.realloc_failed_count,
                    self.start.realloc_failed_count,
                )?,
                requested_bytes: delta(
                    end.cumulative_requested_bytes,
                    self.start.cumulative_requested_bytes,
                )?,
                released_bytes: delta(
                    end.cumulative_released_bytes,
                    self.start.cumulative_released_bytes,
                )?,
                baseline_live_bytes: self.start.live_bytes,
                final_live_bytes: end.live_bytes,
                peak_live_bytes: peak,
            })
        })();
        let interval = match interval_result {
            Ok(interval) => interval,
            Err(error) => {
                self.accounting.mark_invalid();
                return Err(error);
            }
        };

        let byte_delta = i128::from(interval.requested_bytes) - i128::from(interval.released_bytes);
        if byte_delta != interval.net_live_change() {
            self.accounting.mark_invalid();
            return Err(AccountingError::InconsistentSnapshot);
        }
        Ok(interval)
    }

    fn deactivate(&mut self) {
        if self.active {
            self.accounting
                .interval_active
                .store(false, Ordering::Release);
            self.active = false;
        }
    }
}

impl Drop for AllocationIntervalToken<'_> {
    fn drop(&mut self) {
        // Cancellation affects only the active marker. Counters and sticky
        // errors retain their continuously accumulated state.
        self.deactivate();
    }
}

fn delta(end: u64, start: u64) -> Result<u64, AccountingError> {
    end.checked_sub(start)
        .ok_or(AccountingError::InconsistentSnapshot)
}

fn snapshot_is_consistent(snapshot: AllocationSnapshot) -> bool {
    snapshot
        .cumulative_requested_bytes
        .checked_sub(snapshot.cumulative_released_bytes)
        == Some(snapshot.live_bytes)
}

#[cfg(test)]
mod tests {
    use super::{AccountingError, AllocationAccounting, AllocationInterval, AllocationSnapshot};

    fn assert_live_peak(accounting: &AllocationAccounting, live: u64, peak: u64) {
        let snapshot = accounting.snapshot();
        assert_eq!(snapshot.live_bytes, live);
        assert_eq!(snapshot.interval_peak_live_bytes, peak);
        assert!(!snapshot.accounting_error);
    }

    #[test]
    fn initial_state_and_default_are_zeroed() {
        let accounting = AllocationAccounting::new();
        let snapshot = accounting.snapshot();
        assert_eq!(snapshot.alloc_count, 0);
        assert_eq!(snapshot.alloc_zeroed_count, 0);
        assert_eq!(snapshot.realloc_count, 0);
        assert_eq!(snapshot.dealloc_count, 0);
        assert_eq!(snapshot.alloc_failed_count, 0);
        assert_eq!(snapshot.alloc_zeroed_failed_count, 0);
        assert_eq!(snapshot.realloc_failed_count, 0);
        assert_eq!(snapshot.cumulative_requested_bytes, 0);
        assert_eq!(snapshot.cumulative_released_bytes, 0);
        assert_eq!(snapshot.live_bytes, 0);
        assert_eq!(snapshot.interval_peak_live_bytes, 0);
        assert!(!snapshot.accounting_error);
        assert_eq!(AllocationAccounting::default().snapshot(), snapshot);
    }

    #[test]
    fn requested_event_sequence_has_exact_counts_live_and_peak() {
        let accounting = AllocationAccounting::new();
        let token = accounting.begin_interval().unwrap();

        accounting.record_alloc_success(100);
        assert_live_peak(&accounting, 100, 100);
        accounting.record_alloc_zeroed_success(40);
        assert_live_peak(&accounting, 140, 140);
        accounting.record_realloc_success(100, 160);
        assert_live_peak(&accounting, 200, 200);
        accounting.record_realloc_failure();
        assert_live_peak(&accounting, 200, 200);
        accounting.record_dealloc(40);
        assert_live_peak(&accounting, 160, 200);
        accounting.record_realloc_success(160, 80);
        assert_live_peak(&accounting, 80, 200);
        accounting.record_dealloc(80);
        assert_live_peak(&accounting, 0, 200);

        let interval = token.finish().unwrap();
        assert_eq!(interval.alloc_count(), 1);
        assert_eq!(interval.alloc_zeroed_count(), 1);
        assert_eq!(interval.realloc_count(), 2);
        assert_eq!(interval.dealloc_count(), 2);
        assert_eq!(interval.alloc_failed_count(), 0);
        assert_eq!(interval.alloc_zeroed_failed_count(), 0);
        assert_eq!(interval.realloc_failed_count(), 1);
        assert_eq!(interval.requested_bytes(), 380);
        assert_eq!(interval.released_bytes(), 380);
        assert_eq!(interval.baseline_live_bytes(), 0);
        assert_eq!(interval.final_live_bytes(), 0);
        assert_eq!(interval.peak_live_bytes(), 200);
        assert_eq!(interval.net_live_change(), 0);
        assert_eq!(interval.peak_increase(), 200);
        assert!(!accounting.snapshot().accounting_error);
    }

    #[test]
    fn allocation_failures_only_increment_their_own_counters() {
        let accounting = AllocationAccounting::new();
        accounting.record_alloc_failure();
        accounting.record_alloc_zeroed_failure();
        accounting.record_realloc_failure();
        let snapshot = accounting.snapshot();
        assert_eq!(snapshot.alloc_failed_count, 1);
        assert_eq!(snapshot.alloc_zeroed_failed_count, 1);
        assert_eq!(snapshot.realloc_failed_count, 1);
        assert_eq!(snapshot.alloc_count, 0);
        assert_eq!(snapshot.alloc_zeroed_count, 0);
        assert_eq!(snapshot.realloc_count, 0);
        assert_eq!(snapshot.cumulative_requested_bytes, 0);
        assert_eq!(snapshot.cumulative_released_bytes, 0);
        assert_eq!(snapshot.live_bytes, 0);
    }

    #[test]
    fn realloc_shrink_same_size_and_zero_sized_synthetic_events_are_counted() {
        let accounting = AllocationAccounting::new();
        let token = accounting.begin_interval().unwrap();
        accounting.record_alloc_success(30);
        accounting.record_realloc_success(30, 10);
        assert_live_peak(&accounting, 10, 30);
        accounting.record_realloc_success(10, 10);
        assert_live_peak(&accounting, 10, 30);
        accounting.record_alloc_success(0);
        accounting.record_alloc_zeroed_success(0);
        accounting.record_realloc_success(0, 0);
        assert_live_peak(&accounting, 10, 30);
        let interval = token.finish().unwrap();
        assert_eq!(interval.alloc_count(), 2);
        assert_eq!(interval.alloc_zeroed_count(), 1);
        assert_eq!(interval.realloc_count(), 3);
        assert_eq!(interval.requested_bytes(), 50);
        assert_eq!(interval.released_bytes(), 40);
        assert_eq!(interval.final_live_bytes(), 10);
        assert_eq!(interval.peak_live_bytes(), 30);
    }

    #[test]
    fn interval_uses_continuous_live_baseline_and_reports_positive_delta() {
        let accounting = AllocationAccounting::new();
        accounting.record_alloc_success(1000);
        let token = accounting.begin_interval().unwrap();
        accounting.record_alloc_success(500);
        accounting.record_dealloc(300); // Synthetic accounting event.
        let interval = token.finish().unwrap();
        assert_eq!(interval.baseline_live_bytes(), 1000);
        assert_eq!(interval.final_live_bytes(), 1200);
        assert_eq!(interval.peak_live_bytes(), 1500);
        assert_eq!(interval.requested_bytes(), 500);
        assert_eq!(interval.released_bytes(), 300);
        assert_eq!(interval.net_live_change(), 200);
        assert_eq!(interval.peak_increase(), 500);
        let snapshot = accounting.snapshot();
        assert_eq!(snapshot.cumulative_requested_bytes, 1500);
        assert_eq!(snapshot.cumulative_released_bytes, 300);
        assert_eq!(snapshot.live_bytes, 1200);
    }

    #[test]
    fn interval_can_report_negative_live_delta_and_peak_resets_per_interval() {
        let accounting = AllocationAccounting::new();
        accounting.record_alloc_success(1000);
        let first = accounting.begin_interval().unwrap();
        accounting.record_alloc_success(500);
        let first = first.finish().unwrap();
        assert_eq!(first.peak_live_bytes(), 1500);

        let second = accounting.begin_interval().unwrap();
        accounting.record_dealloc(1000);
        let second = second.finish().unwrap();
        assert_eq!(second.baseline_live_bytes(), 1500);
        assert_eq!(second.final_live_bytes(), 500);
        assert_eq!(second.peak_live_bytes(), 1500);
        assert_eq!(second.net_live_change(), -1000);
        assert_eq!(second.peak_increase(), 0);
        accounting.record_alloc_success(1);
        assert_eq!(accounting.snapshot().interval_peak_live_bytes, 1500);
    }

    #[test]
    fn clone_like_synthetic_allocation_and_release_intervals_balance() {
        let accounting = AllocationAccounting::new();
        accounting.record_alloc_success(1000);

        let clone_token = accounting.begin_interval().unwrap();
        accounting.record_alloc_success(1000);
        let cloned = clone_token.finish().unwrap();
        assert_eq!(cloned.baseline_live_bytes(), 1000);
        assert_eq!(cloned.final_live_bytes(), 2000);
        assert_eq!(cloned.peak_live_bytes(), 2000);
        assert_eq!(cloned.net_live_change(), 1000);

        let release_token = accounting.begin_interval().unwrap();
        accounting.record_dealloc(1000);
        let released = release_token.finish().unwrap();
        assert_eq!(released.baseline_live_bytes(), 2000);
        assert_eq!(released.final_live_bytes(), 1000);
        assert_eq!(released.peak_live_bytes(), 2000);
        assert_eq!(released.net_live_change(), -1000);

        accounting.record_dealloc(1000);
        assert_live_peak(&accounting, 0, 2000);
    }

    #[test]
    fn interval_rejects_overlap_and_can_restart_after_finish() {
        let accounting = AllocationAccounting::new();
        let first = accounting.begin_interval().unwrap();
        assert_eq!(
            accounting.begin_interval().err(),
            Some(AccountingError::IntervalAlreadyActive)
        );
        accounting.record_alloc_success(8);
        assert_eq!(first.finish().unwrap().final_live_bytes(), 8);
        assert!(accounting.begin_interval().unwrap().finish().is_ok());
        assert!(!accounting.snapshot().accounting_error);
    }

    #[test]
    fn dropping_token_cancels_without_resetting_counters_or_live() {
        let accounting = AllocationAccounting::new();
        accounting.record_alloc_success(10);
        let token = accounting.begin_interval().unwrap();
        accounting.record_alloc_success(5);
        drop(token);
        let snapshot = accounting.snapshot();
        assert_eq!(snapshot.alloc_count, 2);
        assert_eq!(snapshot.cumulative_requested_bytes, 15);
        assert_eq!(snapshot.live_bytes, 15);
        assert_eq!(snapshot.interval_peak_live_bytes, 15);
        assert!(accounting.begin_interval().unwrap().finish().is_ok());
    }

    #[test]
    fn empty_interval_and_independent_accounting_instances_work() {
        let first = AllocationAccounting::new();
        let second = AllocationAccounting::new();
        let first_token = first.begin_interval().unwrap();
        let second_token = second.begin_interval().unwrap();
        let first_interval = first_token.finish().unwrap();
        let second_interval = second_token.finish().unwrap();
        assert_eq!(first_interval.peak_live_bytes(), 0);
        assert_eq!(second_interval.peak_live_bytes(), 0);
        assert_eq!(first.snapshot().alloc_count, 0);
        assert_eq!(second.snapshot().alloc_count, 0);
    }

    #[test]
    fn overflow_in_each_counter_family_is_sticky_and_never_wraps() {
        let accounting = AllocationAccounting::new();
        accounting
            .alloc_count
            .store(u64::MAX, std::sync::atomic::Ordering::Relaxed);
        accounting.record_alloc_success(1);
        let snapshot = accounting.snapshot();
        assert_eq!(snapshot.alloc_count, u64::MAX);
        assert_eq!(snapshot.cumulative_requested_bytes, 0);
        assert!(snapshot.accounting_error);

        let accounting = AllocationAccounting::new();
        accounting
            .alloc_zeroed_count
            .store(u64::MAX, std::sync::atomic::Ordering::Relaxed);
        accounting.record_alloc_zeroed_success(0);
        assert_eq!(accounting.snapshot().alloc_zeroed_count, u64::MAX);
        assert!(accounting.snapshot().accounting_error);

        let accounting = AllocationAccounting::new();
        accounting
            .realloc_count
            .store(u64::MAX, std::sync::atomic::Ordering::Relaxed);
        accounting.record_realloc_success(0, 0);
        assert_eq!(accounting.snapshot().realloc_count, u64::MAX);
        assert!(accounting.snapshot().accounting_error);

        let accounting = AllocationAccounting::new();
        accounting
            .dealloc_count
            .store(u64::MAX, std::sync::atomic::Ordering::Relaxed);
        accounting.record_dealloc(0);
        assert_eq!(accounting.snapshot().dealloc_count, u64::MAX);
        assert!(accounting.snapshot().accounting_error);

        let accounting = AllocationAccounting::new();
        accounting
            .alloc_failed_count
            .store(u64::MAX, std::sync::atomic::Ordering::Relaxed);
        accounting.record_alloc_failure();
        assert_eq!(accounting.snapshot().alloc_failed_count, u64::MAX);
        assert!(accounting.snapshot().accounting_error);

        let accounting = AllocationAccounting::new();
        accounting
            .alloc_zeroed_failed_count
            .store(u64::MAX, std::sync::atomic::Ordering::Relaxed);
        accounting.record_alloc_zeroed_failure();
        assert_eq!(accounting.snapshot().alloc_zeroed_failed_count, u64::MAX);
        assert!(accounting.snapshot().accounting_error);

        let accounting = AllocationAccounting::new();
        accounting
            .realloc_failed_count
            .store(u64::MAX, std::sync::atomic::Ordering::Relaxed);
        accounting.record_realloc_failure();
        assert_eq!(accounting.snapshot().realloc_failed_count, u64::MAX);
        assert!(accounting.snapshot().accounting_error);

        let accounting = AllocationAccounting::new();
        accounting
            .cumulative_requested_bytes
            .store(u64::MAX, std::sync::atomic::Ordering::Relaxed);
        accounting
            .live_bytes
            .store(u64::MAX, std::sync::atomic::Ordering::Relaxed);
        accounting.record_alloc_success(1);
        assert_eq!(accounting.snapshot().cumulative_requested_bytes, u64::MAX);
        assert!(accounting.snapshot().accounting_error);

        let accounting = AllocationAccounting::new();
        accounting
            .cumulative_released_bytes
            .store(u64::MAX, std::sync::atomic::Ordering::Relaxed);
        accounting.record_dealloc(1);
        assert_eq!(accounting.snapshot().cumulative_released_bytes, u64::MAX);
        assert!(accounting.snapshot().accounting_error);

        let accounting = AllocationAccounting::new();
        accounting
            .live_bytes
            .store(u64::MAX, std::sync::atomic::Ordering::Relaxed);
        accounting.record_alloc_success(1);
        assert_eq!(accounting.snapshot().live_bytes, u64::MAX);
        assert!(accounting.snapshot().accounting_error);
    }

    #[test]
    fn dealloc_and_realloc_underflow_are_sticky_for_all_old_size_shapes() {
        for (old_size, new_size) in [(11, 20), (11, 2), (11, 11)] {
            let accounting = AllocationAccounting::new();
            let token = accounting.begin_interval().unwrap();
            accounting.record_realloc_success(old_size, new_size);
            assert!(accounting.snapshot().accounting_error);
            assert_eq!(token.finish(), Err(AccountingError::AccountingInvalid));
            assert_eq!(
                accounting.begin_interval().err(),
                Some(AccountingError::AccountingInvalid)
            );
        }

        let accounting = AllocationAccounting::new();
        accounting.record_dealloc(1);
        assert!(accounting.snapshot().accounting_error);
        assert_eq!(accounting.snapshot().live_bytes, 0);
    }

    #[test]
    fn realloc_new_size_overflow_after_old_size_check_invalidates_state() {
        let accounting = AllocationAccounting::new();
        accounting
            .live_bytes
            .store(u64::MAX, std::sync::atomic::Ordering::Relaxed);
        // Deliberately inconsistent private fixture: requested-byte addition
        // must succeed so this specifically reaches Live's old-sub/new-add.
        accounting.record_realloc_success(1, u64::MAX);
        assert_eq!(accounting.snapshot().cumulative_requested_bytes, u64::MAX);
        assert_eq!(accounting.snapshot().cumulative_released_bytes, 1);
        assert_eq!(accounting.snapshot().live_bytes, u64::MAX);
        assert!(accounting.snapshot().accounting_error);
    }

    #[test]
    fn sticky_error_stops_later_events_and_rejects_new_or_active_intervals() {
        let accounting = AllocationAccounting::new();
        let token = accounting.begin_interval().unwrap();
        accounting.record_dealloc(1);
        let failed = accounting.snapshot();
        accounting.record_alloc_success(10);
        assert_eq!(accounting.snapshot().live_bytes, failed.live_bytes);
        assert!(accounting.snapshot().accounting_error);
        assert_eq!(token.finish(), Err(AccountingError::AccountingInvalid));
        assert_eq!(
            accounting.begin_interval().err(),
            Some(AccountingError::AccountingInvalid)
        );
    }

    #[test]
    fn cumulative_and_snapshot_inconsistency_is_rejected_and_sticky() {
        let accounting = AllocationAccounting::new();
        accounting
            .cumulative_requested_bytes
            .store(2, std::sync::atomic::Ordering::Relaxed);
        accounting
            .live_bytes
            .store(1, std::sync::atomic::Ordering::Relaxed);
        assert_eq!(
            accounting.begin_interval().err(),
            Some(AccountingError::InconsistentSnapshot)
        );
        assert!(accounting.snapshot().accounting_error);
        assert!(
            !accounting
                .interval_active
                .load(std::sync::atomic::Ordering::Relaxed)
        );

        let accounting = AllocationAccounting::new();
        accounting
            .alloc_count
            .store(1, std::sync::atomic::Ordering::Relaxed);
        let token = accounting.begin_interval().unwrap();
        accounting
            .alloc_count
            .store(0, std::sync::atomic::Ordering::Relaxed);
        accounting
            .interval_peak_live_bytes
            .store(1, std::sync::atomic::Ordering::Relaxed);
        assert_eq!(token.finish(), Err(AccountingError::InconsistentSnapshot));
        assert!(accounting.snapshot().accounting_error);
        assert!(
            !accounting
                .interval_active
                .load(std::sync::atomic::Ordering::Relaxed)
        );
    }

    #[test]
    fn peak_below_interval_baseline_or_final_live_is_rejected() {
        let accounting = AllocationAccounting::new();
        accounting.record_alloc_success(8);
        let token = accounting.begin_interval().unwrap();
        accounting
            .interval_peak_live_bytes
            .store(7, std::sync::atomic::Ordering::Relaxed);
        assert_eq!(token.finish(), Err(AccountingError::InconsistentSnapshot));
        assert!(accounting.snapshot().accounting_error);

        let accounting = AllocationAccounting::new();
        let token = accounting.begin_interval().unwrap();
        accounting.record_alloc_success(8);
        accounting
            .interval_peak_live_bytes
            .store(7, std::sync::atomic::Ordering::Relaxed);
        assert_eq!(token.finish(), Err(AccountingError::InconsistentSnapshot));
        assert!(accounting.snapshot().accounting_error);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn concurrent_event_updates_do_not_lose_atomic_counter_increments() {
        let accounting = AllocationAccounting::new();
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    for _ in 0..1000 {
                        accounting.record_alloc_success(1);
                    }
                });
            }
        });
        let snapshot = accounting.snapshot();
        assert_eq!(snapshot.alloc_count, 4000);
        assert_eq!(snapshot.cumulative_requested_bytes, 4000);
        assert_eq!(snapshot.live_bytes, 4000);
        assert!(!snapshot.accounting_error);
    }

    #[test]
    fn every_failed_event_type_is_counted_inside_interval() {
        let accounting = AllocationAccounting::new();
        let token = accounting.begin_interval().unwrap();
        accounting.record_alloc_failure();
        accounting.record_alloc_zeroed_failure();
        accounting.record_realloc_failure();
        let interval = token.finish().unwrap();
        assert_eq!(interval.alloc_failed_count(), 1);
        assert_eq!(interval.alloc_zeroed_failed_count(), 1);
        assert_eq!(interval.realloc_failed_count(), 1);
        assert_eq!(interval.requested_bytes(), 0);
        assert_eq!(interval.released_bytes(), 0);
    }

    #[test]
    fn snapshot_is_copyable_and_does_not_change_state() {
        let accounting = AllocationAccounting::new();
        accounting.record_alloc_success(9);
        let first = accounting.snapshot();
        let copied = first;
        assert_eq!(first, copied);
        assert_eq!(accounting.snapshot(), first);
    }

    #[test]
    fn signed_difference_handles_u64_values_without_overflow() {
        let interval = AllocationInterval {
            alloc_count: 0,
            alloc_zeroed_count: 0,
            realloc_count: 0,
            dealloc_count: 0,
            alloc_failed_count: 0,
            alloc_zeroed_failed_count: 0,
            realloc_failed_count: 0,
            requested_bytes: 0,
            released_bytes: 0,
            baseline_live_bytes: u64::MAX,
            final_live_bytes: 0,
            peak_live_bytes: u64::MAX,
        };
        assert_eq!(interval.net_live_change(), -i128::from(u64::MAX));
        assert_eq!(interval.peak_increase(), 0);
    }

    #[test]
    fn snapshot_consistency_helper_accepts_valid_empty_state() {
        let snapshot = AllocationSnapshot {
            alloc_count: 0,
            alloc_zeroed_count: 0,
            realloc_count: 0,
            dealloc_count: 0,
            alloc_failed_count: 0,
            alloc_zeroed_failed_count: 0,
            realloc_failed_count: 0,
            cumulative_requested_bytes: 0,
            cumulative_released_bytes: 0,
            live_bytes: 0,
            interval_peak_live_bytes: 0,
            accounting_error: false,
        };
        assert!(super::snapshot_is_consistent(snapshot));
    }
}
