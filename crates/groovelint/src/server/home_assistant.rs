//! As an app of Home Assistant: its options, its login, and telling it that we are here.
//!
//! Home Assistant shows the pages in a frame under a path such as
//! `/api/hassio_ingress/TOKEN` ("ingress"). Whoever comes this way has logged in there.

use super::*;
use axum::extract::ConnectInfo;
use std::net::{IpAddr, Ipv4Addr};

/// Where the requests from the pages of Home Assistant come from. No other app has it.
const INGRESS: IpAddr = IpAddr::V4(Ipv4Addr::new(172, 30, 32, 2));
/// For the tests: another address.
const TEST_INGRESS: &str = "GROOVELINT_TEST_INGRESS";
pub(super) const PATH: &str = "x-ingress-path";

/// The options of the app, as Home Assistant writes them.
#[derive(Deserialize)]
#[serde(default)]
struct Settings {
    folders: Vec<PathBuf>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            folders: vec!["/media".into()],
        }
    }
}

/// The music folders from the options.
pub fn folders(options: &Path) -> Result<Vec<PathBuf>> {
    let text = match std::fs::read_to_string(options) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => "{}".to_owned(),
        Err(e) => return Err(e).with_context(|| options.display().to_string()),
    };
    let read: Settings =
        serde_json::from_str(&text).with_context(|| options.display().to_string())?;
    match read.folders.is_empty() {
        true => Ok(Settings::default().folders),
        false => Ok(read.folders),
    }
}

/// From where pages may come without a login, if this is an app of Home Assistant.
pub(super) fn gate(on: bool) -> Option<IpAddr> {
    let test = std::env::var(TEST_INGRESS).ok();
    on.then(|| test.and_then(|t| t.parse().ok()).unwrap_or(INGRESS))
}

/// The path in front of all addresses, if the request comes from a page of Home Assistant.
pub(super) fn path(app: &App, request: &Request) -> Option<String> {
    let ConnectInfo(from) = request.extensions().get::<ConnectInfo<SocketAddr>>()?;
    if app.ingress? != from.ip().to_canonical() {
        return None;
    }
    let path = request.headers().get(PATH)?.to_str().ok()?;
    place::base(path)
}

/// How Home Assistant and its other apps reach this one. The path in its pages is of no
/// use for other programs. Docker sets the variable.
pub(super) fn address() -> Option<String> {
    let host = std::env::var("HOSTNAME").ok()?;
    (!host.is_empty()).then(|| format!("http://{host}:3230"))
}

/// Whether a page of Home Assistant has sent this. Behind a proxy, only it knows the name
/// that the browser sees.
///
/// It also replaces our `Referrer-Policy` with `no-referrer`, and then browsers send forms
/// with the origin "null". Another website could do that too, but it knows neither the token
/// in the path nor gets the cookie sent that Home Assistant asks for (`SameSite=Strict`).
pub(super) fn same_origin(headers: &HeaderMap) -> bool {
    let text = |name: &str| headers.get(name).and_then(|v| v.to_str().ok());
    if text("origin") == Some("null") {
        return text("sec-fetch-site").is_none_or(|s| s == "same-origin");
    }
    let origin = text("origin").and_then(|o| o.split_once("://"));
    match (origin, text("x-forwarded-host")) {
        (Some((_, o)), Some(h)) => access::host_name(o).eq_ignore_ascii_case(access::host_name(h)),
        _ => false,
    }
}

/// Tells Home Assistant that the integration can connect itself. It keeps the message, so
/// this does nothing if it is the same as the last time.
pub(super) fn announce(port: u16) {
    let (Ok(token), Ok(host)) = (std::env::var("SUPERVISOR_TOKEN"), std::env::var("HOSTNAME"))
    else {
        return;
    };
    let body = serde_json::json!({
        "service": "groovelint",
        "config": { "host": host, "port": port },
    });
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .into();
    for pause in [5, 30, 0] {
        let sent = agent
            .post("http://supervisor/discovery")
            .header("Authorization", format!("Bearer {token}"))
            .header("Content-Type", "application/json")
            .send(body.to_string());
        match sent {
            Ok(_) => return,
            Err(e) if pause == 0 => {
                eprintln!("groovelint: Home Assistant was not told about groovelint: {e}");
            }
            Err(_) => std::thread::sleep(Duration::from_secs(pause)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("options.json");
        let all = |text: &str| {
            std::fs::write(&file, text).unwrap();
            folders(&file).map_err(|e| e.to_string())
        };
        assert_eq!(all("{}").unwrap(), [Path::new("/media")]);
        assert_eq!(all(r#"{"folders": []}"#).unwrap(), [Path::new("/media")]);
        let two = r#"{"folders": ["/media/music", "/share/new"], "other": 1}"#;
        assert_eq!(
            all(two).unwrap(),
            [Path::new("/media/music"), Path::new("/share/new")]
        );
        assert!(all("{").is_err());
        std::fs::remove_file(&file).unwrap();
        assert_eq!(folders(&file).unwrap(), [Path::new("/media")]);
    }
}
