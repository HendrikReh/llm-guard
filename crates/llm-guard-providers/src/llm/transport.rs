//! Shared transport for serialized provider requests, including preview sends.
use super::LlmSettings;
use anyhow::{anyhow, bail, ensure, Context, Result};
use reqwest::{Client, Request, Url};
use std::{
    net::{IpAddr, Ipv4Addr, SocketAddr},
    time::Duration,
};

const MAX_RESPONSE: usize = 1024 * 1024;
pub(super) const MAX_RETRIES: u32 = 2;

pub(super) fn validate_endpoint(value: &str, private_http: bool) -> Result<()> {
    let url = Url::parse(value).context("invalid provider URL")?;
    ensure!(
        matches!(url.scheme(), "http" | "https")
            && url.host().is_some()
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none(),
        "use an HTTP(S) base URL without credentials, query or fragment"
    );
    if url.scheme() == "https" || url.host_str() == Some("localhost") {
        return Ok(());
    }
    // Never use DNS to grant an HTTP exception. Parse the URL's canonical
    // address, including bracketed IPv6 and IPv4-mapped IPv6.
    let ip = url
        .host_str()
        .unwrap_or_default()
        .trim_matches(['[', ']'])
        .parse::<IpAddr>()
        .map_err(|_| anyhow!("use HTTPS for named provider hosts"))?
        .to_canonical();
    let private = match ip {
        IpAddr::V4(ip) => ip.is_private(),
        IpAddr::V6(ip) => ip.is_unique_local(),
    };
    ensure!(
        ip.is_loopback() || (private && private_http),
        "use HTTPS or loopback, or explicitly allow HTTP for this private IP"
    );
    Ok(())
}

pub(super) fn validate_timeout(timeout: Option<u64>) -> Result<()> {
    if let Some(seconds) = timeout {
        ensure!(
            seconds > 0
                && std::time::Instant::now()
                    .checked_add(Duration::from_secs(seconds))
                    .is_some(),
            "timeout_secs must be positive and representable"
        );
    }
    Ok(())
}

pub(super) fn validate(settings: &LlmSettings) -> Result<()> {
    validate_timeout(settings.timeout_secs)?;
    ensure!(
        settings.max_retries <= MAX_RETRIES,
        "max_retries must be 0, 1 or 2"
    );
    if let Some(base) = &settings.endpoint {
        validate_endpoint(base, settings.private_http_endpoint.as_ref() == Some(base))?;
    }
    Ok(())
}

pub(super) fn client(settings: &LlmSettings) -> Result<Client> {
    validate(settings)?;
    let mut builder = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .user_agent(concat!("llm-guard/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(
            settings.timeout_secs.unwrap_or(super::DEFAULT_TIMEOUT_SECS),
        ))
        .resolve("localhost", SocketAddr::from((Ipv4Addr::LOCALHOST, 0)));
    let base = settings
        .endpoint
        .as_deref()
        .or_else(|| settings.provider_kind().ok()?.default_endpoint());
    if base.is_some_and(|url| url.trim().to_ascii_lowercase().starts_with("http:")) {
        // A system HTTP proxy must never receive local prompts or credentials.
        builder = builder.no_proxy();
    }
    builder
        .build()
        .map_err(|_| anyhow!("could not build provider client"))
}

pub(super) async fn execute(
    http: &Client,
    request: &Request,
    mut retries: u32,
    api: &str,
) -> Result<Vec<u8>> {
    let mut delay = Duration::from_millis(200);
    loop {
        let attempt = request.try_clone().context("could not copy request")?;
        match http.execute(attempt).await {
            Ok(mut response) if response.status().is_success() => {
                if response
                    .content_length()
                    .is_some_and(|n| n > MAX_RESPONSE as u64)
                {
                    bail!("provider response exceeds 1 MiB");
                }
                let mut body = Vec::new();
                while let Some(chunk) = response.chunk().await.map_err(|e| {
                    if e.is_timeout() {
                        anyhow!("provider request timed out")
                    } else {
                        anyhow!("could not read provider response")
                    }
                })? {
                    ensure!(
                        chunk.len() <= MAX_RESPONSE - body.len(),
                        "provider response exceeds 1 MiB"
                    );
                    body.extend_from_slice(&chunk);
                }
                return Ok(body);
            }
            Ok(response) => {
                let status = response.status();
                if retries == 0 || !(status.is_server_error() || status.as_u16() == 429) {
                    bail!("{api} API error ({status})");
                }
            }
            Err(e) if retries == 0 || !(e.is_connect() || e.is_timeout()) => {
                if e.is_timeout() {
                    bail!("provider request timed out");
                }
                bail!("provider request failed");
            }
            Err(_) => {}
        }
        retries -= 1;
        tokio::time::sleep(delay).await;
        delay *= 2;
    }
}
