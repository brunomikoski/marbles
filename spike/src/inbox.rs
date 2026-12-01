use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::time::Duration;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

const PORT: u16 = 47821;
const BODY_LIMIT: usize = 32 << 20;
const READ_TIMEOUT: Duration = Duration::from_secs(2);
const HOLD_LIMIT: Duration = Duration::from_secs(600);

pub struct Reply(SyncSender<String>);

impl Reply {
    pub fn send(self, text: String) {
        let _ = self.0.send(text);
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

#[cfg(test)]
pub fn reply() -> (Reply, Receiver<String>) {
    let (sender, receiver) = mpsc::sync_channel(1);
    (Reply(sender), receiver)
}

pub fn start(hwnd: HWND, message: u32) -> std::io::Result<Receiver<Letter>> {
    let listener = TcpListener::bind(("127.0.0.1", port()))?;
    let (sender, receiver) = mpsc::channel();
    let window = hwnd.0 as isize;
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let sender = sender.clone();
            std::thread::spawn(move || {
                let _ = serve(stream, &sender, window, message);
            });
        }
    });
    Ok(receiver)
}

fn serve(mut stream: TcpStream, sender: &Sender<Letter>, window: isize, message: u32) -> std::io::Result<()> {
    stream.set_read_timeout(Some(READ_TIMEOUT))?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut request = String::new();
    reader.read_line(&mut request)?;
    let target = request.split_whitespace().nth(1).unwrap_or("").to_string();
    let mut length = 0;
    let mut expect_continue = false;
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
    }
    // curl holds bodies over 1 KB until the server answers "100 Continue".
    if expect_continue {
        stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n")?;
    }
    let mut body = vec![0; length.min(BODY_LIMIT)];
    reader.read_exact(&mut body)?;

    let mut segments = target.trim_start_matches('/').splitn(2, '/');
    let route = segments.next().unwrap_or("").to_string();
    let path = segments.next().unwrap_or("").to_string();
    let (reply, answer) = mpsc::sync_channel(1);
    let mut text = String::new();
    if sender.send(Letter { route, path, body, reply: Reply(reply) }).is_ok() {
        unsafe {
            let _ = PostMessageW(Some(HWND(window as _)), message, WPARAM(0), LPARAM(0));
        }
        text = answer.recv_timeout(HOLD_LIMIT).unwrap_or_default();
    }
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        text.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(text.as_bytes())
}
