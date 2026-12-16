//! Downloads, for the kits and for the upscaling models: a server that does not answer, or a
//! download that stops moving, is given up on, so that nothing waits for ever.

use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;

/// The largest file accepted from the network.
const MAX_DOWNLOAD: u64 = 1 << 30;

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
pub fn download(url: &str, to: &Path) -> Result<(), String> {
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
                Some(t) => eprintln!("  {:.0} of {:.0} MB", done as f64 / 1e6, t as f64 / 1e6),
                None => eprintln!("  {:.0} MB", done as f64 / 1e6),
            }
        }
    }
    file.sync_all().map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::path::PathBuf;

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
        std::env::temp_dir().join(format!("sb4-net-{name}-{}.part", std::process::id()))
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
