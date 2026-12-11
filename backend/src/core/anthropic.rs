//! Shared HTTP path to the Anthropic Messages API, directly or through
//! OpenRouter.
//!
//! Provider choice (one key runs the whole app):
//! - `ANTHROPIC_API_KEY` set: talk to api.anthropic.com, exactly as before.
//! - else `OPENROUTER_API_KEY` set: talk to OpenRouter's Anthropic-compatible
//!   `/api/v1/messages` endpoint. Same request body, same SSE stream, so
//!   no handler has to translate formats. Only the URL, the auth header and
//!   the model id differ (see [`Credentials::model`]).
//! - neither: callers report [`NO_KEY_MESSAGE`].
//!
//! One process-wide client with keep-alive pooling disabled: NAT boxes
//! and the API's own idle timeouts intermittently kill pooled
//! connections, and reqwest surfaces reusing such a corpse as "error
//! sending request" on the NEXT call (POSTs are never auto-retried).
//! A fresh connection per request costs one TLS handshake, noise next
//! to multi-second model calls. On top of that, a single transport
//! failure is retried once so one flaky socket never bubbles up to
//! the UI as a scan/diagram error.

use std::sync::OnceLock;
use std::time::Duration;

/// Which model class a call needs. On OpenRouter, `Complex` (multi-turn
/// tool use, structure) maps to Sonnet and `Simple` (small one-shot
/// explanations) to Haiku. On the Anthropic API the handler's own model
/// name is used unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    Simple,
    Complex,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provider {
    Anthropic,
    OpenRouter,
}

#[derive(Clone, Debug)]
pub struct Credentials {
    pub provider: Provider,
    pub key: String,
}

pub const NO_KEY_MESSAGE: &str = "ANTHROPIC_API_KEY or OPENROUTER_API_KEY not set";
pub const OPENROUTER_MODEL_SIMPLE: &str = "anthropic/claude-haiku-5.5";
/// Default complex model for the idea agent (OpenAI-format tool calling
/// with `tool_choice: auto`).
pub const OPENROUTER_MODEL_COMPLEX: &str = "anthropic/claude-sonnet-5.5";
/// Default complex model for the Messages-API callers (the diagram). Its
/// loop forces tool use (`tool_choice: any`), which `claude-sonnet-5.5`
/// rejects on OpenRouter (checked), while Sonnet 4.6 accepts it and is the
/// model the diagram already runs on with an Anthropic key.
pub const OPENROUTER_DIAGRAM_COMPLEX: &str = "anthropic/claude-sonnet-4.6";

fn env_nonempty(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

/// The key for OpenRouter alone (the idea agent always uses OpenRouter).
pub fn openrouter_key() -> Option<String> {
    env_nonempty("OPENROUTER_API_KEY")
}

/// OpenRouter model id for a tier. `OPENROUTER_MODEL` is the simple one
/// (Haiku), `OPENROUTER_MODEL_COMPLEX` the complex one (Sonnet).
pub fn openrouter_model(tier: Tier) -> String {
    match tier {
        Tier::Simple => env_nonempty("OPENROUTER_MODEL")
            .unwrap_or_else(|| OPENROUTER_MODEL_SIMPLE.into()),
        Tier::Complex => env_nonempty("OPENROUTER_MODEL_COMPLEX")
            .unwrap_or_else(|| OPENROUTER_MODEL_COMPLEX.into()),
    }
}

/// Pick the provider from the environment. Anthropic wins when both keys
/// are set, so existing setups behave exactly as before.
pub fn credentials() -> Option<Credentials> {
    credentials_from(
        env_nonempty("ANTHROPIC_API_KEY"),
        env_nonempty("OPENROUTER_API_KEY"),
    )
}

fn credentials_from(anthropic: Option<String>, openrouter: Option<String>) -> Option<Credentials> {
    match (anthropic, openrouter) {
        (Some(key), _) => Some(Credentials { provider: Provider::Anthropic, key }),
        (None, Some(key)) => Some(Credentials { provider: Provider::OpenRouter, key }),
        (None, None) => None,
    }
}

impl Credentials {
    /// Model id for a Messages-API request: the handler's Anthropic name
    /// as-is on the Anthropic API; on OpenRouter the tiered id.
    /// `OPENROUTER_MODEL` / `OPENROUTER_MODEL_COMPLEX` override either tier.
    pub fn model(&self, tier: Tier, anthropic_name: &str) -> String {
        match (self.provider, tier) {
            (Provider::Anthropic, _) => anthropic_name.to_string(),
            (Provider::OpenRouter, Tier::Simple) => openrouter_model(Tier::Simple),
            (Provider::OpenRouter, Tier::Complex) => env_nonempty("OPENROUTER_MODEL_COMPLEX")
                .unwrap_or_else(|| OPENROUTER_DIAGRAM_COMPLEX.into()),
        }
    }
}

static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();

pub(crate) fn client() -> &'static reqwest::Client {
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .pool_max_idle_per_host(0)
            // Fail a stuck CONNECT fast so the retry below can re-dial,
            // instead of the whole scan/diagram hanging forever on a
            // half-open socket (the flaky-network "Almost ready…" hang).
            // No overall/read timeout: the Messages call is a long-lived
            // SSE stream and must not be cut off mid-response.
            .connect_timeout(Duration::from_secs(12))
            .build()
            .expect("reqwest client construction cannot fail")
    })
}

/// POST a Messages-API body, retrying once on a transport-level send
/// failure. HTTP-level errors (4xx/5xx) come back as Ok(resp) and stay
/// the caller's business.
pub async fn post_messages(
    creds: &Credentials,
    body: &serde_json::Value,
) -> Result<reqwest::Response, reqwest::Error> {
    let send = || {
        let req = match creds.provider {
            Provider::Anthropic => client()
                .post("https://api.anthropic.com/v1/messages")
                .header("x-api-key", &creds.key),
            Provider::OpenRouter => client()
                .post("https://openrouter.ai/api/v1/messages")
                .bearer_auth(&creds.key),
        };
        req.header("anthropic-version", "2023-06-01")
            .header("content-type", "application/json")
            .json(body)
            .send()
    };
    // Retry a transport-level failure up to twice with a short backoff.
    // This flaky network throws "error sending request" / connect stalls
    // intermittently; one clean re-dial almost always succeeds.
    let mut last: Option<reqwest::Error> = None;
    for attempt in 0..3 {
        if attempt > 0 {
            let backoff = 250 * attempt as u64;
            eprintln!(
                "⚠️ anthropic send failed (attempt {attempt}), retrying in {backoff}ms: {}",
                last.as_ref().map(|e| e.to_string()).unwrap_or_default()
            );
            tokio::time::sleep(Duration::from_millis(backoff)).await;
        }
        match send().await {
            Ok(r) => return Ok(r),
            Err(e) => last = Some(e),
        }
    }
    Err(last.expect("loop runs at least once"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn some(s: &str) -> Option<String> {
        Some(s.to_string())
    }

    #[test]
    fn anthropic_key_wins_so_existing_setups_do_not_change() {
        let c = credentials_from(some("a"), some("o")).unwrap();
        assert_eq!(c.provider, Provider::Anthropic);
        assert_eq!(c.model(Tier::Simple, "claude-sonnet-4-6"), "claude-sonnet-4-6");
    }

    #[test]
    fn openrouter_only_uses_tiered_models() {
        let c = credentials_from(None, some("o")).unwrap();
        assert_eq!(c.provider, Provider::OpenRouter);
        // Defaults (the env vars are not set in unit tests).
        if std::env::var("OPENROUTER_MODEL").is_err() {
            assert_eq!(c.model(Tier::Simple, "claude-sonnet-4-6"), OPENROUTER_MODEL_SIMPLE);
        }
        if std::env::var("OPENROUTER_MODEL_COMPLEX").is_err() {
            assert_eq!(c.model(Tier::Complex, "claude-opus-5"), OPENROUTER_DIAGRAM_COMPLEX);
        }
    }

    #[test]
    fn no_keys_means_none() {
        assert!(credentials_from(None, None).is_none());
    }
}
