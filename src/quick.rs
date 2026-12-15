use reqwest::{Client, StatusCode, header};
use serde_json::{Value, json};
use std::time::Duration;

const ROOT: &str = "https://apis.roblox.com/auth-token-service/v1/login/";
pub const BROWSER_URL: &str = "https://www.roblox.com/crossdevicelogin/ConfirmCode";
const CODE_MIN: usize = 4;
const CODE_MAX: usize = 12;
const DEFAULT_LIFE_SECS: i64 = 120;
const CANCEL_WAIT_SECS: u64 = 5;
const TIMEOUT_SECS: u64 = 25;

pub struct QuickLogin {
    http: Client,
    csrf: String,
    code: String,
    key: String,
    pub expires: chrono::DateTime<chrono::Utc>,
}

impl QuickLogin {
    pub fn new() -> Self {
        let http = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(TIMEOUT_SECS))
            .user_agent("Orbit/0.1")
            .build()
            .expect("http client");
        Self {
            http,
            csrf: String::new(),
            code: String::new(),
            key: String::new(),
            expires: chrono::Utc::now(),
        }
    }

    async fn post(&mut self, url: &str, body: Value) -> Result<reqwest::Response, String> {
        for attempt in 0..2 {
            let mut req = self
                .http
                .post(url)
                .header(header::REFERER, "https://www.roblox.com/")
                .json(&body);
            if !self.csrf.is_empty() {
                req = req.header("x-csrf-token", &self.csrf);
            }
            let response = req.send().await.map_err(|_| {
                "Could not connect to Roblox. Try again or use the Orbit browser window."
                    .to_string()
            })?;
            if attempt == 0 && response.status() == StatusCode::FORBIDDEN {
                if let Some(token) = response
                    .headers()
                    .get("x-csrf-token")
                    .and_then(|v| v.to_str().ok())
                {
                    self.csrf = token.to_string();
                    continue;
                }
            }
            if !response.status().is_success() {
                let status = response.status().as_u16();
                return Err(if status == 400 {
                    "This Quick Login code expired or was rejected. Start again, or use the Orbit browser window.".into()
                } else {
                    format!(
                        "Roblox Quick Login returned HTTP {status}. Retry, or use the Orbit browser window."
                    )
                });
            }
            return Ok(response);
        }
        Err("Roblox Quick Login could not start.".into())
    }

    pub async fn create(&mut self) -> Result<String, String> {
        let data: Value = self
            .post(&format!("{ROOT}create"), json!({}))
            .await?
            .json()
            .await
            .unwrap_or_default();
        self.code = data["code"].as_str().unwrap_or("").to_string();
        self.key = data["privateKey"].as_str().unwrap_or("").to_string();
        if !(CODE_MIN..=CODE_MAX).contains(&self.code.len())
            || !self.code.chars().all(|c| c.is_ascii_alphanumeric())
            || self.key.is_empty()
        {
            return Err("Roblox did not return a valid Quick Login code.".into());
        }
        self.expires = data["expirationTime"]
            .as_str()
            .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok())
            .map(|t| t.to_utc())
            .unwrap_or_else(|| chrono::Utc::now() + chrono::Duration::seconds(DEFAULT_LIFE_SECS));
        Ok(self.code.clone())
    }

    pub async fn status(&mut self) -> Result<String, String> {
        if self.code.is_empty() {
            return Err("Start Quick Login first.".into());
        }
        let body = json!({ "code": self.code, "privateKey": self.key });
        let data: Value = self
            .post(&format!("{ROOT}status"), body)
            .await?
            .json()
            .await
            .unwrap_or_default();
        Ok(data["status"].as_str().unwrap_or("Unknown").to_string())
    }

    pub async fn redeem(&mut self) -> Result<String, String> {
        if self.status().await? != "Validated" {
            return Err("Approve the code in Roblox before adding this account.".into());
        }
        let body = json!({ "ctype": "AuthToken", "cvalue": self.code, "password": self.key });
        let response = self.post("https://auth.roblox.com/v2/login", body).await?;
        let cookie = response.headers().get_all(header::SET_COOKIE).iter().filter_map(|v| v.to_str().ok())
            .find_map(|h| h.strip_prefix(".ROBLOSECURITY=").map(|rest| rest.split(';').next().unwrap_or("").to_string()))
            .filter(|c| !c.is_empty())
            .ok_or("Roblox did not finish signing in. Complete verification using the Orbit browser window instead.")?;
        self.key.clear();
        crate::models::clean_cookie(&cookie)
    }

    pub async fn cancel(&mut self) {
        if self.code.is_empty() || self.key.is_empty() {
            return;
        }
        let code = self.code.clone();
        let _ = tokio::time::timeout(
            Duration::from_secs(CANCEL_WAIT_SECS),
            self.post(&format!("{ROOT}cancel"), json!({ "code": code })),
        )
        .await;
        self.code.clear();
        self.key.clear();
    }
}
