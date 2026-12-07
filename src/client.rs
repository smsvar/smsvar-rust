use crate::error::{Error, ErrorCode};
use crate::models::*;
use reqwest::header::{ACCEPT, USER_AGENT};
use serde_json::{Map, Value};
use std::time::Duration;

/// Version of this SDK.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Address of the API.
pub const DEFAULT_BASE_URL: &str = "https://smsvar.com/api/";

/// API key of test mode.
pub const SANDBOX_KEY: &str = "sandbox";

/// Language of error messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Lang {
    /// Turkish
    Tr,
    /// English
    #[default]
    En,
    /// Chinese
    Zh,
    /// Portuguese
    Pt,
    /// Spanish
    Es,
}

impl Lang {
    /// Language code sent to the API.
    pub fn as_str(self) -> &'static str {
        match self {
            Lang::Tr => "tr",
            Lang::En => "en",
            Lang::Zh => "zh",
            Lang::Pt => "pt",
            Lang::Es => "es",
        }
    }
}

/// Client for the SMSVAR API. Cheap to clone; clones share the connection pool.
#[derive(Debug, Clone)]
pub struct Client {
    api_key: String,
    base_url: String,
    lang: Lang,
    timeout: Duration,
    user_agent: String,
    max_retries: u32,
    http: reqwest::Client,
}

/// Builder of [`Client`].
#[derive(Debug, Clone)]
pub struct ClientBuilder {
    api_key: String,
    base_url: String,
    lang: Lang,
    timeout: Duration,
    user_agent: Option<String>,
    max_retries: u32,
    http: Option<reqwest::Client>,
}

impl Default for ClientBuilder {
    fn default() -> Self {
        Self {
            api_key: String::new(),
            base_url: DEFAULT_BASE_URL.to_string(),
            lang: Lang::En,
            timeout: Duration::from_secs(30),
            user_agent: None,
            max_retries: 2,
            http: None,
        }
    }
}

impl ClientBuilder {
    /// API key from the Profile page of the panel, or [`SANDBOX_KEY`] for test mode.
    pub fn api_key(mut self, api_key: impl Into<String>) -> Self {
        self.api_key = api_key.into();
        self
    }

    /// Address of the API (default [`DEFAULT_BASE_URL`]).
    pub fn base_url(mut self, base_url: impl Into<String>) -> Self {
        let mut url = base_url.into();
        if !url.ends_with('/') {
            url.push('/');
        }
        self.base_url = url;
        self
    }

    /// Language of error messages (default English).
    pub fn lang(mut self, lang: Lang) -> Self {
        self.lang = lang;
        self
    }

    /// Time limit of each request (default 30 seconds).
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Your app name, sent before `smsvar-rust/x.y.z` in the User-Agent header.
    pub fn user_agent(mut self, user_agent: impl Into<String>) -> Self {
        self.user_agent = Some(user_agent.into());
        self
    }

    /// Retries of read-only calls on network errors, HTTP 429 and 5xx (default 2). Buying,
    /// cancelling, finishing and requesting another SMS are never retried.
    pub fn max_retries(mut self, max_retries: u32) -> Self {
        self.max_retries = max_retries;
        self
    }

    /// Your own `reqwest::Client`, for example with a proxy.
    pub fn http_client(mut self, http: reqwest::Client) -> Self {
        self.http = Some(http);
        self
    }

    /// Creates the client.
    pub fn build(self) -> Client {
        let sdk = format!("smsvar-rust/{VERSION}");
        let user_agent = match self.user_agent.as_deref().map(str::trim) {
            Some(app) if !app.is_empty() => format!("{app} {sdk}"),
            _ => sdk,
        };
        Client {
            api_key: self.api_key,
            base_url: self.base_url,
            lang: self.lang,
            timeout: self.timeout,
            user_agent,
            max_retries: self.max_retries,
            http: self.http.unwrap_or_default(),
        }
    }
}

impl Client {
    /// A client with an API key from the Profile page of the panel.
    pub fn new(api_key: impl Into<String>) -> Self {
        Self::builder().api_key(api_key).build()
    }

    /// A client in test mode (API key `sandbox`): numbers are fictional, a code arrives after
    /// about 15 seconds and nothing is charged.
    pub fn sandbox() -> Self {
        Self::new(SANDBOX_KEY)
    }

    /// Builder for the other options.
    pub fn builder() -> ClientBuilder {
        ClientBuilder::default()
    }

    // ------------------------------------------------------------ catalog (no key needed)

    /// Platforms on sale, most used first.
    pub async fn list_platforms(&self) -> Result<Vec<Platform>, Error> {
        let data = self.request("getCategories", &[], true).await?;
        Ok(rows(&data)
            .map(|r| Platform {
                id: uint(r.get("id")),
                name: text(r.get("name")),
            })
            .collect())
    }

    /// Countries of a platform with live price and stock. Recommended countries have
    /// `recommended` set (1 is best).
    pub async fn list_countries(&self, platform_id: u32) -> Result<Vec<CountryOffer>, Error> {
        let data = self
            .request(&format!("getServicesLive/{platform_id}"), &[], true)
            .await?;
        Ok(rows(&data)
            .map(|r| CountryOffer {
                service_id: uint(r.get("id")),
                country: text(r.get("name")),
                price: float(r.get("price")).unwrap_or(0.0),
                stock: uint(r.get("stock")),
                recommended: int(r.get("recommended")).and_then(|v| u32::try_from(v).ok()),
                iso2: string(r.get("iso2")),
            })
            .collect())
    }

    /// Live price and stock of one country offer.
    pub async fn get_price(&self, service_id: u32) -> Result<Price, Error> {
        let data = self
            .request(&format!("getServiceDetails/{service_id}"), &[], true)
            .await?;
        let r = object(&data);
        let id = uint(r.get("id"));
        Ok(Price {
            service_id: if id == 0 { service_id } else { id },
            price: float(r.get("price")).unwrap_or(0.0),
            stock: uint(r.get("stock")),
        })
    }

    // ------------------------------------------------------------ account

    /// Balance of the account.
    pub async fn get_balance(&self) -> Result<Balance, Error> {
        let data = self.keyed("getBalance", &[], true).await?;
        let r = object(&data);
        Ok(Balance {
            balance: float(r.get("balance")).unwrap_or(0.0),
            total_spent: float(r.get("total_spent")).unwrap_or(0.0),
        })
    }

    /// Optional price tiers. Pass a tier's `tier` to [`BuyOptions::tier`] to pay that price.
    pub async fn get_price_options(&self, service_id: u32) -> Result<PriceOptions, Error> {
        let data = self
            .keyed(&format!("getServiceOffers/{service_id}"), &[], true)
            .await?;
        let r = object(&data);
        let tiers = r
            .get("tiers")
            .map(|t| {
                rows(t)
                    .map(|t| PriceTier {
                        tier: float(t.get("tier_key")).unwrap_or(0.0),
                        price: float(t.get("price")).unwrap_or(0.0),
                        stock: uint(t.get("stock")),
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok(PriceOptions {
            auto_price: float(r.get("auto_price")),
            tiers,
        })
    }

    // ------------------------------------------------------------ orders

    /// Buys a number; the price is taken from your balance. Never retried automatically:
    /// after a network error, check [`Client::list_orders`] before buying again.
    pub async fn buy_number(&self, service_id: u32, options: BuyOptions) -> Result<Order, Error> {
        let mut query = Vec::new();
        if let Some(max_price) = options.max_price {
            if !max_price.is_finite() || max_price <= 0.0 {
                return Err(Error::new(
                    ErrorCode::InvalidArgument,
                    "max_price must be greater than 0",
                ));
            }
            query.push(("max_price", decimal(max_price)));
        }
        if let Some(tier) = options.tier {
            query.push(("tier", decimal(tier)));
        }
        if let Some(scenario) = options.scenario.filter(|s| !s.is_empty()) {
            query.push(("scenario", scenario));
        }
        let data = self
            .keyed(&format!("getNumber/{service_id}"), &query, false)
            .await?;
        let r = object(&data);
        Ok(Order {
            order_id: ulong(r.get("number_id")),
            phone_number: text(r.get("number")),
            price: float(r.get("price")),
            expires_at: time(r.get("expires_at")),
        })
    }

    /// State of an order and the code if it arrived. Poll every 5 to 10 seconds.
    pub async fn get_sms(&self, order_id: u64) -> Result<Sms, Error> {
        let data = self
            .keyed(&format!("getMessage/{order_id}"), &[], true)
            .await?;
        let r = object(&data);
        let messages = r
            .get("messages")
            .map(|m| {
                rows(m)
                    .map(|m| SmsMessage {
                        code: string(m.get("code")),
                        text: string(m.get("text")),
                        date: string(m.get("date")),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let id = ulong(r.get("id"));
        Ok(Sms {
            order_id: if id == 0 { order_id } else { id },
            status: status(r.get("status")),
            code: string(r.get("code")),
            messages,
            can_request_another: int(r.get("can_repeat")) == Some(1),
            expires_at: time(r.get("expires_at")),
        })
    }

    /// Polls [`Client::get_sms`] until the code arrives.
    ///
    /// Fails with [`ErrorCode::OrderCancelled`] if the order is cancelled or expires (its price
    /// is refunded to the balance) and with [`ErrorCode::Timeout`] after `options.timeout`.
    pub async fn wait_for_sms(&self, order_id: u64, options: WaitOptions) -> Result<Sms, Error> {
        let deadline = tokio::time::Instant::now() + options.timeout;
        loop {
            let sms = self.get_sms(order_id).await?;
            match sms.status {
                Status::Received => return Ok(sms),
                Status::Cancelled => return Err(Error::new(
                    ErrorCode::OrderCancelled,
                    "The order was cancelled or expired; its price was refunded to the balance.",
                )),
                Status::Waiting => {}
            }
            let left = deadline.saturating_duration_since(tokio::time::Instant::now());
            if left.is_zero() {
                return Err(Error::new(
                    ErrorCode::Timeout,
                    format!(
                        "No SMS arrived within {} seconds.",
                        decimal(options.timeout.as_secs_f64())
                    ),
                ));
            }
            tokio::time::sleep(left.min(options.interval)).await;
        }
    }

    /// Asks for one more SMS to the same number at no extra cost (when `can_request_another` is true).
    pub async fn request_another_sms(&self, order_id: u64) -> Result<(), Error> {
        self.keyed(&format!("requestAnotherSms/{order_id}"), &[], false)
            .await
            .map(|_| ())
    }

    /// Closes an order after using its code.
    pub async fn finish_order(&self, order_id: u64) -> Result<(), Error> {
        self.keyed(&format!("finishActivation/{order_id}"), &[], false)
            .await
            .map(|_| ())
    }

    /// Cancels an order that has no code and refunds its price to the balance.
    ///
    /// Allowed from 2 to 10 minutes after purchase; before that [`ErrorCode::CancelTooEarly`]
    /// with [`Error::retry_after`]. An order without a code is cancelled automatically when it expires.
    pub async fn cancel_order(&self, order_id: u64) -> Result<(), Error> {
        self.keyed(&format!("cancelNumber/{order_id}"), &[], false)
            .await
            .map(|_| ())
    }

    /// Your orders, newest first. `limit` is at most 500; `None` returns all orders.
    pub async fn list_orders(
        &self,
        limit: Option<u32>,
        offset: u32,
    ) -> Result<Vec<OrderInfo>, Error> {
        let mut query = Vec::new();
        if let Some(limit) = limit {
            query.push(("limit", limit.clamp(1, 500).to_string()));
            query.push(("offset", offset.to_string()));
        }
        let data = self.keyed("getActivations", &query, true).await?;
        let rows = object(&data)
            .get("data")
            .map(|d| {
                rows(d)
                    .map(|x| OrderInfo {
                        order_id: ulong(x.get("id")),
                        phone_number: text(x.get("number")),
                        service_id: uint(x.get("service_id")),
                        platform: text(x.get("category_name")),
                        country: text(x.get("service_name")),
                        status: status(x.get("status")),
                        code: string(x.get("message")),
                        price: float(x.get("buy_price")),
                        created_at: time(x.get("time")),
                        expires_at: time(x.get("expires_at")),
                        can_request_another: int(x.get("can_repeat")) == Some(1),
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok(rows)
    }

    // ------------------------------------------------------------ HTTP

    async fn keyed(
        &self,
        path: &str,
        query: &[(&str, String)],
        retry: bool,
    ) -> Result<Value, Error> {
        if self.api_key.is_empty() {
            return Err(Error::new(
                ErrorCode::InvalidApiKey,
                "This method needs an API key. Get it on the Profile page of the panel.",
            ));
        }
        self.request(&format!("{}/{}", encode(&self.api_key), path), query, retry)
            .await
    }

    async fn request(
        &self,
        path: &str,
        query: &[(&str, String)],
        retry: bool,
    ) -> Result<Value, Error> {
        let mut url = format!("{}{}?", self.base_url, path);
        for (key, value) in query {
            url.push_str(&format!("{}={}&", encode(key), encode(value)));
        }
        url.push_str("lang=");
        url.push_str(self.lang.as_str());
        let attempts = 1 + if retry { self.max_retries } else { 0 };
        let mut attempt = 0;
        loop {
            match self.send(&url).await {
                Ok(data) => return Ok(data),
                Err(e) => {
                    let temporary = *e.code() == ErrorCode::NetworkError
                        || e.http_status() == Some(429)
                        || e.http_status().unwrap_or(0) >= 500;
                    if !temporary || attempt + 1 >= attempts {
                        return Err(e);
                    }
                    tokio::time::sleep(Duration::from_millis(500 << attempt.min(10))).await;
                    attempt += 1;
                }
            }
        }
    }

    async fn send(&self, url: &str) -> Result<Value, Error> {
        let response = self
            .http
            .get(url)
            .header(USER_AGENT, &self.user_agent)
            .header(ACCEPT, "application/json")
            .timeout(self.timeout)
            .send()
            .await
            .map_err(|e| self.network_error(e))?;
        let status = response.status().as_u16();
        let body = response.bytes().await.map_err(|e| self.network_error(e))?;
        decode(status, &body)
    }

    /// Network error without the request URL (it contains the API key).
    fn network_error(&self, error: reqwest::Error) -> Error {
        let error = error.without_url();
        let mut reason = if error.is_timeout() {
            "timed out".to_string()
        } else {
            String::new()
        };
        if reason.is_empty() {
            let mut source: Option<&dyn std::error::Error> = Some(&error);
            while let Some(e) = source {
                reason = e.to_string();
                source = e.source();
            }
        }
        if !self.api_key.is_empty() {
            reason = reason.replace(&self.api_key, "***");
        }
        Error::new(
            ErrorCode::NetworkError,
            format!("Could not reach the SMSVAR API: {reason}"),
        )
        .with_source(error)
    }
}

fn decode(status: u16, body: &[u8]) -> Result<Value, Error> {
    let text = String::from_utf8_lossy(body);
    let text = text.trim();
    let data = if text.is_empty() {
        Value::Null
    } else {
        serde_json::from_str(text).unwrap_or(Value::Null)
    };
    if data.is_null() {
        let mut snippet = plain(text);
        if snippet.chars().count() > 160 {
            snippet = snippet.chars().take(160).collect();
        }
        let hint = if text.contains("One moment") {
            " The request may have been blocked by a firewall; send a descriptive User-Agent."
        } else {
            ""
        };
        let shown = if snippet.is_empty() {
            "empty body".to_string()
        } else {
            snippet
        };
        return Err(Error::new(
            ErrorCode::InvalidResponse,
            format!("Unexpected response (HTTP {status}): {shown}{hint}"),
        )
        .with_status(status));
    }
    if let Value::Object(obj) = &data {
        let code = obj
            .get("error_code")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let failed = obj.get("success") == Some(&Value::Bool(false))
            || obj
                .get("error")
                .and_then(Value::as_str)
                .is_some_and(|s| !s.trim().is_empty());
        if !code.is_empty() || failed || status >= 400 {
            let message = ["message", "error", "title"]
                .iter()
                .filter_map(|k| obj.get(*k).and_then(Value::as_str))
                .find(|s| !s.trim().is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("Request failed (HTTP {status})."));
            let code = if !code.is_empty() {
                ErrorCode::from_code(&code)
            } else if status >= 400 {
                ErrorCode::HttpError
            } else {
                ErrorCode::RequestFailed
            };
            return Err(Error::new(code, message)
                .with_status(status)
                .with_response(obj.clone()));
        }
    } else if status >= 400 {
        return Err(Error::new(
            ErrorCode::HttpError,
            format!("Request failed (HTTP {status})."),
        )
        .with_status(status));
    }
    Ok(data)
}

/// Text without HTML tags and with single spaces.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_tag = false;
    for c in text.chars() {
        match c {
            '<' => {
                in_tag = true;
                out.push(' ');
            }
            '>' if in_tag => in_tag = false,
            _ if in_tag => {}
            _ => out.push(c),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn decimal(value: f64) -> String {
    let text = format!("{value:.4}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

static EMPTY: std::sync::OnceLock<Map<String, Value>> = std::sync::OnceLock::new();

fn object(value: &Value) -> &Map<String, Value> {
    match value {
        Value::Object(map) => map,
        _ => EMPTY.get_or_init(Map::new),
    }
}

fn rows(value: &Value) -> impl Iterator<Item = &Map<String, Value>> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_object)
}

pub(crate) fn float(value: Option<&Value>) -> Option<f64> {
    match value? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok().filter(|f| f.is_finite()),
        _ => None,
    }
}

fn int(value: Option<&Value>) -> Option<i64> {
    match value? {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)),
        Value::String(s) => {
            let s = s.trim();
            s.parse::<i64>().ok().or_else(|| {
                s.parse::<f64>()
                    .ok()
                    .filter(|f| f.is_finite())
                    .map(|f| f as i64)
            })
        }
        _ => None,
    }
}

fn uint(value: Option<&Value>) -> u32 {
    int(value).and_then(|v| u32::try_from(v).ok()).unwrap_or(0)
}

fn ulong(value: Option<&Value>) -> u64 {
    int(value).and_then(|v| u64::try_from(v).ok()).unwrap_or(0)
}

fn time(value: Option<&Value>) -> Option<i64> {
    int(value).filter(|v| *v > 0)
}

fn string(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn text(value: Option<&Value>) -> String {
    string(value).unwrap_or_default()
}

fn status(value: Option<&Value>) -> Status {
    match int(value) {
        Some(1) => Status::Received,
        Some(-1) => Status::Cancelled,
        _ => Status::Waiting,
    }
}
