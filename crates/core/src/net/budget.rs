//! How often a service may be asked, when it says so in advance.

use std::collections::VecDeque;
use std::time::Duration;

use tokio::sync::Mutex;
use tokio::time::{Instant, sleep_until};

/// Lets a number of requests through in any stretch of time of one length. The next one waits until the
/// oldest is that long ago.
#[derive(Debug)]
pub struct Budget {
    most: usize,
    period: Duration,
    /// When the last requests were let through, the oldest first.
    spent: Mutex<VecDeque<Instant>>,
}

impl Budget {
    pub fn new(most: usize, period: Duration) -> Self {
        Self {
            most: most.max(1),
            period,
            spent: Mutex::default(),
        }
    }

    #[cfg(test)]
    pub(crate) fn rate(&self) -> (usize, Duration) {
        (self.most, self.period)
    }

    /// Waits until one more request may go out, and counts it. Those that wait go in the order in which
    /// they came, because the first of them keeps the lock.
    pub(super) async fn take(&self) {
        let mut spent = self.spent.lock().await;
        if spent.len() >= self.most
            && let Some(oldest) = spent.front()
        {
            sleep_until(*oldest + self.period).await;
            spent.pop_front();
        }
        spent.push_back(Instant::now());
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    #[tokio::test]
    async fn no_stretch_of_time_has_more_requests_than_allowed() {
        let period = Duration::from_millis(120);
        let budget = Arc::new(Budget::new(3, period));
        let began = Instant::now();

        let all = (0..8).map(|_| {
            let budget = Arc::clone(&budget);
            tokio::spawn(async move {
                budget.take().await;
                Instant::now()
            })
        });
        let mut at = Vec::new();
        for one in all.collect::<Vec<_>>() {
            at.push(one.await.unwrap());
        }

        at.sort();
        assert!(at[2] - began < period, "the first three do not wait");
        assert!(at[3] - began >= period, "the fourth waits");
        assert!(at[6] - began >= period * 2, "the seventh waits twice");
    }

    #[tokio::test]
    async fn one_that_gives_up_while_it_waits_is_not_counted() {
        let budget = Budget::new(1, Duration::from_millis(80));
        budget.take().await;

        let given_up = tokio::time::timeout(Duration::from_millis(5), budget.take()).await;

        assert!(given_up.is_err());
        assert_eq!(budget.spent.lock().await.len(), 1);
    }
}
