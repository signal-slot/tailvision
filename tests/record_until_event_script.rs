//! Runs deploy/record-until-event.sh against a tiny HTTP stand-in on a local
//! port. Needs `curl` on PATH, like the script.

#[path = "support/paths.rs"]
mod paths;

use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::{Arc, Mutex};
use std::thread;

/// Serves /record.mp4: try N answers with events[N-1] (last one repeats).
/// Returns the base URL and the log of request lines + Authorization headers.
fn server(events: Vec<u32>, key: &'static str) -> (String, Arc<Mutex<Vec<String>>>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    let log = Arc::new(Mutex::new(Vec::new()));
    let log2 = log.clone();
    thread::spawn(move || {
        for (n, s) in l.incoming().enumerate() {
            let mut s = s.unwrap();
            let mut buf = Vec::new();
            let mut b = [0u8; 512];
            while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
                let k = s.read(&mut b).unwrap();
                if k == 0 {
                    break;
                }
                buf.extend_from_slice(&b[..k]);
            }
            let req = String::from_utf8_lossy(&buf).into_owned();
            let line = req.lines().next().unwrap_or("").to_string();
            let authed = req.contains(&format!("Bearer {key}"));
            log2.lock().unwrap().push(format!("{line} auth={authed}"));
            let ev = events[n.min(events.len() - 1)];
            let body = b"fakemp4";
            let resp = if authed {
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: video/mp4\r\nX-Tailvision-Glitch-Events: {ev}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                )
            } else {
                "HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into()
            };
            let _ = s.write_all(resp.as_bytes());
            if authed {
                let _ = s.write_all(body);
            }
        }
    });
    (url, log)
}

fn run(dir: &Path, args: &[&str]) -> Output {
    let script = paths::repo("deploy/record-until-event.sh");
    Command::new("/bin/sh")
        .arg(script)
        .args(args)
        .env("RECORD_UNTIL_EVENT_RETRY_SLEEP", "0")
        .current_dir(dir)
        .output()
        .unwrap()
}

/// Removes its path (a directory tree or a file) when dropped, so a test that
/// panics early does not leave it in the temp dir.
struct Tmp(PathBuf);

impl std::ops::Deref for Tmp {
    type Target = PathBuf;
    fn deref(&self) -> &PathBuf {
        &self.0
    }
}

impl AsRef<std::path::Path> for Tmp {
    fn as_ref(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = if self.0.is_dir() {
            std::fs::remove_dir_all(&self.0)
        } else {
            std::fs::remove_file(&self.0)
        };
    }
}

fn tmp(name: &str) -> Tmp {
    let d = std::env::temp_dir().join(format!("rue_{}_{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    Tmp(d)
}

fn out(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn last(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout)
        .lines()
        .last()
        .unwrap_or("")
        .to_string()
}

#[test]
fn events_on_try_three() {
    let d = tmp("three");
    let (url, log) = server(vec![0, 0, 2], "k1");
    let o = run(
        &d,
        &[
            "--url",
            &url,
            "--key",
            "k1",
            "--seconds",
            "3",
            "--region",
            "10,20,300,200",
            "--max-tries",
            "10",
            "--out",
            "o",
        ],
    );
    assert_eq!(o.status.code(), Some(0), "{}", out(&o));
    assert_eq!(
        last(&o),
        "RESULT events=2 tries=3 file=o/try-3.mp4",
        "{}",
        out(&o)
    );
    assert_eq!(fs::read(d.join("o/try-3.mp4")).unwrap(), b"fakemp4");
    assert!(!d.join("o/try-1.mp4").exists(), "event-less mp4 kept");
    let h = fs::read_to_string(d.join("o/try-3.headers")).unwrap();
    assert!(h.to_lowercase().contains("x-tailvision-glitch-events: 2"));
    assert!(d.join("o/try-1.headers").exists());
    let log = log.lock().unwrap();
    assert_eq!(log.len(), 3, "{log:?}");
    assert!(
        log[0].contains("/record.mp4?seconds=3&region=10,20,300,200")
            && log[0].ends_with("auth=true"),
        "{log:?}"
    );
}

#[test]
fn never_events_until_max_tries() {
    let d = tmp("none");
    let (url, log) = server(vec![0], "k");
    let o = run(
        &d,
        &[
            "--url",
            &url,
            "--key",
            "k",
            "--max-tries",
            "3",
            "--keep-all",
        ],
    );
    assert_eq!(o.status.code(), Some(1), "{}", out(&o));
    assert_eq!(last(&o), "RESULT none tries=3");
    assert_eq!(log.lock().unwrap().len(), 3);
    let verdicts = String::from_utf8_lossy(&o.stdout)
        .lines()
        .filter(|l| l.starts_with("try "))
        .count();
    assert_eq!(verdicts, 3);
    assert!(d.join("record-until-event/try-2.mp4").exists());
}

#[test]
fn auth_failure_stops_at_once() {
    let d = tmp("auth");
    let (url, log) = server(vec![5], "right");
    let o = run(&d, &["--url", &url, "--key", "wrong", "--max-tries", "5"]);
    assert_eq!(o.status.code(), Some(2), "{}", out(&o));
    assert_eq!(last(&o), "RESULT error tries=1 reason=auth-failed");
    assert_eq!(log.lock().unwrap().len(), 1);
}

#[test]
fn server_down() {
    let d = tmp("down");
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    drop(l);
    let o = run(&d, &["--url", &url, "--key", "k", "--max-tries", "10"]);
    assert_eq!(o.status.code(), Some(2), "{}", out(&o));
    assert_eq!(last(&o), "RESULT error tries=3 reason=server-unreachable");
}

#[test]
fn needs_a_limit_and_a_key() {
    let d = tmp("args");
    let o = run(&d, &["--url", "http://x", "--key", "k", "--max-tries", "0"]);
    assert_eq!(o.status.code(), Some(2));
    let o = run(&d, &["--url", "http://x"]);
    assert_eq!(o.status.code(), Some(2));
}
