//! Asks other servers, slowly enough for their rules.

use groovelint_core::t;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Both MusicBrainz and Wikimedia want to know who is asking and how to reach them.
const AGENT: &str = concat!(
    "groovelint/",
    env!("CARGO_PKG_VERSION"),
    " ( ",
    env!("CARGO_PKG_REPOSITORY"),
    " )"
);
const LARGEST: u64 = 12 << 20;
/// How often a busy server is asked again.
const TRIES: u32 = 3;

/// Only for tests: one server that plays all the others.
const TEST_SERVER: &str = "GROOVELINT_TEST_WIKI";

pub fn test_server() -> Option<String> {
    std::env::var(TEST_SERVER).ok().filter(|t| !t.is_empty())
}

pub fn server(name: &str) -> String {
    match test_server() {
        Some(test) => format!("{test}/{name}"),
        None => format!("https://{name}"),
    }
}

/// How long to wait between two requests.
fn pause(host: &str) -> Duration {
    let of = |name: &str| host.ends_with(name);
    Duration::from_millis(match () {
        () if host.starts_with("127.0.0.1") => 0,
        () if of("wikipedia.org") || of("wikimedia.org") => 100,
        // servers for pictures
        () if of(".dzcdn.net") || of(".mzstatic.com") => 50,
        // 50 in 5 seconds
        () if of("deezer.com") => 120,
        // about 20 in a minute
        () if of("itunes.apple.com") => 3100,
        () if of("coverartarchive.org") => 300,
        // 3 per second
        () if of("acoustid.org") => 350,
        // MusicBrainz allows one per second and blocks who asks more often
        () => 1100,
    })
}

pub struct Client {
    agent: ureq::Agent,
    /// When each server may be asked again.
    next: Mutex<HashMap<String, Instant>>,
}

pub enum Answer {
    Data(Vec<u8>),
    Missing,
}

pub fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    rest.split(['/', '?', '#']).next().unwrap_or_default()
}

impl Client {
    pub fn new() -> Self {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(20)))
            .user_agent(AGENT)
            .http_status_as_error(false)
            .build();
        Self {
            agent: config.into(),
            next: Mutex::default(),
        }
    }

    fn wait(&self, host: &str) {
        let pause = pause(host);
        let until = {
            let mut next = crate::server::lock(&self.next);
            let now = Instant::now();
            let mine = next.get(host).copied().filter(|t| *t > now).unwrap_or(now);
            next.insert(host.to_owned(), mine + pause);
            mine
        };
        std::thread::sleep(until.saturating_duration_since(Instant::now()));
    }

    pub fn get(&self, url: &str) -> Result<Answer, String> {
        self.send(url, None)
    }

    /// A form, packed. The keys in it are never part of an address or a message.
    pub fn post(&self, url: &str, form: &[(&str, &str)]) -> Result<serde_json::Value, String> {
        let mut q = form_urlencoded::Serializer::new(String::new());
        let body = q.extend_pairs(form).finish();
        let mut packed = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        let packed = std::io::Write::write_all(&mut packed, body.as_bytes())
            .and_then(|()| packed.finish())
            .map_err(|e| e.to_string())?;
        match self.send(url, Some(&packed))? {
            Answer::Data(d) => serde_json::from_slice(&d)
                .map_err(|_| t!("{} sent something unexpected", host(url))),
            Answer::Missing => Err(t!("{} does not know this question", host(url))),
        }
    }

    fn send(&self, url: &str, form: Option<&[u8]>) -> Result<Answer, String> {
        let host = host(url).to_owned();
        for attempt in 1.. {
            self.wait(&host);
            let answer = match form {
                None => self.agent.get(url).call(),
                Some(form) => self
                    .agent
                    .post(url)
                    .header("content-type", "application/x-www-form-urlencoded")
                    .header("content-encoding", "gzip")
                    .send(form),
            };
            let mut r = match answer {
                Ok(r) => r,
                Err(e) => return Err(t!("{} cannot be reached: {}", host, e)),
            };
            // Apple says "forbidden" for "too often"
            let status = match r.status().as_u16() {
                403 if host == "itunes.apple.com" => 429,
                s => s,
            };
            match status {
                // a refused form says why
                200 | 400 | 401 | 403 if status == 200 || form.is_some() => {
                    let body = r.body_mut().with_config().limit(LARGEST);
                    let data = body.read_to_vec();
                    return data
                        .map(Answer::Data)
                        .map_err(|e| t!("reading from {}: {}", host, e));
                }
                400 | 404 | 410 => return Ok(Answer::Missing),
                429 | 503 if attempt < TRIES => {
                    let header = r.headers().get("retry-after");
                    let wait = header.and_then(|v| v.to_str().ok()?.parse::<u64>().ok());
                    let wait = wait.unwrap_or(u64::from(attempt) * 2).min(10);
                    std::thread::sleep(Duration::from_secs(wait));
                }
                429 | 503 => return Err(t!("{} is busy, please try again later", host)),
                status => return Err(t!("{} answered with error {}", host, status)),
            }
        }
        unreachable!("the last attempt returns")
    }

    pub fn json(&self, url: &str) -> Result<Option<serde_json::Value>, String> {
        match self.get(url)? {
            Answer::Missing => Ok(None),
            Answer::Data(d) => serde_json::from_slice(&d)
                .map(Some)
                .map_err(|_| t!("{} sent something unexpected", host(url))),
        }
    }
}
