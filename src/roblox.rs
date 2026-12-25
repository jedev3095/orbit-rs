use crate::limits::*;
use crate::models::{Game, clean_cookie};
use reqwest::{Client, Method, StatusCode, header};
use serde_json::{Value, json};
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct ApiError {
    pub status: u16,
    pub message: String,
}

impl ApiError {
    pub fn plain(message: impl Into<String>) -> Self {
        Self {
            status: 0,
            message: message.into(),
        }
    }
    pub fn requires_login(&self) -> bool {
        self.status == 401
    }
    pub fn rate_limited(&self) -> bool {
        self.status == 429
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl From<ApiError> for String {
    fn from(e: ApiError) -> String {
        e.message
    }
}

impl From<String> for ApiError {
    fn from(message: String) -> Self {
        Self::plain(message)
    }
}

impl From<reqwest::Error> for ApiError {
    fn from(e: reqwest::Error) -> Self {
        Self::plain(if e.is_timeout() {
            "Roblox did not answer in time. Retry in a moment."
        } else {
            "Could not reach Roblox. Check your connection and retry."
        })
    }
}

type Api<T> = Result<T, ApiError>;

pub struct Response {
    pub headers: header::HeaderMap,
    pub body: Value,
}

#[derive(Clone)]
pub struct RobloxApi {
    http: Client,
}

pub struct Identity {
    pub user_id: i64,
    pub username: String,
    pub display_name: String,
}

pub struct PlacePage {
    pub games: Vec<Game>,
    pub next_page_token: String,
    pub session_id: String,
}

fn allowed(url: &url::Url) -> bool {
    url.scheme() == "https"
        && url
            .host_str()
            .is_some_and(|h| h == "roblox.com" || h.ends_with(".roblox.com"))
}

fn enc(value: &str) -> String {
    url::form_urlencoded::byte_serialize(value.as_bytes()).collect()
}

impl RobloxApi {
    pub fn new() -> Self {
        let http = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(HTTP_TIMEOUT_SECS))
            .user_agent("Orbit/0.1")
            .build()
            .expect("http client");
        Self { http }
    }

    async fn check(response: reqwest::Response) -> Api<reqwest::Response> {
        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }
        let code = status.as_u16();
        if status == StatusCode::UNAUTHORIZED {
            return Err(ApiError { status: code, message: "Roblox rejected the saved session (HTTP 401). Sign in again using Add account → Sign in with Roblox, then choose Use this account. Your existing account entry will be refreshed.".into() });
        }
        if code == 429 {
            return Err(ApiError {
                status: code,
                message: "Roblox is rate limiting requests. Wait a moment and retry.".into(),
            });
        }
        if status == StatusCode::FORBIDDEN && response.headers().contains_key("rblx-challenge-id") {
            return Err(ApiError { status: code, message: "Roblox requires account verification (HTTP 403). Sign in and complete verification in the Roblox browser, then refresh this account.".into() });
        }
        let text = response.text().await.unwrap_or_default();
        let message = serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|v| v["errors"][0]["message"].as_str().map(str::to_string))
            .unwrap_or_default();
        Err(ApiError {
            status: code,
            message: format!("Roblox returned {code}. {message}")
                .trim()
                .to_string(),
        })
    }

    pub async fn public(&self, url: &str) -> Api<Value> {
        let response = Self::check(self.http.get(url).send().await?).await?;
        Ok(response.json::<Value>().await.unwrap_or_else(|_| json!({})))
    }

    fn request(
        &self,
        url: &str,
        method: &Method,
        cookie: &str,
        body: Option<&Value>,
        csrf: Option<&str>,
    ) -> Api<reqwest::RequestBuilder> {
        let parsed = url::Url::parse(url).map_err(|_| ApiError::plain("Invalid URL."))?;
        if !allowed(&parsed) {
            return Err(ApiError::plain("Only Roblox HTTPS endpoints are allowed."));
        }
        let cookie = clean_cookie(cookie)?;
        let mut req = self
            .http
            .request(method.clone(), parsed)
            .header(header::COOKIE, format!(".ROBLOSECURITY={cookie}"))
            .header(header::REFERER, "https://www.roblox.com/");
        if let Some(token) = csrf {
            req = req.header("X-CSRF-TOKEN", token);
        }
        req = match body {
            Some(b) => req.json(b),
            None => {
                if *method == Method::GET {
                    req
                } else {
                    req.header(header::CONTENT_LENGTH, 0)
                }
            }
        };
        Ok(req)
    }

    pub async fn send(
        &self,
        cookie: &str,
        url: &str,
        method: Method,
        body: Option<Value>,
    ) -> Api<reqwest::Response> {
        let mut response = self
            .request(url, &method, cookie, body.as_ref(), None)?
            .send()
            .await?;
        if response.status() == StatusCode::FORBIDDEN {
            if let Some(csrf) = response
                .headers()
                .get("x-csrf-token")
                .and_then(|v| v.to_str().ok())
                .map(str::to_string)
            {
                response = self
                    .request(url, &method, cookie, body.as_ref(), Some(&csrf))?
                    .send()
                    .await?;
            }
        }
        Self::check(response).await
    }

    pub async fn auth(
        &self,
        cookie: &str,
        url: &str,
        method: Method,
        body: Option<Value>,
    ) -> Api<Value> {
        let response = self.send(cookie, url, method, body).await?;
        let text = response.text().await.unwrap_or_default();
        Ok(if text.trim().is_empty() {
            json!({})
        } else {
            serde_json::from_str(&text).unwrap_or_else(|_| json!({}))
        })
    }

    pub async fn identify(&self, cookie: &str) -> Api<Identity> {
        let user = self
            .auth(
                cookie,
                "https://users.roblox.com/v1/users/authenticated",
                Method::GET,
                None,
            )
            .await?;
        Ok(Identity {
            user_id: user["id"].as_i64().ok_or_else(|| {
                ApiError::plain("Roblox returned an unexpected account response.")
            })?,
            username: user["name"].as_str().unwrap_or("").to_string(),
            display_name: user["displayName"].as_str().unwrap_or("").to_string(),
        })
    }

    pub async fn refresh(
        &self,
        cookie: &str,
        user_id: i64,
    ) -> Api<(Identity, String, Option<i64>, String)> {
        let identity = self.identify(cookie).await?;
        if identity.user_id != user_id {
            return Err(ApiError::plain(
                "This saved session belongs to another account. Refresh the selected account's sign-in.",
            ));
        }
        let robux = self
            .auth(
                cookie,
                &format!("https://economy.roblox.com/v1/users/{user_id}/currency"),
                Method::GET,
                None,
            )
            .await
            .ok()
            .and_then(|v| v["robux"].as_i64());
        let thumbnail = self.public(&format!("https://thumbnails.roblox.com/v1/users/avatar-headshot?userIds={user_id}&size=150x150&format=Png&isCircular=false")).await.ok()
            .and_then(|v| v["data"][0]["imageUrl"].as_str().map(str::to_string)).unwrap_or_default();
        let status = match self
            .auth(
                cookie,
                "https://presence.roblox.com/v1/presence/users",
                Method::POST,
                Some(json!({ "userIds": [user_id] })),
            )
            .await
        {
            Ok(v) => match v["userPresences"][0]["userPresenceType"].as_i64() {
                Some(1) => "Online",
                Some(2) => "In game",
                Some(3) => "In Studio",
                _ => "Offline",
            },
            Err(_) => "Offline",
        };
        Ok((identity, status.to_string(), robux, thumbnail))
    }

    pub async fn ticket(&self, cookie: &str, expected_user: i64) -> Api<String> {
        let identity = self.identify(cookie).await?;
        if identity.user_id != expected_user {
            return Err(ApiError::plain(
                "This saved session belongs to a different Roblox account. Sign in again to refresh the correct account.",
            ));
        }
        let response = self
            .send(
                cookie,
                "https://auth.roblox.com/v1/authentication-ticket/",
                Method::POST,
                Some(json!({})),
            )
            .await?;
        let ticket = response
            .headers()
            .get("rbx-authentication-ticket")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string)
            .ok_or_else(|| {
                ApiError::plain("Roblox did not issue a launch ticket. Sign in again.")
            })?;
        if ticket.is_empty()
            || ticket.len() > MAX_TICKET_LEN
            || !ticket
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_.=+/".contains(c))
        {
            return Err(ApiError::plain(
                "Roblox returned an unexpected launch ticket. Sign in again.",
            ));
        }
        Ok(ticket)
    }

    pub async fn private_server(
        &self,
        cookie: &str,
        user: i64,
        place: i64,
        input: &crate::launch::PrivateServerInput,
    ) -> Api<crate::launch::PrivateServer> {
        use crate::launch::{PrivateServer, PrivateServerInput};
        if self.identify(cookie).await?.user_id != user {
            return Err(ApiError::plain(
                "The saved session belongs to another account. Refresh its sign-in.",
            ));
        }
        let mut link = String::new();
        let mut server_id = None;
        match input {
            PrivateServerInput::Access(code) => {
                return Ok(PrivateServer {
                    access_code: code.clone(),
                    link_code: link,
                });
            }
            PrivateServerInput::Link(code) => link = code.clone(),
            PrivateServerInput::Share(code) => {
                let value = self
                    .auth(
                        cookie,
                        "https://apis.roblox.com/sharelinks/v1/resolve-link",
                        Method::POST,
                        Some(json!({"linkId":code,"linkType":"Server"})),
                    )
                    .await
                    .map_err(private_lookup_error)?;
                let invite = private_invite(&value, place)?;
                if let Some(access) = invite.0 {
                    return Ok(PrivateServer {
                        access_code: access,
                        link_code: invite.1.unwrap_or_default(),
                    });
                }
                link = invite.1.unwrap_or_default();
                server_id = invite.2;
            }
        }
        if !link.is_empty() {
            let page = self.private_page(cookie, place, &link).await?;
            if let Some(code) = private_page_access(&page, place) {
                return Ok(PrivateServer {
                    access_code: code,
                    link_code: link,
                });
            }
        }
        if let Some(server_id) = server_id {
            let mut cursor = String::new();
            for _ in 0..3 {
                let url = format!(
                    "https://games.roblox.com/v1/games/{place}/private-servers?limit=100&cursor={}",
                    enc(&cursor)
                );
                let value = self
                    .auth(cookie, &url, Method::GET, None)
                    .await
                    .map_err(private_lookup_error)?;
                for server in value["data"].as_array().into_iter().flatten() {
                    if numeric(&server["id"]) == Some(server_id)
                        || numeric(&server["vipServerId"]) == Some(server_id)
                    {
                        if let Some(code) = server["accessCode"]
                            .as_str()
                            .filter(|s| uuid::Uuid::parse_str(s).is_ok())
                        {
                            return Ok(PrivateServer {
                                access_code: code.into(),
                                link_code: link,
                            });
                        }
                    }
                }
                cursor = value["nextPageCursor"].as_str().unwrap_or("").to_string();
                if cursor.is_empty() {
                    break;
                }
            }
        }
        Err(ApiError::plain(
            "Roblox did not provide access to this private server for the selected account. Check that the invite is current, joining is enabled, and the account is allowed to join.",
        ))
    }

    async fn private_page(&self, cookie: &str, place: i64, link: &str) -> Api<String> {
        let mut url = url::Url::parse(&format!(
            "https://www.roblox.com/games/{place}?privateServerLinkCode={}",
            enc(link)
        ))
        .unwrap();
        for _ in 0..4 {
            let response = self
                .request(url.as_str(), &Method::GET, cookie, None, None)?
                .send()
                .await
                .map_err(|_| {
                    ApiError::plain("Could not reach Roblox to resolve the private-server invite.")
                })?;
            if response.status().is_redirection() {
                let next = response
                    .headers()
                    .get(header::LOCATION)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| url.join(v).ok())
                    .ok_or_else(|| {
                        ApiError::plain("Roblox returned an invalid private-server redirect.")
                    })?;
                if next.scheme() != "https"
                    || !matches!(
                        next.host_str(),
                        Some("www.roblox.com" | "web.roblox.com" | "roblox.com")
                    )
                    || next.port().is_some()
                    || !next.username().is_empty()
                    || next.password().is_some()
                {
                    return Err(ApiError::plain(
                        "Roblox redirected the private-server lookup outside its website.",
                    ));
                }
                url = next;
                continue;
            }
            let mut response = Self::check(response).await.map_err(private_lookup_error)?;
            let mut body = Vec::new();
            while let Some(chunk) = response
                .chunk()
                .await
                .map_err(|_| ApiError::plain("The private-server page could not be read."))?
            {
                if body.len() + chunk.len() > 4 * 1024 * 1024 {
                    return Err(ApiError::plain(
                        "The private-server page was unexpectedly large.",
                    ));
                }
                body.extend_from_slice(&chunk);
            }
            return String::from_utf8(body)
                .map_err(|_| ApiError::plain("Roblox returned an invalid private-server page."));
        }
        Err(ApiError::plain(
            "Roblox redirected the private-server lookup too many times.",
        ))
    }

    pub async fn game(&self, place: i64) -> Api<Game> {
        if place <= 0 {
            return Err(ApiError::plain("Enter a valid place ID."));
        }
        let universe = self
            .public(&format!(
                "https://apis.roblox.com/universes/v1/places/{place}/universe"
            ))
            .await?["universeId"]
            .as_i64()
            .ok_or_else(|| ApiError::plain("Roblox could not find that place."))?;
        let detail = self
            .public(&format!(
                "https://games.roblox.com/v1/games?universeIds={universe}"
            ))
            .await?["data"][0]
            .clone();
        let mut game = Game {
            place_id: place,
            universe_id: universe,
            name: detail["name"]
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| format!("Experience {place}")),
            creator: detail["creator"]["name"].as_str().unwrap_or("").to_string(),
            ..Game::default()
        };
        if let Ok(icons) = self.public(&format!("https://thumbnails.roblox.com/v1/games/icons?universeIds={universe}&returnPolicy=PlaceHolder&size=256x256&format=Png&isCircular=false")).await {
            game.image = icons["data"][0]["imageUrl"].as_str().unwrap_or("").to_string();
        }
        Ok(game)
    }

    pub async fn servers(&self, place: i64, cursor: &str) -> Api<Value> {
        self.public(&format!("https://games.roblox.com/v1/games/{place}/servers/Public?sortOrder=Asc&excludeFullGames=true&limit=25&cursor={}", enc(cursor))).await
    }

    pub async fn search_places(&self, query: &str, cursor: &str, session: &str) -> Api<PlacePage> {
        let query = query.trim();
        let len = query.chars().count();
        if !(MIN_SEARCH_LEN..=MAX_SEARCH_LEN).contains(&len) || cursor.len() > MAX_CURSOR_LEN {
            return Err(ApiError::plain("Search using 2–100 characters."));
        }
        let session_id = uuid::Uuid::parse_str(session)
            .unwrap_or_else(|_| uuid::Uuid::new_v4())
            .to_string();
        let response = self.public(&format!("https://apis.roblox.com/search-api/omni-search?searchQuery={}&pageType=games&sessionId={session_id}&pageToken={}", enc(query), enc(cursor))).await?;
        let mut games: Vec<Game> = vec![];
        'outer: for group in response["searchResults"].as_array().into_iter().flatten() {
            if group["contentGroupType"].as_str() != Some("Game") {
                continue;
            }
            for item in group["contents"].as_array().into_iter().flatten() {
                let place = item["rootPlaceId"].as_i64().unwrap_or(0);
                let universe = item["universeId"].as_i64().unwrap_or(0);
                if place <= 0 || universe <= 0 || games.iter().any(|g| g.place_id == place) {
                    continue;
                }
                games.push(Game {
                    place_id: place,
                    universe_id: universe,
                    name: item["name"].as_str().unwrap_or("Experience").into(),
                    creator: item["creatorName"].as_str().unwrap_or("").into(),
                    players: item["playerCount"].as_i64().unwrap_or(0),
                    ..Game::default()
                });
                if games.len() == MAX_SEARCH_HITS {
                    break 'outer;
                }
            }
        }
        if !games.is_empty() {
            let ids = games
                .iter()
                .map(|g| g.universe_id.to_string())
                .collect::<Vec<_>>()
                .join(",");
            if let Ok(icons) = self.public(&format!("https://thumbnails.roblox.com/v1/games/icons?universeIds={ids}&returnPolicy=PlaceHolder&size=256x256&format=Png&isCircular=false")).await {
                for item in icons["data"].as_array().into_iter().flatten() {
                    if let Some(game) = games.iter_mut().find(|g| Some(g.universe_id) == item["targetId"].as_i64()) { game.image = item["imageUrl"].as_str().unwrap_or("").into(); }
                }
            }
        }
        Ok(PlacePage {
            games,
            next_page_token: response["nextPageToken"].as_str().unwrap_or("").into(),
            session_id,
        })
    }

    pub async fn account_tool(
        &self,
        cookie: &str,
        user_id: i64,
        tool: &str,
        value: &str,
    ) -> Api<Value> {
        let number = || {
            value
                .trim()
                .parse::<i64>()
                .ok()
                .filter(|v| *v > 0)
                .ok_or_else(|| ApiError::plain("Enter a numeric user ID."))
        };
        match tool {
            "balance" => {
                self.auth(
                    cookie,
                    &format!("https://economy.roblox.com/v1/users/{user_id}/currency"),
                    Method::GET,
                    None,
                )
                .await
            }
            "profile" => {
                self.public(&format!("https://users.roblox.com/v1/users/{user_id}"))
                    .await
            }
            "blocked" => {
                self.auth(
                    cookie,
                    "https://accountsettings.roblox.com/v1/users/get-detailed-blocked-users",
                    Method::GET,
                    None,
                )
                .await
            }
            "displayName" => {
                self.auth(
                    cookie,
                    &format!("https://users.roblox.com/v1/users/{user_id}/display-names"),
                    Method::PATCH,
                    Some(json!({ "newDisplayName": value })),
                )
                .await
            }
            "block" | "unblock" => {
                let id = number()?;
                self.auth(
                    cookie,
                    &format!("https://accountsettings.roblox.com/v1/users/{id}/{tool}"),
                    Method::POST,
                    None,
                )
                .await
            }
            "friend" => {
                let id = number()?;
                self.auth(
                    cookie,
                    &format!("https://friends.roblox.com/v1/users/{id}/request-friendship"),
                    Method::POST,
                    None,
                )
                .await
            }
            "quickLogin" => {
                self.auth(
                    cookie,
                    "https://apis.roblox.com/auth-token-service/v1/login/quick-login/authorize",
                    Method::POST,
                    Some(json!({ "code": value })),
                )
                .await
            }
            _ => Err(ApiError::plain("Unknown account tool.")),
        }
    }
}

fn private_lookup_error(error: ApiError) -> ApiError {
    if error.status == 401 || error.status == 429 {
        return error;
    }
    if error.status == 403 {
        return ApiError{status:403,message:"Roblox requires verification or does not allow this account to resolve the private-server invite. Refresh its sign-in and check server permissions.".into()};
    }
    ApiError {
        status: error.status,
        message: format!(
            "Roblox could not resolve the private-server invite (HTTP {}). Check the link and try again.",
            error.status
        ),
    }
}
fn numeric(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_str()?.parse().ok())
}
fn private_invite(v: &Value, place: i64) -> Api<(Option<String>, Option<String>, Option<i64>)> {
    let data = v
        .get("privateServerInviteData")
        .or_else(|| v.get("linkData"))
        .or_else(|| v.get("data"))
        .unwrap_or(v);
    if numeric(&data["placeId"]).is_some_and(|p| p != place) {
        return Err(ApiError::plain(
            "The private-server invite belongs to a different place. Use the place ID from that invite.",
        ));
    }
    let access = data["accessCode"]
        .as_str()
        .filter(|s| uuid::Uuid::parse_str(s).is_ok())
        .map(str::to_string);
    let link = data["linkCode"]
        .as_str()
        .or_else(|| data["privateServerLinkCode"].as_str())
        .filter(|s| !s.is_empty() && s.len() <= 128 && s.bytes().all(|c| c.is_ascii_digit()))
        .map(str::to_string);
    Ok((access, link, numeric(&data["privateServerId"])))
}
fn private_page_access(html: &str, place: i64) -> Option<String> {
    let mut rest = html;
    while let Some((_, tail)) = rest.split_once("Roblox.GameLauncher.joinPrivateGame(") {
        let args = tail
            .split(')')
            .next()?
            .split(',')
            .map(|s| s.trim().trim_matches(['\"', '\'']))
            .collect::<Vec<_>>();
        if args.first()?.parse::<i64>().ok() == Some(place) {
            if let Some(code) = args.get(1).filter(|s| uuid::Uuid::parse_str(s).is_ok()) {
                return Some(code.to_string());
            }
        }
        rest = tail;
    }
    for marker in [
        "data-private-server-access-code=",
        "data-access-code=",
        "\"accessCode\":",
    ] {
        if let Some((_, tail)) = html.split_once(marker) {
            let tail = tail.trim_start();
            let quote = tail.chars().next()?;
            if !matches!(quote, '\"' | '\'') {
                continue;
            }
            let code = tail[1..].split(quote).next()?;
            if uuid::Uuid::parse_str(code).is_ok() {
                return Some(code.into());
            }
        }
    }
    None
}

#[cfg(test)]
mod private_server_tests {
    use super::*;
    const ACCESS: &str = "11111111-1111-4111-8111-111111111111";
    #[test]
    fn private_page_requires_a_matching_place_and_valid_access_code() {
        let page = format!(
            "Roblox.GameLauncher.joinPrivateGame(189707, '{ACCESS}', '12345678901234567890')"
        );
        assert_eq!(private_page_access(&page, 189707), Some(ACCESS.into()));
        assert_eq!(private_page_access(&page, 9), None);
        assert_eq!(
            private_page_access(
                "Roblox.GameLauncher.joinPrivateGame(189707, 'not-an-access-code')",
                189707
            ),
            None
        );
        assert_eq!(
            private_page_access(
                &format!("<div data-private-server-access-code=\"{ACCESS}\">"),
                189707
            ),
            Some(ACCESS.into())
        );
        assert_eq!(private_page_access("<html>Sign in</html>", 189707), None);
    }
    #[test]
    fn share_resolution_validates_the_place_and_extracts_server_details() {
        let v = json!({"privateServerInviteData":{"placeId":189707,"accessCode":ACCESS,"linkCode":"12345678901234567890","privateServerId":7}});
        let (access, link, id) = private_invite(&v, 189707).unwrap();
        assert_eq!(access.as_deref(), Some(ACCESS));
        assert_eq!(link.as_deref(), Some("12345678901234567890"));
        assert_eq!(id, Some(7));
        assert!(private_invite(&v, 9).is_err());
        let v = json!({"privateServerInviteData":{"placeId":189707,"linkCode":"12345678&injected=true","accessCode":"invalid"}});
        let (access, link, _) = private_invite(&v, 189707).unwrap();
        assert!(access.is_none() && link.is_none());
    }
    #[test]
    fn lookup_errors_do_not_expose_invite_values_or_request_urls() {
        let err = private_lookup_error(ApiError {
            status: 0,
            message: "failed at https://www.roblox.com/games/1?privateServerLinkCode=private-value"
                .into(),
        });
        assert!(!err.message.contains("private-value"));
    }
}
