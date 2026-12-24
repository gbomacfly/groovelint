//! Asks other servers, slowly enough for their rules.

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
const LARGEST: u64 = 8 << 20;
/// How often a busy server is asked again.
const TRIES: u32 = 3;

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

    /// MusicBrainz allows one request per second and blocks who asks more often.
    fn wait(&self, host: &str) {
        let pause = match host.contains("wikipedia.org") || host.contains("wikimedia.org") {
            true => Duration::from_millis(100),
            false if host.starts_with("127.0.0.1") => Duration::ZERO,
            false => Duration::from_millis(1100),
        };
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
        let host = host(url).to_owned();
        for attempt in 1.. {
            self.wait(&host);
            let mut r = match self.agent.get(url).call() {
                Ok(r) => r,
                Err(e) => return Err(format!("{host} cannot be reached: {e}")),
            };
            match r.status().as_u16() {
                200 => {
                    let body = r.body_mut().with_config().limit(LARGEST);
                    let data = body.read_to_vec();
                    return data
                        .map(Answer::Data)
                        .map_err(|e| format!("reading from {host}: {e}"));
                }
                400 | 404 | 410 => return Ok(Answer::Missing),
                429 | 503 if attempt < TRIES => {
                    let header = r.headers().get("retry-after");
                    let wait = header.and_then(|v| v.to_str().ok()?.parse::<u64>().ok());
                    let wait = wait.unwrap_or(u64::from(attempt) * 2).min(10);
                    std::thread::sleep(Duration::from_secs(wait));
                }
                429 | 503 => return Err(format!("{host} is busy, please try again later")),
                status => return Err(format!("{host} answered with error {status}")),
            }
        }
        unreachable!("the last attempt returns")
    }

    pub fn json(&self, url: &str) -> Result<Option<serde_json::Value>, String> {
        match self.get(url)? {
            Answer::Missing => Ok(None),
            Answer::Data(d) => serde_json::from_slice(&d)
                .map(Some)
                .map_err(|_| format!("{} sent something unexpected", host(url))),
        }
    }
}
