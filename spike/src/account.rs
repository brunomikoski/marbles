use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY, SW_SHOWNORMAL};

use crate::clock::epoch;
use crate::fetch;
use crate::inbox::Post;
use crate::secure;

pub const API: &str = "https://marbles.bar";
pub const ROUTE: &str = "account";
pub const RENEW_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
const CLIENT_ID: &str = "1010951469254-rdhvpiggaosugacqbnduiu79ugjm06qk.apps.googleusercontent.com";
const SECRET: Option<&str> = option_env!("MARBLES_GOOGLE_SECRET");
const AUTH: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const TOKEN: &str = "https://oauth2.googleapis.com/token";
const REVOKE: &str = "https://oauth2.googleapis.com/revoke";
const PRIMARY: &str = "https://www.googleapis.com/calendar/v3/users/me/calendarList/primary?fields=id";
const CALENDAR_SCOPES: [&str; 2] =
    ["https://www.googleapis.com/auth/calendar.calendarlist.readonly", "https://www.googleapis.com/auth/calendar.events.readonly"];
const NO_SECRET: &str = "This copy of Marbles was built without its Google sign-in key.";
const FILE: &str = "account";
const WAIT: Duration = Duration::from_secs(5 * 60);
const POLL: Duration = Duration::from_millis(150);
const EARLY: Duration = Duration::from_secs(60);
const REQUEST_LIMIT: usize = 16 << 10;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way {
    Email,
    Google,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Google {
    pub email: String,
    refresh: String,
}

impl Google {
    pub fn id(&self) -> String {
        let digest = secure::sha256(self.refresh.as_bytes()).unwrap_or_default();
        secure::base64url(&digest[..6])
    }

    fn to_json(&self) -> Value {
        json!({ "email": self.email, "refresh": self.refresh })
    }

    fn from_json(value: &Value) -> Option<Self> {
        Some(Self { email: value["email"].as_str().unwrap_or("").to_string(), refresh: value["refresh"].as_str()?.to_string() })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Account {
    pub email: String,
    pub google: Vec<Google>,
    device: String,
    pass: String,
    expires: u64,
}

impl Account {
    pub fn fresh(&self, now: u64) -> bool {
        self.expires > now
    }

    fn link(&mut self, google: Google) {
        let same = self.google.iter().position(|held| !google.email.is_empty() && held.email == google.email);
        // The old token is dropped, not revoked: Google revokes the app's whole grant for that person, the new token too.
        match same {
            Some(at) => self.google[at] = google,
            None => self.google.push(google),
        }
    }

    fn to_json(&self) -> Value {
        json!({
            "email": self.email,
            "google": self.google.iter().map(Google::to_json).collect::<Vec<_>>(),
            "device": self.device,
            "pass": self.pass,
            "expires": self.expires,
        })
    }

    fn from_json(value: &Value) -> Option<Self> {
        Some(Self {
            email: value["email"].as_str()?.to_string(),
            google: linked(value),
            device: value["device"].as_str()?.to_string(),
            pass: value["pass"].as_str()?.to_string(),
            expires: value["expires"].as_u64()?,
        })
    }
}

fn linked(value: &Value) -> Vec<Google> {
    if let Some(list) = value["google"].as_array() {
        return list.iter().filter_map(Google::from_json).collect();
    }
    let Some(refresh) = value["google"].as_str().filter(|refresh| !refresh.is_empty()) else {
        return Vec::new();
    };
    if value["calendar"].as_bool() != Some(true) {
        return Vec::new();
    }
    vec![Google { email: String::new(), refresh: refresh.to_string() }]
}

pub fn required() -> bool {
    if std::env::var("SMART_DOCK_GATE").is_ok() {
        return true;
    }
    std::env::var("SMART_DOCK_PORT").is_err()
}

pub fn load() -> Option<Account> {
    let path = crate::data_path(FILE)?;
    let sealed = std::fs::read(path).ok()?;
    let plain = secure::unprotect(&sealed)?;
    let value: Value = serde_json::from_slice(&plain).ok()?;
    Account::from_json(&value)
}

fn store(account: &Account) -> Result<(), String> {
    let path = crate::data_path(FILE).ok_or("no data folder")?;
    let plain = account.to_json().to_string();
    let sealed = secure::protect(plain.as_bytes()).ok_or("Windows could not encrypt the sign-in")?;
    std::fs::write(path, sealed).map_err(|e| e.to_string())
}

pub fn device_auth() -> Option<String> {
    load().map(|account| format!("Bearer {}", account.device))
}

pub fn forget() {
    if let Some(path) = crate::data_path(FILE) {
        let _ = std::fs::remove_file(path);
    }
    GOOGLE.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

struct Token {
    id: String,
    refresh: String,
    access: Option<(String, Instant)>,
}

static GOOGLE: Mutex<Vec<Token>> = Mutex::new(Vec::new());

pub fn bearer(id: &str) -> Option<String> {
    let refresh = {
        let mut held = GOOGLE.lock().unwrap_or_else(|e| e.into_inner());
        if !held.iter().any(|token| token.id == id) {
            drop(held);
            let google = load()?.google.into_iter().find(|google| google.id() == id)?;
            held = GOOGLE.lock().unwrap_or_else(|e| e.into_inner());
            if !held.iter().any(|token| token.id == id) {
                held.push(Token { id: id.to_string(), refresh: google.refresh, access: None });
            }
        }
        let token = held.iter().find(|token| token.id == id)?;
        if let Some((access, until)) = &token.access {
            if *until > Instant::now() + EARLY {
                return Some(access.clone());
            }
        }
        token.refresh.clone()
    };
    let secret = SECRET?;
    let body =
        secure::form(&[("client_id", CLIENT_ID), ("client_secret", secret), ("refresh_token", &refresh), ("grant_type", "refresh_token")]);
    let (code, text) = match fetch::call("POST", TOKEN, &[("Content-Type", "application/x-www-form-urlencoded")], body.as_bytes()) {
        Ok(reply) => reply,
        Err(e) => {
            note!("google: token refresh failed: {e}");
            return None;
        }
    };
    let reply: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    if code != 200 {
        note!("google: token refresh refused (HTTP {code}): {}", reply["error"].as_str().unwrap_or("?"));
        return None;
    }
    let access = reply["access_token"].as_str()?.to_string();
    let life = Duration::from_secs(reply["expires_in"].as_u64().unwrap_or(3600));
    let mut held = GOOGLE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(token) = held.iter_mut().find(|token| token.id == id) {
        token.access = Some((access.clone(), Instant::now() + life));
    }
    Some(access)
}

pub fn expire(id: &str) {
    let mut held = GOOGLE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(token) = held.iter_mut().find(|token| token.id == id) {
        token.access = None;
    }
}

pub fn disconnect(id: &str) {
    GOOGLE.lock().unwrap_or_else(|e| e.into_inner()).retain(|token| token.id != id);
    let Some(mut account) = load() else {
        return;
    };
    let Some(at) = account.google.iter().position(|google| google.id() == id) else {
        return;
    };
    let google = account.google.remove(at);
    if let Err(e) = store(&account) {
        note!("google: the account was not removed: {e}");
        return;
    }
    note!("disconnected a Google account, {} left", account.google.len());
    std::thread::spawn(move || revoke(&google.refresh));
}

fn reply_letter(post: &Post, path: &str, body: Value) {
    post.send(ROUTE, path, body.to_string().into_bytes());
}

pub fn sign_in(post: Post, way: Way) -> Arc<AtomicBool> {
    run(post, move |stop| flow(way, stop))
}

pub fn connect(post: Post) -> Arc<AtomicBool> {
    run(post, link)
}

fn run(post: Post, flow: impl FnOnce(&AtomicBool) -> Outcome + Send + 'static) -> Arc<AtomicBool> {
    let cancel = Arc::new(AtomicBool::new(false));
    let stop = cancel.clone();
    std::thread::spawn(move || {
        let (path, body) = match flow(&stop) {
            Outcome::In(account) => ("in", json!({ "email": account.email })),
            Outcome::Refused { email, message } => ("refused", json!({ "email": email, "message": message })),
            Outcome::Failed(message) => ("failed", json!({ "message": message })),
            Outcome::Cancelled => ("cancelled", json!({})),
        };
        note!("sign-in: {path}");
        reply_letter(&post, path, body);
    });
    cancel
}

pub fn renew(post: Post) {
    std::thread::spawn(move || {
        let (path, body) = renewed();
        note!("sign-in renewal: {path}");
        reply_letter(&post, path, body);
    });
}

fn renewed() -> (&'static str, Value) {
    let Some(mut account) = load() else {
        return ("removed", json!({ "message": "Sign in to Marbles." }));
    };
    let bearer = format!("Bearer {}", account.device);
    let body = json!({ "version": crate::update::VERSION }).to_string();
    let headers = [("Authorization", bearer.as_str()), ("Content-Type", "application/json")];
    let (code, text) = match fetch::call("POST", &format!("{API}/v1/pass"), &headers, body.as_bytes()) {
        Ok(reply) => reply,
        Err(e) => return ("unreachable", json!({ "message": e })),
    };
    let reply: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    match code {
        200 => {
            let (Some(pass), Some(expires)) = (reply["pass"].as_str(), reply["expires_at"].as_u64()) else {
                return ("unreachable", json!({ "message": "the server sent no pass" }));
            };
            account.pass = pass.to_string();
            account.expires = expires;
            if let Err(e) = store(&account) {
                note!("sign-in: pass not saved: {e}");
            }
            ("renewed", json!({ "email": account.email }))
        }
        401 => {
            let message = reply["message"].as_str().unwrap_or("This PC is no longer signed in to Marbles. Sign in again.");
            ("removed", json!({ "message": message }))
        }
        _ => ("unreachable", json!({ "message": format!("HTTP {code}") })),
    }
}

pub fn sign_out() {
    let account = load();
    forget();
    let Some(account) = account else {
        return;
    };
    std::thread::spawn(move || {
        let bearer = format!("Bearer {}", account.device);
        let _ = fetch::call("DELETE", &format!("{API}/v1/session"), &[("Authorization", &bearer)], b"");
        for google in &account.google {
            revoke(&google.refresh);
        }
        note!("signed out {}", account.email);
    });
}

fn revoke(token: &str) {
    let body = secure::form(&[("token", token)]);
    let _ = fetch::call("POST", REVOKE, &[("Content-Type", "application/x-www-form-urlencoded")], body.as_bytes());
}

enum Outcome {
    In(Account),
    Refused { email: String, message: String },
    Failed(String),
    Cancelled,
}

struct Pkce {
    verifier: String,
    challenge: String,
    state: String,
}

fn pkce() -> Option<Pkce> {
    let verifier = secure::base64url(&secure::random(32)?);
    let challenge = secure::base64url(&secure::sha256(verifier.as_bytes())?);
    let state = secure::base64url(&secure::random(16)?);
    Some(Pkce { verifier, challenge, state })
}

pub fn consent_url(scope: &str, redirect: &str, challenge: &str, state: &str) -> String {
    let query = secure::form(&[
        ("client_id", CLIENT_ID),
        ("redirect_uri", redirect),
        ("response_type", "code"),
        ("scope", scope),
        ("code_challenge", challenge),
        ("code_challenge_method", "S256"),
        ("state", state),
        ("access_type", "offline"),
        ("prompt", "select_account consent"),
    ]);
    format!("{AUTH}?{query}")
}

pub fn email_url(redirect: &str, challenge: &str, state: &str) -> String {
    let query = secure::form(&[("redirect", redirect), ("challenge", challenge), ("state", state)]);
    format!("{API}/signin?{query}")
}

fn sign_in_scope() -> String {
    format!("openid email profile {}", CALENDAR_SCOPES.join(" "))
}

struct Trip {
    stream: TcpStream,
    code: String,
    redirect: String,
    verifier: String,
}

struct Grant {
    refresh: String,
    calendar: bool,
    access: Option<String>,
}

fn flow(way: Way, cancel: &AtomicBool) -> Outcome {
    let trip = match way {
        Way::Email => browse(cancel, |redirect, pkce| email_url(redirect, &pkce.challenge, &pkce.state)),
        Way::Google => {
            if SECRET.is_none() {
                return Outcome::Failed(NO_SECRET.into());
            }
            browse(cancel, |redirect, pkce| consent_url(&sign_in_scope(), redirect, &pkce.challenge, &pkce.state))
        }
    };
    let mut trip = match trip {
        Ok(trip) => trip,
        Err(outcome) => return outcome,
    };
    let outcome = match (way, SECRET) {
        (Way::Email, _) => session(json!({ "code": trip.code, "verifier": trip.verifier }), None),
        (Way::Google, Some(secret)) => finish_google(&trip, secret),
        (Way::Google, None) => Outcome::Failed(NO_SECRET.into()),
    };
    match &outcome {
        Outcome::In(account) => answer(
            &mut trip.stream,
            "You're signed in to Marbles",
            &format!("Signed in as {}. You can close this tab; Marbles is filling your taskbar.", account.email),
        ),
        Outcome::Refused { message, .. } => answer(&mut trip.stream, "Not on the list yet", message),
        Outcome::Failed(message) => answer(&mut trip.stream, "Sign-in didn't work", message),
        Outcome::Cancelled => answer(&mut trip.stream, "Sign-in cancelled", "You can close this tab."),
    }
    outcome
}

fn link(cancel: &AtomicBool) -> Outcome {
    let Some(secret) = SECRET else {
        return Outcome::Failed(NO_SECRET.into());
    };
    let scope = CALENDAR_SCOPES.join(" ");
    let mut trip = match browse(cancel, |redirect, pkce| consent_url(&scope, redirect, &pkce.challenge, &pkce.state)) {
        Ok(trip) => trip,
        Err(outcome) => return outcome,
    };
    let outcome = finish_link(&trip, secret);
    match &outcome {
        Outcome::In(_) => {
            answer(&mut trip.stream, "Google Calendar connected", "Your calendars are on their way to the taskbar. You can close this tab.")
        }
        Outcome::Failed(message) | Outcome::Refused { message, .. } => answer(&mut trip.stream, "Connecting didn't work", message),
        Outcome::Cancelled => answer(&mut trip.stream, "Connecting cancelled", "You can close this tab."),
    }
    outcome
}

fn browse(cancel: &AtomicBool, url: impl Fn(&str, &Pkce) -> String) -> Result<Trip, Outcome> {
    let Some(pkce) = pkce() else {
        return Err(Outcome::Failed("Windows could not make a sign-in code.".into()));
    };
    let listener = match TcpListener::bind(("127.0.0.1", 0)) {
        Ok(listener) => listener,
        Err(e) => return Err(Outcome::Failed(format!("Marbles could not listen for the browser's answer: {e}"))),
    };
    let Ok(port) = listener.local_addr().map(|addr| addr.port()) else {
        return Err(Outcome::Failed("Marbles could not listen for the browser's answer.".into()));
    };
    let redirect = format!("http://127.0.0.1:{port}");
    open_browser(&url(&redirect, &pkce));
    let (mut stream, query) = wait(&listener, cancel)?;
    let params = parse_query(&query);
    let param = |key: &str| params.iter().find(|(name, _)| name == key).map(|(_, value)| value.as_str());
    if param("state") != Some(pkce.state.as_str()) {
        answer(&mut stream, "Sign-in didn't match", "This answer was not for this sign-in. Go back to Marbles and try again.");
        return Err(Outcome::Failed("The browser's answer did not match this sign-in. Try again.".into()));
    }
    if let Some(error) = param("error") {
        answer(&mut stream, "Sign-in cancelled", "Nothing was shared with Marbles. You can close this tab.");
        note!("sign-in: the browser said {error}");
        return Err(Outcome::Cancelled);
    }
    let Some(code) = param("code").map(str::to_string) else {
        answer(&mut stream, "Sign-in didn't work", "The browser sent no sign-in code. Go back to Marbles and try again.");
        return Err(Outcome::Failed("The browser sent no sign-in code. Try again.".into()));
    };
    Ok(Trip { stream, code, redirect, verifier: pkce.verifier })
}

fn google_tokens(trip: &Trip, secret: &str) -> Result<Value, Outcome> {
    let body = secure::form(&[
        ("code", &trip.code),
        ("client_id", CLIENT_ID),
        ("client_secret", secret),
        ("redirect_uri", &trip.redirect),
        ("grant_type", "authorization_code"),
        ("code_verifier", &trip.verifier),
    ]);
    match fetch::call("POST", TOKEN, &[("Content-Type", "application/x-www-form-urlencoded")], body.as_bytes()) {
        Ok((200, text)) => Ok(serde_json::from_str::<Value>(&text).unwrap_or(Value::Null)),
        Ok((code, text)) => {
            let reply: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            note!("sign-in: token exchange refused (HTTP {code}): {}", reply["error"].as_str().unwrap_or("?"));
            Err(Outcome::Failed("Google did not accept the sign-in. Try again.".into()))
        }
        Err(e) => Err(Outcome::Failed(format!("Marbles couldn't reach Google ({e}). Check your connection and try again."))),
    }
}

fn grant(tokens: &Value) -> Option<Grant> {
    let refresh = tokens["refresh_token"].as_str()?.to_string();
    let granted = tokens["scope"].as_str().unwrap_or("");
    let calendar = CALENDAR_SCOPES.iter().all(|scope| granted.split(' ').any(|given| given == *scope));
    let access = tokens["access_token"].as_str().map(str::to_string);
    Some(Grant { refresh, calendar, access })
}

fn finish_google(trip: &Trip, secret: &str) -> Outcome {
    let tokens = match google_tokens(trip, secret) {
        Ok(tokens) => tokens,
        Err(outcome) => return outcome,
    };
    let (Some(id_token), Some(grant)) = (tokens["id_token"].as_str(), grant(&tokens)) else {
        return Outcome::Failed("Google didn't give Marbles lasting access. Try again.".into());
    };
    session(json!({ "id_token": id_token }), Some(grant))
}

fn finish_link(trip: &Trip, secret: &str) -> Outcome {
    let tokens = match google_tokens(trip, secret) {
        Ok(tokens) => tokens,
        Err(outcome) => return outcome,
    };
    let Some(grant) = grant(&tokens) else {
        return Outcome::Failed("Google didn't give Marbles lasting access. Try again.".into());
    };
    if !grant.calendar {
        return Outcome::Failed("Tick both calendar boxes on Google's page so Marbles can read your calendars, then try again.".into());
    }
    let Some(mut account) = load() else {
        revoke(&grant.refresh);
        return Outcome::Failed("Sign in to Marbles first, then connect your calendar.".into());
    };
    let email = grant.access.as_deref().and_then(primary).unwrap_or_default();
    account.link(Google { email, refresh: grant.refresh.clone() });
    if let Err(e) = store(&account) {
        revoke(&grant.refresh);
        return Outcome::Failed(format!("Marbles couldn't save the calendar access: {e}"));
    }
    note!("connected a Google account, {} in all", account.google.len());
    Outcome::In(account)
}

fn primary(access: &str) -> Option<String> {
    let bearer = format!("Bearer {access}");
    let (code, text) = fetch::call("GET", PRIMARY, &[("Authorization", &bearer)], b"").ok()?;
    if code != 200 {
        note!("google: the main calendar was not named (HTTP {code})");
        return None;
    }
    let reply: Value = serde_json::from_str(&text).ok()?;
    Some(reply["id"].as_str()?.to_string())
}

fn session(mut request: Value, google: Option<Grant>) -> Outcome {
    let drop_grant = || {
        if let Some(grant) = &google {
            revoke(&grant.refresh);
        }
    };
    request["device"] = json!(std::env::var("COMPUTERNAME").unwrap_or_default());
    request["version"] = json!(crate::update::VERSION);
    let body = request.to_string();
    let (code, text) = match fetch::call("POST", &format!("{API}/v1/session"), &[("Content-Type", "application/json")], body.as_bytes()) {
        Ok(reply) => reply,
        Err(e) => {
            drop_grant();
            return Outcome::Failed(format!("Marbles couldn't reach its server ({e}). Try again in a minute."));
        }
    };
    let reply: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    let message = reply["message"].as_str().unwrap_or("Sign-in didn't go through. Try again.").to_string();
    if code == 403 {
        drop_grant();
        let email = reply["email"].as_str().unwrap_or("").to_string();
        return Outcome::Refused { email, message };
    }
    if code != 200 {
        drop_grant();
        return Outcome::Failed(message);
    }
    let fields = (reply["email"].as_str(), reply["device_token"].as_str(), reply["pass"].as_str(), reply["expires_at"].as_u64());
    let (Some(email), Some(device), Some(pass), Some(expires)) = fields else {
        drop_grant();
        return Outcome::Failed("Marbles' server sent an answer it couldn't read. Try again.".into());
    };
    let kept = load().filter(|old| old.email == email).map(|old| old.google).unwrap_or_default();
    let mut account = Account { email: email.to_string(), google: kept, device: device.to_string(), pass: pass.to_string(), expires };
    if let Some(grant) = google.as_ref().filter(|grant| grant.calendar) {
        account.link(Google { email: email.to_string(), refresh: grant.refresh.clone() });
    }
    if let Err(e) = store(&account) {
        drop_grant();
        return Outcome::Failed(format!("Marbles couldn't save the sign-in: {e}"));
    }
    note!(
        "signed in as {} ({} Google accounts, pass until {})",
        account.email,
        account.google.len(),
        account.expires.saturating_sub(epoch())
    );
    Outcome::In(account)
}

pub fn open_browser(url: &str) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        ShellExecuteW(None, w!("open"), &HSTRING::from(url), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
    }
}

fn wait(listener: &TcpListener, cancel: &AtomicBool) -> Result<(TcpStream, String), Outcome> {
    if listener.set_nonblocking(true).is_err() {
        return Err(Outcome::Failed("Marbles could not listen for Google's answer.".into()));
    }
    let deadline = Instant::now() + WAIT;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(Outcome::Cancelled);
        }
        if Instant::now() > deadline {
            return Err(Outcome::Failed("Sign-in timed out. Try again when you're ready.".into()));
        }
        let Ok((mut stream, _)) = listener.accept() else {
            std::thread::sleep(POLL);
            continue;
        };
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let Some(target) = read_target(&mut stream) else {
            continue;
        };
        let Some((path, query)) = target.split_once('?') else {
            let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            continue;
        };
        if path != "/" {
            let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            continue;
        }
        return Ok((stream, query.to_string()));
    }
}

fn read_target(stream: &mut TcpStream) -> Option<String> {
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 2048];
    while !buffer.windows(4).any(|window| window == b"\r\n\r\n") {
        let read = stream.read(&mut chunk).ok()?;
        if read == 0 {
            break;
        }
        buffer.extend_from_slice(&chunk[..read]);
        if buffer.len() > REQUEST_LIMIT {
            return None;
        }
    }
    let text = String::from_utf8_lossy(&buffer);
    let line = text.lines().next()?;
    let mut words = line.split(' ');
    if words.next()? != "GET" {
        return None;
    }
    words.next().map(str::to_string)
}

pub fn parse_query(query: &str) -> Vec<(String, String)> {
    query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            (secure::unescape(key), secure::unescape(value))
        })
        .collect()
}

fn html_escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

pub fn page(title: &str, text: &str) -> String {
    format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
<title>Marbles</title><style>body{{font:17px/1.6 \"Segoe UI Variable Text\",\"Segoe UI\",system-ui,sans-serif;margin:0;min-height:100vh;display:grid;place-items:center;\
background:#f3f3f5;color:#1d1d1f}}main{{max-width:30rem;padding:2.5rem 2.25rem;background:#fff;border-radius:22px;box-shadow:0 1px 2px rgba(0,0,0,.06),0 12px 40px rgba(0,0,0,.08)}}\
h1{{font-size:1.5rem;line-height:1.25;margin:0 0 .5rem;font-weight:650;letter-spacing:-.01em}}p{{margin:0;color:#48484d}}\
@media (prefers-color-scheme:dark){{body{{background:#161618;color:#f5f5f7}}main{{background:#232326;box-shadow:none}}p{{color:#b8b8bd}}}}</style></head>\
<body><main><h1>{}</h1><p>{}</p></main></body></html>",
        html_escape(title),
        html_escape(text)
    )
}

fn answer(stream: &mut TcpStream, title: &str, text: &str) {
    let body = page(title, text);
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body.as_bytes());
    let _ = stream.flush();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_consent_url_asks_for_read_only_calendars_with_pkce() {
        let url = consent_url(&sign_in_scope(), "http://127.0.0.1:5000", "challenge", "state-1");
        assert!(url.starts_with(AUTH));
        let query = url.split_once('?').map(|(_, query)| query).unwrap_or("");
        let params = parse_query(query);
        let param = |key: &str| params.iter().find(|(name, _)| name == key).map(|(_, value)| value.clone());
        assert_eq!(param("client_id").as_deref(), Some(CLIENT_ID));
        assert_eq!(param("redirect_uri").as_deref(), Some("http://127.0.0.1:5000"));
        assert_eq!(param("code_challenge_method").as_deref(), Some("S256"));
        assert_eq!(param("access_type").as_deref(), Some("offline"));
        let scope = param("scope").unwrap_or_default();
        assert!(scope.contains("calendar.events.readonly"));
        assert!(scope.contains("calendar.calendarlist.readonly"));
        assert!(!scope.split(' ').any(|scope| scope.ends_with("/calendar")), "never the full calendar scope");
    }

    #[test]
    fn connecting_a_calendar_asks_google_for_the_calendars_only() {
        let url = consent_url(&CALENDAR_SCOPES.join(" "), "http://127.0.0.1:5000", "challenge", "state-1");
        let query = url.split_once('?').map(|(_, query)| query).unwrap_or("");
        let params = parse_query(query);
        let scope = params.iter().find(|(name, _)| name == "scope").map(|(_, value)| value.clone()).unwrap_or_default();
        assert_eq!(scope.split(' ').collect::<Vec<_>>(), CALENDAR_SCOPES);
    }

    #[test]
    fn the_email_sign_in_page_gets_the_loopback_and_pkce_but_no_google() {
        let url = email_url("http://127.0.0.1:5000", "chal-lenge_1", "state-1");
        let (page, query) = url.split_once('?').unwrap_or_default();
        assert_eq!(page, format!("{API}/signin"));
        let params = parse_query(query);
        assert_eq!(
            params,
            [
                ("redirect".to_string(), "http://127.0.0.1:5000".to_string()),
                ("challenge".to_string(), "chal-lenge_1".to_string()),
                ("state".to_string(), "state-1".to_string()),
            ]
        );
        assert!(!url.contains(CLIENT_ID));
    }

    fn google(email: &str, refresh: &str) -> Google {
        Google { email: email.into(), refresh: refresh.into() }
    }

    fn account(google: Vec<Google>) -> Account {
        Account { email: "a@b.c".into(), google, device: "d".into(), pass: "p".into(), expires: 42 }
    }

    #[test]
    fn an_email_account_has_no_google_token() {
        let saved = json!({ "email": "a@b.c", "device": "d", "pass": "p", "expires": 42 });
        let account = Account::from_json(&saved).expect("an account without Google still loads");
        assert!(account.google.is_empty());
    }

    #[test]
    fn an_account_survives_its_json() {
        let account = account(vec![google("me@gmail.com", "g1"), google("", "g2")]);
        assert_eq!(Account::from_json(&account.to_json()), Some(account.clone()));
        assert!(account.fresh(41));
        assert!(!account.fresh(42));
    }

    #[test]
    fn the_one_google_token_saved_before_becomes_one_account_only_if_it_reads_calendars() {
        let saved = json!({ "email": "a@b.c", "device": "d", "pass": "p", "expires": 42, "google": "g", "calendar": true });
        assert_eq!(Account::from_json(&saved).map(|account| account.google), Some(vec![google("", "g")]));
        let unticked = json!({ "email": "a@b.c", "device": "d", "pass": "p", "expires": 42, "google": "g", "calendar": false });
        assert_eq!(Account::from_json(&unticked).map(|account| account.google), Some(Vec::new()));
    }

    #[test]
    fn linking_the_same_google_account_again_replaces_it_and_another_one_adds_to_it() {
        let mut account = account(vec![google("me@gmail.com", "old")]);
        account.link(google("me@gmail.com", "new"));
        assert_eq!(account.google, [google("me@gmail.com", "new")]);
        account.link(google("work@example.com", "w"));
        account.link(google("", "nameless"));
        account.link(google("", "nameless too"));
        let emails: Vec<&str> = account.google.iter().map(|google| google.email.as_str()).collect();
        assert_eq!(emails, ["me@gmail.com", "work@example.com", "", ""]);
    }

    #[test]
    fn a_google_account_id_is_short_stable_and_safe_in_a_link() {
        let one = google("me@gmail.com", "refresh-1");
        assert_eq!(one.id(), google("other@gmail.com", "refresh-1").id(), "the id follows the token, not the name");
        assert_ne!(one.id(), google("me@gmail.com", "refresh-2").id());
        assert_eq!(one.id().len(), 8);
        assert!(one.id().chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
        assert!(!one.id().contains("refresh"));
    }

    #[test]
    fn the_browser_page_escapes_what_it_shows() {
        let page = page("Hi", "<script>alert(1)</script> & \"x\"");
        assert!(page.contains("&lt;script&gt;alert(1)&lt;/script&gt; &amp; &quot;x&quot;"));
        assert!(!page.contains("<script>"));
    }

    #[test]
    fn query_values_are_decoded() {
        let params = parse_query("code=4%2F0Ab&scope=email+openid&state=x");
        assert_eq!(params[0], ("code".to_string(), "4/0Ab".to_string()));
        assert_eq!(params[1], ("scope".to_string(), "email openid".to_string()));
    }
}
