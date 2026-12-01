//! Shared provider clients and models used by the MCP server and companion UIs.

use anyhow::{Context, Result, bail};
use reqwest::Client as HttpClient;
use serde::{Deserialize, Serialize};
use std::time::Duration;

pub mod meshctl {
    use super::*;

    #[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
    pub struct Radio {
        pub id: u64,
        pub name: String,
        pub address: String,
        pub kind: String,
        pub link: String,
        pub enabled: bool,
    }

    #[derive(Clone)]
    pub struct Client {
        http: HttpClient,
        base_url: String,
        token: Option<String>,
    }

    impl Client {
        pub fn new(base_url: &str, token: Option<String>, timeout: Duration) -> Result<Self> {
            let base_url = base_url.trim_end_matches('/').to_owned();
            let parsed = reqwest::Url::parse(&base_url).context("invalid meshctl URL")?;
            if !matches!(parsed.scheme(), "http" | "https") {
                bail!("meshctl URL must use http or https")
            }
            Ok(Self {
                http: HttpClient::builder()
                    .timeout(timeout.max(Duration::from_millis(1)))
                    .build()?,
                base_url,
                token,
            })
        }

        pub async fn list_radios(&self) -> Result<Vec<Radio>> {
            let mut request = self.http.get(format!("{}/api/v1/radios", self.base_url));
            if let Some(token) = &self.token {
                request = request.header("x-meshctl-token", token);
            }
            let response = request.send().await.context("requesting meshctl radios")?;
            let status = response.status();
            let body = response
                .text()
                .await
                .context("reading meshctl radios response")?;
            if !status.is_success() {
                bail!("meshctl returned {status}: {body}")
            }
            serde_json::from_str(&body).context("decoding meshctl radios response")
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use wiremock::{
            Mock, MockServer, ResponseTemplate,
            matchers::{header, method, path},
        };

        #[test]
        fn validates_http_urls() {
            assert!(Client::new("http://127.0.0.1:7434", None, Duration::from_secs(1)).is_ok());
            assert!(Client::new("file:///tmp/mesh", None, Duration::from_secs(1)).is_err());
        }

        #[tokio::test]
        async fn lists_radios_with_authentication() {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .and(path("/api/v1/radios"))
                .and(header("x-meshctl-token", "secret"))
                .respond_with(ResponseTemplate::new(200).set_body_json(vec![Radio {
                    id: 1,
                    name: "lab".into(),
                    address: "127.0.0.1".into(),
                    kind: "meshtastic".into(),
                    link: "connected".into(),
                    enabled: true,
                }]))
                .mount(&server)
                .await;
            let client =
                Client::new(&server.uri(), Some("secret".into()), Duration::from_secs(1)).unwrap();
            let radios = client.list_radios().await.unwrap();
            assert_eq!(radios[0].name, "lab");
        }
    }
}
