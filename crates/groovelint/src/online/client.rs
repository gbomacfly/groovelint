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
/// So long, a server that was busy is asked at half the speed.
const CAREFUL: Duration = Duration::from_secs(600);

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

/// So long, a busy server is asked again. MusicBrainz declines questions often, also when it
/// has too many from others, and mostly answers a few seconds later. A page has to be there
/// before a reverse proxy gives up.
fn patience(host: &str) -> Duration {
    Duration::from_secs(match pause(host).as_millis() {
        0 | 1100 => 25,
        _ => 8,
    })
}

/// Before the next try, if the server does not say it: 1, 2, 4 and then 8 seconds.
fn wait_for(host: &str, tries: u32, asked: Option<u64>) -> Duration {
    let wait = Duration::from_secs(asked.unwrap_or(1 << tries.min(3)).clamp(1, 10));
    // the server for tests
    match pause(host).is_zero() {
        true => wait / 100,
        false => wait,
    }
}

#[derive(Default)]
struct Pace {
    /// When it may be asked again.
    next: Option<Instant>,
    careful: Option<Instant>,
}

pub struct Client {
    agent: ureq::Agent,
    paces: Mutex<HashMap<String, Pace>>,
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
            paces: Mutex::default(),
        }
    }

    fn wait(&self, host: &str) {
        loop {
            let until = {
                let mut paces = crate::server::lock(&self.paces);
                let pace = paces.entry(host.to_owned()).or_default();
                let now = Instant::now();
                match pace.next.filter(|t| *t > now) {
                    Some(t) => t,
                    None => {
                        let careful = pace.careful.is_some_and(|t| t > now);
                        pace.next = Some(now + pause(host) * if careful { 2 } else { 1 });
                        return;
                    }
                }
            };
            // it may have become busy meanwhile, so look again afterwards
            std::thread::sleep(until.saturating_duration_since(Instant::now()));
        }
    }

    /// Nobody asks a busy server for a while: MusicBrainz declines everything until it gets less.
    fn hold(&self, host: &str, wait: Duration) {
        let mut paces = crate::server::lock(&self.paces);
        let pace = paces.entry(host.to_owned()).or_default();
        let now = Instant::now();
        pace.next = pace.next.max(Some(now + wait));
        pace.careful = Some(now + CAREFUL);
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
        let began = Instant::now();
        for tries in 0.. {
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
                429 | 502..=504 => {
                    let header = r.headers().get("retry-after");
                    let asked = header.and_then(|v| v.to_str().ok()?.parse::<u64>().ok());
                    let wait = wait_for(&host, tries, asked);
                    self.hold(&host, wait);
                    if began.elapsed() + wait > patience(&host)
                        || (pause(&host).is_zero() && tries > 5)
                    {
                        return Err(t!(
                            "{} has too much to do right now and declines questions",
                            host
                        ));
                    }
                }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_busy_server_is_left_alone() {
        let host = "musicbrainz.org";
        let waits: Vec<u64> = (0..5).map(|n| wait_for(host, n, None).as_secs()).collect();
        assert_eq!(waits, [1, 2, 4, 8, 8]);
        assert_eq!(wait_for(host, 0, Some(3600)).as_secs(), 10);
        assert_eq!(wait_for(host, 0, Some(0)).as_secs(), 1);
        let c = Client::new();
        let next = |c: &Client| crate::server::lock(&c.paces)[host].next.unwrap();
        c.wait(host);
        let usual = next(&c).duration_since(Instant::now());
        assert!(usual < Duration::from_millis(1101));
        c.hold(host, Duration::from_millis(1200));
        let began = Instant::now();
        c.wait(host);
        assert!(began.elapsed() >= Duration::from_millis(1190));
        // and slower from then on
        assert!(next(&c).duration_since(Instant::now()) > Duration::from_millis(1900));
    }
}
