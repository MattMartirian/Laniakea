//! What the service's HTTP tests share: one request on a fresh connection, a service started on its own
//! runtime with a session, and a walk over the files of a folder.
#![allow(dead_code)]

use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;

use laniakea_service::{AutoLock, Options, start};
use serde_json::Value;

pub struct Reply {
    pub status: u16,
    pub cookie: Option<String>,
    pub body: Value,
}

/// One HTTP/1.1 request on a fresh connection, as the desktop window would send it.
pub fn call(addr: SocketAddr, method: &str, path: &str, cookie: Option<&str>, body: Option<&Value>) -> Reply {
    let payload = body.map(|b| b.to_string()).unwrap_or_default();
    let mut head = format!("{method} {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n");
    if let Some(cookie) = cookie {
        head += &format!("Cookie: {cookie}\r\n");
    }
    if body.is_some() {
        head += &format!("Origin: http://{addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n", payload.len());
    }
    let mut stream = TcpStream::connect(addr).unwrap();
    stream.write_all(format!("{head}\r\n{payload}").as_bytes()).unwrap();
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).unwrap();
    let text = String::from_utf8_lossy(&raw).into_owned();
    let (headers, body) = text.split_once("\r\n\r\n").unwrap();
    let status = headers.split_whitespace().nth(1).unwrap().parse().unwrap();
    let cookie = headers
        .lines()
        .find_map(|l| l.strip_prefix("set-cookie: ").or_else(|| l.strip_prefix("Set-Cookie: ")))
        .and_then(|c| c.split(';').next())
        .map(str::to_owned);
    Reply { status, cookie, body: serde_json::from_str(body.trim()).unwrap_or(Value::Null) }
}

/// Starts a service on its own runtime and opens a session the way the desktop window does.
pub fn open(config_dir: &Path, default_library: &Path) -> (tokio::runtime::Runtime, SocketAddr, String) {
    let (runtime, addr, cookie, _) = open_with_lock(config_dir, default_library);
    (runtime, addr, cookie)
}

/// The same, with what the desktop app tells when the computer is left.
pub fn open_with_lock(config_dir: &Path, default_library: &Path) -> (tokio::runtime::Runtime, SocketAddr, String, AutoLock) {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let running = runtime.block_on(start(Options { config_dir: config_dir.to_owned(), default_library: default_library.to_owned(), portable: false })).unwrap();
    let token = running.launch_url.split("token=").nth(1).unwrap().to_owned();
    let reply = call(running.addr, "GET", &format!("/launch?token={token}"), None, None);
    (runtime, running.addr, reply.cookie.expect("a session cookie"), running.auto_lock)
}

pub fn files_under(path: &Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in fs::read_dir(path).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() { files_under(&path, out) } else { out.push(path) }
    }
}

/// A request whose answer is not JSON: the raw status line and headers, and the body bytes.
pub fn fetch(addr: SocketAddr, path: &str, cookie: &str, extra: &str) -> (u16, String, Vec<u8>) {
    let head = format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\nCookie: {cookie}\r\n{extra}\r\n");
    let mut stream = TcpStream::connect(addr).unwrap();
    stream.write_all(head.as_bytes()).unwrap();
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).unwrap();
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    let headers = String::from_utf8_lossy(&raw[..split]).to_lowercase();
    let status = headers.split_whitespace().nth(1).unwrap().parse().unwrap();
    (status, headers, raw[split + 4..].to_vec())
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for byte in data {
        crc ^= *byte as u32;
        for _ in 0..8 {
            crc = if crc & 1 == 1 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for byte in data {
        a = (a + *byte as u32) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend((data.len() as u32).to_be_bytes());
    let mut body = kind.to_vec();
    body.extend(data);
    out.extend(&body);
    out.extend(crc32(&body).to_be_bytes());
}

/// A real RGBA PNG of `width` by `height` filled with noise from `seed`, so it does not compress (a photo's weight).
pub fn png_noise(width: u32, height: u32, seed: u32) -> Vec<u8> {
    let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut header = Vec::new();
    header.extend(width.to_be_bytes());
    header.extend(height.to_be_bytes());
    header.extend([8, 6, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &header);
    let mut state = seed.wrapping_mul(2_654_435_761).wrapping_add(1);
    let mut raw = Vec::new();
    for _ in 0..height {
        // Filter type 0 (none) opens every row.
        raw.extend([0u8]);
        for _ in 0..width * 4 {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            raw.push((state >> 24) as u8);
        }
    }
    // Stored deflate blocks of at most 65535 bytes.
    let mut zlib = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = raw.chunks(65535).collect();
    for (n, block) in blocks.iter().enumerate() {
        zlib.push(u8::from(n + 1 == blocks.len()));
        zlib.extend((block.len() as u16).to_le_bytes());
        zlib.extend((!(block.len() as u16)).to_le_bytes());
        zlib.extend(*block);
    }
    zlib.extend(adler32(&raw).to_be_bytes());
    chunk(&mut out, b"IDAT", &zlib);
    chunk(&mut out, b"IEND", &[]);
    out
}
