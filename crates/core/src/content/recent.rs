//! What a source answered a short time ago, so that a player who goes back and forth between screens does
//! not wait again, and the source is not asked again.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::{Duration, Instant};

use tokio::sync::Mutex as Turn;

use crate::error::Error;

/// The answer to a question: the body, or that there is no such thing.
pub(super) type Body = Option<Arc<Vec<u8>>>;

/// Why nobody has answered the question of this turn.
pub(super) type Failed = Option<Error>;

/// It is in memory only.
#[derive(Debug)]
pub(super) struct Recent {
    /// How long an answer holds.
    fresh: Duration,
    /// How many bytes all answers may have together.
    most: usize,
    answers: Mutex<HashMap<String, (Instant, Body)>>,
    /// The questions that somebody asks at this moment.
    asked: Mutex<HashMap<String, Weak<Turn<Failed>>>>,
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
            asked: Mutex::default(),
        }
    }

    /// Whoever asks the source has the turn of the question meanwhile. Another one with the same question waits for it,
    /// and then finds the answer here, or in the turn why there is none.
    pub fn turn(&self, question: &str) -> Arc<Turn<Failed>> {
        let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        asked.retain(|_, turn| turn.strong_count() > 0);
        if let Some(turn) = asked.get(question).and_then(Weak::upgrade) {
            return turn;
        }
        let turn = Arc::new(Turn::new(None));
        asked.insert(question.to_owned(), Arc::downgrade(&turn));
        turn
    }

    pub fn forget(&self) {
        let mut answers = self.answers.lock().unwrap_or_else(PoisonError::into_inner);
        answers.clear();
        // Whoever asks anew does not wait for an answer to a question from before.
        let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        asked.clear();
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
