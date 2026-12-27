//! Observable pedal position plus the position latched by the last Strike.
//! Compute from integer elapsed frames so Process boundaries are irrelevant.
#[derive(Clone, Copy, Default)]
pub(super) struct Pedal {
    from: f64,
    target: f64,
    elapsed: u64,
    duration: u64,
    latched: f64,
}

impl Pedal {
    fn position(&self) -> f64 {
        if self.elapsed >= self.duration {
            return self.target;
        }
        self.from + (self.target - self.from) * (self.elapsed as f64 / self.duration as f64)
    }

    pub(super) fn set(&mut self, target: f64, duration: u64) {
        self.from = self.position();
        self.target = target;
        self.duration = duration;
        self.elapsed = 0;
    }

    pub(super) fn strike(&mut self, intensity: f64) {
        self.latched = intensity * self.position();
    }

    pub(super) fn sample(&mut self) -> f64 {
        let value = (self.position() + self.latched) * 0.25;
        if self.elapsed < self.duration {
            self.elapsed += 1;
        }
        value
    }
}
