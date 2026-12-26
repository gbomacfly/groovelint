//! Login through another service with OpenID Connect: Authentik, Authelia, Keycloak and
//! others. Only what a web server needs: the code flow with PKCE, and tokens that are
//! checked in every respect.

use crate::login::{random, same};
use anyhow::Result;
use aws_lc_rs::{hmac, signature};
use base64::prelude::{Engine, BASE64_STANDARD, BASE64_URL_SAFE_NO_PAD};
use groovelint_core::t;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use ureq::http::Uri;
use ureq::tls::{Certificate, PemItem, RootCerts, TlsConfig};

/// Where the service sends people back to, below the address of groovelint.
pub const BACK: &str = "/login/oidc/back";
const DISCOVERY: &str = "/.well-known/openid-configuration";
const PATIENCE: Duration = Duration::from_secs(10);
const LARGEST: u64 = 1 << 20;
/// How long addresses and keys of a service are used without asking again.
const FRESH: Duration = Duration::from_secs(3600);
/// Unknown keys make groovelint ask again, but not all the time.
const KEYS_PAUSE: Duration = Duration::from_secs(30);
/// Time for typing a password and a second factor.
pub const LOGIN_TIME: Duration = Duration::from_secs(600);
/// Requests to the service at the same time. If it hangs, groovelint must not.
const MOST_WAITING: usize = 10;
const MOST_PENDING: usize = 1000;
/// Clocks are never quite the same.
const LEEWAY: i64 = 60;

type Outcome<T> = std::result::Result<T, String>;

/// How to reach the service, and who may come in.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Oidc {
    /// On the button.
    pub name: String,
    pub issuer: String,
    pub client_id: String,
    /// Empty for a public client.
    pub client_secret: String,
    /// Of groovelint, as the browser sees it.
    pub address: String,
    /// One of them is enough; without any and without users, everybody may come in.
    pub groups: Vec<String>,
    pub users: Vec<String>,
    /// Empty: `groups`.
    pub groups_claim: String,
    /// Empty: what the service offers.
    pub scopes: String,
    /// Leave out the login page.
    pub auto: bool,
}

fn web_address(s: &str) -> Option<Uri> {
    let uri: Uri = s.parse().ok()?;
    let good = matches!(uri.scheme_str(), Some("http" | "https"))
        && uri.host().is_some_and(|h| !h.is_empty())
        && uri.query().is_none()
        && !s.contains(['#', '@']);
    good.then_some(uri)
}

/// Scheme, host and port.
fn origin(uri: &Uri) -> Option<(String, String, u16)> {
    let scheme = uri.scheme_str()?.to_ascii_lowercase();
    let port = uri.port_u16();
    let port = port.unwrap_or(if scheme == "https" { 443 } else { 80 });
    Some((scheme, uri.host()?.to_ascii_lowercase(), port))
}

impl Oidc {
    /// Takes out what people copy along, and says what is missing.
    pub fn check(mut self) -> Outcome<Self> {
        for s in [
            &mut self.name,
            &mut self.issuer,
            &mut self.client_id,
            &mut self.client_secret,
            &mut self.address,
            &mut self.groups_claim,
            &mut self.scopes,
        ] {
            *s = s.trim().to_owned();
        }
        if let Some(short) = self.issuer.strip_suffix(DISCOVERY) {
            self.issuer = short.to_owned();
        }
        if web_address(&self.issuer).is_none() {
            return Err(
                t!("The address of the service has to be like https://auth.example.org.")
                    .to_owned(),
            );
        }
        if self.client_id.is_empty() {
            return Err(t!("The client ID is missing.").to_owned());
        }
        self.address = self.address.trim_end_matches('/').to_owned();
        if web_address(&self.address).is_none() {
            return Err(
                t!("The address of groovelint has to be like https://music.example.org.")
                    .to_owned(),
            );
        }
        Ok(self)
    }

    pub fn title(&self) -> &str {
        match self.name.as_str() {
            "" => "OpenID Connect",
            n => n,
        }
    }

    pub fn redirect_uri(&self) -> String {
        format!("{}{BACK}", self.address)
    }

    pub fn https(&self) -> bool {
        self.address.starts_with("https://")
    }

    pub fn host(&self) -> String {
        let uri = web_address(&self.address);
        uri.and_then(|u| u.host().map(str::to_owned))
            .unwrap_or_default()
    }

    fn claim(&self) -> &str {
        match self.groups_claim.as_str() {
            "" => "groups",
            c => c,
        }
    }

    /// `offered`: the scopes that the service knows, if it says so.
    fn scope(&self, offered: &[String]) -> String {
        if !self.scopes.is_empty() {
            let mut all: Vec<&str> = self.scopes.split_whitespace().collect();
            if !all.contains(&"openid") {
                all.insert(0, "openid");
            }
            return all.join(" ");
        }
        let has = |s: &str| offered.iter().any(|o| o == s);
        let mut all = vec!["openid", "profile"];
        // an unknown one is an error for some, a missing one costs others the groups
        if !self.groups.is_empty() && self.claim() == "groups" && has("groups") {
            all.push("groups");
        }
        all.join(" ")
    }

    /// Whether this person may come in, or why not.
    fn admit(&self, p: &Person) -> Outcome<()> {
        // Keycloak likes to write groups as paths
        let same = |a: &str, b: &str| a.trim_start_matches('/') == b.trim_start_matches('/');
        let group = |g: &String| p.groups.iter().any(|h| same(g, h));
        let user = |u: &String| *u == p.user || *u == p.id;
        if (self.groups.is_empty() && self.users.is_empty())
            || self.groups.iter().any(group)
            || self.users.iter().any(user)
        {
            return Ok(());
        }
        Err(match (self.groups.is_empty(), p.groups.is_empty()) {
            (true, _) => t!("{} may not log in here.", p.name),
            (_, true) => t!(
                "{} may not log in here: {} did not send any groups.",
                p.name,
                self.title()
            ),
            _ => t!(
                "{} may not log in here. The groups are: {}.",
                p.name,
                p.groups.join(", ")
            ),
        })
    }
}

/// Who has logged in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    pub id: String,
    /// The name for the login, may be empty.
    pub user: String,
    /// Only for showing: many services let people choose it.
    pub name: String,
    pub groups: Vec<String>,
}

/// What the service says about itself.
#[derive(Debug, Clone, Deserialize)]
struct Service {
    issuer: String,
    authorization_endpoint: String,
    token_endpoint: String,
    jwks_uri: String,
    userinfo_endpoint: Option<String>,
    end_session_endpoint: Option<String>,
    #[serde(default)]
    scopes_supported: Vec<String>,
    token_endpoint_auth_methods_supported: Option<Vec<String>>,
}

#[derive(Debug, Clone)]
struct Known {
    service: Service,
    keys: Vec<Value>,
    asked: Instant,
    keys_asked: Instant,
}

/// Somebody is at the login page of the service right now.
#[derive(Debug)]
struct Pending {
    oidc: Oidc,
    draft: bool,
    /// Only the browser that has started may finish.
    browser: String,
    nonce: String,
    verifier: String,
    next: String,
    since: Instant,
}

/// Everything that is left once somebody has come back.
#[derive(Debug)]
pub struct Arrival {
    pub oidc: Oidc,
    pub draft: bool,
    pub next: String,
    pub person: Outcome<Person>,
}

pub struct Client {
    agent: ureq::Agent,
    /// By the address of the service.
    known: Mutex<HashMap<String, Known>>,
    pending: Mutex<HashMap<String, Pending>>,
    waiting: AtomicUsize,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// For services with a certificate of one's own authority.
fn roots() -> Result<Option<RootCerts>> {
    use anyhow::Context;
    let Some(file) = std::env::var_os("GROOVELINT_OIDC_CA_FILE").filter(|f| !f.is_empty()) else {
        return Ok(None);
    };
    let place = || format!("GROOVELINT_OIDC_CA_FILE {}", file.display());
    let data = std::fs::read(&file).with_context(place)?;
    let mut all: Vec<Certificate<'static>> = Vec::new();
    for item in ureq::tls::parse_pem(&data) {
        if let PemItem::Certificate(c) = item.with_context(place)? {
            all.push(c);
        }
    }
    anyhow::ensure!(
        !all.is_empty(),
        "{}: there is no certificate in it",
        place()
    );
    Ok(Some(all.into()))
}

fn encoded(pairs: &[(&str, &str)]) -> String {
    let mut out = form_urlencoded::Serializer::new(String::new());
    out.extend_pairs(pairs);
    out.finish()
}

impl Client {
    pub fn new() -> Result<Self> {
        let mut config = ureq::Agent::config_builder()
            .timeout_global(Some(PATIENCE))
            .user_agent(concat!("groovelint/", env!("CARGO_PKG_VERSION")))
            // codes and secrets are only for the address that the service has named
            .max_redirects(0)
            .http_status_as_error(false);
        if let Some(r) = roots()? {
            config = config.tls_config(TlsConfig::builder().root_certs(r).build());
        }
        Ok(Self {
            agent: config.build().into(),
            known: Mutex::default(),
            pending: Mutex::default(),
            waiting: AtomicUsize::new(0),
        })
    }

    fn read(
        &self,
        url: &str,
        answer: std::result::Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    ) -> Outcome<(u16, Value)> {
        let mut answer = answer.map_err(|e| t!("{} cannot be reached: {}", url, e))?;
        let status = answer.status().as_u16();
        let text = answer.body_mut().with_config().limit(LARGEST);
        let text = text
            .read_to_string()
            .map_err(|e| t!("{} cannot be reached: {}", url, e))?;
        Ok((status, serde_json::from_str(&text).unwrap_or(Value::Null)))
    }

    fn get(&self, url: &str, token: Option<&str>) -> Outcome<Value> {
        let mut request = self.agent.get(url).header("accept", "application/json");
        if let Some(t) = token {
            request = request.header("authorization", format!("Bearer {t}"));
        }
        match self.read(url, request.call())? {
            (200, v) if v.is_object() => Ok(v),
            (200, _) => Err(t!("{} does not answer with JSON.", url)),
            (status, _) => Err(t!("{} answers with error {}.", url, status)),
        }
    }

    fn keys(&self, service: &Service) -> Outcome<Vec<Value>> {
        let all = self.get(&service.jwks_uri, None)?;
        Ok(all["keys"].as_array().cloned().unwrap_or_default())
    }

    fn known(&self, oidc: &Oidc) -> Outcome<Known> {
        if let Some(k) = lock(&self.known).get(&oidc.issuer) {
            if k.asked.elapsed() < FRESH {
                return Ok(k.clone());
            }
        }
        let url = format!("{}{DISCOVERY}", oidc.issuer.trim_end_matches('/'));
        let v = self.get(&url, None)?;
        let service: Service = serde_json::from_value(v)
            .map_err(|_| t!("{} is no description of an OpenID service.", url))?;
        let wanted = web_address(&oidc.issuer);
        // Authentik can use one name for all applications, but never that of another server
        let own = wanted.as_ref().and_then(origin);
        if own.is_none() || own != web_address(&service.issuer).as_ref().and_then(origin) {
            return Err(t!(
                "{} calls itself {}. Enter exactly that address.",
                oidc.issuer,
                service.issuer
            ));
        }
        let secure = oidc.issuer.starts_with("https://");
        let all = [
            Some(&service.authorization_endpoint),
            Some(&service.token_endpoint),
            Some(&service.jwks_uri),
            service.userinfo_endpoint.as_ref(),
            service.end_session_endpoint.as_ref(),
        ];
        for a in all.into_iter().flatten() {
            if !(a.starts_with("https://") || (!secure && a.starts_with("http://"))) {
                return Err(t!("{} names an address without HTTPS: {}", oidc.issuer, a));
            }
        }
        let known = Known {
            keys: self.keys(&service)?,
            service,
            asked: Instant::now(),
            keys_asked: Instant::now(),
        };
        lock(&self.known).insert(oidc.issuer.clone(), known.clone());
        Ok(known)
    }

    /// Forget what is known, for another try after something has been repaired.
    pub fn forget(&self) {
        lock(&self.known).clear();
    }

    /// Where people can end their session at the service, if it is known already.
    pub fn end_session(&self, oidc: &Oidc) -> Option<String> {
        let all = lock(&self.known);
        all.get(&oidc.issuer)?.service.end_session_endpoint.clone()
    }

    /// Not too many at once.
    fn one_of_few<T>(&self, work: impl FnOnce() -> Outcome<T>) -> Outcome<T> {
        let before = self.waiting.fetch_add(1, Ordering::Relaxed);
        let done = match before < MOST_WAITING {
            true => work(),
            false => Err(t!("too many attempts, try again in a few seconds").to_owned()),
        };
        self.waiting.fetch_sub(1, Ordering::Relaxed);
        done
    }

    /// The address of the login page there.
    pub fn start(&self, oidc: Oidc, draft: bool, browser: &str, next: &str) -> Outcome<String> {
        let service = self.one_of_few(|| self.known(&oidc))?.service;
        let secret = || random().map_err(|e| e.to_string());
        let (state, nonce, verifier) = (secret()?, secret()?, secret()?);
        let challenge = BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(&verifier));
        let query = encoded(&[
            ("response_type", "code"),
            ("client_id", &oidc.client_id),
            ("redirect_uri", &oidc.redirect_uri()),
            ("scope", &oidc.scope(&service.scopes_supported)),
            ("state", &state),
            ("nonce", &nonce),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
        ]);
        let mut all = lock(&self.pending);
        all.retain(|_, p| p.since.elapsed() < LOGIN_TIME);
        if all.len() >= MOST_PENDING {
            let oldest = all.iter().min_by_key(|(_, p)| p.since);
            if let Some(k) = oldest.map(|(k, _)| k.clone()) {
                all.remove(&k);
            }
        }
        all.insert(
            state,
            Pending {
                oidc,
                draft,
                browser: browser.to_owned(),
                nonce,
                verifier,
                next: next.to_owned(),
                since: Instant::now(),
            },
        );
        let to = service.authorization_endpoint;
        let sign = if to.contains('?') { '&' } else { '?' };
        Ok(format!("{to}{sign}{query}"))
    }

    /// `None`: nobody has started that here, or too long ago.
    pub fn finish(
        &self,
        state: &str,
        browser: &str,
        code: &str,
        error: &str,
        issuer: &str,
    ) -> Option<Arrival> {
        let pending = {
            let mut all = lock(&self.pending);
            let p = all.get(state)?;
            if p.since.elapsed() >= LOGIN_TIME || !same(&p.browser, browser) {
                return None;
            }
            all.remove(state)?
        };
        let person = match (error, code) {
            ("", "") => Err(t!("{} sent no code.", pending.oidc.title())),
            ("", code) => self.one_of_few(|| self.exchange(&pending, code, issuer)),
            // only names from the standard, and nothing that somebody else has written
            (e, _) if e.len() < 60 && e.bytes().all(|b| b.is_ascii_lowercase() || b == b'_') => {
                Err(t!("{} refused the login: {}", pending.oidc.title(), e))
            }
            _ => Err(t!("{} refused the login.", pending.oidc.title())),
        };
        Some(Arrival {
            person,
            oidc: pending.oidc,
            draft: pending.draft,
            next: pending.next,
        })
    }

    fn exchange(&self, p: &Pending, code: &str, issuer: &str) -> Outcome<Person> {
        let o = &p.oidc;
        let mut known = self.known(o)?;
        if !issuer.is_empty() && issuer != known.service.issuer {
            return Err(t!("The answer does not come from {}.", o.title()));
        }
        let back = o.redirect_uri();
        let mut form = vec![
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", &back),
            ("client_id", &o.client_id),
            ("code_verifier", &p.verifier),
        ];
        let url = known.service.token_endpoint.clone();
        let mut request = self
            .agent
            .post(&url)
            .header("accept", "application/json")
            .header("content-type", "application/x-www-form-urlencoded");
        let ways = known
            .service
            .token_endpoint_auth_methods_supported
            .as_deref();
        // the standard one, if the service does not say anything
        let basic = ways.is_none_or(|w| w.iter().any(|w| w == "client_secret_basic"));
        if !o.client_secret.is_empty() && basic {
            let part = |s: &str| form_urlencoded::byte_serialize(s.as_bytes()).collect::<String>();
            let both = format!("{}:{}", part(&o.client_id), part(&o.client_secret));
            let both = BASE64_STANDARD.encode(both);
            request = request.header("authorization", format!("Basic {both}"));
        } else if !o.client_secret.is_empty() {
            form.push(("client_secret", &o.client_secret));
        }
        let (status, answer) = self.read(&url, request.send(encoded(&form)))?;
        let text = |name: &str| answer[name].as_str().unwrap_or_default();
        if status != 200 {
            return Err(match text("error") {
                "invalid_client" => t!(
                    "{} does not accept the client ID or the client secret.",
                    o.title()
                ),
                "" => t!("{} answers with error {}.", url, status),
                e => t!(
                    "{} refused the login: {}",
                    o.title(),
                    format!("{e} {}", text("error_description"))
                ),
            });
        }
        let token = text("id_token");
        if token.is_empty() {
            return Err(t!(
                "{} sent no ID token. Is it really set up for OpenID Connect?",
                o.title()
            ));
        }
        if !signed(token, &known.keys, &o.client_secret)? {
            // the service may have new keys
            let again = known.keys_asked.elapsed() > KEYS_PAUSE;
            if again {
                known.keys = self.keys(&known.service)?;
                if let Some(k) = lock(&self.known).get_mut(&o.issuer) {
                    k.keys.clone_from(&known.keys);
                    k.keys_asked = Instant::now();
                }
            }
            if !again || !signed(token, &known.keys, &o.client_secret)? {
                return Err(t!("The signature of {} is wrong.", o.title()));
            }
        }
        let claims = part(token, 1).ok_or_else(|| t!("The ID token cannot be read.").to_owned())?;
        valid(&claims, &known.service.issuer, &o.client_id, &p.nonce)?;
        let mut person = person(&claims, o.claim());
        let known_name = claims["preferred_username"].is_string();
        let lacks_groups = !o.groups.is_empty() && person.groups.is_empty();
        // Authelia keeps the token small and tells the rest only when asked
        if !known_name || lacks_groups {
            if let (Some(url), false) = (
                &known.service.userinfo_endpoint,
                text("access_token").is_empty(),
            ) {
                let more = self.get(url, Some(text("access_token")))?;
                if more["sub"] != claims["sub"] {
                    return Err(t!("The answers of {} do not fit together.", o.title()));
                }
                let more = self::person(&more, o.claim());
                if !known_name {
                    person.name = more.name;
                    person.user = more.user;
                }
                if person.groups.is_empty() {
                    person.groups = more.groups;
                }
            }
        }
        o.admit(&person)?;
        Ok(person)
    }
}

/// One of the three parts of a token.
fn part(token: &str, i: usize) -> Option<Value> {
    let data = BASE64_URL_SAFE_NO_PAD
        .decode(token.split('.').nth(i)?)
        .ok()?;
    serde_json::from_slice(&data).ok()
}

fn person(claims: &Value, groups: &str) -> Person {
    let text = |name: &str| claims[name].as_str().filter(|s| !s.is_empty());
    let id = text("sub").unwrap_or_default();
    let user = text("preferred_username").unwrap_or_default();
    let name = ["preferred_username", "name", "email"]
        .into_iter()
        .find_map(text);
    // roles of Keycloak are further inside: realm_access.roles
    let inside = groups.split('.').fold(claims, |v, name| &v[name]);
    let found = match &claims[groups] {
        Value::Null => inside,
        v => v,
    };
    let groups = match found {
        Value::String(s) => vec![s.clone()],
        Value::Array(a) => a
            .iter()
            .filter_map(|g| g.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    };
    Person {
        id: id.to_owned(),
        user: user.to_owned(),
        name: name.unwrap_or(id).to_owned(),
        groups,
    }
}

/// Whether the token is meant for us, now, and for this login.
fn valid(claims: &Value, issuer: &str, client_id: &str, nonce: &str) -> Outcome<()> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let now = now.map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX));
    #[allow(clippy::cast_possible_truncation)]
    let time = |name: &str| claims[name].as_f64().map(|t| t as i64);
    let problem = |what: &str| Err(t!("The ID token is not valid: {}", what));
    if claims["iss"].as_str() != Some(issuer) {
        return problem("iss");
    }
    let (aud, us) = (&claims["aud"], Some(client_id));
    let several = aud.as_array().is_some_and(|a| a.len() > 1);
    let ours = aud.as_str() == us
        || aud
            .as_array()
            .is_some_and(|a| a.iter().any(|x| x.as_str() == us));
    let azp = &claims["azp"];
    if !ours || (several && azp.is_null()) || (!azp.is_null() && azp.as_str() != us) {
        return problem("aud");
    }
    if claims["sub"].as_str().is_none_or(str::is_empty) {
        return problem("sub");
    }
    if !claims["nonce"].as_str().is_some_and(|n| same(n, nonce)) {
        return problem("nonce");
    }
    let expired = time("exp").is_none_or(|t| t.saturating_add(LEEWAY) < now);
    let early = |name| time(name).is_some_and(|t| t.saturating_sub(LEEWAY) > now);
    if expired || early("iat") || early("nbf") {
        return Err(
            t!("The ID token is from another time. Compare the clocks of both servers.").to_owned(),
        );
    }
    Ok(())
}

/// Whether one of the keys fits. An error if the kind of signature is not acceptable.
fn signed(token: &str, keys: &[Value], secret: &str) -> Outcome<bool> {
    let broken = || t!("The ID token cannot be read.").to_owned();
    let head = part(token, 0).ok_or_else(broken)?;
    let (message, sign) = token.rsplit_once('.').ok_or_else(broken)?;
    if message.matches('.').count() != 1 {
        // five parts: it is encrypted
        return Err(broken());
    }
    let sign = BASE64_URL_SAFE_NO_PAD.decode(sign).map_err(|_| broken())?;
    let message = message.as_bytes();
    let alg = head["alg"].as_str().unwrap_or_default();
    let hash = match alg {
        "HS256" => Some(hmac::HMAC_SHA256),
        "HS384" => Some(hmac::HMAC_SHA384),
        "HS512" => Some(hmac::HMAC_SHA512),
        _ => None,
    };
    if let Some(h) = hash {
        // Authentik without a signing key; nobody but the two of us knows the secret
        let key = hmac::Key::new(h, secret.as_bytes());
        return Ok(!secret.is_empty() && hmac::verify(&key, message, &sign).is_ok());
    }
    let kind = match alg {
        "RS256" | "RS384" | "RS512" | "PS256" | "PS384" | "PS512" => "RSA",
        "ES256" | "ES384" => "EC",
        "EdDSA" | "Ed25519" => "OKP",
        _ => {
            return Err(t!(
                "The ID token has an unknown signature: {}",
                format!("{alg:?}")
            ))
        }
    };
    let id = &head["kid"];
    let fits = |k: &&Value| {
        k["kty"] == kind
            && (id.is_null() || k["kid"].is_null() || k["kid"] == *id)
            && k["use"] != "enc"
            && (k["alg"].is_null() || k["alg"] == alg)
    };
    Ok(keys
        .iter()
        .filter(fits)
        .any(|k| verify(alg, k, message, &sign).is_some()))
}

fn verify(alg: &str, key: &Value, message: &[u8], sign: &[u8]) -> Option<()> {
    let number = |name: &str| BASE64_URL_SAFE_NO_PAD.decode(key[name].as_str()?).ok();
    let rsa: Option<&signature::RsaParameters> = match alg {
        "RS256" => Some(&signature::RSA_PKCS1_2048_8192_SHA256),
        "RS384" => Some(&signature::RSA_PKCS1_2048_8192_SHA384),
        "RS512" => Some(&signature::RSA_PKCS1_2048_8192_SHA512),
        "PS256" => Some(&signature::RSA_PSS_2048_8192_SHA256),
        "PS384" => Some(&signature::RSA_PSS_2048_8192_SHA384),
        "PS512" => Some(&signature::RSA_PSS_2048_8192_SHA512),
        _ => None,
    };
    if let Some(way) = rsa {
        let (n, e) = (number("n")?, number("e")?);
        let zeros = n.iter().take_while(|b| **b == 0).count();
        let key = signature::RsaPublicKeyComponents {
            n: &n[zeros..],
            e: &e[..],
        };
        return key.verify(way, message, sign).ok();
    }
    let (way, point): (&dyn signature::VerificationAlgorithm, Vec<u8>) = match alg {
        "ES256" | "ES384" => {
            let (way, curve): (&dyn signature::VerificationAlgorithm, _) = match alg {
                "ES256" => (&signature::ECDSA_P256_SHA256_FIXED, "P-256"),
                _ => (&signature::ECDSA_P384_SHA384_FIXED, "P-384"),
            };
            if key["crv"] != curve {
                return None;
            }
            (way, [vec![4], number("x")?, number("y")?].concat())
        }
        _ if key["crv"] == "Ed25519" => (&signature::ED25519, number("x")?),
        _ => return None,
    };
    let key = signature::UnparsedPublicKey::new(way, point);
    key.verify(message, sign).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use aws_lc_rs::encoding::AsDer;
    use aws_lc_rs::rand::SystemRandom;
    use aws_lc_rs::signature::KeyPair;
    use serde_json::json;

    fn encode(data: impl AsRef<[u8]>) -> String {
        BASE64_URL_SAFE_NO_PAD.encode(data)
    }

    fn token(alg: &str, sign: impl Fn(&[u8]) -> Vec<u8>) -> String {
        let head = encode(json!({"alg": alg, "kid": "k"}).to_string());
        let message = format!("{head}.{}", encode("{\"sub\":\"x\"}"));
        let sign = encode(sign(message.as_bytes()));
        format!("{message}.{sign}")
    }

    /// Each kind of signature: the right one counts, any other does not.
    #[test]
    fn signatures() {
        let random = SystemRandom::new();
        let rsa = aws_lc_rs::rsa::KeyPair::generate(aws_lc_rs::rsa::KeySize::Rsa2048).unwrap();
        let public = rsa.public_key();
        // PKCS#1: two numbers, each with a head
        let (n, e) = (&public.as_ref()[9..265], [1, 0, 1]);
        let rsa_key = json!({"kty": "RSA", "kid": "k", "n": encode(n), "e": encode(e)});
        let rsa_with = |way: &'static dyn signature::RsaEncoding, m: &[u8]| {
            let mut out = vec![0; rsa.public_modulus_len()];
            rsa.sign(way, &random, m, &mut out).unwrap();
            out
        };
        let ec = |way, curve: &str, size: usize| {
            let pair = signature::EcdsaKeyPair::generate(way).unwrap();
            let p = pair.public_key().as_ref()[1..].to_vec();
            let (x, y) = p.split_at(size);
            (
                pair,
                json!({"kty": "EC", "crv": curve, "x": encode(x), "y": encode(y)}),
            )
        };
        let (p256, key256) = ec(&signature::ECDSA_P256_SHA256_FIXED_SIGNING, "P-256", 32);
        let (p384, key384) = ec(&signature::ECDSA_P384_SHA384_FIXED_SIGNING, "P-384", 48);
        let ed = signature::Ed25519KeyPair::generate().unwrap();
        let ed_key = json!({"kty": "OKP", "crv": "Ed25519", "x": encode(ed.public_key().as_ref())});
        let ec_with =
            |k: &signature::EcdsaKeyPair, m: &[u8]| k.sign(&random, m).unwrap().as_ref().to_vec();
        let all = [
            (
                token("RS256", |m| rsa_with(&signature::RSA_PKCS1_SHA256, m)),
                rsa_key.clone(),
            ),
            (
                token("RS512", |m| rsa_with(&signature::RSA_PKCS1_SHA512, m)),
                rsa_key.clone(),
            ),
            (
                token("PS256", |m| rsa_with(&signature::RSA_PSS_SHA256, m)),
                rsa_key,
            ),
            (token("ES256", |m| ec_with(&p256, m)), key256),
            (token("ES384", |m| ec_with(&p384, m)), key384),
            (token("EdDSA", |m| ed.sign(m).as_ref().to_vec()), ed_key),
        ];
        for (i, (t, key)) in all.iter().enumerate() {
            assert_eq!(
                signed(t, std::slice::from_ref(key), "secret"),
                Ok(true),
                "{i}"
            );
            let others: Vec<Value> = all
                .iter()
                .map(|a| a.1.clone())
                .filter(|k| k != key)
                .collect();
            assert_eq!(signed(t, &others, "secret"), Ok(false), "{i}");
            // another content under the same signature
            let mut parts: Vec<&str> = t.split('.').collect();
            let forged = encode("{\"sub\":\"y\"}");
            parts[1] = &forged;
            assert_eq!(
                signed(&parts.join("."), std::slice::from_ref(key), ""),
                Ok(false),
                "{i}"
            );
        }
        assert!(p256.to_pkcs8v1().is_ok() && rsa.as_der().is_ok());
    }

    #[test]
    fn signatures_with_the_secret() {
        let with = |secret: &str| {
            let key = hmac::Key::new(hmac::HMAC_SHA256, secret.as_bytes());
            token("HS256", |m| hmac::sign(&key, m).as_ref().to_vec())
        };
        assert_eq!(signed(&with("secret"), &[], "secret"), Ok(true));
        assert_eq!(signed(&with("other"), &[], "secret"), Ok(false));
        assert_eq!(
            signed(&with(""), &[], ""),
            Ok(false),
            "everybody knows no secret"
        );
        // a public key is no secret, so it must not serve as one
        let key = json!({"kty": "oct", "kid": "k", "k": encode("public")});
        assert_eq!(signed(&with("public"), &[key], "secret"), Ok(false));
        for alg in ["none", "None", "", "RS1", "ES512"] {
            assert!(
                signed(&token(alg, |_| Vec::new()), &[], "secret").is_err(),
                "{alg}"
            );
        }
        for t in ["", ".", "..", "a.b.c", "a.b.c.d.e"] {
            assert!(signed(t, &[], "secret").is_err(), "{t}");
        }
    }

    #[test]
    fn claims() {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let good = json!({
            "iss": "https://a/", "aud": "us", "sub": "1", "nonce": "n", "exp": now + 60, "iat": now,
        });
        let check = |change: Value| {
            let mut c = good.clone();
            for (k, v) in change.as_object().unwrap() {
                c[k] = v.clone();
            }
            valid(&c, "https://a/", "us", "n").is_ok()
        };
        assert!(check(json!({})));
        assert!(check(json!({"aud": ["us"]})));
        assert!(check(json!({"aud": ["us", "them"], "azp": "us"})));
        assert!(
            check(json!({"exp": now - 30})),
            "clocks may differ a little"
        );
        for bad in [
            json!({"iss": "https://a"}),
            json!({"iss": null}),
            json!({"aud": "them"}),
            json!({"aud": ["them"]}),
            json!({"aud": ["us", "them"]}),
            json!({"aud": null}),
            json!({"azp": "them"}),
            json!({"sub": ""}),
            json!({"nonce": "m"}),
            json!({"nonce": null}),
            json!({"exp": now - 300}),
            json!({"exp": null}),
            json!({"iat": now + 300}),
            json!({"nbf": now + 300}),
        ] {
            assert!(!check(bad.clone()), "{bad}");
        }
    }

    #[test]
    fn who_may_come_in() {
        let claims = json!({
            "sub": "7", "preferred_username": "ann", "groups": ["/music", "family"],
            "realm_access": {"roles": ["dj"]}, "one": "alone",
        });
        let p = person(&claims, "groups");
        assert_eq!((p.id.as_str(), p.name.as_str()), ("7", "ann"));
        assert_eq!(person(&claims, "realm_access.roles").groups, ["dj"]);
        assert_eq!(person(&claims, "one").groups, ["alone"]);
        assert!(person(&claims, "nothing.here").groups.is_empty());
        let may = |groups: &[&str], users: &[&str]| {
            let all = |l: &[&str]| l.iter().map(|s| (*s).to_owned()).collect();
            let o = Oidc {
                groups: all(groups),
                users: all(users),
                ..Oidc::default()
            };
            o.admit(&p).is_ok()
        };
        assert!(may(&[], &[]) && may(&["music"], &[]) && may(&["x", "family"], &[]));
        assert!(may(&["x"], &["ann"]) && may(&[], &["7"]));
        assert!(!may(&["Music"], &[]) && !may(&[], &["Ann"]) && !may(&["ann"], &["family"]));
        // names for showing can often be chosen freely
        let other = person(
            &json!({"sub": "8", "name": "ann", "email": "ann"}),
            "groups",
        );
        assert_eq!(other.name, "ann");
        let ann = Oidc {
            users: vec!["ann".to_owned()],
            ..Oidc::default()
        };
        assert!(ann.admit(&p).is_ok() && ann.admit(&other).is_err());
    }

    #[test]
    fn settings() {
        let o = Oidc {
            issuer: " https://auth.example.org/realms/x/.well-known/openid-configuration "
                .to_owned(),
            client_id: "us".to_owned(),
            address: "https://music.example.org/g/".to_owned(),
            ..Oidc::default()
        };
        let good = o.clone().check().unwrap();
        assert_eq!(good.issuer, "https://auth.example.org/realms/x");
        assert_eq!(
            good.redirect_uri(),
            "https://music.example.org/g/login/oidc/back"
        );
        assert_eq!(good.host(), "music.example.org");
        for bad in [
            "",
            "auth.example.org",
            "ftp://a",
            "https://",
            "https://a/?b",
            "https://a@b",
        ] {
            let mut o = o.clone();
            o.issuer = bad.to_owned();
            assert!(o.check().is_err(), "{bad}");
        }
        let offered = ["openid", "groups"].map(str::to_owned);
        assert_eq!(good.scope(&offered), "openid profile");
        let mut with = good.clone();
        with.groups = vec!["a".to_owned()];
        assert_eq!(with.scope(&offered), "openid profile groups");
        assert_eq!(with.scope(&[]), "openid profile");
        with.scopes = "email x".to_owned();
        assert_eq!(with.scope(&offered), "openid email x");
    }
}
