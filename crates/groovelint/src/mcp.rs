//! `groovelint mcp`: for assistants that only know programs on the same computer. Passes
//! every line on to a groovelint elsewhere, and its answer back.

use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::Path;
use std::time::Duration;

const VERSION: &str = "io.modelcontextprotocol/protocolVersion";
/// Longer answers are a mistake.
const LARGEST: u64 = 64 << 20;

/// Headers can only hold plain ASCII.
fn header(value: &str) -> String {
    use base64::prelude::{Engine, BASE64_STANDARD};
    let safe = value.bytes().all(|b| (0x20..0x7f).contains(&b)) && value.trim() == value;
    match safe && !value.starts_with("=?base64?") {
        true => value.to_owned(),
        false => format!("=?base64?{}?=", BASE64_STANDARD.encode(value)),
    }
}

/// Address of the server and the key, without line breaks at the end.
fn target(url: &str, key: Option<String>, file: Option<&Path>) -> Result<(String, String)> {
    let key = match (key, file) {
        (_, Some(f)) => std::fs::read_to_string(f).with_context(|| f.display().to_string())?,
        (Some(k), None) => k,
        (None, None) => bail!("a key is missing: set GROOVELINT_KEY or use --key-file"),
    };
    let key = key.trim();
    if key.is_empty() || !key.bytes().all(|b| b.is_ascii_graphic()) {
        bail!("this is no key of groovelint");
    }
    let url = url.trim().trim_end_matches('/');
    if !url.starts_with("http://") && !url.starts_with("https://") {
        bail!("the address has to begin with http:// or https://");
    }
    let url = url.strip_suffix("/mcp").unwrap_or(url);
    Ok((format!("{url}/mcp"), key.to_owned()))
}

pub fn run(url: &str, key: Option<String>, key_file: Option<&Path>) -> Result<()> {
    let (url, key) = target(url, key, key_file)?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(120)))
        // the key is meant for this server only
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
        .into();
    let mut out = std::io::stdout().lock();
    // the versions with `initialize` agree on one at the beginning
    let mut agreed: Option<String> = None;
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let message: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
        let method = message["method"].as_str().unwrap_or_default();
        let own = message["params"]["_meta"][VERSION].as_str();
        let mut request = agent
            .post(&url)
            .header("content-type", "application/json")
            .header("accept", "application/json, text/event-stream")
            .header("authorization", format!("Bearer {key}"));
        if let Some(v) = own.or(agreed.as_deref().filter(|_| method != "initialize")) {
            request = request.header("mcp-protocol-version", header(v));
        }
        if own.is_some() {
            request = request.header("mcp-method", header(method));
            if let Some(name) = message["params"]["name"].as_str() {
                request = request.header("mcp-name", header(name));
            }
        }
        let answer = request.send(&line).map_err(|e| e.to_string());
        let answer = answer.and_then(|mut r| {
            let body = r.body_mut().with_config().limit(LARGEST).read_to_string();
            Ok((r.status().as_u16(), body.map_err(|e| e.to_string())?))
        });
        // nobody waits for an answer to a notification
        let Some(id) = message.get("id").filter(|_| !method.is_empty()) else {
            continue;
        };
        let fail = |text: String| json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32000, "message": text } });
        let answer = match answer {
            Err(e) => fail(format!("groovelint cannot be reached at {url}: {e}")),
            Ok((status, body)) => match serde_json::from_str::<Value>(&body) {
                Ok(v) if v["jsonrpc"] == "2.0" => v,
                Ok(v) => fail(v["message"].as_str().unwrap_or("strange answer").to_owned()),
                Err(_) => fail(format!(
                    "{url} answers with status {status}, is this groovelint?"
                )),
            },
        };
        if method == "initialize" {
            let version = answer["result"]["protocolVersion"].as_str();
            agreed = version.map(str::to_owned);
        }
        // in one line, whatever the server has sent
        writeln!(out, "{answer}")?;
        out.flush()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn address_and_key() {
        let key = || Some("groovelint_x\n".to_owned());
        for url in ["http://nas:3230", "http://nas:3230/", "http://nas:3230/mcp"] {
            let (url, key) = target(url, key(), None).unwrap();
            assert_eq!(
                (url.as_str(), key.as_str()),
                ("http://nas:3230/mcp", "groovelint_x")
            );
        }
        assert!(target("nas:3230", key(), None).is_err());
        assert!(target("http://nas", None, None).is_err());
        assert!(target("http://nas", Some("a b".to_owned()), None).is_err());
        assert_eq!(header("tools/call"), "tools/call");
        assert_eq!(header("Größe"), "=?base64?R3LDtsOfZQ==?=");
    }
}
