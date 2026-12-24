//! Limits how often something may happen.

use std::time::{Duration, Instant};

#[derive(Debug, PartialEq, Eq)]
pub enum Pass {
    Yes,
    /// The first one too many in this period: the moment to say that more are left out.
    FirstRefusal,
    No,
}

/// Lets a number of things through per period. The next period begins with the first thing that
/// comes after the last one has ended.
#[derive(Debug)]
pub struct Throttle {
    limit: u32,
    period: Duration,
    began: Option<Instant>,
    count: u32,
}

impl Throttle {
    pub fn new(limit: u32, period: Duration) -> Self {
        Self {
            limit,
            period,
            began: None,
            count: 0,
        }
    }

    pub fn pass(&mut self, now: Instant) -> Pass {
        if self
            .began
            .is_none_or(|began| now.duration_since(began) >= self.period)
        {
            self.began = Some(now);
            self.count = 0;
        }
        self.count = self.count.saturating_add(1);
        if self.count <= self.limit {
            Pass::Yes
        } else if self.count == self.limit + 1 {
            Pass::FirstRefusal
        } else {
            Pass::No
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_limit_holds_for_a_period_and_then_starts_again() {
        let mut throttle = Throttle::new(2, Duration::from_secs(60));
        let start = Instant::now();
        let mut at = |seconds| throttle.pass(start + Duration::from_secs(seconds));

        assert_eq!(at(0), Pass::Yes);
        assert_eq!(at(1), Pass::Yes);
        assert_eq!(at(2), Pass::FirstRefusal);
        assert_eq!(at(59), Pass::No);
        assert_eq!(at(60), Pass::Yes);
        assert_eq!(at(61), Pass::Yes);
        assert_eq!(at(62), Pass::FirstRefusal);
    }
}
