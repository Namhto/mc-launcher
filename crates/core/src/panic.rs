//! What becomes of a mistake in the launcher: whoever waits for the work gets an error.

use std::future::{Future, poll_fn};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::pin::pin;
use std::task::Poll;

use crate::error::{Error, ErrorCode, Result};
use crate::text::say;

/// The error that stands for a panic. The words of a panic can hold a piece of what the program was reading, which may
/// be a token, so the error does not have them. `detail` says for the log what ended.
pub(crate) fn broken(detail: &str) -> Error {
    Error::new(ErrorCode::Internal, say("task.broken"), detail)
}

/// The answer of the work, or an error when it panics.
///
/// What the work has left half done can be seen afterwards. That is no worse than without this: a thread that panics
/// ends alone, and the launcher goes on with what is there.
pub(crate) fn caught<T>(work: impl FnOnce() -> T) -> Result<T> {
    catch_unwind(AssertUnwindSafe(work)).map_err(|_| broken("work in the launcher panicked"))
}

/// The same for work that waits in between.
pub(crate) async fn caught_async<T>(work: impl Future<Output = T>) -> Result<T> {
    let mut work = pin!(work);
    poll_fn(|context| match caught(|| work.as_mut().poll(context)) {
        Ok(Poll::Ready(answer)) => Poll::Ready(Ok(answer)),
        Ok(Poll::Pending) => Poll::Pending,
        Err(error) => Poll::Ready(Err(error)),
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_that_panics_is_an_error_without_the_words_of_the_panic() {
        let error = caught(|| -> u32 { panic!("token=abc") }).unwrap_err();

        assert_eq!(error.code, ErrorCode::Internal);
        assert!(!format!("{error} {error:?}").contains("token"), "{error}");
        assert_eq!(caught(|| 3).unwrap(), 3);
    }

    #[tokio::test]
    async fn so_is_work_that_panics_after_it_has_waited() {
        let work = async {
            tokio::task::yield_now().await;
            panic!("token=abc")
        };

        let error = caught_async::<u32>(work).await.unwrap_err();

        assert_eq!(error.code, ErrorCode::Internal);
        assert!(!format!("{error} {error:?}").contains("token"), "{error}");
        let waits = async {
            tokio::task::yield_now().await;
            3
        };
        assert_eq!(caught_async(waits).await.unwrap(), 3);
    }
}
