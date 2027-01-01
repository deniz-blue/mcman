use std::time::{Duration, Instant};

#[derive(Default)]
pub(crate) struct Poll {
    last: Option<Instant>,
    in_flight: bool,
}

impl Poll {
    pub fn starts_if_due(&mut self, now: Instant, between: Duration) -> bool {
        let is_due = !self.in_flight
            && self
                .last
                .is_none_or(|last| now.duration_since(last) >= between);
        self.in_flight |= is_due;

        is_due
    }

    pub fn ended(&mut self, now: Instant) {
        self.in_flight = false;
        self.last = Some(now);
    }

    pub fn ask_again_at_once(&mut self) {
        self.last = None;
    }
}
