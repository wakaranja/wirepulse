use laravel::http::client::{self, Client, PendingRequest, Response, reqwest};
use laravel::prelude::*;

use super::PollError;

/// HTTP clients for routers. They never follow redirects, so a router can't send the hub's
/// credentials elsewhere, and they ignore any proxy set for the hub.
pub struct Http {
    strict: Client,
    lenient: Client,
}

impl Http {
    pub fn new() -> Self {
        Self {
            strict: build(false),
            lenient: build(true),
        }
    }

    pub fn client(&self, accept_invalid_certs: bool) -> &Client {
        if accept_invalid_certs {
            &self.lenient
        } else {
            &self.strict
        }
    }
}

fn build(accept_invalid_certs: bool) -> Client {
    Client::new()
        .timeout(5.seconds())
        .connect_timeout(3.seconds())
        .user_agent("WirePulse")
        .configure_transport(move |transport| {
            transport
                .redirect(reqwest::redirect::Policy::none())
                .no_proxy()
                .danger_accept_invalid_certs(accept_invalid_certs)
        })
}

pub async fn send(request: PendingRequest) -> Result<Response, PollError> {
    let response = request.await.map_err(explain)?;
    if response.redirect() {
        let target = response.header("location").unwrap_or("another address");
        return Err(PollError::Redirect(target.chars().take(120).collect()));
    }
    Ok(response)
}

fn explain(error: client::Error) -> PollError {
    let mut text = error.to_string();
    let mut source = std::error::Error::source(&error);
    while let Some(inner) = source {
        text.push_str(&inner.to_string());
        source = inner.source();
    }
    match error {
        client::Error::Connection(error) if error.is_timeout() => PollError::Timeout,
        client::Error::Connection(_) if text.to_lowercase().contains("certificate") => PollError::Certificate,
        client::Error::Connection(_) => PollError::Unreachable,
        other => PollError::Other(other.to_string()),
    }
}

/// Turn what the user typed into a base URL. Plain HTTP when no scheme is given.
pub fn base_url(address: &str) -> Option<String> {
    let address = address.trim();
    let url = if address.contains("://") {
        address.to_string()
    } else {
        format!("http://{address}")
    };
    let url = reqwest::Url::parse(&url).ok()?;
    let plain = matches!(url.scheme(), "http" | "https")
        && url.host_str().is_some()
        && url.username().is_empty()
        && url.password().is_none()
        && url.path() == "/"
        && url.query().is_none()
        && url.fragment().is_none();
    plain.then(|| url.as_str().trim_end_matches('/').to_string())
}

#[cfg(test)]
mod tests {
    use super::base_url;

    #[test]
    fn addresses_become_base_urls() {
        assert_eq!(base_url(" 192.168.1.1 ").as_deref(), Some("http://192.168.1.1"));
        assert_eq!(
            base_url("https://router.lan:8443/").as_deref(),
            Some("https://router.lan:8443")
        );
        assert_eq!(base_url("ftp://192.168.1.1"), None);
        assert_eq!(base_url("http://root:pw@192.168.1.1"), None);
        assert_eq!(base_url("192.168.1.1/cgi-bin"), None);
        assert_eq!(base_url(""), None);
    }
}
