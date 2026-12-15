//! moq-auth: a NIP-98 HTTP-auth event in, a short-lived JWT out. Listening
//! needs no particular identity (Nevermore uses a throwaway key, so the
//! room's servers don't learn who listens); publishing is allowed only
//! under the signer's own pubkey.

use base64::Engine;

use crate::{Error, Result};

/// The URL the NIP-98 event must name (its `u` tag), for an auth server.
pub fn auth_endpoint(auth: &str) -> String {
    format!("{}/auth", auth.trim_end_matches('/'))
}

/// The MoQ namespace of a room.
pub fn namespace(host_hex: &str, d: &str) -> String {
    format!("nests/30312:{host_hex}:{d}")
}

/// Ask for a token. `nip98_json` is the signed kind 27235 event (JSON),
/// `u` = [`auth_endpoint`], `method` = POST.
pub async fn token(auth: &str, nip98_json: &str, namespace: &str, publish: bool) -> Result<String> {
    let header = format!("Nostr {}", base64::engine::general_purpose::STANDARD.encode(nip98_json));
    let resp = reqwest::Client::new()
        .post(auth_endpoint(auth))
        .timeout(std::time::Duration::from_secs(15))
        .header("Authorization", header)
        .json(&serde_json::json!({ "namespace": namespace, "publish": publish }))
        .send()
        .await
        .map_err(|e| Error::Auth(format!("couldn't reach the room's auth server: {e}")))?;
    let status = resp.status();
    // A token is small: don't read an answer without end.
    let mut resp = resp;
    let mut body = Vec::new();
    while let Some(chunk) =
        resp.chunk().await.map_err(|_| Error::Auth("the room's auth server answered oddly".into()))?
    {
        body.extend_from_slice(&chunk);
        if body.len() > 64 * 1024 {
            return Err(Error::Auth("the room's auth server answered with too much".into()));
        }
    }
    let v: serde_json::Value =
        serde_json::from_slice(&body).map_err(|_| Error::Auth("the room's auth server answered oddly".into()))?;
    match v["token"].as_str() {
        Some(t) if status.is_success() => Ok(t.to_string()),
        _ => Err(Error::Auth(format!(
            "the room's auth server said no ({status}): {}",
            v["error"].as_str().unwrap_or("no reason given")
        ))),
    }
}
