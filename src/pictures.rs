//! Avatar pictures from VRChat's servers, at the addresses VRCX remembers. Kept once downloaded.
//!
//! VRChat's rules for apps that fetch from it: one request at a time, spaced out, nothing for a
//! while after trouble, and say who is asking.
//! https://hello.vrchat.com/creator-guidelines ("API Usage")

use crate::store;
use base64::{Engine, engine::general_purpose::STANDARD};
use reqwest::{ClientBuilder, StatusCode, Url, header::RETRY_AFTER, redirect::Policy};
use std::{
    collections::HashMap,
    fs,
    path::Path,
    sync::{
        LazyLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

/// VRChat asks apps to say how to reach whoever makes them.
const USER_AGENT: &str = concat!(
    "V2OSC/",
    env!("CARGO_PKG_VERSION"),
    " (contact: Discord projectvr)"
);
const MAX_BYTES: usize = 5_000_000;
const GAP: Duration = Duration::from_secs(1);
const LONGEST_QUIET: u64 = 6 * 3600;
/// How long an address without a picture is left alone.
const GONE_FOR: Duration = Duration::from_secs(7 * 24 * 3600);
/// How long an avatar is left alone after a miss, also when others may be asked for sooner and
/// whatever the page does. Being held back isn't a miss, as nothing was sent.
const MISSED_FOR: Duration = Duration::from_secs(600);

fn ours(u: &Url) -> bool {
    u.scheme() == "https" && u.host_str().is_some_and(|h| h.ends_with(".vrchat.cloud"))
}

/// When the next request may go out. Times count from any fixed moment, and are passed in.
struct Pacer {
    gap: Duration,
    ready_at: Duration,
    quiet_until: Duration,
    failures: u32,
}
impl Pacer {
    fn new(gap: Duration) -> Self {
        Self {
            gap,
            ready_at: Duration::ZERO,
            quiet_until: Duration::ZERO,
            failures: 0,
        }
    }
    /// How long to wait before a request, or None when it is not to be sent at all for now.
    fn wait(&self, now: Duration) -> Option<Duration> {
        (now >= self.quiet_until).then(|| self.ready_at.saturating_sub(now))
    }
    fn sending(&mut self, now: Duration) {
        self.ready_at = now + self.gap;
    }
    fn worked(&mut self) {
        self.failures = 0;
    }
    /// Goes quiet, for twice as long each time it keeps happening.
    fn failed(&mut self, now: Duration, failure: &Failure) {
        // Told to stop, or just a hiccup.
        let first = match failure.status {
            Some(401 | 403 | 429) => 600,
            _ => 60,
        };
        let pause = first << self.failures.min(10);
        self.failures = self.failures.saturating_add(1);
        let asked = failure.retry_after.as_deref().unwrap_or_default();
        let asked = if !asked.is_empty() && asked.bytes().all(|b| b.is_ascii_digit()) {
            asked.parse().unwrap_or(u64::MAX) // too many digits to count is still a long time
        } else {
            0
        };
        self.quiet_until = now + Duration::from_secs(pause.max(asked).min(LONGEST_QUIET));
    }
}

/// The server's refusal, or nothing known when there was no whole answer.
#[derive(Default)]
struct Failure {
    status: Option<u16>,
    retry_after: Option<String>,
}
impl From<reqwest::Error> for Failure {
    fn from(_: reqwest::Error) -> Self {
        Self::default()
    }
}

/// Follows redirects only to where `may_ask` allows, and never sends a request again by itself.
fn client(may_ask: fn(&Url) -> bool) -> ClientBuilder {
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(10))
        .retry(reqwest::retry::never())
        .redirect(Policy::custom(move |a| {
            if may_ask(a.url()) && a.previous().len() < 4 {
                a.follow()
            } else {
                a.stop()
            }
        }))
}
/// The picture, or None when the server is fine but has no usable picture there.
async fn fetch(client: ClientBuilder, url: Url) -> Result<Option<Vec<u8>>, Failure> {
    let mut res = client.build()?.get(url).send().await?;
    let status = res.status();
    if matches!(status, StatusCode::NOT_FOUND | StatusCode::GONE) {
        return Ok(None);
    }
    if !status.is_success() {
        let retry_after = res.headers().get(RETRY_AFTER);
        return Err(Failure {
            status: Some(status.as_u16()),
            retry_after: retry_after.and_then(|v| Some(v.to_str().ok()?.trim().into())),
        });
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = res.chunk().await? {
        if bytes.len() + chunk.len() > MAX_BYTES {
            return Ok(None);
        }
        bytes.extend_from_slice(&chunk);
    }
    let picture = bytes.starts_with(b"\x89PNG") || bytes.starts_with(&[255, 216]);
    Ok(picture.then_some(bytes))
}

struct Turn {
    pacer: Pacer,
    /// By avatar, when a request last brought no picture.
    missed: HashMap<String, Duration>,
}
/// Everyone who wants a picture waits here for their turn.
struct Queue {
    /// Held during a request, so there is only one at a time.
    turn: tokio::sync::Mutex<Turn>,
    closing: AtomicBool,
    clock: Box<dyn Fn() -> Duration + Send + Sync>,
    may_ask: fn(&Url) -> bool,
    client: fn() -> ClientBuilder,
}
static QUEUE: LazyLock<Queue> = LazyLock::new(|| {
    let start = Instant::now();
    Queue {
        turn: tokio::sync::Mutex::new(Turn {
            pacer: Pacer::new(GAP),
            missed: HashMap::new(),
        }),
        closing: AtomicBool::new(false),
        clock: Box::new(move || start.elapsed()),
        may_ask: ours,
        client: || client(ours),
    }
});

impl Queue {
    async fn picture(
        &self,
        folder: &Path,
        id: &str,
        url: &str,
        allowed: impl Fn() -> bool,
    ) -> Option<Vec<u8>> {
        let file = folder.join(format!("{id}.img"));
        if let Ok(bytes) = fs::read(&file) {
            return Some(bytes);
        }
        let address = Url::parse(url).ok().filter(self.may_ask)?;
        let mut turn = self.turn.lock().await;
        let Turn { pacer, missed } = &mut *turn;
        // Someone ahead in the queue may have wanted the same one.
        if let Ok(bytes) = fs::read(&file) {
            return allowed().then_some(bytes);
        }
        let gone = folder.join(format!("{id}.gone"));
        let now = (self.clock)();
        let recently = |at: &Duration| now.saturating_sub(*at) < MISSED_FOR;
        if known_gone(&gone, url) || missed.get(id).is_some_and(recently) {
            return None;
        }
        tokio::time::sleep(pacer.wait(now)?).await;
        if self.closing.load(Ordering::Relaxed) || !allowed() {
            return None;
        }
        pacer.sending((self.clock)());
        let answer = fetch((self.client)(), address).await;
        let now = (self.clock)();
        let bytes = match answer {
            Ok(bytes) => {
                pacer.worked();
                bytes
            }
            Err(failure) => {
                pacer.failed(now, &failure);
                missed.insert(id.into(), now);
                return None;
            }
        };
        let kept = match &bytes {
            Some(_) if !allowed() => return None,
            Some(bytes) => store::replace(&file, bytes),
            // Remembered, rather than asking every time.
            None => store::replace(&gone, url.as_bytes()),
        };
        if bytes.is_none() || kept.is_err() {
            missed.insert(id.into(), now);
            return None;
        }
        bytes
    }
}
/// Whether this same address had no picture less than a week ago.
fn known_gone(file: &Path, url: &str) -> bool {
    let written = file.metadata().and_then(|m| m.modified());
    // A time in the future, after the PC's clock was put back, counts as just now.
    written.is_ok_and(|at| at.elapsed().unwrap_or_default() < GONE_FOR)
        && fs::read(file).is_ok_and(|known| known == url.as_bytes())
}

/// None when there is no picture, or it can't be asked for now. Asking for it again is fine at
/// any time, as that only leads to a request when one is due.
/// `allowed` is asked again after each wait, as it can be switched off meanwhile.
pub async fn picture(id: String, url: String, allowed: impl Fn() -> bool) -> Option<String> {
    let name = id.strip_prefix("avtr_")?;
    if !name.chars().all(|c| c.is_ascii_hexdigit() || c == '-') || !allowed() {
        return None;
    }
    let folder = store::folder().ok()?;
    let bytes = QUEUE.picture(&folder, &id, &url, allowed).await?;
    let kind = if bytes.starts_with(b"\x89PNG") {
        "png"
    } else {
        "jpeg"
    };
    Some(format!(
        "data:image/{kind};base64,{}",
        STANDARD.encode(bytes)
    ))
}
/// Nothing that is still queued is asked for after this.
pub fn close() {
    QUEUE.closing.store(true, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::osc::lock;
    use std::{
        io::Read,
        net::TcpListener,
        sync::{Arc, Mutex, atomic::AtomicUsize},
        thread,
        time::SystemTime,
    };
    use tiny_http::{Header, Response, Server};

    const PNG: &[u8] = b"\x89PNG picture";

    fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }
    fn local(u: &Url) -> bool {
        u.host_str() == Some("127.0.0.1")
    }

    struct Answer {
        status: u16,
        header: Option<(&'static str, String)>,
        body: Vec<u8>,
        takes: Duration,
    }
    #[derive(Default)]
    struct Seen {
        agents: Vec<String>,
        times: Vec<Instant>,
    }
    /// Stands in for VRChat, on this PC, with a queue that may only ask there.
    struct Site {
        queue: Queue,
        now: Arc<Mutex<Duration>>,
        answer: Arc<Mutex<Answer>>,
        seen: Arc<Mutex<Seen>>,
        most_at_once: Arc<AtomicUsize>,
        folder: tempfile::TempDir,
        url: String,
    }
    impl Site {
        fn new() -> Self {
            let server = Server::http("127.0.0.1:0").unwrap();
            let url = format!("http://{}/file_x/1/256", server.server_addr());
            let mut site = Self::at(url);
            let (answer, seen) = (site.answer.clone(), site.seen.clone());
            let most = Arc::new(AtomicUsize::new(0));
            site.most_at_once = most.clone();
            let at_once = Arc::new(AtomicUsize::new(0));
            thread::spawn(move || {
                for request in server.incoming_requests() {
                    let agent = request
                        .headers()
                        .iter()
                        .find(|h| h.field.equiv("User-Agent"));
                    let agent = agent.map(|h| h.value.to_string()).unwrap_or_default();
                    let mut seen = lock(&seen);
                    seen.agents.push(agent);
                    seen.times.push(Instant::now());
                    drop(seen);
                    most.fetch_max(at_once.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                    let (answer, at_once) = (answer.clone(), at_once.clone());
                    thread::spawn(move || {
                        let answer = lock(&answer);
                        let mut reply = Response::from_data(answer.body.clone())
                            .with_status_code(answer.status);
                        if let Some((name, value)) = &answer.header {
                            reply.add_header(Header::from_bytes(*name, value.as_bytes()).unwrap());
                        }
                        let takes = answer.takes;
                        drop(answer);
                        thread::sleep(takes);
                        at_once.fetch_sub(1, Ordering::SeqCst);
                        let _ = request.respond(reply);
                    });
                }
            });
            site
        }
        fn at(url: String) -> Self {
            let now = Arc::new(Mutex::new(secs(1000)));
            let clock = now.clone();
            let turn = Turn {
                pacer: Pacer::new(GAP),
                missed: HashMap::new(),
            };
            Self {
                queue: Queue {
                    turn: tokio::sync::Mutex::new(turn),
                    closing: AtomicBool::new(false),
                    clock: Box::new(move || *lock(&clock)),
                    may_ask: local,
                    // A proxy would take these requests off this PC.
                    client: || client(local).no_proxy(),
                },
                now,
                answer: Arc::new(Mutex::new(Answer {
                    status: 200,
                    header: None,
                    body: PNG.into(),
                    takes: Duration::ZERO,
                })),
                seen: Arc::default(),
                most_at_once: Arc::default(),
                folder: tempfile::tempdir().unwrap(),
                url,
            }
        }
        fn answers(&self, status: u16, body: &[u8]) {
            let mut answer = lock(&self.answer);
            (answer.status, answer.body, answer.header) = (status, body.into(), None);
        }
        fn answers_with(&self, status: u16, name: &'static str, value: &str) {
            self.answers(status, b"");
            lock(&self.answer).header = Some((name, value.into()));
        }
        fn later(&self, by: Duration) {
            *lock(&self.now) += by;
        }
        fn get_if(&self, id: &str, url: &str, allowed: impl Fn() -> bool) -> Option<Vec<u8>> {
            let folder = self.folder.path();
            tauri::async_runtime::block_on(self.queue.picture(folder, id, url, allowed))
        }
        /// Each avatar has an address of its own.
        fn get(&self, id: &str) -> Option<Vec<u8>> {
            self.get_if(id, &format!("{}?{id}", self.url), || true)
        }
        fn asked(&self) -> usize {
            lock(&self.seen).times.len()
        }
        /// How long nothing will be sent from now on.
        fn quiet(&self) -> Duration {
            let turn = tauri::async_runtime::block_on(self.queue.turn.lock());
            turn.pacer.quiet_until.saturating_sub(*lock(&self.now))
        }
    }
    fn refused(status: u16, retry_after: Option<&str>) -> Failure {
        Failure {
            status: Some(status),
            retry_after: retry_after.map(Into::into),
        }
    }

    #[test]
    fn a_kept_picture_needs_permission() {
        if store::tests::elsewhere("pictures::tests::a_kept_picture_needs_permission") {
            return;
        }
        // This is the real queue, which must not send anything whatever happens.
        close();
        assert!(QUEUE.closing.load(Ordering::Relaxed));
        let ask = |id: &str, url: &str, on: bool| {
            tauri::async_runtime::block_on(picture(id.into(), url.into(), move || on))
        };
        fs::write(store::folder().unwrap().join("avtr_abc.img"), b"\x89PNG").unwrap();
        assert_eq!(ask("avtr_abc", "", false), None);
        assert_eq!(
            ask("avtr_abc", "", true).unwrap(),
            "data:image/png;base64,iVBORw=="
        );
        assert_eq!(ask("avtr_../abc", "", true), None);
    }

    /// Only loopback addresses are ever asked for here, so that breaking the check fails this
    /// test without sending anything to a real server.
    #[test]
    fn pictures_only_come_from_vrchat() {
        for (url, fine) in [
            ("https://api.vrchat.cloud/a.png", true),
            ("https://files.vrchat.cloud/a.png", true),
            ("http://api.vrchat.cloud/a.png", false),
            ("https://example.com/a.png", false),
            ("https://vrchat.cloud.example/a.png", false),
            ("https://api.vrchat.cloud@example.com/a.png", false),
            ("https://files.vrchat.cloud.evil.example/x", false),
            ("https://127.0.0.1/a.png", false),
            ("file:///c:/x", false),
        ] {
            assert_eq!((QUEUE.may_ask)(&Url::parse(url).unwrap()), fine, "{url}");
        }
        let (mut site, other) = (Site::new(), Site::new());
        site.queue.may_ask = QUEUE.may_ask;
        assert_eq!(site.get("avtr_a"), None);
        assert_eq!(site.get_if("avtr_a", "", || true), None);
        assert_eq!(site.asked(), 0);
        // What the real queue sends with doesn't follow a redirect to another server either.
        site.answers_with(302, "Location", &other.url);
        let real = (QUEUE.client)().no_proxy();
        let answer = fetch(real, Url::parse(&site.url).unwrap());
        let answer = tauri::async_runtime::block_on(answer);
        assert_eq!(answer.err().unwrap().status, Some(302));
        assert_eq!((site.asked(), other.asked()), (1, 0));
    }

    #[test]
    fn downloaded_once_and_says_who_is_asking() {
        let site = Site::new();
        assert_eq!(site.get("avtr_a").unwrap(), PNG);
        assert_eq!(site.get("avtr_a").unwrap(), PNG);
        let version = env!("CARGO_PKG_VERSION");
        assert_eq!(
            lock(&site.seen).agents,
            [format!("V2OSC/{version} (contact: Discord projectvr)")],
            "the contact is on Discord, never an email address"
        );
    }

    #[test]
    fn too_many_requests_stops_everything_for_longer_each_time() {
        let site = Site::new();
        assert!(site.get("avtr_kept").is_some());
        site.later(GAP);
        site.answers_with(429, "Retry-After", "30");
        assert_eq!(site.get("avtr_a"), None);
        assert_eq!((site.asked(), site.quiet()), (2, secs(600)));
        site.later(secs(599));
        assert_eq!(site.get("avtr_b"), None);
        assert_eq!(site.asked(), 2);
        assert!(site.get("avtr_kept").is_some());
        site.later(secs(1));
        assert_eq!(site.get("avtr_b"), None);
        assert_eq!((site.asked(), site.quiet()), (3, secs(1200)));
        site.later(secs(1199));
        assert_eq!(site.get("avtr_c"), None);
        assert_eq!(site.asked(), 3);
        // Being told to wait isn't a miss, so it is asked for as soon as that is over.
        site.later(secs(1));
        site.answers(200, PNG);
        assert!(site.get("avtr_c").is_some());
        site.later(GAP);
        site.answers(429, b"");
        assert_eq!(site.get("avtr_d"), None);
        assert_eq!(site.quiet(), secs(600), "it starts over after a success");
    }

    #[test]
    fn a_longer_retry_after_is_honoured() {
        let site = Site::new();
        site.answers_with(503, "Retry-After", "4000");
        assert_eq!(site.get("avtr_a"), None);
        assert_eq!(site.quiet(), secs(4000));
        site.later(secs(3999));
        assert_eq!(site.get("avtr_b"), None);
        assert_eq!(site.asked(), 1);
    }

    #[test]
    fn a_failed_picture_is_left_alone_for_longer_than_the_others() {
        let site = Site::new();
        site.answers(500, b"");
        assert_eq!(site.get("avtr_a"), None);
        assert_eq!(site.quiet(), secs(60));
        site.answers(200, PNG);
        site.later(secs(60));
        assert_eq!(site.get("avtr_a"), None);
        assert_eq!(site.asked(), 1);
        assert!(site.get("avtr_b").is_some());
        site.later(secs(539));
        for _ in 0..3 {
            assert_eq!(site.get("avtr_a"), None);
            assert_eq!(site.get_if("avtr_a", &site.url, || true), None);
        }
        site.later(secs(1));
        assert!(site.get("avtr_a").is_some());
        assert_eq!(site.asked(), 3);
    }

    #[test]
    fn a_broken_connection_stops_everything_for_a_minute() {
        for answer in ["", "HTTP/1.1 200 OK\r\nContent-Length: 99\r\n\r\n\u{89}PNG"] {
            let server = TcpListener::bind("127.0.0.1:0").unwrap();
            let site = Site::at(format!("http://{}/", server.local_addr().unwrap()));
            let seen = site.seen.clone();
            thread::spawn(move || {
                for connection in server.incoming() {
                    let mut connection = connection.unwrap();
                    lock(&seen).times.push(Instant::now());
                    let _ = connection.read(&mut [0; 4096]);
                    let _ = std::io::Write::write_all(&mut connection, answer.as_bytes());
                }
            });
            assert_eq!(site.get("avtr_a"), None);
            assert_eq!(site.quiet(), secs(60));
            site.later(secs(59));
            assert_eq!(site.get("avtr_b"), None);
            assert_eq!(site.asked(), 1);
            site.later(secs(1));
            assert_eq!(site.get("avtr_b"), None);
            assert_eq!((site.asked(), site.quiet()), (2, secs(120)));
            assert_eq!(fs::read_dir(site.folder.path()).unwrap().count(), 0);
        }
    }

    #[test]
    fn a_deleted_picture_is_not_asked_for_again() {
        for status in [404, 410] {
            let site = Site::new();
            site.answers(status, b"");
            assert_eq!(site.get("avtr_a"), None);
            let gone = site.folder.path().join("avtr_a.gone");
            let url = format!("{}?avtr_a", site.url);
            assert_eq!(fs::read_to_string(&gone).unwrap(), url);
            assert_eq!(site.quiet(), secs(0), "not a reason to stop the others");
            site.later(secs(3600));
            assert_eq!(site.get("avtr_a"), None);
            assert_eq!(site.asked(), 1);

            let written = |ago: Duration| {
                let file = fs::File::options().write(true).open(&gone).unwrap();
                file.set_modified(SystemTime::now() - ago).unwrap();
            };
            written(GONE_FOR - secs(60));
            assert_eq!(site.get("avtr_a"), None);
            assert_eq!(site.asked(), 1);
            written(GONE_FOR + secs(60));
            assert_eq!(site.get("avtr_a"), None);
            assert_eq!(site.asked(), 2);
            // A new picture has a new address, but the avatar still had a miss just now.
            site.answers(200, PNG);
            site.later(secs(599));
            assert_eq!(site.get_if("avtr_a", &site.url, || true), None);
            assert_eq!(site.asked(), 2);
            site.later(secs(1));
            assert!(site.get_if("avtr_a", &site.url, || true).is_some());
        }
    }

    #[test]
    fn what_is_not_a_picture_is_not_asked_for_again() {
        let mut big = PNG.to_vec();
        big.resize(MAX_BYTES + 1, 0);
        for body in [b"<html>".as_slice(), b"", &big] {
            let site = Site::new();
            site.answers(200, body);
            assert_eq!(site.get("avtr_a"), None);
            site.later(secs(3600));
            assert_eq!(site.get("avtr_a"), None);
            assert_eq!((site.asked(), site.quiet()), (1, secs(0)));
            assert!(!site.folder.path().join("avtr_a.img").exists());
        }
        let site = Site::new();
        site.answers(200, &big[..MAX_BYTES]);
        assert_eq!(site.get("avtr_a").unwrap().len(), MAX_BYTES);
        site.later(GAP);
        site.answers(200, &[255, 216, 1]);
        assert!(site.get("avtr_b").is_some());
    }

    #[test]
    fn a_picture_that_cannot_be_kept_is_not_downloaded_again_and_again() {
        let site = Site::new();
        let get = || {
            let folder = site.folder.path().join("missing");
            let picture = site.queue.picture(&folder, "avtr_a", &site.url, || true);
            tauri::async_runtime::block_on(picture)
        };
        assert_eq!(get(), None);
        site.later(secs(599));
        assert_eq!(get(), None);
        assert_eq!(site.asked(), 1);
    }

    #[test]
    fn redirects_elsewhere_are_not_followed() {
        let (site, other) = (Site::new(), Site::new());
        // The same server by a name that isn't allowed.
        let elsewhere = other.url.replace("127.0.0.1", "localhost");
        site.answers_with(302, "Location", &elsewhere);
        assert_eq!(site.get("avtr_a"), None);
        assert_eq!((site.asked(), other.asked()), (1, 0));
        assert_eq!(site.quiet(), secs(60));
        site.later(secs(60));
        site.answers_with(302, "Location", &other.url);
        assert!(site.get("avtr_b").is_some());
        assert_eq!(other.asked(), 1);
    }

    #[test]
    fn saying_no_or_closing_stops_the_queue() {
        let site = Site::new();
        assert_eq!(site.get_if("avtr_a", &site.url, || false), None);
        site.queue.closing.store(true, Ordering::Relaxed);
        assert_eq!(site.get("avtr_a"), None);
        assert_eq!(site.asked(), 0);
        // Also one that was already waiting for its time.
        site.queue.closing.store(false, Ordering::Relaxed);
        tauri::async_runtime::block_on(site.queue.turn.lock())
            .pacer
            .ready_at = secs(1001);
        thread::scope(|scope| {
            let waiting = scope.spawn(|| site.get("avtr_a"));
            thread::sleep(Duration::from_millis(100));
            assert!(!waiting.is_finished());
            site.queue.closing.store(true, Ordering::Relaxed);
            assert_eq!(waiting.join().unwrap(), None);
        });
        assert_eq!(site.asked(), 0);
        // Saying no while it downloads.
        site.queue.closing.store(false, Ordering::Relaxed);
        let allowed = || site.asked() == 0;
        assert_eq!(site.get_if("avtr_a", &site.url, allowed), None);
        assert_eq!(site.asked(), 1);
        assert_eq!(fs::read_dir(site.folder.path()).unwrap().count(), 0);
    }

    #[test]
    fn requests_are_spaced_out_and_one_at_a_time() {
        let gap = Duration::from_millis(200);
        for takes in [Duration::ZERO, gap * 2] {
            let mut site = Site::new();
            let start = Instant::now();
            site.queue.clock = Box::new(move || start.elapsed());
            site.queue.turn.get_mut().pacer.gap = gap;
            lock(&site.answer).takes = takes;
            // Permission is asked for right before a request, which says when that was sent. When
            // it arrives also depends on how busy the PC is.
            let sent = Mutex::new(HashMap::new());
            thread::scope(|scope| {
                // The last two are the same one, which is downloaded once.
                for id in ["avtr_a", "avtr_b", "avtr_c", "avtr_c"] {
                    let (site, sent) = (&site, &sent);
                    let allowed = move || {
                        lock(sent).entry(id).or_insert_with(Instant::now);
                        true
                    };
                    scope.spawn(move || assert!(site.get_if(id, &site.url, allowed).is_some()));
                }
            });
            assert_eq!(site.asked(), 3);
            assert_eq!(site.most_at_once.load(Ordering::SeqCst), 1);
            let mut sent: Vec<_> = lock(&sent).values().copied().collect();
            sent.sort();
            assert!(sent.windows(2).all(|t| t[1] - t[0] >= gap), "{sent:?}");
        }
    }

    #[test]
    fn only_the_time_still_needed_is_waited() {
        let mut pacer = Pacer::new(GAP);
        assert_eq!(pacer.wait(secs(0)), Some(secs(0)));
        pacer.sending(secs(10));
        let quarter = Duration::from_millis(250);
        assert_eq!(pacer.wait(secs(10)), Some(GAP));
        assert_eq!(pacer.wait(secs(10) + quarter), Some(quarter * 3));
        assert_eq!(pacer.wait(secs(11)), Some(secs(0)));
        assert_eq!(pacer.wait(secs(99)), Some(secs(0)));
    }

    #[test]
    fn quiet_doubles_up_to_six_hours() {
        for (failure, first) in [
            (refused(401, None), 600),
            (refused(403, None), 600),
            (refused(429, None), 600),
            (refused(500, None), 60),
            (refused(302, None), 60),
            (Failure::default(), 60),
        ] {
            let mut pacer = Pacer::new(GAP);
            for n in 0..40 {
                pacer.failed(secs(5), &failure);
                let pause = (first << n.min(20)).min(6 * 3600);
                assert_eq!(pacer.quiet_until, secs(5 + pause));
            }
            assert_eq!(pacer.wait(secs(5 + 6 * 3600 - 1)), None);
            assert_eq!(pacer.wait(secs(5 + 6 * 3600)), Some(secs(0)));
            pacer.worked();
            pacer.failed(secs(5), &failure);
            assert_eq!(pacer.quiet_until, secs(5 + first));
        }
    }

    #[test]
    fn retry_after_only_makes_it_longer_and_has_the_same_limit() {
        for (asked, pause) in [
            ("30", 600),
            ("601", 601),
            ("21600", 21600),
            ("999999", 21600),
            ("99999999999999999999999", 21600),
            ("", 600),
            ("-5", 600),
            ("soon", 600),
        ] {
            let mut pacer = Pacer::new(GAP);
            pacer.failed(secs(5), &refused(429, Some(asked)));
            assert_eq!(pacer.quiet_until, secs(5 + pause), "{asked}");
        }
    }
}
