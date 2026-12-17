//! Signing in to BrainBend BMS and publishing courses to it: Studio's side of the contract in BMS's `docs/STUDIO-API.md`.
//!
//! Sign-in is OAuth for a public client (`client_id=brainbend-studio`): the browser with a one-time loopback listener and
//! PKCE (S256), or a device code when no browser can be used. The refresh token is kept in the system's store for secrets
//! (see [`KeychainStore`]); access tokens live only in memory. Every refresh returns a new refresh token, which is saved
//! before the new access token is used, and an `invalid_grant` means the author is signed out.
//!
//! Every call blocks: the app runs them on a thread of their own.
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const CLIENT_ID: &str = "brainbend-studio";
/// Write includes read.
pub const SCOPE: &str = "courses:write";
/// Where BrainBend BMS runs.
pub const DEFAULT_BASE_URL: &str = "https://bms.brainbend.net";
/// BMS run on this computer, for development (`npm run dev`).
pub const DEV_BASE_URL: &str = "http://localhost:3000";

/// How long the browser sign-in waits for the author to come back.
const BROWSER_WAIT: Duration = Duration::from_secs(10 * 60);
/// How long a version may take to be checked and unpacked before Studio stops watching.
const PROCESSING_WAIT: Duration = Duration::from_secs(30 * 60);
const POLL_EVERY: Duration = Duration::from_millis(1500);

// ---------------------------------------------------------------------------------------------------------------------
// What BMS answers with.

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct User {
    pub email: String,
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workspace {
    pub id: String,
    pub name: String,
}

/// Who the app is signed in as, and to which workspace: what "Signed in as … · workspace" shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub user: User,
    pub workspace: Workspace,
}

impl Account {
    /// "Ada · Acme Learning", or the email when there is no name.
    pub fn label(&self) -> String {
        let who = self.user.name.as_deref().filter(|n| !n.trim().is_empty()).unwrap_or(&self.user.email);
        format!("{who} · {}", self.workspace.name)
    }
}

/// `GET /api/v1/me`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Me {
    pub user: User,
    pub workspace: Workspace,
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub scope: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    Queued,
    Checking,
    Unpacking,
    Ready,
    Failed,
    #[serde(other)]
    Unknown,
}

impl Stage {
    pub fn done(self) -> bool { matches!(self, Stage::Ready | Stage::Failed) }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Version {
    pub id: String,
    pub course_id: String,
    pub version: u32,
    pub status: String,
    pub stage: Stage,
    /// Why it failed, written for the author.
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub scorm_version: Option<String>,
    #[serde(default)]
    pub file_count: Option<u64>,
    #[serde(default)]
    pub processed_files: Option<u64>,
    /// Given when an upload is completed.
    #[serde(default)]
    pub status_url: Option<String>,
    /// Given by the status URL.
    #[serde(default)]
    pub course: Option<Box<Course>>,
}

impl Version {
    /// The stage in a few words, for the author: "Checking the package", "Unpacking 12 of 40 files", ….
    pub fn stage_text(&self) -> String {
        match self.stage {
            Stage::Queued => "Waiting to be processed".into(),
            Stage::Checking => "Checking the package".into(),
            Stage::Unpacking => match (self.processed_files, self.file_count) {
                (Some(done), Some(all)) => format!("Unpacking {done} of {all} files"),
                _ => "Unpacking".into(),
            },
            Stage::Ready => format!("Version {} is ready", self.version),
            Stage::Failed => "Processing failed".into(),
            Stage::Unknown => "Processing".into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CourseUrls {
    /// "Open in BMS".
    pub course: String,
    /// The share link, once the author has shared the course.
    #[serde(default)]
    pub share: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Course {
    pub id: String,
    pub title: String,
    pub visibility: String,
    #[serde(default)]
    pub studio_project_id: Option<String>,
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub latest_version: Option<Version>,
    pub urls: CourseUrls,
}

#[derive(Deserialize)]
struct CourseList {
    courses: Vec<Course>,
}

/// `POST /api/v1/courses/:id/uploads`: where to PUT the zip.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Upload {
    pub upload_id: String,
    pub upload_url: String,
    #[serde(default = "put")]
    pub method: String,
    /// Exactly these headers go with the PUT, and no others of ours.
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    #[serde(default)]
    pub max_bytes: Option<u64>,
    #[serde(default)]
    pub expires_at: Option<String>,
    pub complete_url: String,
}

fn put() -> String { "PUT".into() }

/// `POST /oauth/device_authorization`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DeviceStart {
    pub device_code: String,
    /// Like `BCDF-GHJK`: the author checks it matches the one BMS shows.
    pub user_code: String,
    pub verification_uri: String,
    #[serde(default)]
    pub verification_uri_complete: Option<String>,
    pub expires_in: u64,
    #[serde(default = "five")]
    pub interval: u64,
}

fn five() -> u64 { 5 }

impl DeviceStart {
    /// The link to open: with the code filled in when BMS gave one.
    pub fn link(&self) -> &str { self.verification_uri_complete.as_deref().unwrap_or(&self.verification_uri) }
}

// ---------------------------------------------------------------------------------------------------------------------
// Errors.

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// Not signed in, or the sign-in ended (revoked in BMS, the author left the workspace, 90 days unused, or a token was
    /// used twice): sign in again.
    SignedOut,
    /// The author stopped it in Studio.
    Cancelled,
    /// The author chose Cancel in BMS.
    Denied,
    /// The device code ran out before the author allowed it.
    Expired,
    /// The browser sign-in could not be started here (no listener, or no browser): use a device code.
    NoBrowser(String),
    /// The course is not there (deleted, or in another workspace).
    NotFound(String),
    /// The sign-in may only read courses.
    Scope,
    /// BMS said no; the message is written for people.
    Http { status: u16, message: String },
    /// BMS could not be reached.
    Network(String),
    /// The system's store for secrets could not be used.
    Keychain(String),
    /// An answer that does not follow the contract.
    Protocol(String),
    /// The package was uploaded and BMS could not process it; the message is BMS's, written for the author.
    ProcessingFailed(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::SignedOut => write!(f, "You are not signed in to BrainBend BMS. Sign in and try again."),
            Error::Cancelled => write!(f, "Stopped."),
            Error::Denied => write!(f, "Sign-in was cancelled in BrainBend BMS."),
            Error::Expired => write!(f, "The sign-in code expired before it was used. Start again."),
            Error::NoBrowser(why) => write!(f, "The browser sign-in could not start ({why})."),
            Error::NotFound(m) => write!(f, "{m}"),
            Error::Scope => write!(f, "This sign-in may only read courses. Sign out and sign in again to publish."),
            Error::Http { status, message } => write!(f, "BrainBend BMS answered {status}: {message}"),
            Error::Network(m) => write!(f, "BrainBend BMS could not be reached: {m}"),
            Error::Keychain(m) => write!(f, "The sign-in could not be kept in the system's keychain: {m}"),
            Error::Protocol(m) => write!(f, "BrainBend BMS gave an answer Studio did not expect: {m}"),
            Error::ProcessingFailed(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for Error {}

fn net(e: impl std::fmt::Display) -> Error { Error::Network(e.to_string()) }

// ---------------------------------------------------------------------------------------------------------------------
// Where the refresh token is kept.

/// Keeps the refresh token between runs of the app.
pub trait TokenStore: Send + Sync {
    fn load(&self) -> Result<Option<String>, String>;
    fn save(&self, refresh_token: &str) -> Result<(), String>;
    fn clear(&self) -> Result<(), String>;
}

/// The Keychain on macOS, the Credential Manager on Windows, the Secret Service on Linux. One entry per BMS server, so a
/// sign-in to a development server does not replace the real one.
pub struct KeychainStore {
    service: String,
    account: String,
}

impl KeychainStore {
    pub fn for_server(base_url: &str) -> Self {
        Self { service: "BrainBend Studio".into(), account: format!("bms-refresh-token {}", normalize_base(base_url)) }
    }

    fn entry(&self) -> Result<keyring::Entry, String> { keyring::Entry::new(&self.service, &self.account).map_err(|e| e.to_string()) }
}

impl TokenStore for KeychainStore {
    fn load(&self) -> Result<Option<String>, String> {
        match self.entry()?.get_password() {
            Ok(t) => Ok(Some(t).filter(|t| !t.trim().is_empty())),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    fn save(&self, refresh_token: &str) -> Result<(), String> { self.entry()?.set_password(refresh_token).map_err(|e| e.to_string()) }

    fn clear(&self) -> Result<(), String> {
        match self.entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}

/// A store in memory only, for tests.
#[derive(Default)]
pub struct MemoryStore(pub Mutex<Option<String>>);

impl TokenStore for MemoryStore {
    fn load(&self) -> Result<Option<String>, String> { Ok(self.0.lock().map_err(|e| e.to_string())?.clone()) }
    fn save(&self, t: &str) -> Result<(), String> { *self.0.lock().map_err(|e| e.to_string())? = Some(t.to_string()); Ok(()) }
    fn clear(&self) -> Result<(), String> { *self.0.lock().map_err(|e| e.to_string())? = None; Ok(()) }
}

impl<T: TokenStore + ?Sized> TokenStore for std::sync::Arc<T> {
    fn load(&self) -> Result<Option<String>, String> { (**self).load() }
    fn save(&self, t: &str) -> Result<(), String> { (**self).save(t) }
    fn clear(&self) -> Result<(), String> { (**self).clear() }
}

// ---------------------------------------------------------------------------------------------------------------------
// The client.

#[derive(Default)]
struct Tokens {
    /// The store has been read (it is read once, when first needed).
    loaded: bool,
    refresh: Option<String>,
    /// The access token and when to stop using it (a minute before it expires).
    access: Option<(String, Instant)>,
}

pub struct Client {
    base: String,
    agent: ureq::Agent,
    store: Box<dyn TokenStore>,
    /// Held while tokens are refreshed, so two calls never spend the same refresh token (which would sign the app out).
    tokens: Mutex<Tokens>,
    /// The last time the refresh token could not be saved, why.
    keychain_problem: Mutex<Option<String>>,
}

/// The BMS origin, without a trailing slash.
pub fn normalize_base(base_url: &str) -> String { base_url.trim().trim_end_matches('/').to_string() }

/// Whether `s` is a BMS address Studio can use: http or https, with a host.
pub fn valid_base(s: &str) -> bool {
    let s = normalize_base(s);
    let rest = s.strip_prefix("https://").or_else(|| s.strip_prefix("http://"));
    rest.is_some_and(|r| !r.is_empty() && !r.contains(['/', ' ', '?', '#']))
}

fn b64(bytes: &[u8]) -> String { base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes) }

fn random(n: usize) -> Result<String, Error> {
    let mut buf = vec![0u8; n];
    getrandom::fill(&mut buf).map_err(|e| Error::Protocol(format!("no randomness: {e}")))?;
    Ok(b64(&buf))
}

/// A new lasting id for a Studio project, sent as the course's `studioProjectId` (letters, digits, `-` and `_`).
pub fn new_project_id() -> Result<String, Error> { random(16) }

/// The PKCE challenge for a verifier: base64url(sha256(verifier)).
pub fn pkce_challenge(verifier: &str) -> String {
    use sha2::Digest;
    b64(&sha2::Sha256::digest(verifier.as_bytes()))
}

/// What a request answered: status, the `WWW-Authenticate` header and the body as JSON (`Null` when it is not JSON).
struct Answer {
    status: u16,
    www_authenticate: String,
    body: Value,
}

impl Answer {
    /// The message for people in an error answer (`error_description`, or `error`).
    fn message(&self) -> String {
        let b = &self.body;
        b["error_description"].as_str().or_else(|| b["error"].as_str()).map(str::to_string).unwrap_or_else(|| format!("HTTP {}", self.status))
    }
}

/// Stages of a publish, for the app to show.
#[derive(Clone, Debug, PartialEq)]
pub enum Progress {
    /// Making the course (first publish of a project).
    CreatingCourse,
    /// The course publishing goes to: the app saves its id in the project now, so a retry does not make another.
    Course(Course),
    /// Sending the package, this many bytes.
    Uploading(u64),
    /// Uploaded: BMS is checking and unpacking it.
    Processing(Version),
}

/// Where a publish goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// A course this project was published to before.
    Existing(String),
    /// A new course, made with this title and the project's id.
    New { title: String, studio_project_id: Option<String> },
}

/// What a finished publish made.
#[derive(Clone, Debug, PartialEq)]
pub struct Published {
    pub course: Course,
    pub version: Version,
}

impl Client {
    /// A client for the BMS at `base_url` that keeps its refresh token in `store`.
    pub fn new(base_url: &str, store: Box<dyn TokenStore>) -> Self {
        let agent = ureq::Agent::config_builder().http_status_as_error(false).timeout_global(Some(Duration::from_secs(60))).build().into();
        Self { base: normalize_base(base_url), agent, store, tokens: Mutex::new(Tokens::default()), keychain_problem: Mutex::new(None) }
    }

    /// A client for `base_url` with its refresh token in the system's keychain.
    pub fn with_keychain(base_url: &str) -> Self { Self::new(base_url, Box::new(KeychainStore::for_server(base_url))) }

    pub fn base_url(&self) -> &str { &self.base }

    /// A path on the BMS, or an absolute URL as it is (BMS gives some URLs whole).
    fn url(&self, path: &str) -> String {
        if path.starts_with("http://") || path.starts_with("https://") { path.to_string() } else { format!("{}{}", self.base, path) }
    }

    /// Why the refresh token could not be kept, if it could not (it is then kept for this run only).
    pub fn keychain_problem(&self) -> Option<String> { self.keychain_problem.lock().ok().and_then(|p| p.clone()) }

    fn lock(&self) -> std::sync::MutexGuard<'_, Tokens> { self.tokens.lock().unwrap_or_else(|e| e.into_inner()) }

    fn load(&self, t: &mut Tokens) -> Result<(), Error> {
        if !t.loaded {
            t.refresh = self.store.load().map_err(Error::Keychain)?;
            t.loaded = true;
        }
        Ok(())
    }

    /// Whether a sign-in is kept (it may still have been ended in BMS; a call finds out).
    pub fn has_sign_in(&self) -> Result<bool, Error> {
        let mut t = self.lock();
        self.load(&mut t)?;
        Ok(t.refresh.is_some())
    }

    fn read(resp: Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Result<Answer, Error> {
        let mut resp = resp.map_err(net)?;
        let status = resp.status().as_u16();
        let www_authenticate = resp.headers().get("www-authenticate").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
        let text = resp.body_mut().read_to_string().unwrap_or_default();
        Ok(Answer { status, www_authenticate, body: serde_json::from_str(&text).unwrap_or(Value::Null) })
    }

    fn post_form(&self, path: &str, params: &[(&str, &str)]) -> Result<Answer, Error> {
        Self::read(self.agent.post(&self.url(path)).header("Accept", "application/json").send_form(params.iter().copied()))
    }

    /// Takes a token answer: the new refresh token is saved before the access token is used.
    fn take_tokens(&self, t: &mut Tokens, a: &Answer) -> Result<String, Error> {
        let access = a.body["access_token"].as_str().ok_or_else(|| Error::Protocol("no access_token".into()))?.to_string();
        let refresh = a.body["refresh_token"].as_str().ok_or_else(|| Error::Protocol("no refresh_token".into()))?.to_string();
        let expires_in = a.body["expires_in"].as_u64().unwrap_or(3600);
        // Kept in memory whatever happens, so this run goes on working if the keychain refuses it.
        t.refresh = Some(refresh.clone());
        t.loaded = true;
        let saved = self.store.save(&refresh);
        if let Ok(mut p) = self.keychain_problem.lock() { *p = saved.err(); }
        t.access = Some((access.clone(), Instant::now() + Duration::from_secs(expires_in.saturating_sub(60).max(1))));
        Ok(access)
    }

    fn account_of(a: &Answer) -> Result<Account, Error> {
        let workspace: Workspace = serde_json::from_value(a.body["workspace"].clone()).map_err(|e| Error::Protocol(format!("workspace: {e}")))?;
        let user: User = serde_json::from_value(a.body["user"].clone()).map_err(|e| Error::Protocol(format!("user: {e}")))?;
        Ok(Account { user, workspace })
    }

    /// The end of a sign-in: forget it here.
    fn signed_out(&self, t: &mut Tokens) {
        t.refresh = None;
        t.access = None;
        t.loaded = true;
        let _ = self.store.clear();
    }

    /// An access token that is still good, refreshing it if needed.
    fn access_token(&self, t: &mut Tokens) -> Result<String, Error> {
        if let Some((a, until)) = &t.access {
            if Instant::now() < *until { return Ok(a.clone()); }
        }
        self.refresh(t)
    }

    fn refresh(&self, t: &mut Tokens) -> Result<String, Error> {
        self.load(t)?;
        let Some(rt) = t.refresh.clone() else { return Err(Error::SignedOut) };
        let a = self.post_form("/oauth/token", &[("grant_type", "refresh_token"), ("client_id", CLIENT_ID), ("refresh_token", &rt)])?;
        if a.status == 200 { return self.take_tokens(t, &a); }
        match a.body["error"].as_str() {
            Some("invalid_grant") => { self.signed_out(t); Err(Error::SignedOut) }
            _ => Err(Error::Http { status: a.status, message: a.message() }),
        }
    }

    // ----- Signing in -----------------------------------------------------------------------------------------------

    /// Signs in with the browser and a loopback redirect: listens on `127.0.0.1`, calls `open` with the address to open
    /// in the system browser, and waits for the author to come back (until `cancel` is set). [`Error::NoBrowser`] means
    /// this computer cannot do it this way, and a device code is the way to go.
    pub fn sign_in_browser(&self, open: &dyn Fn(&str) -> Result<(), String>, cancel: &AtomicBool) -> Result<Account, Error> {
        let server = tiny_http::Server::http("127.0.0.1:0").map_err(|e| Error::NoBrowser(format!("could not listen for the browser: {e}")))?;
        let port = server.server_addr().to_ip().map(|a| a.port()).ok_or_else(|| Error::NoBrowser("the listener has no port".into()))?;
        let redirect_uri = format!("http://127.0.0.1:{port}/callback");
        let verifier = random(32)?;
        let state = random(16)?;
        let query = form_urlencoded::Serializer::new(String::new())
            .append_pair("response_type", "code")
            .append_pair("client_id", CLIENT_ID)
            .append_pair("redirect_uri", &redirect_uri)
            .append_pair("code_challenge", &pkce_challenge(&verifier))
            .append_pair("code_challenge_method", "S256")
            .append_pair("state", &state)
            .append_pair("scope", SCOPE)
            .finish();
        open(&format!("{}/oauth/authorize?{query}", self.base)).map_err(Error::NoBrowser)?;
        let code = self.wait_for_callback(&server, &state, cancel)?;
        drop(server);
        let a = self.post_form("/oauth/token", &[("grant_type", "authorization_code"), ("client_id", CLIENT_ID), ("code", &code), ("code_verifier", &verifier), ("redirect_uri", &redirect_uri)])?;
        if a.status != 200 { return Err(Error::Http { status: a.status, message: a.message() }); }
        let mut t = self.lock();
        self.take_tokens(&mut t, &a)?;
        Self::account_of(&a)
    }

    /// Waits for the browser to arrive at `/callback` with our `state`, answers it, and gives the code.
    fn wait_for_callback(&self, server: &tiny_http::Server, state: &str, cancel: &AtomicBool) -> Result<String, Error> {
        let until = Instant::now() + BROWSER_WAIT;
        loop {
            if cancel.load(Ordering::Relaxed) { return Err(Error::Cancelled); }
            if Instant::now() > until { return Err(Error::Network("the browser did not come back in time. Try again.".into())); }
            let Ok(Some(req)) = server.recv_timeout(Duration::from_millis(200)) else { continue };
            let url = req.url().to_string();
            let (path, query) = url.split_once('?').unwrap_or((&url, ""));
            if path != "/callback" {
                let _ = req.respond(tiny_http::Response::from_string("Not found").with_status_code(404));
                continue;
            }
            let q: BTreeMap<String, String> = form_urlencoded::parse(query.as_bytes()).into_owned().collect();
            // Anything without our state did not come from this sign-in: answer it and keep waiting.
            if q.get("state").map(String::as_str) != Some(state) {
                let _ = req.respond(page(400, "This sign-in link is not the one BrainBend Studio is waiting for. Start the sign-in again from Studio."));
                continue;
            }
            if let Some(iss) = q.get("iss") {
                if normalize_base(iss) != self.base {
                    let _ = req.respond(page(400, "Sign-in came back from a different server than the one BrainBend Studio asked. Go back to Studio."));
                    return Err(Error::Protocol(format!("sign-in came back from {iss}, not {}. Check the BMS address in Studio's account settings.", self.base)));
                }
            } else {
                let _ = req.respond(page(400, "Sign-in did not say which server it came from. Go back to Studio."));
                return Err(Error::Protocol("the sign-in answer did not say which server it came from (iss)".into()));
            }
            if let Some(err) = q.get("error") {
                let _ = req.respond(page(200, "Sign-in was cancelled. You can close this tab and go back to BrainBend Studio."));
                return Err(if err == "access_denied" { Error::Denied } else { Error::Http { status: 400, message: q.get("error_description").cloned().unwrap_or_else(|| err.clone()) } });
            }
            let Some(code) = q.get("code").cloned() else {
                let _ = req.respond(page(400, "Sign-in did not finish. Go back to BrainBend Studio and try again."));
                return Err(Error::Protocol("no code in the sign-in answer".into()));
            };
            let _ = req.respond(page(200, "You're signed in. You can close this tab and go back to BrainBend Studio."));
            return Ok(code);
        }
    }

    /// Starts a device-code sign-in: show the author [`DeviceStart::user_code`] and [`DeviceStart::link`], then call
    /// [`Client::device_finish`].
    pub fn device_start(&self) -> Result<DeviceStart, Error> {
        let a = self.post_form("/oauth/device_authorization", &[("client_id", CLIENT_ID), ("scope", SCOPE)])?;
        if a.status != 200 { return Err(Error::Http { status: a.status, message: a.message() }); }
        let mut d: DeviceStart = serde_json::from_value(a.body).map_err(|e| Error::Protocol(e.to_string()))?;
        d.verification_uri = self.url(&d.verification_uri);
        d.verification_uri_complete = d.verification_uri_complete.map(|u| self.url(&u));
        Ok(d)
    }

    /// Waits for the author to allow the device code in BMS (until `cancel` is set or the code expires).
    pub fn device_finish(&self, d: &DeviceStart, cancel: &AtomicBool) -> Result<Account, Error> {
        let mut interval = Duration::from_secs(d.interval.max(1));
        let until = Instant::now() + Duration::from_secs(d.expires_in.max(1));
        loop {
            let wake = Instant::now() + interval;
            while Instant::now() < wake {
                if cancel.load(Ordering::Relaxed) { return Err(Error::Cancelled); }
                std::thread::sleep(Duration::from_millis(100));
            }
            if Instant::now() > until { return Err(Error::Expired); }
            let a = self.post_form("/oauth/token", &[("grant_type", "urn:ietf:params:oauth:grant-type:device_code"), ("client_id", CLIENT_ID), ("device_code", &d.device_code)])?;
            if a.status == 200 {
                let mut t = self.lock();
                self.take_tokens(&mut t, &a)?;
                return Self::account_of(&a);
            }
            match a.body["error"].as_str() {
                Some("authorization_pending") => {}
                Some("slow_down") => interval += Duration::from_secs(5),
                Some("access_denied") => return Err(Error::Denied),
                Some("expired_token") => return Err(Error::Expired),
                _ => return Err(Error::Http { status: a.status, message: a.message() }),
            }
        }
    }

    /// Signs out: ends the sign-in in BMS (`/oauth/revoke`) and forgets it here. It is forgotten here even when BMS
    /// cannot be reached; the error then says so, and the author can disconnect it in BMS under Connected apps.
    pub fn sign_out(&self) -> Result<(), Error> {
        let mut t = self.lock();
        let _ = self.load(&mut t);
        let token = t.refresh.clone().or_else(|| t.access.as_ref().map(|a| a.0.clone()));
        self.signed_out(&mut t);
        drop(t);
        let Some(token) = token else { return Ok(()) };
        let a = self.post_form("/oauth/revoke", &[("client_id", CLIENT_ID), ("token", &token)])?;
        if a.status >= 400 { return Err(Error::Http { status: a.status, message: a.message() }); }
        Ok(())
    }

    // ----- The API --------------------------------------------------------------------------------------------------

    /// A call with the access token; a `401 invalid_token` refreshes and tries once more.
    fn api(&self, method: &str, path: &str, body: Option<&Value>) -> Result<Value, Error> {
        let send = |token: &str| {
            let url = self.url(path);
            let auth = format!("Bearer {token}");
            let r = match (method, body) {
                ("GET", _) => self.agent.get(&url).header("Authorization", &auth).header("Accept", "application/json").call(),
                (_, Some(b)) => self.agent.post(&url).header("Authorization", &auth).header("Accept", "application/json").header("Content-Type", "application/json").send(b.to_string()),
                (_, None) => self.agent.post(&url).header("Authorization", &auth).header("Accept", "application/json").send_empty(),
            };
            Self::read(r)
        };
        let token = { let mut t = self.lock(); self.access_token(&mut t)? };
        let mut a = send(&token)?;
        if a.status == 401 && a.www_authenticate.contains("invalid_token") {
            let token = {
                let mut t = self.lock();
                // Another call may have refreshed it already.
                if t.access.as_ref().map(|x| x.0.as_str()) == Some(token.as_str()) { t.access = None; }
                self.access_token(&mut t)?
            };
            a = send(&token)?;
        }
        match a.status {
            200..=299 => Ok(a.body),
            401 => { let mut t = self.lock(); t.access = None; Err(Error::SignedOut) }
            403 if a.www_authenticate.contains("insufficient_scope") || a.body["error"] == "insufficient_scope" => Err(Error::Scope),
            404 => Err(Error::NotFound(a.body["error"].as_str().unwrap_or("Not found in this workspace.").to_string())),
            _ => Err(Error::Http { status: a.status, message: a.body["error"].as_str().map(str::to_string).unwrap_or_else(|| format!("HTTP {}", a.status)) }),
        }
    }

    fn decode<T: serde::de::DeserializeOwned>(v: Value) -> Result<T, Error> { serde_json::from_value(v).map_err(|e| Error::Protocol(e.to_string())) }

    /// `GET /api/v1/me`.
    pub fn me(&self) -> Result<Me, Error> { Self::decode(self.api("GET", "/api/v1/me", None)?) }

    /// `GET /api/v1/courses`, newest first; only one Studio project's when `studio_project_id` is given.
    pub fn list_courses(&self, studio_project_id: Option<&str>) -> Result<Vec<Course>, Error> {
        let path = match studio_project_id {
            Some(id) => format!("/api/v1/courses?{}", form_urlencoded::Serializer::new(String::new()).append_pair("studioProjectId", id).finish()),
            None => "/api/v1/courses".into(),
        };
        Ok(Self::decode::<CourseList>(self.api("GET", &path, None)?)?.courses)
    }

    /// `POST /api/v1/courses`: a new private course.
    pub fn create_course(&self, title: &str, studio_project_id: Option<&str>) -> Result<Course, Error> {
        let mut body = serde_json::json!({ "title": title });
        if let Some(id) = studio_project_id { body["studioProjectId"] = Value::String(id.into()); }
        Self::decode(self.api("POST", "/api/v1/courses", Some(&body))?)
    }

    /// `GET /api/v1/courses/:id`.
    pub fn get_course(&self, id: &str) -> Result<Course, Error> { Self::decode(self.api("GET", &format!("/api/v1/courses/{}", path_part(id)), None)?) }

    /// `POST /api/v1/courses/:id/uploads`.
    pub fn create_upload(&self, course_id: &str) -> Result<Upload, Error> { Self::decode(self.api("POST", &format!("/api/v1/courses/{}/uploads", path_part(course_id)), None)?) }

    /// `PUT <uploadUrl>`: the zip, with exactly the headers the upload lists and no Authorization.
    pub fn put_upload(&self, upload: &Upload, zip: &[u8]) -> Result<(), Error> {
        if let Some(max) = upload.max_bytes {
            if zip.len() as u64 > max { return Err(Error::Http { status: 413, message: format!("The package is {} MB, more than BMS takes ({} MB).", zip.len() >> 20, max >> 20) }); }
        }
        if !upload.method.eq_ignore_ascii_case("PUT") { return Err(Error::Protocol(format!("upload method {}", upload.method))); }
        let mut req = self.agent.put(&upload.upload_url).config().timeout_global(Some(Duration::from_secs(30 * 60))).build();
        for (k, v) in &upload.headers { req = req.header(k.as_str(), v.as_str()); }
        let a = Self::read(req.send(zip))?;
        match a.status {
            200..=299 => Ok(()),
            403 => Err(Error::Http { status: 403, message: a.body["error"].as_str().unwrap_or("The upload address has expired. Publish again.").to_string() }),
            _ => Err(Error::Http { status: a.status, message: a.body["error"].as_str().map(str::to_string).unwrap_or_else(|| format!("HTTP {}", a.status)) }),
        }
    }

    /// `POST <completeUrl>`: the new version, with its `status_url`.
    pub fn complete_upload(&self, upload: &Upload) -> Result<Version, Error> {
        let v: Version = Self::decode(self.api("POST", &upload.complete_url, None)?)?;
        if v.status_url.is_none() { return Err(Error::Protocol("the version has no statusUrl".into())); }
        Ok(v)
    }

    /// `GET <statusUrl>`: where the version is in processing, with its course.
    pub fn version_status(&self, status_url: &str) -> Result<Version, Error> { Self::decode(self.api("GET", status_url, None)?) }

    /// Publishes `zip` to `target` from start to finish: makes the course if it is new, uploads, completes and follows
    /// processing until the version is ready. A new target whose project already has a course in the workspace publishes
    /// to that course. `progress` hears each stage. A course that is gone is
    /// [`Error::NotFound`]; a package BMS could not process is [`Error::ProcessingFailed`] with BMS's reason.
    pub fn publish(&self, target: &Target, zip: &[u8], progress: &dyn Fn(Progress), cancel: &AtomicBool) -> Result<Published, Error> {
        let course = match target {
            Target::Existing(id) => self.get_course(id)?,
            Target::New { title, studio_project_id } => {
                // A course already made for this project (whose id was never saved in the project file) is used again,
                // so publishing twice from an unsaved project does not make two courses.
                let made = match studio_project_id { Some(id) => self.list_courses(Some(id))?.into_iter().next(), None => None };
                match made {
                    Some(c) => c,
                    None => { progress(Progress::CreatingCourse); self.create_course(title, studio_project_id.as_deref())? }
                }
            }
        };
        progress(Progress::Course(course.clone()));
        if cancel.load(Ordering::Relaxed) { return Err(Error::Cancelled); }
        let upload = self.create_upload(&course.id)?;
        progress(Progress::Uploading(zip.len() as u64));
        self.put_upload(&upload, zip)?;
        let mut version = self.complete_upload(&upload)?;
        let status_url = version.status_url.clone().unwrap_or_default();
        let until = Instant::now() + PROCESSING_WAIT;
        loop {
            progress(Progress::Processing(version.clone()));
            match version.stage {
                Stage::Ready => break,
                Stage::Failed => return Err(Error::ProcessingFailed(version.error.clone().unwrap_or_else(|| "BrainBend BMS could not process the package.".into()))),
                _ => {}
            }
            if Instant::now() > until { return Err(Error::Network("the course is still processing in BrainBend BMS. Check it there in a while.".into())); }
            let wake = Instant::now() + POLL_EVERY;
            while Instant::now() < wake {
                if cancel.load(Ordering::Relaxed) { return Err(Error::Cancelled); }
                std::thread::sleep(Duration::from_millis(100));
            }
            version = self.version_status(&status_url)?;
        }
        let course = match version.course.take() { Some(c) => *c, None => self.get_course(&course.id)? };
        Ok(Published { course, version })
    }
}

/// An id as one segment of a path.
fn path_part(id: &str) -> String { form_urlencoded::byte_serialize(id.as_bytes()).collect() }

/// The short page the browser shows when it comes back to Studio.
fn page(status: u16, text: &str) -> tiny_http::Response<std::io::Cursor<Vec<u8>>> {
    let esc = text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let html = format!("<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>BrainBend Studio</title><style>body{{font:16px/1.5 system-ui,sans-serif;max-width:32em;margin:15vh auto;padding:0 1em;color:#222}}h1{{font-size:20px}}</style></head><body><h1>BrainBend Studio</h1><p>{esc}</p></body></html>");
    let ct = tiny_http::Header::from_bytes("Content-Type", "text/html; charset=utf-8").expect("a valid header");
    tiny_http::Response::from_string(html).with_status_code(status).with_header(ct)
}

#[cfg(test)]
mod tests;
