use std::collections::HashMap;
use std::fmt;
use std::net::IpAddr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use argon2::{Argon2, PasswordHasher, PasswordVerifier};
use jukelight_domain::{Settings, Timestamp};
use sha2::{Digest, Sha256};
use tokio::sync::watch;

use crate::{AdminAccount, AdminRepository, Clock, StorageError};

/// The setup code's characters: no 0, O, 1, I or L, which look alike.
pub const SETUP_CODE_ALPHABET: &str = "ABCDEFGHJKMNPQRSTUVWXYZ23456789";
const SETUP_CODE_LENGTH: usize = 8;
/// How long after a start the admin can be created without the code, while
/// no browser on this machine has received it.
const SETUP_WINDOW: Duration = Duration::from_mins(15);
const SESSION: Duration = Duration::from_hours(30 * 24);
const MIN_PASSWORD_CHARS: usize = 10;
const MAX_USERNAME_CHARS: usize = 32;
const MAX_FAILURES: u32 = 5;
const LOCKOUT: Duration = Duration::from_mins(1);

/// How far setup has come.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupState {
    NeedsAdmin,
    NeedsPlayer,
    Ready,
}

/// The setup state, whether a player is set, and the setup code when the
/// asker may see it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetupView {
    pub state: SetupState,
    /// Whether a player is set (a fake player counts).
    pub player: bool,
    pub code: Option<String>,
}

/// A request to create the admin.
pub struct NewAdmin {
    pub username: String,
    pub password: String,
    pub code: Option<String>,
}

/// A login: the token for the cookie, never logged or shown.
pub struct Session {
    pub token: String,
    pub expires_at: Timestamp,
}

#[derive(Debug, thiserror::Error)]
pub enum AdminError {
    #[error("an admin already exists")]
    AdminExists,
    #[error("the username needs 1 to {MAX_USERNAME_CHARS} characters")]
    InvalidUsername,
    #[error("the password needs at least {MIN_PASSWORD_CHARS} characters")]
    ShortPassword,
    #[error("the setup code is wrong; the kiosk shows the current one")]
    WrongCode,
    #[error("setup is closed; restart Jukelight to open setup again")]
    SetupClosed,
    #[error("wrong username or password")]
    WrongCredentials,
    #[error("too many attempts; try again in a minute")]
    TooManyAttempts,
    #[error(transparent)]
    Storage(#[from] StorageError),
}

/// Setup, the admin account, logins and sessions.
///
/// While no admin exists, a setup code is held, new at every start (and
/// after the admin is removed); only browsers on this machine receive it.
/// Until one has, the admin can be created without it for 15 minutes.
pub struct AdminService {
    repository: Arc<dyn AdminRepository>,
    settings: watch::Receiver<Settings>,
    fake_player: bool,
    clock: Arc<dyn Clock>,
    setup: Mutex<Setup>,
    failures: Mutex<HashMap<IpAddr, Failures>>,
}

struct Setup {
    /// `None` while an admin exists.
    code: Option<String>,
    window_opened: Timestamp,
    code_given: bool,
    /// Whether an admin existed at the last look, to notice its removal.
    admin_seen: bool,
}

#[derive(Default)]
struct Failures {
    in_a_row: u32,
    locked_until: Option<Timestamp>,
}

impl AdminService {
    /// `fake_player`: a fake device counts as a set player.
    pub fn new(
        repository: Arc<dyn AdminRepository>,
        settings: watch::Receiver<Settings>,
        fake_player: bool,
        clock: Arc<dyn Clock>,
    ) -> Self {
        let now = clock.now();
        Self {
            repository,
            settings,
            fake_player,
            clock,
            setup: Mutex::new(Setup {
                code: Some(new_code()),
                window_opened: now,
                code_given: false,
                admin_seen: false,
            }),
            failures: Mutex::new(HashMap::new()),
        }
    }

    /// The setup state; with the code for a request from this machine
    /// while no admin exists.
    pub fn setup(&self, from_this_machine: bool) -> Result<SetupView, StorageError> {
        let admin = self.repository.admin()?.is_some();
        let mut setup = self.current_setup(admin);
        let code = match (&setup.code, from_this_machine) {
            (Some(code), true) => Some(code.clone()),
            _ => None,
        };
        if code.is_some() {
            setup.code_given = true;
        }
        let player = self.fake_player || self.settings.borrow().player().is_some();
        let state = match (admin, player) {
            (false, _) => SetupState::NeedsAdmin,
            (true, false) => SetupState::NeedsPlayer,
            (true, true) => SetupState::Ready,
        };
        Ok(SetupView {
            state,
            player,
            code,
        })
    }

    /// Creates the admin and logs it in: with the current code, or without
    /// one while the setup window is open.
    pub fn create_admin(&self, from: IpAddr, request: &NewAdmin) -> Result<Session, AdminError> {
        self.refuse_if_locked(from)?;
        let admin = self.repository.admin()?.is_some();
        if admin {
            return Err(AdminError::AdminExists);
        }
        let username = request.username.trim();
        if username.is_empty() || username.chars().count() > MAX_USERNAME_CHARS {
            return Err(AdminError::InvalidUsername);
        }
        if request.password.chars().count() < MIN_PASSWORD_CHARS {
            return Err(AdminError::ShortPassword);
        }
        {
            let setup = self.current_setup(admin);
            let now = self.clock.now();
            match (&request.code, &setup.code) {
                (Some(sent), Some(code)) if same(sent.trim(), code) => {}
                (Some(_), _) => {
                    drop(setup);
                    self.record_failure(from);
                    return Err(AdminError::WrongCode);
                }
                (None, _) if setup.code_given => {
                    drop(setup);
                    self.record_failure(from);
                    return Err(AdminError::WrongCode);
                }
                (None, _) if now.since(setup.window_opened) >= SETUP_WINDOW => {
                    return Err(AdminError::SetupClosed);
                }
                (None, _) => {}
            }
        }
        let account = AdminAccount {
            username: username.to_owned(),
            password_hash: hash_password(&request.password)?,
        };
        if !self.repository.create_admin(&account)? {
            return Err(AdminError::AdminExists);
        }
        // Drops the code now that an admin exists.
        drop(self.current_setup(true));
        self.clear_failures(from);
        self.start_session()
    }

    /// Logs the admin in. The same answer for an unknown username as for a
    /// wrong password; 5 failures in a row lock the address for a minute.
    pub fn login(
        &self,
        from: IpAddr,
        username: &str,
        password: &str,
    ) -> Result<Session, AdminError> {
        self.refuse_if_locked(from)?;
        let account = self.repository.admin()?;
        let verified = account.as_ref().is_some_and(|account| {
            // Verify even for a wrong username, so the answer takes as long.
            let matches = verify_password(password, &account.password_hash);
            matches && account.username == username.trim()
        });
        if !verified {
            self.record_failure(from);
            return Err(AdminError::WrongCredentials);
        }
        self.clear_failures(from);
        self.start_session()
    }

    pub fn logout(&self, token: &str) -> Result<(), StorageError> {
        self.repository.remove_session(&token_hash(token))
    }

    /// The admin's username for a valid session, or `None`.
    pub fn check(&self, token: &str) -> Result<Option<String>, StorageError> {
        let Some(expires_at) = self.repository.session_expiry(&token_hash(token))? else {
            return Ok(None);
        };
        if self.clock.now() >= expires_at {
            return Ok(None);
        }
        Ok(self.repository.admin()?.map(|account| account.username))
    }

    /// The setup, brought up to date with whether an admin exists: a code
    /// is dropped once one does, and a new code and window start once it
    /// is removed.
    fn current_setup(&self, admin: bool) -> MutexGuard<'_, Setup> {
        let mut setup = lock(&self.setup);
        if admin {
            setup.code = None;
            setup.admin_seen = true;
        } else if setup.admin_seen || setup.code.is_none() {
            *setup = Setup {
                code: Some(new_code()),
                window_opened: self.clock.now(),
                code_given: false,
                admin_seen: false,
            };
        }
        setup
    }

    fn start_session(&self) -> Result<Session, AdminError> {
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes).map_err(|error| StorageError(error.to_string()))?;
        let token = hex(&bytes);
        let expires_at = self.clock.now().plus(SESSION);
        self.repository
            .add_session(&token_hash(&token), expires_at)?;
        Ok(Session { token, expires_at })
    }

    fn refuse_if_locked(&self, from: IpAddr) -> Result<(), AdminError> {
        let now = self.clock.now();
        let failures = lock(&self.failures);
        match failures.get(&from).and_then(|f| f.locked_until) {
            Some(until) if now < until => Err(AdminError::TooManyAttempts),
            _ => Ok(()),
        }
    }

    fn record_failure(&self, from: IpAddr) {
        let now = self.clock.now();
        let mut failures = lock(&self.failures);
        let entry = failures.entry(from).or_default();
        if entry.locked_until.is_some_and(|until| now >= until) {
            *entry = Failures::default();
        }
        entry.in_a_row += 1;
        if entry.in_a_row >= MAX_FAILURES {
            entry.locked_until = Some(now.plus(LOCKOUT));
        }
    }

    fn clear_failures(&self, from: IpAddr) {
        lock(&self.failures).remove(&from);
    }
}

impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Session")
            .field("expires_at", &self.expires_at)
            .finish_non_exhaustive()
    }
}

fn new_code() -> String {
    let alphabet: Vec<char> = SETUP_CODE_ALPHABET.chars().collect();
    let mut code = String::with_capacity(SETUP_CODE_LENGTH);
    while code.len() < SETUP_CODE_LENGTH {
        let mut byte = [0u8; 1];
        // Without the system's randomness Jukelight can't run safely.
        #[allow(clippy::expect_used)]
        getrandom::fill(&mut byte).expect("the system's random numbers");
        // Rejection sampling keeps every character equally likely.
        let index = usize::from(byte[0]);
        if index < alphabet.len() * (256 / alphabet.len()) {
            code.push(alphabet[index % alphabet.len()]);
        }
    }
    code
}

/// Compares in time independent of where the texts differ.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |diff, (x, y)| diff | (x ^ y))
            == 0
}

fn hash_password(password: &str) -> Result<String, StorageError> {
    Argon2::default()
        .hash_password(password.as_bytes())
        .map(|hash| hash.to_string())
        .map_err(|error| StorageError(format!("cannot hash the password: {error}")))
}

fn verify_password(password: &str, hash: &str) -> bool {
    Argon2::default()
        .verify_password(password.as_bytes(), hash)
        .is_ok()
}

fn token_hash(token: &str) -> String {
    hex(&Sha256::digest(token.as_bytes()))
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut out, byte| {
        let _ = write!(out, "{byte:02x}");
        out
    })
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
