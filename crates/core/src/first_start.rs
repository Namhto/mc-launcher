//! The instance that a new player finds after the first sign-in: vanilla Minecraft in its latest release.
//! It is an instance like any other, and it is made once. Nothing of the game is fetched for it.

use std::path::PathBuf;
use std::sync::Arc;

use crate::Outlet;
use crate::auth::{Auth, SignIn};
use crate::error::{Error, ErrorCode, Result};
use crate::event::{Event, LogLevel};
use crate::instance::{self, Game, NewInstance};
use crate::meta::Services;
use crate::meta::versions::{self, Kind};
use crate::net::Net;
use crate::settings::SettingsFile;
use crate::text::{fill, say};

pub(crate) struct FirstStart {
    /// The data folder.
    pub root: PathBuf,
    pub auth: Arc<Auth>,
    pub settings: Arc<SettingsFile>,
    pub meta: Services,
    pub net: Net,
    pub out: Arc<Outlet>,
}

impl FirstStart {
    /// Makes the instance if a player is signed in and this is still to be done. When it cannot be done
    /// now, the next sign-in or the next start of the launcher tries again.
    pub async fn get_ready(self) {
        let this = Arc::new(self);
        if let Err(error) = this.look().await {
            let line = format!("the instance for the first start: {error}");
            this.out.log(LogLevel::Warning, line);
        }
    }

    async fn look(self: &Arc<Self>) -> Result<()> {
        if !self.apart(Self::is_wanted).await? {
            return Ok(());
        }
        let file = self.root.join(versions::FILE);
        let latest = versions::list(&self.meta, &self.net, file, &self.out)
            .await?
            .latest;
        self.apart(move |this| this.make(latest)).await
    }

    /// Runs work that waits for the disk where it holds up nobody.
    async fn apart<T, W>(self: &Arc<Self>, work: W) -> Result<T>
    where
        T: Send + 'static,
        W: FnOnce(&Self) -> Result<T> + Send + 'static,
    {
        let this = Arc::clone(self);
        let done = tokio::task::spawn_blocking(move || work(&this)).await;
        done.unwrap_or_else(|error| {
            let detail = error.to_string();
            Err(Error::new(ErrorCode::Internal, say("task.broken"), detail))
        })
    }

    /// Whoever has instances already needs none, also not after they have deleted them.
    fn is_wanted(&self) -> Result<bool> {
        if !matches!(self.auth.state(), SignIn::SignedIn { .. }) {
            return Ok(false);
        }
        let current = self.settings.current();
        // Nobody can write into the file then, so it would be made again and again.
        if let Some(problem) = current.problem {
            return Err(problem);
        }
        if current.settings.first_sign_in.is_some() {
            return Ok(false);
        }
        let found = instance::find(&self.root)?;
        if found.all.is_empty() && found.unusable.is_empty() {
            return Ok(true);
        }
        self.settings.had_first_sign_in(None)?;
        Ok(false)
    }

    fn make(&self, latest: String) -> Result<()> {
        // The player may have made one in the meantime, or signed out.
        if !self.is_wanted()? {
            return Ok(());
        }
        let wanted = NewInstance {
            name: fill("first-start.name", &[("version", &latest)]).to_string(),
            game: Game {
                version: latest,
                kind: Kind::Release,
            },
            loader: None,
            folder: None,
            memory_mb: None,
        };
        let made = instance::create(&self.root, wanted)?;
        self.settings.had_first_sign_in(Some(made.id))?;
        self.out.send(Event::FirstInstance);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::{Duration, Instant};

    use mc_launcher_test_server::Answer;

    use crate::install::tests::Bench;
    use crate::instance::Instances;

    /// What the launcher does after a sign-in and at its start.
    fn get_ready(bench: &Bench) -> Instances {
        let first_start = bench.core.first_start().unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(first_start.get_ready());
        bench.core.instances().unwrap()
    }

    #[test]
    fn a_new_player_gets_the_latest_release_once_and_nothing_is_fetched_for_it() {
        let bench = Bench::with_a_version().signed_in();

        let found = get_ready(&bench);

        let made = &found.all[0];
        assert_eq!(
            (&*made.id, &*made.name),
            ("minecraft-1-18-2", "Minecraft 1.18.2")
        );
        assert_eq!((&*made.game.version, made.installed), ("1.18.2", false));
        assert_eq!(found.first.as_ref(), Some(&made.id));
        assert!(bench.core.tasks().list().is_empty());
        assert!(bench.server.requests_for("/v/1.18.2.json").is_empty());
        assert!(bench.server.requests_for("/client.jar").is_empty());

        assert_eq!(get_ready(&bench).all.len(), 1);
        bench.core.delete_instance(&made.id, "").unwrap();
        assert!(get_ready(&bench).all.is_empty());
        assert_eq!(bench.server.requests_for("/versions").len(), 1);
    }

    #[test]
    fn whoever_has_an_instance_gets_none_also_when_it_is_gone() {
        for content in [
            r#"{ "schema": 1, "name": "Mine", "game": { "version": "1.18.2", "type": "release" } }"#,
            "damaged",
        ] {
            let bench = Bench::with_a_version().signed_in();
            let mine = bench.folder.path().join("data/instances/mine");
            fs::create_dir_all(&mine).unwrap();
            fs::write(mine.join("instance.json"), content).unwrap();

            let found = get_ready(&bench);
            assert_eq!(found.all.len() + found.unusable.len(), 1, "{content}");
            assert_eq!(found.first, None, "{content}");

            fs::remove_dir_all(&mine).unwrap();
            assert_eq!(get_ready(&bench), Instances::default(), "{content}");
        }
    }

    #[test]
    fn when_it_cannot_be_made_now_a_later_try_makes_it() {
        let bench = Bench::with_a_version();
        // Nobody is signed in.
        assert!(get_ready(&bench).all.is_empty());

        let bench = bench.signed_in();
        // A newer launcher wrote the settings, and what it says of the first sign-in is not known.
        let settings = bench.folder.path().join("data/launcher.json");
        fs::write(&settings, r#"{ "schema": 2 }"#).unwrap();
        assert!(get_ready(&bench).all.is_empty());
        fs::remove_file(&settings).unwrap();

        bench.server.serve("/versions", [Answer::status(503)]);
        assert!(get_ready(&bench).all.is_empty());
        let logged = bench.log();
        let line = "the instance for the first start: ";
        assert_eq!(logged.iter().filter(|one| one.starts_with(line)).count(), 2);

        bench.mojang_describes(&[bench.game("1.18.2")]);
        assert_eq!(get_ready(&bench).all.len(), 1);
    }

    #[test]
    fn a_start_makes_it_for_a_player_who_is_signed_in_from_before() {
        let bench = Bench::with_a_version().signed_in();

        // The app calls it once at its start.
        bench.core.renew_sign_in().unwrap();

        let end = Instant::now() + Duration::from_secs(10);
        while bench.core.instances().unwrap().all.is_empty() {
            assert!(Instant::now() < end, "it was not made");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}
