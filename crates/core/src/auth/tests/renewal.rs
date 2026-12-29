//! The renewal of the session: what is asked, what the player notices, and what stays.

use super::*;

/// How Microsoft answers a renewal.
const RENEWED: &str = r#"{"token_type":"bearer","expires_in":3600,"access_token":"secret-access-2","refresh_token":"secret-refresh-2"}"#;

/// A token for Minecraft that ends after this many seconds.
fn minecraft_for(seconds: u64) -> Answer {
    Answer::status(200).body(format!(
        r#"{{"access_token":"secret-minecraft-2","expires_in":{seconds}}}"#
    ))
}

fn given(body: &str) -> Answer {
    Answer::status(200).body(body)
}

fn refused(reason: &str) -> Answer {
    Answer::status(400).body(format!(
        r#"{{"error":"{reason}","error_description":"secret-text"}}"#
    ))
}

/// A player who signed in before the launcher was started, which has not asked anybody yet.
fn a_player_from_before() -> Trial {
    let trial = a_signed_in_player().starts_again();
    assert_eq!(trial.core.sign_in_state(), signed_in());
    trial.server.serve("/token", [given(RENEWED)]);
    trial.server.serve("/minecraft", [minecraft_for(86_400)]);
    trial
}

impl Trial {
    /// A game is about to start.
    fn starts_a_game(&self) -> Result<ForAGame> {
        let runtime = self.core.tasks().runtime().unwrap();
        runtime.block_on(self.core.sign_in_for_a_game())
    }

    /// How often a renewal or a sign-in asked Microsoft.
    fn asked(&self) -> usize {
        self.server.requests_for("/token").len()
    }

    fn token_in_memory(&self) -> Option<Secret> {
        let now = lock(&self.core.auth.now);
        let minecraft = now.session.as_ref()?.minecraft.as_ref()?;
        Some(minecraft.token.clone())
    }

    /// Everything that the UI was told about the sign-in and that is in the log, up to now.
    fn told(&self) -> (Vec<SignIn>, String) {
        let (mut states, mut log) = (Vec::new(), String::new());
        while let Ok(event) = self.events.try_recv() {
            match event {
                Event::SignIn(state) => states.push(state),
                Event::Log(line) => log += &format!("{}\n", line.text),
                _ => {}
            }
        }
        (states, log)
    }
}

/// The problem that a signed-in player reads.
fn notice(state: SignIn) -> Error {
    match state {
        SignIn::SignedIn {
            problem: Some(problem),
            ..
        } => problem,
        other => panic!("there is no notice: {other:?}"),
    }
}

fn message(state: SignIn) -> String {
    notice(state).message.to_string()
}

const NOT_RENEWED: &str = "Your session was not renewed. You can still play in single-player.";

#[test]
fn at_the_start_the_session_is_renewed_and_the_player_notices_nothing() {
    let trial = a_player_from_before();
    let before = trial.asked();

    trial.core.renew_sign_in().unwrap();
    let until = Instant::now() + SOON;
    while trial.token_in_memory().is_none() {
        assert!(Instant::now() < until, "{:?}", trial.told());
        std::thread::sleep(Duration::from_millis(10));
    }

    assert_eq!(trial.asked(), before + 1);
    let sent = form(&trial.server.requests_for("/token")[before].body);
    assert_eq!(sent["client_id"], MICROSOFT_CLIENT_ID);
    assert_eq!(sent["grant_type"], "refresh_token");
    assert_eq!(sent["refresh_token"], "secret-refresh");
    assert_eq!(sent["scope"], "XboxLive.signin offline_access");
    assert_eq!(trial.core.sign_in_state(), signed_in());
    // The new token is there for the start after this one.
    assert_eq!(
        trial.kept_token(PLAYER_ID).as_deref(),
        Some("secret-refresh-2")
    );
    // The page of the browser and the steps on the screen stay closed.
    let (states, log) = trial.told();
    assert_eq!(states, []);
    assert!(log.contains("the session was renewed"), "{log}");
    assert!(!log.contains("secret"), "{log}");
}

#[test]
fn nobody_is_asked_while_nobody_is_signed_in() {
    let trial = Trial::new();

    trial.core.renew_sign_in().unwrap();
    let problem = trial.starts_a_game().unwrap_err();

    assert_eq!(problem.message, "Sign in to play.");
    assert_eq!(trial.server.requests().len(), 0);
}

#[test]
fn a_game_gets_the_player_and_a_token_that_lasts_for_an_evening() {
    // An hour before its end, and with a whole day.
    for (seconds, asked) in [(3600, 1), (86_400, 0)] {
        let trial = Trial::new();
        trial.gives_tokens();
        trial.server.serve(
            "/minecraft",
            [
                Answer::status(200).body(format!(
                    r#"{{"access_token":"secret-minecraft","expires_in":{seconds}}}"#
                )),
                minecraft_for(86_400),
            ],
        );
        let mut trial = trial;
        in_the_browser_again(&trial);
        trial.signs_in();
        let before = trial.asked();

        let game = trial.starts_a_game().unwrap();

        assert_eq!(trial.asked(), before + asked, "{seconds}");
        assert_eq!(game.id, PLAYER_ID);
        assert_eq!(game.name, "PixelMarten");
        assert_eq!(game.notice, None);
        let token = ["secret-minecraft", "secret-minecraft-2"][asked];
        assert_eq!(game.token, Some(Secret::new(token)));
        // The next game finds the session good.
        trial.starts_a_game().unwrap();
        assert_eq!(trial.asked(), before + asked, "{seconds}");
    }
}

/// `in_the_browser` with the tokens that the trial gives already.
fn in_the_browser_again(trial: &Trial) {
    trial.core.start_sign_in().unwrap();
    trial.page().comes_back_with_a_code();
}

#[test]
fn a_game_that_starts_during_the_renewal_waits_for_it_and_does_not_ask_again() {
    let trial = a_player_from_before();
    let before = trial.asked();
    let slowly = given(RENEWED).after(Duration::from_millis(300));
    trial
        .server
        .serve("/token", [slowly, refused("invalid_grant")]);

    trial.core.renew_sign_in().unwrap();
    let until = Instant::now() + SOON;
    while trial.asked() == before {
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(5));
    }
    let game = trial.starts_a_game().unwrap();

    assert_eq!(game.token, Some(Secret::new("secret-minecraft-2")));
    assert_eq!(trial.asked(), before + 1);
}

#[test]
fn a_new_name_and_a_new_face_are_there_after_a_renewal_and_after_the_next_start() {
    let trial = a_player_from_before();
    let renamed = format!(r#"{{"id":"{PLAYER_ID}","name":"Marten_2","skins":[],"capes":[]}}"#);
    trial.server.serve("/profile", [given(&renamed)]);

    trial.starts_a_game().unwrap();

    let renamed = SignIn::SignedIn {
        player: Player {
            name: "Marten_2".into(),
            face: None,
        },
        problem: None,
    };
    assert_eq!(trial.told().0, std::slice::from_ref(&renamed));
    assert_eq!(trial.starts_again().core.sign_in_state(), renamed);
}

#[test]
fn a_skin_that_does_not_come_leaves_the_face_as_it_was() {
    let trial = a_player_from_before();
    trial
        .server
        .serve("/texture/1a4af718", [Answer::status(404)]);

    trial.starts_a_game().unwrap();

    assert_eq!(trial.core.sign_in_state(), signed_in());
}

#[test]
fn without_a_new_token_of_microsoft_the_old_one_goes_on() {
    let trial = a_player_from_before();
    trial
        .server
        .serve("/token", [given(r#"{"access_token":"secret-access-2"}"#)]);

    let game = trial.starts_a_game().unwrap();

    assert!(game.token.is_some());
    assert_eq!(
        trial.kept_token(PLAYER_ID).as_deref(),
        Some("secret-refresh")
    );
}

/// Every file of a folder, with what is in it.
fn everything_in(folder: &std::path::Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(everything_in(&path));
        } else {
            files.push((path.clone(), std::fs::read(path).unwrap()));
        }
    }
    files.sort();
    files
}

#[test]
fn a_revoked_token_leads_to_sign_in_again_and_leaves_the_instances_alone() {
    for reason in ["invalid_grant", "interaction_required", "consent_required"] {
        let mut trial = a_player_from_before();
        let instances = trial.folder.path().join("instances");
        let worlds = instances.join("one/.minecraft/saves/World");
        std::fs::create_dir_all(&worlds).unwrap();
        std::fs::write(worlds.join("level.dat"), "a world").unwrap();
        std::fs::write(instances.join("one/instance.json"), "{}").unwrap();
        let before = everything_in(&instances);
        trial.server.serve("/token", [refused(reason)]);

        trial.core.renew_sign_in().unwrap();
        let problem = trial.problem();

        assert_eq!(problem.code, ErrorCode::SignInOver);
        assert!(problem.message.ends_with("Sign in again."), "{problem}");
        assert!(problem.detail.contains(reason), "{problem}");
        assert!(!problem.to_string().contains("secret"), "{problem}");
        // Play says the same.
        assert_eq!(trial.starts_a_game().unwrap_err().message, problem.message);
        assert_eq!(trial.kept_token(PLAYER_ID), None);
        let file = std::fs::read_to_string(trial.accounts()).unwrap();
        assert!(!file.contains("PixelMarten"), "{file}");
        assert_eq!(everything_in(&instances), before);
        // And the player can do so.
        trial.server.serve("/token", [given(RENEWED)]);
        trial.core.start_sign_in().unwrap();
        assert_eq!(trial.next(), SignIn::InBrowser);
        trial.core.cancel_sign_in();
        assert_eq!(trial.starts_again().core.sign_in_state(), NOBODY);
    }
}

#[test]
fn a_revoked_token_that_cannot_be_deleted_signs_nobody_in_at_the_next_start() {
    let mut trial = a_player_from_before();
    trial.server.serve("/token", [refused("invalid_grant")]);
    trial.credentials.breaks();

    trial.core.renew_sign_in().unwrap();
    assert_eq!(trial.problem().code, ErrorCode::SignInOver);

    trial.credentials.is_repaired();
    let trial = trial.starts_again();
    assert_eq!(trial.core.sign_in_state(), NOBODY);
    assert_eq!(trial.kept_token(PLAYER_ID), None);
}

#[test]
fn an_account_that_lost_the_game_has_to_sign_in_again() {
    let mut trial = a_player_from_before();
    trial.server.serve("/licence", [given(r#"{"items":[]}"#)]);

    trial.core.renew_sign_in().unwrap();
    let problem = trial.problem();

    assert_eq!(problem.code, ErrorCode::SignInOver);
    assert!(problem.message.contains("does not own"), "{problem}");
    assert_eq!(trial.kept_token(PLAYER_ID), None);
}

#[test]
fn without_a_network_the_player_can_start_a_game_and_reads_that_nothing_was_renewed() {
    let trial = a_player_from_before();
    trial
        .server
        .serve("/token", [given(RENEWED).cut_after(3), given(RENEWED)]);

    let game = trial.starts_a_game().unwrap();

    assert_eq!(game.id, PLAYER_ID);
    assert_eq!(game.name, "PixelMarten");
    assert_eq!(game.token, None);
    let told = game.notice.unwrap();
    assert_eq!(told.code, ErrorCode::NotRenewed);
    assert_eq!(told.message, NOT_RENEWED);
    let (states, log) = trial.told();
    assert_eq!(states.len(), 1);
    assert_eq!(message(states[0].clone()), NOT_RENEWED);
    assert!(log.contains("not renewed: "), "{log}");
    assert_eq!(
        trial.kept_token(PLAYER_ID).as_deref(),
        Some("secret-refresh")
    );

    // The network is back at the next game, and the notice goes away.
    let game = trial.starts_a_game().unwrap();
    assert_eq!(game.notice, None);
    assert!(game.token.is_some());
    assert_eq!(trial.told().0, [signed_in()]);
}

#[test]
fn a_service_that_says_no_for_now_leaves_the_player_signed_in() {
    let xbox = |reason: u64| Answer::status(401).body(format!(r#"{{"XErr":{reason}}}"#));
    let not_approved = Answer::status(403)
        .body(r#"{"errorMessage":"Invalid app registration, see https://aka.ms/AppRegInfo"}"#);
    let another = given(r#"{"id":"00000000000000000000000000000000","name":"Other"}"#);
    for (path, answer, reads) in [
        ("/token", Answer::status(503), NOT_RENEWED),
        ("/token", refused("temporarily_unavailable"), NOT_RENEWED),
        (
            "/token",
            given(r#"{"access_token":"a","refresh_token":""}"#),
            NOT_RENEWED,
        ),
        ("/xsts", xbox(2_148_916_227), "enforcement.xbox.com"),
        ("/xsts", xbox(2_148_916_233), "no Xbox profile yet"),
        ("/xsts", xbox(2_148_916_235), "country or region"),
        ("/xsts", xbox(2_148_916_236), "is an adult"),
        ("/xsts", xbox(2_148_916_238), "belongs to a child"),
        ("/profile", Answer::status(404), "no player profile yet"),
        ("/minecraft", not_approved, NOT_RENEWED),
        ("/minecraft", Answer::status(500), NOT_RENEWED),
        ("/licence", Answer::status(429), NOT_RENEWED),
        ("/profile", Answer::status(500), NOT_RENEWED),
        ("/xbox", given("{}"), NOT_RENEWED),
        ("/licence", given("[]"), NOT_RENEWED),
        ("/profile", another, NOT_RENEWED),
    ] {
        let trial = a_player_from_before();
        trial.server.serve(path, [answer]);

        let game = trial.starts_a_game().unwrap();

        assert_eq!(game.token, None, "{path}");
        let told = notice(trial.core.sign_in_state());
        // The screen tells the player only what they can do something about.
        let theirs = reads != NOT_RENEWED;
        let code = if theirs {
            ErrorCode::Account
        } else {
            ErrorCode::NotRenewed
        };
        assert_eq!(told.code, code, "{path}: {told}");
        assert_eq!(game.notice.as_ref(), Some(&told), "{path}");
        let told = told.message.to_string();
        assert!(told.contains(reads), "{path}: {told}");
        assert_eq!(told == NOT_RENEWED, !theirs, "{path}: {told}");
        assert!(told.ends_with(NOT_RENEWED), "{path}: {told}");
        // Whoever is signed in would have to sign out for that, and could not play any more.
        assert!(!told.contains("again"), "{path}: {told}");
        assert!(trial.kept_token(PLAYER_ID).is_some(), "{path}");
        assert_eq!(trial.starts_again().core.sign_in_state(), signed_in());
    }
}

#[test]
fn a_token_that_is_still_good_starts_the_game_although_it_was_not_renewed() {
    let trial = a_player_from_before();
    trial.server.serve("/minecraft", [minecraft_for(3600)]);
    trial.starts_a_game().unwrap();
    trial.server.serve("/token", [Answer::status(503)]);

    let game = trial.starts_a_game().unwrap();

    assert_eq!(game.token, Some(Secret::new("secret-minecraft-2")));
    assert_eq!(game.notice.unwrap().message, NOT_RENEWED);

    // One that has ended does not go to the game.
    if let Some(session) = &mut lock(&trial.core.auth.now).session {
        session.minecraft.as_mut().unwrap().until = SystemTime::now();
    }
    assert_eq!(trial.starts_a_game().unwrap().token, None);
}

#[test]
fn a_service_that_never_answers_holds_a_game_up_for_a_while_only() {
    let mut trial = a_player_from_before();
    Arc::get_mut(&mut trial.core.auth)
        .unwrap()
        .services
        .patience_for_renewal = Duration::from_millis(300);
    trial
        .server
        .serve("/xbox", [Answer::status(200).body("x").stall_after(0)]);

    let started = Instant::now();
    let game = trial.starts_a_game().unwrap();

    assert!(started.elapsed() < SOON / 2);
    assert_eq!(game.token, None);
    assert!(game.notice.unwrap().detail.contains("not done in 300ms"));
}

#[test]
fn a_sign_out_during_the_renewal_stays_one() {
    let mut trial = a_player_from_before();
    let before = trial.asked();
    let slowly = given(RENEWED).after(Duration::from_millis(300));
    trial.server.serve("/token", [slowly]);
    trial.core.renew_sign_in().unwrap();
    let until = Instant::now() + SOON;
    while trial.asked() == before {
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(5));
    }

    trial.core.sign_out().unwrap();
    assert_eq!(trial.next(), NOBODY);
    std::thread::sleep(Duration::from_millis(500));

    assert_eq!(trial.core.sign_in_state(), NOBODY);
    assert_eq!(trial.kept_token(PLAYER_ID), None);
    assert_eq!(trial.told().0, []);
}

#[test]
fn a_sign_in_that_was_not_kept_is_renewed_and_still_ends_with_the_launcher() {
    let mut trial = Trial::new();
    trial.credentials.breaks();
    in_the_browser(&trial);
    trial.signs_in();
    trial.credentials.is_repaired();
    let not_kept = message(trial.core.sign_in_state());
    assert!(not_kept.starts_with("Windows did not keep"), "{not_kept}");
    if let Some(session) = &mut lock(&trial.core.auth.now).session {
        session.minecraft = None;
    }
    trial.server.serve("/token", [given(RENEWED)]);

    assert!(trial.starts_a_game().unwrap().token.is_some());

    assert_eq!(message(trial.core.sign_in_state()), not_kept);
    assert_eq!(trial.kept_token(PLAYER_ID), None);
    assert_eq!(trial.starts_again().core.sign_in_state(), NOBODY);
}

#[test]
fn a_new_token_that_windows_does_not_keep_costs_nothing_now() {
    let trial = a_player_from_before();
    trial.credentials.breaks();

    let game = trial.starts_a_game().unwrap();

    assert!(game.token.is_some());
    assert_eq!(trial.core.sign_in_state(), signed_in());
    // The one from before is still good at the next start.
    assert_eq!(
        trial.kept_token(PLAYER_ID).as_deref(),
        Some("secret-refresh")
    );
}

#[test]
fn a_new_token_of_microsoft_is_not_lost_when_a_later_step_fails() {
    let trial = a_player_from_before();
    let before = trial.asked();
    trial.server.serve("/xbox", [Answer::status(500)]);

    trial.starts_a_game().unwrap();
    assert_eq!(
        trial.kept_token(PLAYER_ID).as_deref(),
        Some("secret-refresh-2")
    );
    trial.starts_a_game().unwrap();

    let sent = form(&trial.server.requests_for("/token")[before + 1].body);
    assert_eq!(sent["refresh_token"], "secret-refresh-2");
}

#[test]
fn a_game_waits_for_one_renewal_also_when_that_does_not_work() {
    let trial = a_player_from_before();
    let before = trial.asked();
    let slowly = Answer::status(503).after(Duration::from_millis(300));
    trial.server.serve("/token", [slowly, given(RENEWED)]);
    trial.core.renew_sign_in().unwrap();
    let until = Instant::now() + SOON;
    while trial.asked() == before {
        assert!(Instant::now() < until);
        std::thread::sleep(Duration::from_millis(5));
    }

    let game = trial.starts_a_game().unwrap();

    assert_eq!(game.notice.unwrap().message, NOT_RENEWED);
    assert_eq!(trial.asked(), before + 1);
    // The next one tries it again.
    assert_eq!(trial.starts_a_game().unwrap().notice, None);
}

#[test]
fn a_game_after_a_sign_in_that_ended_asks_for_one() {
    // The player stopped it, and Microsoft refused it.
    let mut trial = Trial::new();
    trial.core.start_sign_in().unwrap();
    trial.page();
    trial.core.cancel_sign_in();
    let problem = trial.starts_a_game().unwrap_err();
    assert_eq!(problem.message, "Sign in to play.");
    assert_eq!(problem.code, ErrorCode::SignIn);

    trial.server.serve("/token", [refused("invalid_grant")]);
    in_the_browser_again(&trial);
    while !matches!(
        trial.next(),
        SignIn::SignedOut { problem: Some(problem), .. } if problem.code == ErrorCode::SignIn
    ) {}
    assert_eq!(
        trial.starts_a_game().unwrap_err().message,
        "Sign in to play."
    );

    // The player does not know yet why nobody is signed in.
    for (file, code) in [
        ("{", ErrorCode::DamagedFile),
        (r#"{"schema":99}"#, ErrorCode::NewerFile),
    ] {
        std::fs::write(trial.accounts(), file).unwrap();
        trial = trial.starts_again();
        assert_eq!(trial.starts_a_game().unwrap_err().code, code);
    }
}

#[test]
fn a_game_after_windows_did_not_give_the_sign_in_says_so() {
    let trial = a_player_from_before();
    trial.credentials.breaks();

    let problem = trial.starts_again().starts_a_game().unwrap_err();

    assert_eq!(problem.code, ErrorCode::Storage);
}

#[test]
fn the_token_has_to_be_good_for_six_hours() {
    for (minutes, asked) in [(6 * 60 - 1, 1), (6 * 60 + 2, 0)] {
        let trial = a_player_from_before();
        trial
            .server
            .serve("/minecraft", [minecraft_for(minutes * 60)]);
        trial.starts_a_game().unwrap();
        let before = trial.asked();

        trial.starts_a_game().unwrap();

        assert_eq!(trial.asked(), before + asked, "{minutes}");
    }
}

#[test]
fn a_refresh_asks_although_the_session_is_good_for_long() {
    let trial = a_player_from_before();
    trial.starts_a_game().unwrap();
    let before = trial.asked();
    let renamed = format!(r#"{{"id":"{PLAYER_ID}","name":"Marten_2","skins":[],"capes":[]}}"#);
    trial.server.serve("/profile", [given(&renamed)]);
    let refreshes = || {
        let runtime = trial.core.tasks().runtime().unwrap();
        runtime.block_on(trial.core.refresh_profile())
    };

    refreshes().unwrap();
    assert_eq!(trial.asked(), before + 1);
    let SignIn::SignedIn { player, .. } = trial.core.sign_in_state() else {
        panic!("still signed in");
    };
    assert_eq!(player.name, "Marten_2");

    // Without an answer they stay signed in, and whoever pressed the button learns of it.
    trial.server.serve("/token", [Answer::status(503)]);
    assert_eq!(refreshes().unwrap_err().code, ErrorCode::NotRenewed);
    assert_eq!(message(trial.core.sign_in_state()), NOT_RENEWED);
    // The next launch tries it again, although the token is still good for long.
    trial.server.serve("/token", [given(RENEWED)]);
    assert!(trial.starts_a_game().unwrap().notice.is_none());
    let state = trial.core.sign_in_state();
    assert!(matches!(state, SignIn::SignedIn { problem: None, .. }));

    trial.server.serve("/token", [refused("invalid_grant")]);
    assert_eq!(refreshes().unwrap_err().code, ErrorCode::SignInOver);
    assert_eq!(refreshes().unwrap_err().code, ErrorCode::SignInOver);
    assert_eq!(trial.core.player_id(), None);
}

#[test]
fn the_player_id_has_the_dashes_that_servers_write() {
    let trial = a_player_from_before();

    let id = trial.core.player_id().unwrap();

    assert_eq!(id.replace('-', ""), PLAYER_ID);
    let lengths: Vec<_> = id.split('-').map(str::len).collect();
    assert_eq!(lengths, [8, 4, 4, 4, 12]);
}

/// A player whose sign-in Windows did not keep, with a session that has to be renewed.
fn a_player_who_was_not_kept(trial: &mut Trial) {
    trial.credentials.breaks();
    in_the_browser(trial);
    trial.signs_in();
    if let Some(session) = &mut lock(&trial.core.auth.now).session {
        session.minecraft = None;
    }
}

#[test]
fn a_new_name_leaves_the_mark_of_a_sign_in_that_was_not_kept() {
    let mut trial = Trial::new();
    let kept = format!(r#"{{"schema":1,"accounts":[{{"id":"{PLAYER_ID}","name":"x"}}]}}"#);
    std::fs::write(trial.accounts(), kept).unwrap();
    trial.credentials.set(PLAYER_ID, "from before").unwrap();
    a_player_who_was_not_kept(&mut trial);
    trial.server.serve("/token", [given(RENEWED)]);
    let renamed = format!(r#"{{"id":"{PLAYER_ID}","name":"Marten_2","skins":[],"capes":[]}}"#);
    trial.server.serve("/profile", [given(&renamed)]);

    assert!(trial.starts_a_game().unwrap().token.is_some());

    trial.credentials.is_repaired();
    assert_eq!(trial.starts_again().core.sign_in_state(), NOBODY);
}

#[test]
fn a_player_who_is_neither_kept_nor_renewed_reads_both() {
    let mut trial = Trial::new();
    a_player_who_was_not_kept(&mut trial);
    trial.server.serve("/token", [Answer::status(503)]);

    trial.starts_a_game().unwrap();

    assert_eq!(
        message(trial.core.sign_in_state()),
        format!("{NOT_RENEWED} You are signed in until you close MC Launcher.")
    );
}

#[test]
fn a_mistake_in_the_launcher_costs_the_renewal_only() {
    let trial = a_player_from_before();
    trial.credentials.panics();

    let game = trial.starts_a_game().unwrap();

    let notice = game.notice.unwrap();
    assert_eq!(notice.code, ErrorCode::NotRenewed);
    assert_eq!(notice.message, NOT_RENEWED);
    assert_eq!(notice.detail, "work on a thread of its own panicked");
    assert!(trial.kept_token(PLAYER_ID).is_some());
    assert!(!trial.told().1.contains("the store panics"));
}

impl Trial {
    /// From here on a task reports all the while, on the one thread that the tasks have, and the
    /// credential store takes a second for each change.
    fn has_a_slow_store_beside_a_task(&self) {
        let tasks = self.core.tasks();
        tasks.runtime_with(1).unwrap();
        let reports = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&reports);
        let work = move |step: crate::task::Step| {
            let count = Arc::clone(&count);
            async move {
                loop {
                    let done = count.fetch_add(1, Ordering::Relaxed);
                    step.percent(u8::try_from(done % 100).unwrap());
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            }
        };
        tasks.start("Downloading", work).unwrap();
        let slow = self.credentials.slow.set(reports);
        slow.expect("it is slow only once");
    }

    /// The store was changed this often, and the task went on each time.
    fn has_held_up_nothing(&self, changes: usize) {
        let reported = self.credentials.reported.lock().unwrap().clone();
        assert_eq!(reported.len(), changes, "{reported:?}");
        // About a hundred on a computer that has nothing else to do.
        assert!(reported.iter().all(|&during| during > 5), "{reported:?}");
    }
}

#[test]
fn a_slow_store_holds_up_no_task_when_a_player_signs_in() {
    let mut trial = Trial::new();
    trial.has_a_slow_store_beside_a_task();
    trial.gives_tokens();

    in_the_browser(&trial);

    assert_eq!(trial.next(), SignIn::InBrowser);
    assert_eq!(trial.next(), SignIn::Finishing);
    trial.goes_on_to_the_end();
    // An entry from before is deleted first.
    trial.has_held_up_nothing(2);
}

#[test]
fn a_slow_store_holds_up_no_task_when_the_session_is_renewed() {
    let trial = a_player_from_before();
    trial.has_a_slow_store_beside_a_task();

    trial.starts_a_game().unwrap();

    assert_eq!(
        trial.kept_token(PLAYER_ID).as_deref(),
        Some("secret-refresh-2")
    );
    trial.has_held_up_nothing(1);
}

#[test]
fn a_slow_store_holds_up_no_task_when_the_sign_in_is_over() {
    let mut trial = a_player_from_before();
    trial.server.serve("/token", [refused("invalid_grant")]);
    trial.has_a_slow_store_beside_a_task();

    trial.core.renew_sign_in().unwrap();

    assert_eq!(trial.problem().code, ErrorCode::SignInOver);
    assert_eq!(trial.kept_token(PLAYER_ID), None);
    trial.has_held_up_nothing(1);
}

#[test]
fn a_mistake_in_the_store_ends_a_sign_in_with_a_problem() {
    let mut trial = Trial::new();
    trial.gives_tokens();
    trial.credentials.panics();

    in_the_browser(&trial);

    let problem = loop {
        match trial.next() {
            SignIn::SignedOut { problem, .. } => break problem.unwrap(),
            SignIn::SignedIn { .. } => panic!("the player is signed in"),
            _ => {}
        }
    };
    assert_eq!(problem.code, ErrorCode::Internal);
}

#[test]
fn a_mistake_in_the_store_when_the_sign_in_is_over_is_told_as_not_renewed() {
    let trial = a_player_from_before();
    trial.server.serve("/token", [refused("invalid_grant")]);
    trial.credentials.panics();

    let game = trial.starts_a_game().unwrap();

    let told = notice(trial.core.sign_in_state());
    assert_eq!(told.code, ErrorCode::NotRenewed);
    assert_eq!(told.message, NOT_RENEWED);
    assert_eq!(told.detail, "work on a thread of its own panicked");
    assert_eq!(game.notice, Some(told));
    assert!(!trial.told().1.contains("the store panics"));
}

/// Somebody holds the state for a second, as a sign-out does while the store is slow.
#[test]
fn whoever_waits_for_the_state_holds_up_no_task() {
    let trial = a_player_from_before();
    trial.has_a_slow_store_beside_a_task();
    let (auth, net) = (&trial.core.auth, trial.core.net().unwrap());
    let runtime = trial.core.tasks().runtime().unwrap();

    let held = lock(&auth.now);
    let game = runtime.spawn(ForAGame::of(Arc::clone(&auth.now)));
    trial.credentials.takes_its_time();
    drop(held);
    let game = runtime.block_on(game).unwrap().unwrap();
    assert_eq!(game.id, PLAYER_ID);

    let held = lock(&auth.now);
    auth.renew(net, runtime);
    trial.credentials.takes_its_time();
    drop(held);
    trial.has_held_up_nothing(2);
}
