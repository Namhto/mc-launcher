//! The lists that Mojang and Fabric publish, such as the one of the game versions. Each is kept in the cache, so
//! that there is one without a network, and is fetched anew only when it has changed.

use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::Services;
use crate::Outlet;
use crate::error::{Error, Result};
use crate::event::LogLevel;
use crate::net::{Fetched, Net};
use crate::store::{self, Document, on_the_disk};

/// A list as it is kept.
pub(crate) trait Listing: Document + Clone + Send + 'static {
    /// What the log calls it: "the list of versions".
    const NAME: &str;

    /// Where its service has it.
    fn address(services: &Services) -> String;

    /// What of the answer is kept.
    fn read(body: &[u8], etag: Option<String>, services: &Services, out: &Outlet) -> Result<Self>;

    /// An answer that makes no sense.
    fn unreadable(reason: &str) -> Error;

    /// What the service calls this state of the list, if it has names for them.
    fn etag(&self) -> Option<&str>;

    /// The same list, about which the service said just now that it has not changed.
    fn confirmed(self) -> Self;
}

/// The list in the cache. `None` when there is none, or one that cannot be read, which the log says.
/// The service has it all, so nothing is lost then.
pub(crate) async fn in_the_cache<L: Listing>(file: &Path, out: &Outlet) -> Option<L> {
    let kept = on_the_disk(file, store::read::<L>).await;
    kept.unwrap_or_else(|error| {
        out.log(LogLevel::Warning, format!("{}: {error}", L::NAME));
        None
    })
}

/// The list as its service has it now, or else `kept`, the one from before, with the reason.
pub(crate) async fn asked<L: Listing>(
    services: &Services,
    net: &Net,
    file: &Path,
    kept: Option<L>,
    out: &Outlet,
) -> Result<(L, Option<Error>)> {
    let patience: Duration = match kept {
        Some(_) => services.patience,
        None => services.patience_without_a_list,
    };
    let etag = kept.as_ref().and_then(L::etag);

    let answer = net.get_list(&L::address(services), etag, patience).await;
    let new = match (answer, &kept) {
        (Ok(Fetched::Same), Some(kept)) => Ok(kept.clone().confirmed()),
        (Ok(Fetched::Same), None) => {
            Err(L::unreadable("nothing has changed, but there is no list"))
        }
        (Ok(Fetched::New { body, etag }), _) => L::read(&body, etag, services, out),
        (Err(error), _) => Err(error),
    };
    match (new, kept) {
        (Ok(new), _) => {
            let written = new.clone();
            let saved = on_the_disk(file, move |file| store::write(file, &written)).await;
            if let Err(error) = saved {
                out.log(LogLevel::Warning, format!("{}: {error}", L::NAME));
            }
            Ok((new, None))
        }
        (Err(problem), Some(kept)) => {
            out.log(LogLevel::Warning, format!("{}: {problem}", L::NAME));
            Ok((kept, Some(problem)))
        }
        (Err(problem), None) => Err(problem),
    }
}

/// The time in seconds since 1970.
pub(crate) fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| since.as_secs().try_into().unwrap_or(i64::MAX))
}
