use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::windows::io::AsRawSocket;
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use windows::Win32::Foundation::{SetHandleInformation, HANDLE, HANDLE_FLAGS, HANDLE_FLAG_INHERIT, HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

const PORT: u16 = 47821;
const WORKERS: usize = 2;
const STACK_SIZE: usize = 128 * 1024;
const BODY_LIMIT: usize = 32 << 20;
const READ_TIMEOUT: Duration = Duration::from_secs(2);
pub(crate) const HOLD_LIMIT: Duration = Duration::from_secs(600);
const LOOPBACK: [&str; 2] = ["127.0.0.1", "localhost"];

pub struct Reply {
    sender: SyncSender<String>,
    from: Caller,
}

enum Caller {
    Unknown,
    Port(u16),
    #[cfg(test)]
    Process(u32),
}

impl Reply {
    pub fn send(self, text: String) {
        let _ = self.sender.send(text);
    }

    pub fn caller(&self) -> Option<u32> {
        match self.from {
            Caller::Unknown => None,
            Caller::Port(from) => crate::process::caller(from, port()),
            #[cfg(test)]
            Caller::Process(pid) => Some(pid),
        }
    }
}

pub struct Letter {
    pub route: String,
    pub path: String,
    pub body: Vec<u8>,
    pub reply: Reply,
}

pub fn port() -> u16 {
    std::env::var("SMART_DOCK_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(PORT)
}

pub fn capture() -> (Reply, Receiver<String>) {
    let (sender, receiver) = mpsc::sync_channel(1);
    (Reply { sender, from: Caller::Unknown }, receiver)
}

#[cfg(test)]
pub fn reply() -> (Reply, Receiver<String>) {
    capture()
}

#[cfg(test)]
pub fn reply_from(pid: u32) -> (Reply, Receiver<String>) {
    let (sender, receiver) = mpsc::sync_channel(1);
    (Reply { sender, from: Caller::Process(pid) }, receiver)
}

#[derive(Clone)]
pub struct Post {
    sender: Sender<Letter>,
    window: isize,
    message: u32,
}

impl Post {
    pub fn send(&self, route: &str, path: &str, body: Vec<u8>) {
        let (sender, _) = mpsc::sync_channel(1);
        self.deliver(Letter { route: route.to_string(), path: path.to_string(), body, reply: Reply { sender, from: Caller::Unknown } });
    }

    fn deliver(&self, letter: Letter) -> bool {
        if self.sender.send(letter).is_err() {
            return false;
        }
        unsafe {
            let _ = PostMessageW(Some(HWND(self.window as _)), self.message, WPARAM(0), LPARAM(0));
        }
        true
    }
}

pub fn start(hwnd: HWND, message: u32) -> std::io::Result<(Receiver<Letter>, Post)> {
    let listener = TcpListener::bind(("127.0.0.1", port()))?;
    let (sender, receiver) = mpsc::channel();
    let post = Post { sender, window: hwnd.0 as isize, message };
    dispatch_pool(listener, post.clone());
    Ok((receiver, post))
}

fn dispatch_pool(listener: TcpListener, post: Post) {
    let (tx, rx) = mpsc::sync_channel::<TcpStream>(0);
    let rx = Arc::new(Mutex::new(rx));
    for _ in 0..WORKERS {
        let rx = Arc::clone(&rx);
        let post = post.clone();
        let _ = std::thread::Builder::new().name("inbox-worker".into()).stack_size(STACK_SIZE).spawn(move || loop {
            let next = rx.lock().unwrap_or_else(|e| e.into_inner()).recv();
            let Ok(stream) = next else {
                break;
            };
            let _ = serve(stream, &post);
        });
    }
    let _ = std::thread::Builder::new().name("inbox-accept".into()).stack_size(STACK_SIZE).spawn(move || {
        for stream in listener.incoming().flatten() {
            private(&stream);
            if let Err(mpsc::TrySendError::Full(stream)) = tx.try_send(stream) {
                let post = post.clone();
                let _ = std::thread::Builder::new().name("inbox-overflow".into()).stack_size(STACK_SIZE).spawn(move || {
                    let _ = serve(stream, &post);
                });
            }
        }
    });
}

// An accepted socket can come out inheritable, and a refresh script the dock starts while it answers would keep
// the caller's connection open until the script exits, then reset it.
fn private(stream: &TcpStream) {
    let socket = HANDLE(stream.as_raw_socket() as *mut std::ffi::c_void);
    if let Err(e) = unsafe { SetHandleInformation(socket, HANDLE_FLAG_INHERIT.0, HANDLE_FLAGS(0)) } {
        note!("inbox: socket left inheritable: {e}");
    }
}

fn serve(mut stream: TcpStream, post: &Post) -> std::io::Result<()> {
    stream.set_read_timeout(Some(READ_TIMEOUT))?;
    let clone = stream.try_clone()?;
    private(&clone);
    let mut reader = BufReader::new(clone);
    let mut request = String::new();
    reader.read_line(&mut request)?;
    let method = request.split_whitespace().next().unwrap_or("").to_string();
    let target = request.split_whitespace().nth(1).unwrap_or("").to_string();
    let mut length = 0;
    let mut expect_continue = false;
    let mut host = None;
    let mut origin = None;
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header)? == 0 {
            break;
        }
        let header = header.trim_end();
        if header.is_empty() {
            break;
        }
        let Some((name, value)) = header.split_once(':') else {
            continue;
        };
        let value = value.trim();
        if name.eq_ignore_ascii_case("content-length") {
            length = value.parse().unwrap_or(0);
        }
        if name.eq_ignore_ascii_case("expect") && value.eq_ignore_ascii_case("100-continue") {
            expect_continue = true;
        }
        if name.eq_ignore_ascii_case("host") {
            host = Some(value.to_string());
        }
        if name.eq_ignore_ascii_case("origin") {
            origin = Some(value.to_string());
        }
    }
    // curl holds bodies over 1 KB until the server answers "100 Continue".
    if expect_continue {
        stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n")?;
    }
    let mut body = vec![0; length.min(BODY_LIMIT)];
    reader.read_exact(&mut body)?;
    if !trusted(host.as_deref(), origin.as_deref(), port()) {
        return refuse(&mut stream);
    }
    if method == "GET" {
        return page(&mut stream, &target);
    }

    let mut segments = target.trim_start_matches('/').splitn(2, '/');
    let route = segments.next().unwrap_or("").to_string();
    let path = segments.next().unwrap_or("").to_string();
    let (sender, answer) = mpsc::sync_channel(1);
    let from = stream.peer_addr().map_or(Caller::Unknown, |peer| Caller::Port(peer.port()));
    let mut text = String::new();
    if post.deliver(Letter { route, path, body, reply: Reply { sender, from } }) {
        text = answer.recv_timeout(HOLD_LIMIT).unwrap_or_default();
    }
    let status = match refused(&text) {
        true => "400 Bad Request",
        false => "200 OK",
    };
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        text.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(text.as_bytes())
}

fn refused(text: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(text).is_ok_and(|reply| reply.get("error").is_some_and(serde_json::Value::is_string))
}

// Binding to 127.0.0.1 is not enough: any web page can post here, and DNS rebinding lets one read the replies too.
fn trusted(host: Option<&str>, origin: Option<&str>, port: u16) -> bool {
    if let Some(host) = host {
        let name = host.rsplit_once(':').map_or(host, |(name, _)| name);
        if !LOOPBACK.contains(&name) {
            return false;
        }
    }
    let Some(origin) = origin else {
        return true;
    };
    LOOPBACK.iter().any(|name| origin == format!("http://{name}:{port}"))
}

fn refuse(stream: &mut TcpStream) -> std::io::Result<()> {
    let text = "Marbles takes requests from programs on this PC, not from web pages.";
    let head = format!(
        "HTTP/1.1 403 Forbidden\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        text.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(text.as_bytes())
}

// Read from the source folder on every request, so panel edits show on reload without a rebuild.
fn page(stream: &mut TcpStream, target: &str) -> std::io::Result<()> {
    let path = target.split('?').next().unwrap_or("");
    let panel = matches!(path, "/panel" | "/panel/")
        .then(|| std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/panel.html")).ok())
        .flatten();
    let (status, kind, text) = match panel {
        Some(html) => ("200 OK", "text/html; charset=utf-8", html),
        None => ("404 Not Found", "text/plain; charset=utf-8", "Open /panel".to_string()),
    };
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        text.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_is_a_bad_request() {
        assert!(refused(r#"{"error": "a widget is always calm"}"#));
        assert!(!refused("ok"));
        assert!(!refused(r#"{"island": "island/render", "values": {}}"#));
        assert!(!refused(""));
    }

    #[test]
    fn tools_on_this_pc_are_trusted() {
        assert!(trusted(Some("127.0.0.1"), None, 47821));
        assert!(trusted(Some("127.0.0.1:47821"), None, 47821));
        assert!(trusted(Some("localhost:47821"), None, 47821));
        assert!(trusted(None, None, 47821));
    }

    #[test]
    fn the_served_panel_is_trusted() {
        assert!(trusted(Some("127.0.0.1:47821"), Some("http://127.0.0.1:47821"), 47821));
        assert!(trusted(Some("localhost:47821"), Some("http://localhost:47821"), 47821));
    }

    #[test]
    fn a_rebound_host_is_refused() {
        assert!(!trusted(Some("evil.example:47821"), None, 47821));
        assert!(!trusted(Some("127.0.0.1.nip.io:47821"), None, 47821));
    }

    #[test]
    fn a_web_page_origin_is_refused() {
        assert!(!trusted(Some("127.0.0.1:47821"), Some("https://evil.example"), 47821));
        assert!(!trusted(Some("127.0.0.1:47821"), Some("null"), 47821));
        assert!(!trusted(Some("127.0.0.1:47821"), Some("http://localhost:3000"), 47821));
    }

    #[test]
    fn held_requests_do_not_block_concurrent_posts() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let (sender, receiver) = mpsc::channel();
        let post = Post { sender, window: 0, message: 0 };
        dispatch_pool(listener, post);
        std::thread::sleep(Duration::from_millis(20));

        let send_post = |path: &str| {
            let path = path.to_string();
            std::thread::spawn(move || {
                let mut stream = TcpStream::connect(addr).unwrap();
                let req = format!("POST /{path} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: 2\r\n\r\nhi");
                stream.write_all(req.as_bytes()).unwrap();
                let mut out = String::new();
                stream.read_to_string(&mut out).unwrap();
                out
            })
        };

        let h1 = send_post("claude/ask/1");
        let l1 = receiver.recv_timeout(Duration::from_secs(2)).unwrap();
        let h2 = send_post("claude/ask/2");
        let l2 = receiver.recv_timeout(Duration::from_secs(2)).unwrap();

        let h3 = send_post("claude/done");
        let l3 = receiver.recv_timeout(Duration::from_secs(2)).unwrap();
        l3.reply.send("fast".into());
        assert!(h3.join().unwrap().ends_with("fast"));

        l1.reply.send("one".into());
        l2.reply.send("two".into());
        assert!(h1.join().unwrap().ends_with("one"));
        assert!(h2.join().unwrap().ends_with("two"));
    }
}
