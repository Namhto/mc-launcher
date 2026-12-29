//! What a source answered a short time ago, so that a player who goes back and forth between screens does
//! not wait again, and the source is not asked again.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// The answer to a question: the body, or that there is no such thing.
pub(super) type Body = Option<Arc<Vec<u8>>>;

/// It is in memory only.
#[derive(Debug)]
pub(super) struct Recent {
    /// How long an answer holds.
    fresh: Duration,
    /// How many bytes all answers may have together.
    most: usize,
    answers: Mutex<HashMap<String, (Instant, Body)>>,
}

/// The question is kept as well, so an answer without a body counts too.
fn size(question: &str, body: &Body) -> usize {
    question.len() + body.as_ref().map_or(0, |body| body.len())
}

impl Recent {
    pub fn new(fresh: Duration, most: usize) -> Self {
        Self {
            fresh,
            most,
            answers: Mutex::default(),
        }
    }

    pub fn forget(&self) {
        let mut answers = self.answers.lock().unwrap_or_else(PoisonError::into_inner);
        answers.clear();
    }

    /// The answer, and when it came.
    pub fn get(&self, question: &str) -> Option<(Instant, Body)> {
        let answers = self.answers.lock().unwrap_or_else(PoisonError::into_inner);
        let (when, body) = answers.get(question)?;
        (when.elapsed() < self.fresh).then(|| (*when, body.clone()))
    }

    /// Keeps an answer that came then. The oldest ones go when there are too many, and one that is too large alone is not
    /// kept.
    pub fn keep(&self, question: String, body: Body, when: Instant) {
        if size(&question, &body) > self.most {
            return;
        }
        let mut answers = self.answers.lock().unwrap_or_else(PoisonError::into_inner);
        answers.insert(question, (when, body));
        answers.retain(|_, (when, _)| when.elapsed() < self.fresh);
        let mut all: usize = answers.iter().map(|(of, (_, body))| size(of, body)).sum();
        while all > self.most {
            let oldest = answers.iter().min_by_key(|(_, (when, _))| *when);
            let Some(oldest) = oldest.map(|(question, _)| question.clone()) else {
                return;
            };
            if let Some((_, body)) = answers.remove(&oldest) {
                all -= size(&oldest, &body);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::thread::sleep;

    use super::*;

    fn body(bytes: usize) -> Body {
        Some(Arc::new(vec![0; bytes]))
    }

    #[test]
    fn an_answer_holds_for_a_while_and_so_does_that_there_is_none() {
        let recent = Recent::new(Duration::from_millis(60), 1000);
        recent.keep("a".into(), body(3), Instant::now());
        recent.keep("b".into(), None, Instant::now());

        assert_eq!(recent.get("a").map(|(_, body)| body), Some(body(3)));
        assert_eq!(recent.get("b").map(|(_, body)| body), Some(None));
        assert_eq!(recent.get("c"), None);
        recent.forget();
        assert_eq!(recent.get("a"), None);
        recent.keep("a".into(), body(3), Instant::now());

        sleep(Duration::from_millis(70));
        assert_eq!(recent.get("a"), None);
        recent.keep("c".into(), None, Instant::now());
        assert_eq!(recent.answers.lock().unwrap().len(), 1);
    }

    #[test]
    fn the_oldest_go_when_there_are_too_many() {
        let recent = Recent::new(Duration::from_secs(60), 25);
        for question in ["a", "b", "c"] {
            recent.keep(question.into(), body(9), Instant::now());
            sleep(Duration::from_millis(20));
        }

        assert_eq!(recent.get("a"), None);
        assert!(recent.get("b").is_some() && recent.get("c").is_some());
        recent.keep("d".into(), body(30), Instant::now());
        assert_eq!(recent.get("d"), None);
        assert!(recent.get("b").is_some() && recent.get("c").is_some());
    }
}
