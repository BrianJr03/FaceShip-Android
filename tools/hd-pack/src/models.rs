//! The upscaling models the pack can be built with, where they are published, and the SHA-256 of
//! the exact file this tool was checked against. A file is downloaded once, verified, and kept
//! in the models folder; one that does not match is never used.

use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub struct Model {
    /// Name used on the command line and stamped into the pack.
    pub id: &'static str,
    pub file: &'static str,
    pub url: &'static str,
    pub sha256: &'static str,
    pub about: &'static str,
}

pub const MODELS: &[Model] = &[
    Model {
        id: "pbrify-v4",
        file: "4x-PBRify_UpscalerV4.safetensors",
        url: "https://github.com/Kim2091/Kim2091-Models/releases/download/4x-PBRify_UpscalerV4/4x-PBRify_UpscalerV4.safetensors",
        sha256: "a00fa50116895a9b766aeb012edad0a14d66f3afda65539efc0f6fc28c991ba2",
        about: "4x-PBRify_UpscalerV4 by Kim2091 (DAT2, CC0) — sharp, adds material detail",
    },
    Model {
        id: "hdcube3",
        file: "4xHDcube3_500k.pth",
        url: "https://github.com/Venomalia/HDcube/releases/download/3.0/4xHDcube3_500k.pth",
        sha256: "fdffd8999df0f99d581888f78acb29e1c32f72f791691a29fcaa421319acc131",
        about: "4xHDcube3 by Venomalia (ESRGAN, trained on GameCube/Wii textures) — faithful",
    },
    Model {
        id: "hdcube4-compact",
        file: "4xHDCube4Compact.pth",
        url: "https://raw.githubusercontent.com/Venomalia/HDcube/main/v4Compact/4xHDCube4Compact.pth",
        sha256: "f841188a346581b0e851f6306b69d50da0f5ac668498bb46a32c7c1c03589e58",
        about: "4xHDCube4Compact by Venomalia (Real-ESRGAN Compact) — fast, soft",
    },
    Model {
        id: "hdcube-digital-compact",
        file: "4xHDcubeDigitalCompact.pth",
        url: "https://raw.githubusercontent.com/Venomalia/HDcube/main/v4DigitalCompact/4xHDcubeDigitalCompact.pth",
        sha256: "90f5120d084e37d761ba00bd0d861c20efc586d6d7857f3f0dc46fbbda33e3e2",
        about: "4xHDcubeDigitalCompact by Venomalia (DAT) — for PNG/JPG sources",
    },
    Model {
        id: "hdcube-digital-a",
        file: "4xHDcubeDigital-A.pth",
        url: "https://raw.githubusercontent.com/Venomalia/HDcube/main/v4Digital/4xHDcubeDigital-A.pth",
        sha256: "f3a0279812ffca9995bbce77a994231dc0144963e59b1e324b84f569e246142e",
        about: "4xHDcubeDigital-A by Venomalia (ESRGAN) — for PNG/JPG sources",
    },
    Model {
        id: "hdcube-alpha",
        file: "4xHDcube-Alpha.pth",
        url: "https://raw.githubusercontent.com/Venomalia/HDcube/main/Alpha/4xHDcube-Alpha.pth",
        sha256: "1781430c1613a037aed1f4eb7493118bff030e0fd5a2bbff641d9bf23f990d88",
        about: "4xHDcube-Alpha by Venomalia (Real-ESRGAN Compact, for GameCube/Wii alpha channels) — smooth cut-out edges",
    },
];

/// The model `sb4 build` uses for the colour of material surfaces unless told otherwise.
pub const DEFAULT: &str = "pbrify-v4";

/// The faithful model for the colour of drawn art unless told otherwise (see `upscale`).
pub const DEFAULT_DRAWN: &str = "hdcube3";

/// The model used for transparency and font glyph sheets unless told otherwise.
pub const DEFAULT_ALPHA: &str = "hdcube-alpha";

/// A second faithful model, whose agreement finer detail needs as well unless told otherwise.
pub const DEFAULT_AGREEING: &str = "hdcube-digital-a";

/// The models a pack is built with.
pub struct Set {
    pub surface: &'static Model,
    pub drawn: &'static Model,
    pub alpha: &'static Model,
    pub agreeing: &'static Model,
}

impl Set {
    /// How the pack's manifest names them.
    pub fn label(&self) -> String {
        format!("{}+{}+{}+{}", self.surface.id, self.drawn.id, self.alpha.id, self.agreeing.id)
    }
}

/// Largest model file accepted from the network.
const MAX_DOWNLOAD: u64 = 1 << 30;

pub fn find(id: &str) -> Option<&'static Model> {
    MODELS.iter().find(|m| m.id == id)
}

fn sha256_of(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// The model's file in `dir`, downloading it first when it is missing or does not match.
pub fn ensure(model: &Model, dir: &Path) -> Result<PathBuf, String> {
    let path = dir.join(model.file);
    if path.is_file() {
        if sha256_of(&path).map_err(|e| format!("{}: {e}", path.display()))? == model.sha256 {
            return Ok(path);
        }
        eprintln!("[hd-pack] {} does not match its checksum; downloading it again", path.display());
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    eprintln!("[hd-pack] downloading {} from {}", model.file, model.url);
    let part = dir.join(format!("{}.part", model.file));
    let result = download(model.url, &part).and_then(|()| {
        let got = sha256_of(&part).map_err(|e| e.to_string())?;
        if got == model.sha256 {
            Ok(())
        } else {
            Err(format!("the downloaded {} has SHA-256 {got}, expected {}; it was not used", model.file, model.sha256))
        }
    });
    if let Err(e) = result {
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    std::fs::rename(&part, &path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

/// How long a download may wait: ureq has no limits unless given, and a connection that stalls
/// would hold the build (and the launcher's update) for ever.
struct Limits {
    /// To reach the server.
    connect: Duration,
    /// For the server to answer once asked.
    response: Duration,
    /// Without a single byte arriving while the file comes in: a slow download that keeps moving
    /// goes on however long it takes (ureq's own limit for the body is on its total time).
    stall: Duration,
}

const LIMITS: Limits = Limits { connect: Duration::from_secs(20), response: Duration::from_secs(60), stall: Duration::from_secs(60) };

/// Downloads `url` to `to`, giving up on a server that does not answer or a download that stops
/// moving.
pub(crate) fn download(url: &str, to: &Path) -> Result<(), String> {
    download_within(url, to, &LIMITS)
}

fn download_within(url: &str, to: &Path, limits: &Limits) -> Result<(), String> {
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_connect(Some(limits.connect)).timeout_recv_response(Some(limits.response)).build().into();
    let response = agent.get(url).call().map_err(|e| match e {
        ureq::Error::Timeout(_) => format!("{url}: the server did not answer in time ({e}); check the connection and try again"),
        e => format!("{url}: {e}"),
    })?;
    let total = response.headers().get("content-length").and_then(|v| v.to_str().ok()?.parse::<u64>().ok());
    let mut reader = response.into_body().into_with_config().limit(MAX_DOWNLOAD).reader();
    let mut file = std::fs::File::create(to).map_err(|e| format!("{}: {e}", to.display()))?;
    // The body is read on a thread of its own, so that a read that never returns can be given up
    // on (the thread ends with the program).
    let (sender, chunks) = std::sync::mpsc::sync_channel::<Result<Vec<u8>, String>>(4);
    std::thread::spawn(move || {
        loop {
            let mut buf = vec![0u8; 1 << 20];
            match reader.read(&mut buf) {
                Ok(0) => return,
                Ok(n) => {
                    buf.truncate(n);
                    if sender.send(Ok(buf)).is_err() {
                        return;
                    }
                }
                Err(e) => {
                    let _ = sender.send(Err(e.to_string()));
                    return;
                }
            }
        }
    });
    let (mut done, mut shown) = (0u64, 0u64);
    loop {
        let buf = match chunks.recv_timeout(limits.stall) {
            Ok(chunk) => chunk.map_err(|e| format!("{url}: {e}"))?,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                return Err(format!(
                    "{url}: the download stopped: nothing arrived for {:?}, after {:.0} MB; check the connection and try again",
                    limits.stall,
                    done as f64 / 1e6
                ));
            }
        };
        let n = buf.len();
        file.write_all(&buf).map_err(|e| format!("{}: {e}", to.display()))?;
        done += n as u64;
        if done - shown >= 16 << 20 {
            shown = done;
            match total {
                Some(t) => eprintln!("[hd-pack]   {:.0} of {:.0} MB", done as f64 / 1e6, t as f64 / 1e6),
                None => eprintln!("[hd-pack]   {:.0} MB", done as f64 / 1e6),
            }
        }
    }
    file.sync_all().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn limits(stall_ms: u64) -> Limits {
        Limits { connect: Duration::from_millis(500), response: Duration::from_millis(400), stall: Duration::from_millis(stall_ms) }
    }

    /// A server on this machine that takes one connection and runs `serve` on it.
    fn serve_once(serve: impl FnOnce(std::net::TcpStream) + Send + 'static) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/model", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            // (Read what is asked, so that closing the socket later does not reset it.)
            let mut request = [0u8; 1024];
            let _ = stream.read(&mut request);
            serve(stream);
        });
        url
    }

    fn part(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("sb4-hd-pack-{name}-{}.part", std::process::id()))
    }

    #[test]
    fn a_server_that_says_nothing_is_given_up_on() {
        let url = serve_once(|_stream| std::thread::sleep(Duration::from_secs(3)));
        let started = std::time::Instant::now();
        let error = download_within(&url, &part("silent"), &limits(400)).unwrap_err();
        assert!(started.elapsed() < Duration::from_secs(2) && error.contains("did not answer in time"), "{error}");
        let _ = std::fs::remove_file(part("silent"));
    }

    #[test]
    fn a_download_that_stops_half_way_is_given_up_on() {
        let url = serve_once(|mut stream| {
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\nabc");
            std::thread::sleep(Duration::from_secs(3));
        });
        let error = download_within(&url, &part("stalled"), &limits(400)).unwrap_err();
        assert!(error.contains("the download stopped: nothing arrived for 400ms, after 0 MB") && error.contains("check the connection"), "{error}");
        let _ = std::fs::remove_file(part("stalled"));
    }

    #[test]
    fn a_slow_download_that_keeps_moving_is_not_cut_off() {
        // Twelve bytes, one every 150 ms: 1.8 s in all, with a stall limit of 400 ms.
        let url = serve_once(|mut stream| {
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 12\r\n\r\n");
            for _ in 0..12 {
                let _ = stream.write_all(b"x");
                let _ = stream.flush();
                std::thread::sleep(Duration::from_millis(150));
            }
        });
        let to = part("slow");
        download_within(&url, &to, &limits(400)).unwrap();
        assert_eq!(std::fs::read(&to).unwrap(), b"xxxxxxxxxxxx");
        let _ = std::fs::remove_file(&to);
    }
}
