use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use reqwest::{Client, Method, Response, Url, redirect};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::error::{Error, IslesError, Result};

const COMPONENT: &AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'.').remove(b'_').remove(b'~');

/// No query, or no body.
pub(crate) const NONE: Option<&()> = None;

/// Sends requests to the API with its key.
#[derive(Clone)]
pub(crate) struct Transport(Arc<Inner>);

struct Inner {
    http: Client,
    /// Opens WebSockets, which need HTTP/1.1.
    sockets: Client,
    url: String,
    key: Option<String>,
    timeout: Duration,
}

#[derive(Deserialize)]
struct Failure {
    error: Problem,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Problem {
    code: Option<String>,
    message: Option<String>,
    request_id: Option<String>,
    retry_after: Option<u64>,
    units_limit: Option<i64>,
}

impl fmt::Debug for Transport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Transport")
            .field("url", &self.0.url)
            .finish_non_exhaustive()
    }
}

/// Percent-encode one component of a URL's path or query.
pub(crate) fn encode(value: &str) -> String {
    utf8_percent_encode(value, COMPONENT).to_string()
}

/// Encode a value as one component of a path.
pub(crate) fn part(value: impl fmt::Display) -> Result<String> {
    let value = value.to_string();
    if matches!(value.as_str(), "" | "." | "..") {
        return Err(Error::new("invalid", "invalid URL path component"));
    }
    Ok(encode(&value))
}

/// Return the origin if credentials sent to it are encrypted. Plain HTTP passes only for this computer.
pub(crate) fn require_https(raw: &str, what: &str) -> Result<String> {
    let safe = Url::parse(raw).ok().filter(|url| {
        let local = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
        (url.scheme() == "https" || (local && url.scheme() == "http"))
            && url.path() == "/"
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none()
    });
    match safe {
        Some(url) => Ok(url.origin().ascii_serialization()),
        None => Err(Error::new(
            "invalid",
            format!("{what} requires an https origin or localhost"),
        )),
    }
}

/// The error for a request that got no response.
pub(crate) fn unreachable(error: &reqwest::Error, what: &str) -> Error {
    if error.is_timeout() {
        return Error::new("timeout", format!("{what} did not answer in time"));
    }
    let mut message = format!("could not reach {what}");
    // reqwest puts the reason, such as a refused connection, in the innermost source.
    let mut source = std::error::Error::source(error);
    while let Some(cause) = source {
        source = cause.source();
        if source.is_none() {
            message += &format!(": {cause}");
        }
    }
    Error::new("unreachable", message)
}

impl Transport {
    pub(crate) fn new(url: &str, key: Option<String>, timeout: Duration) -> Result<Self> {
        let url = require_https(url, "the API URL")?;
        let client = || {
            Client::builder()
                .user_agent(concat!("isles-rust/", env!("CARGO_PKG_VERSION")))
                .connect_timeout(Duration::from_secs(30))
                .tcp_keepalive(Duration::from_secs(30))
                // Neither the API nor a node redirects, and a credential must not follow one to another host.
                .redirect(redirect::Policy::none())
        };
        let built = |error: reqwest::Error| Error::new("invalid", format!("could not set up HTTP: {error}"));
        Ok(Self(Arc::new(Inner {
            http: client().build().map_err(built)?,
            sockets: client().http1_only().build().map_err(built)?,
            url,
            key,
            timeout,
        })))
    }

    pub(crate) fn url(&self) -> &str {
        &self.0.url
    }

    pub(crate) fn http(&self) -> &Client {
        &self.0.http
    }

    pub(crate) fn sockets(&self) -> &Client {
        &self.0.sockets
    }

    pub(crate) fn timeout(&self) -> Duration {
        self.0.timeout
    }

    async fn request<Q, B>(&self, method: Method, path: &str, query: Option<&Q>, body: Option<&B>) -> Result<Response>
    where
        Q: Serialize + ?Sized,
        B: Serialize + ?Sized,
    {
        let Some(key) = &self.0.key else {
            return Err(Error::new(
                "unauthorized",
                "no API key: set ISLES_API_KEY or pass api_key",
            ));
        };
        let mut request = self
            .0
            .http
            .request(method, format!("{}{path}", self.0.url))
            .bearer_auth(key)
            .timeout(self.0.timeout);
        if let Some(query) = query {
            request = request.query(query);
        }
        if let Some(body) = body {
            request = request.json(body);
        }
        let response = request.send().await.map_err(|error| unreachable(&error, &self.0.url))?;
        if response.status().is_success() {
            return Ok(response);
        }
        Err(failure(response).await)
    }

    pub(crate) async fn send<Q, B, T>(
        &self,
        method: Method,
        path: &str,
        query: Option<&Q>,
        body: Option<&B>,
    ) -> Result<T>
    where
        Q: Serialize + ?Sized,
        B: Serialize + ?Sized,
        T: DeserializeOwned,
    {
        let response = self.request(method, path, query, body).await?;
        let status = response.status().as_u16();
        let body = response
            .bytes()
            .await
            .map_err(|error| unreachable(&error, &self.0.url))?;
        serde_json::from_slice(&body)
            .map_err(|error| Error::refused("api_error", format!("unexpected API response: {error}"), status))
    }

    pub(crate) async fn send_empty<Q, B>(
        &self,
        method: Method,
        path: &str,
        query: Option<&Q>,
        body: Option<&B>,
    ) -> Result<()>
    where
        Q: Serialize + ?Sized,
        B: Serialize + ?Sized,
    {
        self.request(method, path, query, body).await.map(drop)
    }
}

/// The error in an API response.
async fn failure(response: Response) -> Error {
    let status = response.status();
    let header = response.headers().get("x-request-id");
    let traced = header.and_then(|id| id.to_str().ok()).map(str::to_owned);
    let text = response.text().await.unwrap_or_default();
    let problem = serde_json::from_str::<Failure>(&text).map(|failure| failure.error);
    let structured = problem.is_ok();
    let problem = problem.unwrap_or_default();
    let reason = || {
        let text = text.trim();
        let text = if structured { "" } else { text };
        let fallback = status.canonical_reason().unwrap_or("request failed");
        if text.is_empty() { fallback } else { text }.to_owned()
    };
    Error::Isles(IslesError {
        code: problem.code.unwrap_or_else(|| "api_error".into()),
        message: problem.message.unwrap_or_else(reason),
        status: status.as_u16(),
        request_id: problem.request_id.or(traced),
        retry_after: problem.retry_after,
        units_limit: problem.units_limit,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credentials_need_https_except_on_this_computer() {
        for url in [
            "http://api.example",
            "https://user@host",
            "https://host/path",
            "https://host?a=b",
            "ftp://localhost",
            "nonsense",
        ] {
            assert_eq!(require_https(url, "x").unwrap_err().code(), "invalid", "{url}");
        }
        assert_eq!(
            require_https("http://localhost:8080/", "x").unwrap(),
            "http://localhost:8080"
        );
        assert_eq!(require_https("http://[::1]:5888", "x").unwrap(), "http://[::1]:5888");
        assert_eq!(
            require_https("https://api.example", "x").unwrap(),
            "https://api.example"
        );
    }

    #[test]
    fn path_parts_are_one_component() {
        assert_eq!(part("a/b c%").unwrap(), "a%2Fb%20c%25");
        assert_eq!(part(8080).unwrap(), "8080");
        for value in ["", ".", ".."] {
            assert!(part(value).is_err());
        }
    }
}
