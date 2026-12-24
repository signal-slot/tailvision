//! Runs deploy/fetch-recording.sh with /bin/sh against stand-in `curl`,
//! `ffprobe` and `ffmpeg` found through PATH in a temporary directory.

#[path = "support/paths.rs"]
mod paths;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output};

// Understands -D FILE, -o FILE, -f, -K - and the URL. $T/status selects the
// HTTP status (default 200); the stdin config is logged to $T/curl-config.
const CURL: &str = r#"#!/bin/sh
hdr=; out=; fail=; cfg=; url=
while [ $# -gt 0 ]; do
    case "$1" in
        -D) hdr=$2; shift ;;
        -o) out=$2; shift ;;
        -K) cfg=$2; shift ;;
        -f) fail=1 ;;
        -*) ;;
        *) url=$1 ;;
    esac
    shift
done
[ "$cfg" = - ] && cat > "$T/curl-config"
echo "$url" > "$T/curl-url"
st=$(cat "$T/status" 2>/dev/null || echo 200)
printf 'HTTP/1.1 %s X\r\nX-Tailvision-Fps: 60\r\nContent-Type: video/mp4\r\nx-tailvision-drops: 0\r\n\r\n' "$st" > "$hdr"
if [ "$fail" = 1 ] && [ "$st" -ge 400 ]; then
    echo "curl: (22) The requested URL returned error: $st" >&2
    exit 22
fi
printf 'fakevideo' > "$out"
"#;

const FFPROBE: &str = r#"#!/bin/sh
echo codec_name=h264
echo width=640
echo height=480
echo "avg_frame_rate=$(cat "$T/avg" 2>/dev/null || echo 60/1)"
echo r_frame_rate=60/1
echo nb_frames=600
echo duration=10.000000
"#;

const FFMPEG: &str = r#"#!/bin/sh
if [ -f "$T/decode-error" ]; then
    echo "[h264 @ 0x1] error while decoding MB 3 4" >&2
    echo "[h264 @ 0x1] second error" >&2
    exit 0
fi
exit 0
"#;

struct Rig {
    dir: PathBuf,
}

impl Rig {
    fn new(name: &str) -> Rig {
        let dir = std::env::temp_dir().join(format!("fetch_rec_{}_{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("bin")).unwrap();
        for (n, b) in [("curl", CURL), ("ffprobe", FFPROBE), ("ffmpeg", FFMPEG)] {
            let p = dir.join("bin").join(n);
            fs::write(&p, b).unwrap();
            fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
        }
        Rig { dir }
    }

    fn run(&self, args: &[&str]) -> Output {
        let script = paths::repo("deploy/fetch-recording.sh");
        let path = format!("{}:/usr/bin:/bin", self.dir.join("bin").display());
        Command::new("/bin/sh")
            .arg(script)
            .args(args)
            .env("PATH", path)
            .env("T", &self.dir)
            .env("TMPDIR", &self.dir)
            .current_dir(&self.dir)
            .output()
            .unwrap()
    }

    fn set(&self, file: &str, body: &str) {
        fs::write(self.dir.join(file), body).unwrap();
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

#[test]
fn good_file() {
    let r = Rig::new("good");
    let o = r.run(&[
        "--url",
        "http://h/record.mp4?seconds=10",
        "--key",
        "sekrit",
        "-o",
        "x.mp4",
    ]);
    let s = stdout(&o);
    assert!(
        o.status.success(),
        "{s}{}",
        String::from_utf8_lossy(&o.stderr)
    );
    for l in [
        "codec=h264",
        "width=640",
        "height=480",
        "avg_frame_rate=60/1",
        "r_frame_rate=60/1",
        "nb_frames=600",
        "duration=10.000000",
        "PASS decode",
        "X-Tailvision-Fps: 60",
        "x-tailvision-drops: 0",
    ] {
        assert!(s.lines().any(|x| x == l), "missing {l:?} in:\n{s}");
    }
    assert!(!s.contains("WARN"), "{s}");
    assert_eq!(fs::read(r.dir.join("x.mp4")).unwrap(), b"fakevideo");
    let cfg = fs::read_to_string(r.dir.join("curl-config")).unwrap();
    assert!(cfg.contains("Authorization: Bearer sekrit"), "{cfg}");
}

#[test]
fn default_name_and_no_key() {
    let r = Rig::new("name");
    let o = r.run(&["--url", "http://h/recordings/a1.mp4"]);
    assert!(o.status.success());
    assert!(r.dir.join("a1.mp4").exists());
    assert!(!r.dir.join("curl-config").exists());
}

#[test]
fn frame_rate_mismatch_warns() {
    let r = Rig::new("vfr");
    r.set("avg", "5900/100");
    let o = r.run(&["--url", "http://h/record.mp4", "-o", "x.mp4"]);
    let s = stdout(&o);
    assert!(o.status.success());
    assert!(s.contains("WARN") && s.contains("dropped frames"), "{s}");
}

#[test]
fn decode_error() {
    let r = Rig::new("dec");
    r.set("decode-error", "");
    let o = r.run(&["--url", "http://h/record.mp4", "-o", "x.mp4"]);
    let s = stdout(&o);
    assert_eq!(o.status.code(), Some(1), "{s}");
    assert!(
        s.contains("FAIL decode: [h264 @ 0x1] error while decoding MB 3 4"),
        "{s}"
    );
    assert!(!s.contains("second error") && !s.contains("PASS"), "{s}");
}

#[test]
fn http_401() {
    let r = Rig::new("401");
    r.set("status", "401");
    let o = r.run(&["--url", "http://h/record.mp4", "-o", "x.mp4"]);
    assert_eq!(o.status.code(), Some(1));
    let e = String::from_utf8_lossy(&o.stderr);
    assert!(e.contains("401") && e.contains("FAIL download"), "{e}");
    assert!(!r.dir.join("x.mp4").exists());
    assert!(!stdout(&o).contains("PASS"));
}

#[test]
fn usage_error() {
    let r = Rig::new("usage");
    assert_eq!(r.run(&[]).status.code(), Some(2));
}
