use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;

use serde_json::Value;

pub mod secure;
pub mod setup;

const CONNECT: Duration = Duration::from_secs(2);

pub fn post(port: u16, path: &str, body: &[u8], timeout: Duration) -> Result<String, String> {
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = TcpStream::connect_timeout(&address, CONNECT.min(timeout))
        .map_err(|_| format!("Marbles is not running (nothing on 127.0.0.1:{port})"))?;
    stream.set_read_timeout(Some(timeout)).map_err(|e| e.to_string())?;
    let path = path.trim_start_matches('/');
    let head = format!("POST /{path} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
    stream.write_all(head.as_bytes()).map_err(|e| e.to_string())?;
    stream.write_all(body).map_err(|e| e.to_string())?;
    let mut response = Vec::new();
    stream.read_to_end(&mut response).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&response);
    let Some((_, reply)) = text.split_once("\r\n\r\n") else {
        return Err("the dock sent no reply".into());
    };
    if let Some(error) = serde_json::from_str::<Value>(reply).ok().and_then(|v| v["error"].as_str().map(str::to_string)) {
        return Err(error);
    }
    Ok(reply.to_string())
}
