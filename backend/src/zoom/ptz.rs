//! Bounded VAPIX PTZ requests to a single video channel.

use std::{
    num::NonZeroU32,
    sync::LazyLock,
    time::{Duration, Instant},
};

use http_auth::{PasswordClient, PasswordParams};
use percent_encoding::percent_decode_str;
use reqwest::{
    Client, RequestBuilder, Response, StatusCode,
    header::{AUTHORIZATION, HeaderValue, WWW_AUTHENTICATE},
};
use url::{Host, Position, Url};

use super::{Error, tls};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(3);

// Reqwest pools connections by origin. Credentials stay on each request.
static HTTP: LazyLock<Result<Client, Error>> = LazyLock::new(|| Ok(client_builder().build()?));
static LOCAL_AXIS: LazyLock<Result<Client, Error>> = LazyLock::new(|| {
    let config = tls::config().map_err(|_| Error::Unreachable)?;
    Ok(client_builder().tls_backend_preconfigured(config).build()?)
});

fn client_builder() -> reqwest::ClientBuilder {
    Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .timeout(REQUEST_TIMEOUT)
}

/// Camera control endpoint and the original userinfo for challenge-based authentication.
pub struct Ptz {
    client: &'static Client,
    endpoint: Url,
    username: String,
    password: String,
    challenge: Option<PasswordClient>,
}

impl Ptz {
    pub fn new(rtsp_url: &str, control_url: Option<&str>) -> Result<Self, Error> {
        let stream = Url::parse(rtsp_url).map_err(|_| Error::InvalidEndpoint)?;
        if stream.scheme() != "rtsp" || !stream.has_host() {
            return Err(Error::InvalidEndpoint);
        }
        let mut channels = stream.query_pairs().filter(|(key, _)| key == "camera");
        let channel = channels
            .next()
            .map(|(_, value)| value.parse::<NonZeroU32>())
            .transpose()
            .map_err(|_| Error::InvalidEndpoint)?
            .unwrap_or(NonZeroU32::MIN);
        if channels.next().is_some() {
            return Err(Error::InvalidEndpoint);
        }
        let mut endpoint = match control_url {
            Some(origin) => Url::parse(origin),
            None => Url::parse(&format!(
                "https://{}",
                &stream[Position::BeforeUsername..Position::AfterHost]
            )),
        }
        .map_err(|_| Error::InvalidEndpoint)?;
        if !matches!(endpoint.scheme(), "http" | "https")
            || !endpoint.has_host()
            || endpoint.path() != "/"
            || endpoint.query().is_some()
            || endpoint.fragment().is_some()
        {
            return Err(Error::InvalidEndpoint);
        }

        // reqwest converts URL userinfo to preemptive Basic auth. Keep it off the request URL.
        let decode = |s: &str| {
            percent_decode_str(s)
                .decode_utf8()
                .map(|s| s.into_owned())
                .map_err(|_| Error::InvalidEndpoint)
        };
        let username = decode(endpoint.username())?;
        let password = decode(endpoint.password().unwrap_or_default())?;
        endpoint
            .set_password(None)
            .map_err(|_| Error::InvalidEndpoint)?;
        endpoint
            .set_username("")
            .map_err(|_| Error::InvalidEndpoint)?;
        endpoint.set_path("/axis-cgi/com/ptz.cgi");
        endpoint
            .query_pairs_mut()
            .append_pair("camera", &channel.to_string());
        let client = match (control_url, endpoint.host()) {
            (None, Some(Host::Ipv4(ip))) if ip.is_private() => &LOCAL_AXIS,
            _ => &HTTP,
        };
        Ok(Self {
            client: client.as_ref().map_err(|_| Error::Unreachable)?,
            endpoint,
            username,
            password,
            challenge: None,
        })
    }

    /// Send a PTZ command with at most one authentication challenge. Require the exact
    /// success status because rejected Axis movements can return HTTP 200.
    pub async fn get(
        &mut self,
        command: &str,
        value: &str,
        expected: StatusCode,
    ) -> Result<Response, Error> {
        let mut url = self.endpoint.clone();
        url.query_pairs_mut().append_pair(command, value);
        let started = Instant::now();
        let mut response = self.request(&url)?.send().await?;
        if response.status() == StatusCode::UNAUTHORIZED
            && !(self.username.is_empty() && self.password.is_empty())
        {
            self.challenge = Some(
                PasswordClient::try_from(response.headers().get_all(WWW_AUTHENTICATE))
                    .map_err(|_| Error::PermissionDenied)?,
            );
            response = self
                .request(&url)?
                .timeout(REQUEST_TIMEOUT.saturating_sub(started.elapsed()))
                .send()
                .await?;
        }
        match response.status() {
            status if status == expected => Ok(response),
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Err(Error::PermissionDenied),
            _ => Err(Error::Rejected),
        }
    }

    // Share the negotiated challenge between the capability check and movement.
    // Digest signs each command URI separately and increments its nonce count.
    fn request(&mut self, url: &Url) -> Result<RequestBuilder, Error> {
        let request = self.client.get(url.clone());
        let Some(challenge) = &mut self.challenge else {
            return Ok(request);
        };
        if matches!(challenge, PasswordClient::Basic(_)) && url.scheme() != "https" {
            return Err(Error::PermissionDenied);
        }
        let authorization = challenge
            .respond(&PasswordParams {
                username: &self.username,
                password: &self.password,
                uri: &url[Position::BeforePath..],
                method: "GET",
                body: Some(&[]),
            })
            .map_err(|_| Error::PermissionDenied)?;
        let mut header =
            HeaderValue::try_from(authorization).map_err(|_| Error::PermissionDenied)?;
        header.set_sensitive(true);
        Ok(request.header(AUTHORIZATION, header))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_implicit_private_ipv4_endpoints_use_the_axis_client() {
        let private = "rtsp://192.168.1.10/video";
        for (stream, control, expected) in [
            (private, None, &LOCAL_AXIS),
            (private, Some("https://192.168.1.10"), &HTTP),
            ("rtsp://203.0.113.1/video", None, &HTTP),
            ("rtsp://cam.local/video", None, &HTTP),
            ("rtsp://[::1]/video", None, &HTTP),
        ] {
            let ptz = Ptz::new(stream, control).unwrap();
            assert!(std::ptr::eq(ptz.client, expected.as_ref().unwrap()));
        }
    }

    #[test]
    fn resolves_channel_and_keeps_credentials_with_their_origin() {
        let stream = "rtsp://user:p%40ss@[::1]:8554/video?camera=2";
        let default = Ptz::new(stream, None).unwrap();
        assert_eq!(
            default.endpoint.as_str(),
            "https://[::1]/axis-cgi/com/ptz.cgi?camera=2"
        );
        assert_eq!(
            (default.username.as_str(), default.password.as_str()),
            ("user", "p@ss")
        );
        let separate = Ptz::new(stream, Some("http://localhost:8080")).unwrap();
        assert_eq!(
            separate.endpoint.as_str(),
            "http://localhost:8080/axis-cgi/com/ptz.cgi?camera=2"
        );
        assert!(separate.username.is_empty() && separate.password.is_empty());
    }
}
