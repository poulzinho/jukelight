//! Spec: administration, "Setup state", "Setup code", "Create the admin",
//! "Login and sessions" and "Remove the admin" (the server's part).

#![allow(clippy::unwrap_used, clippy::expect_used)] // tests may panic on bad test data

use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;
use std::time::Duration;

use jukelight_application::testing::{FixedClock, InMemoryAdmin};
use jukelight_application::{
    AdminError, AdminRepository, AdminService, NewAdmin, SETUP_CODE_ALPHABET, SetupState,
};
use jukelight_domain::{Settings, SettingsChange};
use tokio::sync::watch;

const START_MS: u64 = 1_000_000_000_000;
const MINUTE_MS: u64 = 60_000;
/// Test passwords are made at run time, never written in the code.
static PASSWORD: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| random_password(16));

/// A password of `length` random letters and digits.
fn random_password(length: usize) -> String {
    let mut bytes = vec![0u8; length];
    getrandom::fill(&mut bytes).unwrap();
    bytes
        .iter()
        .map(|byte| char::from(b'a' + byte % 26))
        .collect()
}
const OWNER: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 20));
const OTHER: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 30));

struct Fixture {
    service: AdminService,
    repository: Arc<InMemoryAdmin>,
    clock: Arc<FixedClock>,
    settings: watch::Sender<Settings>,
}

fn with_player() -> Settings {
    Settings::default()
        .change(SettingsChange {
            player: Some(Some(("192.168.1.40".into(), 11000))),
            ..SettingsChange::default()
        })
        .unwrap()
}

fn fixture(settings: Settings, fake_player: bool) -> Fixture {
    let repository = Arc::new(InMemoryAdmin::default());
    let clock = Arc::new(FixedClock::at(START_MS));
    let (sender, receiver) = watch::channel(settings);
    let service = AdminService::new(repository.clone(), receiver, fake_player, clock.clone());
    Fixture {
        service,
        repository,
        clock,
        settings: sender,
    }
}

fn fresh() -> Fixture {
    fixture(Settings::default(), false)
}

fn new_admin(code: Option<String>) -> NewAdmin {
    NewAdmin {
        username: "admin".into(),
        password: PASSWORD.clone(),
        code,
    }
}

/// The code, as the kiosk on the same machine receives it.
fn code_for_the_kiosk(fixture: &Fixture) -> String {
    fixture
        .service
        .setup(true)
        .unwrap()
        .code
        .expect("a code for the kiosk")
}

fn minutes_later(fixture: &Fixture, minutes: u64) {
    fixture.clock.set(START_MS + minutes * MINUTE_MS);
}

mod setup_state {
    use super::*;

    #[test]
    fn fresh_install() {
        assert_eq!(
            fresh().service.setup(false).unwrap().state,
            SetupState::NeedsAdmin
        );
    }

    #[test]
    fn upgraded_install() {
        let fixture = fixture(with_player(), false);
        assert_eq!(
            fixture.service.setup(false).unwrap().state,
            SetupState::NeedsAdmin
        );
    }

    #[test]
    fn needs_player() {
        let fixture = fresh();
        let code = code_for_the_kiosk(&fixture);
        fixture
            .service
            .create_admin(OWNER, &new_admin(Some(code)))
            .unwrap();
        assert_eq!(
            fixture.service.setup(false).unwrap().state,
            SetupState::NeedsPlayer
        );
    }

    #[test]
    fn ready() {
        let fixture = fresh();
        let code = code_for_the_kiosk(&fixture);
        fixture
            .service
            .create_admin(OWNER, &new_admin(Some(code)))
            .unwrap();
        fixture.settings.send_replace(with_player());
        assert_eq!(
            fixture.service.setup(false).unwrap().state,
            SetupState::Ready
        );
    }

    #[test]
    fn a_fake_player_counts() {
        let fixture = fixture(Settings::default(), true);
        let code = code_for_the_kiosk(&fixture);
        fixture
            .service
            .create_admin(OWNER, &new_admin(Some(code)))
            .unwrap();
        assert_eq!(
            fixture.service.setup(false).unwrap().state,
            SetupState::Ready
        );
    }
}

mod setup_code {
    use super::*;

    #[test]
    fn the_kiosks_own_browser() {
        let code = code_for_the_kiosk(&fresh());
        assert_eq!(code.chars().count(), 8);
        assert!(
            code.chars().all(|c| SETUP_CODE_ALPHABET.contains(c)),
            "{code}"
        );
        for look_alike in ['0', 'O', '1', 'I', 'L'] {
            assert!(!SETUP_CODE_ALPHABET.contains(look_alike));
        }
    }

    #[test]
    fn another_machine() {
        assert_eq!(fresh().service.setup(false).unwrap().code, None);
    }

    #[test]
    fn restart() {
        // A new service is a restart: a new code.
        let first = code_for_the_kiosk(&fresh());
        let second = code_for_the_kiosk(&fresh());
        assert_ne!(first, second);
    }

    #[test]
    fn no_code_once_the_admin_exists() {
        let fixture = fresh();
        let code = code_for_the_kiosk(&fixture);
        fixture
            .service
            .create_admin(OWNER, &new_admin(Some(code)))
            .unwrap();
        assert_eq!(fixture.service.setup(true).unwrap().code, None);
    }
}

mod create_the_admin {
    use super::*;

    #[test]
    fn with_the_code() {
        let fixture = fresh();
        let code = code_for_the_kiosk(&fixture);
        let session = fixture
            .service
            .create_admin(OWNER, &new_admin(Some(code)))
            .unwrap();
        assert_eq!(
            fixture.service.check(&session.token).unwrap().as_deref(),
            Some("admin")
        );
    }

    #[test]
    fn wrong_code() {
        let fixture = fresh();
        let code = code_for_the_kiosk(&fixture);
        let wrong = if code == "ABCDEFGH" {
            "HGFEDCBA"
        } else {
            "ABCDEFGH"
        };
        let error = fixture
            .service
            .create_admin(OTHER, &new_admin(Some(wrong.into())))
            .unwrap_err();
        assert!(matches!(error, AdminError::WrongCode), "{error:?}");
        assert_eq!(fixture.repository.admin().unwrap(), None);
    }

    #[test]
    fn no_code_once_the_kiosk_has_it() {
        let fixture = fresh();
        code_for_the_kiosk(&fixture);
        let error = fixture
            .service
            .create_admin(OTHER, &new_admin(None))
            .unwrap_err();
        assert!(matches!(error, AdminError::WrongCode), "{error:?}");
    }

    #[test]
    fn no_kiosk_on_this_machine() {
        let fixture = fresh();
        fixture.service.setup(false).unwrap();
        minutes_later(&fixture, 5);
        fixture
            .service
            .create_admin(OWNER, &new_admin(None))
            .unwrap();
        assert!(fixture.repository.admin().unwrap().is_some());
    }

    #[test]
    fn window_closed() {
        let fixture = fresh();
        minutes_later(&fixture, 16);
        let error = fixture
            .service
            .create_admin(OWNER, &new_admin(None))
            .unwrap_err();
        assert!(matches!(error, AdminError::SetupClosed), "{error:?}");
        assert!(error.to_string().contains("restart Jukelight"), "{error}");
    }

    #[test]
    fn the_code_works_after_the_window() {
        let fixture = fresh();
        let code = code_for_the_kiosk(&fixture);
        minutes_later(&fixture, 60);
        fixture
            .service
            .create_admin(OWNER, &new_admin(Some(code)))
            .unwrap();
    }

    #[test]
    fn admin_already_exists() {
        let fixture = fresh();
        let code = code_for_the_kiosk(&fixture);
        fixture
            .service
            .create_admin(OWNER, &new_admin(Some(code.clone())))
            .unwrap();
        let before = fixture.repository.admin().unwrap();

        for code in [Some(code), None] {
            let error = fixture
                .service
                .create_admin(
                    OTHER,
                    &NewAdmin {
                        username: "other".into(),
                        password: random_password(16),
                        code,
                    },
                )
                .unwrap_err();
            assert!(matches!(error, AdminError::AdminExists), "{error:?}");
        }
        assert_eq!(fixture.repository.admin().unwrap(), before);
    }

    #[test]
    fn short_password() {
        let fixture = fresh();
        let code = code_for_the_kiosk(&fixture);
        let error = fixture
            .service
            .create_admin(
                OWNER,
                &NewAdmin {
                    username: "admin".into(),
                    password: random_password(9),
                    code: Some(code),
                },
            )
            .unwrap_err();
        assert!(matches!(error, AdminError::ShortPassword), "{error:?}");
        assert!(error.to_string().contains("10"), "{error}");
    }

    #[test]
    fn username_limits() {
        let fixture = fresh();
        let code = code_for_the_kiosk(&fixture);
        for username in ["  ", &"x".repeat(33)] {
            let error = fixture
                .service
                .create_admin(
                    OWNER,
                    &NewAdmin {
                        username: username.into(),
                        password: PASSWORD.clone(),
                        code: Some(code.clone()),
                    },
                )
                .unwrap_err();
            assert!(matches!(error, AdminError::InvalidUsername), "{error:?}");
        }
    }

    #[test]
    fn password_at_rest() {
        let fixture = fresh();
        let code = code_for_the_kiosk(&fixture);
        fixture
            .service
            .create_admin(OWNER, &new_admin(Some(code)))
            .unwrap();
        let stored = fixture.repository.admin().unwrap().unwrap();
        assert!(!stored.password_hash.contains(PASSWORD.as_str()));
        assert!(
            stored.password_hash.starts_with("$argon2id$"),
            "{}",
            stored.password_hash
        );
    }

    #[test]
    fn wrong_codes_count_as_failed_attempts() {
        let fixture = fresh();
        let code = code_for_the_kiosk(&fixture);
        for _ in 0..5 {
            let _ = fixture
                .service
                .create_admin(OTHER, &new_admin(Some("WRONGCDE".into())));
        }
        let error = fixture
            .service
            .create_admin(OTHER, &new_admin(Some(code)))
            .unwrap_err();
        assert!(matches!(error, AdminError::TooManyAttempts), "{error:?}");
    }
}

mod login_and_sessions {
    use super::*;

    fn with_admin() -> Fixture {
        let fixture = fresh();
        let code = code_for_the_kiosk(&fixture);
        fixture
            .service
            .create_admin(OWNER, &new_admin(Some(code)))
            .unwrap();
        fixture
    }

    #[test]
    fn log_in() {
        let fixture = with_admin();
        let session = fixture.service.login(OWNER, "admin", &PASSWORD).unwrap();
        assert_eq!(session.token.len(), 64);
        assert!(
            !format!("{session:?}").contains(&session.token),
            "token in Debug output"
        );
        assert_eq!(
            fixture.service.check(&session.token).unwrap().as_deref(),
            Some("admin")
        );
    }

    #[test]
    fn wrong_password_and_unknown_username_read_the_same() {
        let fixture = with_admin();
        let wrong_password = fixture
            .service
            .login(OWNER, "admin", &random_password(16))
            .unwrap_err();
        let unknown_user = fixture
            .service
            .login(OWNER, "nobody", &PASSWORD)
            .unwrap_err();
        assert!(matches!(wrong_password, AdminError::WrongCredentials));
        assert_eq!(wrong_password.to_string(), unknown_user.to_string());
    }

    #[test]
    fn too_many_failures() {
        let fixture = with_admin();
        for _ in 0..5 {
            let _ = fixture.service.login(OTHER, "admin", &random_password(16));
        }
        let error = fixture
            .service
            .login(OTHER, "admin", &PASSWORD)
            .unwrap_err();
        assert_eq!(
            error.to_string(),
            "too many attempts; try again in a minute"
        );
        // Another address isn't affected.
        fixture.service.login(OWNER, "admin", &PASSWORD).unwrap();
        // A minute later, the right password works again.
        fixture.clock.set(START_MS + MINUTE_MS + 1);
        fixture.service.login(OTHER, "admin", &PASSWORD).unwrap();
    }

    #[test]
    fn log_out() {
        let fixture = with_admin();
        let session = fixture.service.login(OWNER, "admin", &PASSWORD).unwrap();
        fixture.service.logout(&session.token).unwrap();
        assert_eq!(fixture.service.check(&session.token).unwrap(), None);
    }

    #[test]
    fn session_expires() {
        let fixture = with_admin();
        let session = fixture.service.login(OWNER, "admin", &PASSWORD).unwrap();
        fixture.clock.set(START_MS + 30 * 24 * 60 * MINUTE_MS - 1);
        assert!(fixture.service.check(&session.token).unwrap().is_some());
        fixture
            .clock
            .set(START_MS + 30 * 24 * 60 * MINUTE_MS + MINUTE_MS);
        assert_eq!(fixture.service.check(&session.token).unwrap(), None);
    }

    #[test]
    fn unknown_token() {
        let fixture = with_admin();
        assert_eq!(fixture.service.check("not-a-session").unwrap(), None);
    }

    #[test]
    fn only_the_tokens_hash_is_stored() {
        let fixture = with_admin();
        let session = fixture.service.login(OWNER, "admin", &PASSWORD).unwrap();
        assert_eq!(fixture.repository.session(&session.token).unwrap(), None);
    }
}

mod remove_the_admin {
    use super::*;

    #[test]
    fn forgotten_password() {
        let fixture = fixture(with_player(), false);
        let code = code_for_the_kiosk(&fixture);
        let session = fixture
            .service
            .create_admin(OWNER, &new_admin(Some(code)))
            .unwrap();
        minutes_later(&fixture, 60);

        // `jukelight reset-admin`, run beside the running server.
        fixture.repository.remove_admin().unwrap();

        let setup = fixture.service.setup(false).unwrap();
        assert_eq!(setup.state, SetupState::NeedsAdmin);
        assert_eq!(fixture.service.check(&session.token).unwrap(), None);
        // A new window from now: the admin can be created without a code.
        minutes_later(&fixture, 65);
        fixture
            .service
            .create_admin(OWNER, &new_admin(None))
            .unwrap();
        assert!(
            fixture.settings.borrow().player().is_some(),
            "the player stays"
        );
    }

    #[test]
    fn a_new_code_after_the_reset() {
        let fixture = fresh();
        let code = code_for_the_kiosk(&fixture);
        fixture
            .service
            .create_admin(OWNER, &new_admin(Some(code)))
            .unwrap();
        fixture.repository.remove_admin().unwrap();
        assert!(fixture.service.setup(true).unwrap().code.is_some());
    }
}

#[test]
fn the_window_lasts_15_minutes() {
    let fixture = fresh();
    fixture.clock.set(START_MS + 15 * MINUTE_MS - 1);
    fixture
        .service
        .create_admin(OWNER, &new_admin(None))
        .unwrap();
    let _ = Duration::ZERO;
}

mod found_in_review {
    use std::sync::{Mutex, mpsc};

    use jukelight_application::{AdminAccount, AdminSession, NewSession, StorageError};

    use super::*;

    type Hook = Box<dyn FnOnce(&InMemoryAdmin) + Send>;

    /// Runs a hook once, right after the next read of the admin: what
    /// another request or `reset-admin` might do at that moment.
    #[derive(Default)]
    struct Interleaved {
        inner: InMemoryAdmin,
        hook: Mutex<Option<Hook>>,
    }

    impl Interleaved {
        fn after_next_read(&self, hook: impl FnOnce(&InMemoryAdmin) + Send + 'static) {
            *self.hook.lock().unwrap() = Some(Box::new(hook));
        }
    }

    impl AdminRepository for Interleaved {
        fn admin(&self) -> Result<Option<AdminAccount>, StorageError> {
            let admin = self.inner.admin();
            let hook = self.hook.lock().unwrap().take();
            if let Some(hook) = hook {
                hook(&self.inner);
            }
            admin
        }
        fn create_admin(&self, a: &AdminAccount, s: &NewSession) -> Result<bool, StorageError> {
            self.inner.create_admin(a, s)
        }
        fn remove_admin(&self) -> Result<(), StorageError> {
            self.inner.remove_admin()
        }
        fn add_session(&self, id: &str, s: &NewSession) -> Result<bool, StorageError> {
            self.inner.add_session(id, s)
        }
        fn session(&self, hash: &str) -> Result<Option<AdminSession>, StorageError> {
            self.inner.session(hash)
        }
        fn remove_session(&self, hash: &str) -> Result<(), StorageError> {
            self.inner.remove_session(hash)
        }
    }

    fn interleaved() -> (Arc<AdminService>, Arc<Interleaved>) {
        let repository = Arc::new(Interleaved::default());
        let (_settings, receiver) = watch::channel(Settings::default());
        let service = Arc::new(AdminService::new(
            repository.clone(),
            receiver,
            false,
            Arc::new(FixedClock::at(START_MS)),
        ));
        (service, repository)
    }

    fn with_an_admin(service: &AdminService) {
        let code = service.setup(true).unwrap().code.unwrap();
        service.create_admin(OWNER, &new_admin(Some(code))).unwrap();
    }

    fn replacement() -> (AdminAccount, NewSession) {
        (
            AdminAccount {
                id: "replacement".into(),
                username: "replacement".into(),
                password_hash: "example-hash".into(),
            },
            NewSession {
                token_hash: "example-hash-of-a-token".into(),
                expires_at: jukelight_domain::Timestamp::from_millis(u64::MAX / 2),
            },
        )
    }

    /// Found in review (#65): attempts sent at once all passed the lockout
    /// check before any of them failed.
    #[test]
    fn attempts_on_their_way_count() {
        let (service, repository) = interleaved();
        with_an_admin(&service);
        let (sender, results) = mpsc::channel();
        let others = Arc::clone(&service);
        // Five wrong guesses arrive while the first attempt checks its
        // password.
        repository.after_next_read(move |_| {
            for _ in 0..5 {
                let wrong = random_password(16);
                sender.send(others.login(OTHER, "admin", &wrong)).unwrap();
            }
        });

        service.login(OTHER, "admin", &PASSWORD).unwrap();

        let results: Vec<_> = results.try_iter().collect();
        assert!(
            results[..4]
                .iter()
                .all(|r| matches!(r, Err(AdminError::WrongCredentials))),
            "four more guesses are checked"
        );
        assert!(
            matches!(results[4], Err(AdminError::TooManyAttempts)),
            "the sixth attempt is refused: five were on their way"
        );
    }

    /// Found in review (#65, follow-up): a success that finished while a
    /// wrong guess was being checked wiped that guess's count.
    #[test]
    fn a_success_doesnt_wipe_guesses_still_being_checked() {
        let (service, repository) = interleaved();
        with_an_admin(&service);
        let owner = Arc::clone(&service);
        // The right password finishes while a wrong one is being checked.
        repository.after_next_read(move |_| {
            owner.login(OTHER, "admin", &PASSWORD).unwrap();
        });
        let first = service.login(OTHER, "admin", &random_password(16));
        assert!(matches!(first, Err(AdminError::WrongCredentials)));

        for _ in 0..4 {
            let wrong = service.login(OTHER, "admin", &random_password(16));
            assert!(matches!(wrong, Err(AdminError::WrongCredentials)));
        }

        let sixth = service.login(OTHER, "admin", &PASSWORD);
        assert!(
            matches!(sixth, Err(AdminError::TooManyAttempts)),
            "the guess being checked during the success counts: {sixth:?}"
        );
    }

    /// Found in review (#65): a login that checked the old password stored
    /// its session after `reset-admin`, and it worked for the next admin.
    #[test]
    fn a_login_overtaken_by_a_reset_gets_no_session() {
        let (service, repository) = interleaved();
        with_an_admin(&service);
        repository.after_next_read(|inner| {
            inner.remove_admin().unwrap();
            let (account, session) = replacement();
            assert!(inner.create_admin(&account, &session).unwrap());
        });

        let result = service.login(OWNER, "admin", &PASSWORD);

        assert!(
            matches!(result, Err(AdminError::WrongCredentials)),
            "{result:?}"
        );
    }

    /// Found in review (#65, follow-up): a creation that found no admin,
    /// overtaken by a reset and a replacement admin, stores nothing.
    #[test]
    fn a_creation_overtaken_by_a_replacement_stores_nothing() {
        let (service, repository) = interleaved();
        let code = service.setup(true).unwrap().code.unwrap();
        repository.after_next_read(|inner| {
            inner.remove_admin().unwrap();
            let (account, session) = replacement();
            assert!(inner.create_admin(&account, &session).unwrap());
        });

        let result = service.create_admin(OWNER, &new_admin(Some(code)));

        assert!(matches!(result, Err(AdminError::AdminExists)), "{result:?}");
        let admin = repository.admin().unwrap().unwrap();
        assert_eq!(admin.username, "replacement", "the replacement stays");
    }

    /// Found in review (#65): an old session never works for the next admin.
    #[test]
    fn an_old_session_never_works_for_the_next_admin() {
        let fixture = fresh();
        let code = code_for_the_kiosk(&fixture);
        let old = fixture
            .service
            .create_admin(OWNER, &new_admin(Some(code)))
            .unwrap();
        fixture.repository.remove_admin().unwrap();
        let code = code_for_the_kiosk(&fixture);
        let new = fixture
            .service
            .create_admin(OWNER, &new_admin(Some(code)))
            .unwrap();

        assert_eq!(fixture.service.check(&old.token).unwrap(), None);
        assert_eq!(
            fixture.service.check(&new.token).unwrap().as_deref(),
            Some("admin")
        );
    }

    /// Found in review (#65): a creation without the code that was let in
    /// before the kiosk received the code could finish afterwards; now the
    /// kiosk's request waits, and the creation is one step.
    #[test]
    fn the_kiosk_waits_for_a_creation_on_its_way() {
        let (service, repository) = interleaved();
        let kiosk = Arc::clone(&service);
        let (sender, answer) = mpsc::channel();
        repository.after_next_read(move |_| {
            std::thread::spawn(move || sender.send(kiosk.setup(true).unwrap()).unwrap());
            std::thread::sleep(Duration::from_millis(100));
        });

        service.create_admin(OTHER, &new_admin(None)).unwrap();

        let seen = answer.recv().unwrap();
        assert_eq!(seen.code, None, "no code once the admin exists");
        assert_eq!(seen.state, SetupState::NeedsPlayer);
    }

    /// Found in review (#65): a server started with an admin noticed
    /// `reset-admin` only after a setup request.
    #[test]
    fn a_reset_after_a_start_with_an_admin_opens_a_new_window() {
        let repository = Arc::new(InMemoryAdmin::default());
        let (account, session) = replacement();
        assert!(repository.create_admin(&account, &session).unwrap());
        let clock = Arc::new(FixedClock::at(START_MS));
        let (_settings, receiver) = watch::channel(Settings::default());
        let service = AdminService::new(repository.clone(), receiver, false, clock.clone());
        clock.set(START_MS + 20 * MINUTE_MS);

        repository.remove_admin().unwrap();

        service.create_admin(OWNER, &new_admin(None)).unwrap();
    }
}
