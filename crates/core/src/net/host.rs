//! What the downloads share: the places at each server, and the name of each unfinished file.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tokio::sync::{OwnedMutexGuard, Semaphore, SemaphorePermit};
use tokio::time::{Instant, sleep_until};

pub(super) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One server, as all downloads from it see it.
#[derive(Debug)]
pub(super) struct Host {
    places: Semaphore,
    quiet_until: Mutex<Option<Instant>>,
}

impl Host {
    pub fn new(at_once: usize) -> Self {
        Self {
            places: Semaphore::new(at_once.max(1)),
            quiet_until: Mutex::new(None),
        }
    }

    /// Waits for one of the places at this server. Whoever holds it may send a request.
    pub async fn place(&self) -> SemaphorePermit<'_> {
        self.places
            .acquire()
            .await
            .expect("nobody closes the places of a server")
    }

    /// The server asked to be left alone for this long. That holds for every download from it.
    pub fn quiet_for(&self, time: Duration) {
        let until = Instant::now() + time;
        let mut quiet_until = lock(&self.quiet_until);
        if quiet_until.is_none_or(|already| already < until) {
            *quiet_until = Some(until);
        }
    }

    /// How long the server still wants to be left alone.
    pub fn quiet_left(&self) -> Duration {
        lock(&self.quiet_until).map_or(Duration::ZERO, |until| {
            until.saturating_duration_since(Instant::now())
        })
    }

    /// Waits until the server may be asked again.
    pub async fn may_be_asked(&self) {
        loop {
            let until = *lock(&self.quiet_until);
            match until {
                Some(until) if until > Instant::now() => sleep_until(until).await,
                _ => return,
            }
        }
    }
}

/// The names of the unfinished files that a download is writing right now. Two downloads of the
/// same content write the same unfinished file, so the second waits for the first.
#[derive(Debug, Default)]
pub(super) struct Busy {
    names: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
}

impl Busy {
    /// Waits until nobody else writes the file of this name, and keeps it until the answer is
    /// dropped.
    pub async fn take(&self, name: &str) -> Alone<'_> {
        let one = Arc::clone(lock(&self.names).entry(name.to_owned()).or_default());
        // Before the wait, so that the name is tidied up as well when the wait is given up.
        let name = Name {
            busy: self,
            name: name.to_owned(),
        };
        let held = one.lock_owned().await;
        Alone {
            _held: held,
            _name: name,
        }
    }

    /// The same without a wait: nothing when somebody else writes the file of this name.
    pub fn try_take(&self, name: &str) -> Option<Alone<'_>> {
        let one = Arc::clone(lock(&self.names).entry(name.to_owned()).or_default());
        let name = Name {
            busy: self,
            name: name.to_owned(),
        };
        let held = one.try_lock_owned().ok()?;
        Some(Alone {
            _held: held,
            _name: name,
        })
    }

    #[cfg(test)]
    fn names(&self) -> usize {
        lock(&self.names).len()
    }
}

/// The right to write one unfinished file. The fields are dropped in this order: the file is let
/// go first, and then its name is taken from the list when nobody waits for it.
#[derive(Debug)]
pub(super) struct Alone<'a> {
    _held: OwnedMutexGuard<()>,
    _name: Name<'a>,
}

#[derive(Debug)]
struct Name<'a> {
    busy: &'a Busy,
    name: String,
}

impl Drop for Name<'_> {
    fn drop(&mut self) {
        let mut names = lock(&self.busy.names);
        // Only the list itself still knows the name.
        if names
            .get(&self.name)
            .is_some_and(|one| Arc::strong_count(one) == 1)
        {
            names.remove(&self.name);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use tokio::time::{sleep, timeout};

    use super::*;

    const SOON: Duration = Duration::from_millis(50);

    #[tokio::test]
    async fn a_server_has_as_many_places_as_it_was_given() {
        let host = Host::new(2);

        let _first = host.place().await;
        let _second = host.place().await;

        assert!(timeout(SOON, host.place()).await.is_err());
    }

    #[tokio::test]
    async fn a_place_that_is_given_back_goes_to_the_next() {
        let host = Host::new(1);

        let first = host.place().await;
        drop(first);

        assert!(timeout(SOON, host.place()).await.is_ok());
    }

    #[tokio::test]
    async fn a_server_with_no_place_at_all_still_gets_one() {
        let host = Host::new(0);

        assert!(timeout(SOON, host.place()).await.is_ok());
    }

    #[tokio::test]
    async fn a_server_that_asked_for_quiet_is_not_asked_before_the_time_is_over() {
        let host = Host::new(1);
        let began = Instant::now();

        host.quiet_for(Duration::from_millis(120));
        host.may_be_asked().await;

        assert!(began.elapsed() >= Duration::from_millis(120));
    }

    #[tokio::test]
    async fn a_shorter_quiet_does_not_end_a_longer_one() {
        let host = Host::new(1);
        let began = Instant::now();

        host.quiet_for(Duration::from_millis(120));
        host.quiet_for(Duration::from_millis(1));
        host.may_be_asked().await;

        assert!(began.elapsed() >= Duration::from_millis(120));
    }

    #[tokio::test]
    async fn a_quiet_that_grows_while_someone_waits_is_waited_out() {
        let host = Arc::new(Host::new(1));
        let began = Instant::now();
        host.quiet_for(Duration::from_millis(200));

        let waiting = Arc::clone(&host);
        let waiter = tokio::spawn(async move { waiting.may_be_asked().await });
        // The waiter begins to wait for the short quiet. Only a computer that stands still for all
        // of it, right here, could change the result.
        tokio::task::yield_now().await;
        host.quiet_for(Duration::from_millis(300));
        waiter.await.expect("the wait ends");

        assert!(began.elapsed() >= Duration::from_millis(300));
    }

    #[tokio::test]
    async fn a_server_that_never_asked_for_quiet_may_be_asked_at_once() {
        let host = Host::new(1);

        assert!(timeout(SOON, host.may_be_asked()).await.is_ok());
    }

    #[tokio::test]
    async fn one_at_a_time_has_a_name_and_other_names_do_not_wait() {
        let busy = Busy::default();

        let first = busy.take("a.part").await;

        assert!(timeout(SOON, busy.take("a.part")).await.is_err());
        assert!(timeout(SOON, busy.take("b.part")).await.is_ok());

        drop(first);
        assert!(timeout(SOON, busy.take("a.part")).await.is_ok());
    }

    #[tokio::test]
    async fn a_name_is_taken_without_a_wait_only_when_it_is_free() {
        let busy = Busy::default();

        let first = busy.try_take("a.part").expect("it is free");

        assert!(busy.try_take("a.part").is_none());
        assert!(busy.try_take("b.part").is_some());
        assert_eq!(busy.names(), 1);

        drop(first);
        assert!(busy.try_take("a.part").is_some());
        assert_eq!(busy.names(), 0);
    }

    #[tokio::test]
    async fn whoever_waits_for_a_name_gets_it_when_it_is_free() {
        let busy = Arc::new(Busy::default());
        let writers = Arc::new(AtomicUsize::new(0));
        let mut waiting = tokio::task::JoinSet::new();

        for _ in 0..8 {
            let (busy, writers) = (Arc::clone(&busy), Arc::clone(&writers));
            waiting.spawn(async move {
                let _alone = busy.take("a.part").await;
                assert_eq!(writers.fetch_add(1, Ordering::SeqCst), 0);
                sleep(Duration::from_millis(5)).await;
                writers.fetch_sub(1, Ordering::SeqCst);
            });
        }

        while let Some(done) = waiting.join_next().await {
            done.unwrap();
        }
        assert_eq!(busy.names(), 0);
    }

    #[tokio::test]
    async fn no_name_is_left_when_everyone_is_done_or_gave_up() {
        let busy = Busy::default();

        let first = busy.take("a.part").await;
        // Gives up while the first one still has the name.
        assert!(timeout(SOON, busy.take("a.part")).await.is_err());
        assert_eq!(busy.names(), 1);
        drop(first);

        assert_eq!(busy.names(), 0);
    }

    #[tokio::test]
    async fn a_name_stays_while_someone_who_waited_has_it() {
        let busy = Arc::new(Busy::default());
        let first = busy.take("a.part").await;
        let second = {
            let busy = Arc::clone(&busy);
            tokio::spawn(async move {
                let _alone = busy.take("a.part").await;
                sleep(Duration::from_millis(100)).await;
            })
        };
        sleep(SOON).await;

        drop(first);
        sleep(Duration::from_millis(20)).await;

        assert_eq!(busy.names(), 1);
        second.await.unwrap();
        assert_eq!(busy.names(), 0);
    }
}
