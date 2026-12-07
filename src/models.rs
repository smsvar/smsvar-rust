use serde::Serialize;
use std::time::Duration;

/// State of an order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// No code yet.
    Waiting,
    /// The code arrived.
    Received,
    /// Cancelled or expired; the price was refunded to the balance.
    Cancelled,
}

/// An app or website you can receive codes for (WhatsApp, Telegram, ...).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Platform {
    /// Platform id for [`Client::list_countries`](crate::Client::list_countries).
    pub id: u32,
    /// Platform name.
    pub name: String,
}

/// One country of a platform. Buy it with `service_id`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CountryOffer {
    /// Service id for [`Client::buy_number`](crate::Client::buy_number).
    pub service_id: u32,
    /// Country name.
    pub country: String,
    /// Live price in Turkish lira (TRY).
    pub price: f64,
    /// Numbers in stock.
    pub stock: u32,
    /// Rank of a recommended country (1 is best).
    pub recommended: Option<u32>,
    /// ISO 3166-1 alpha-2 code of recommended countries.
    pub iso2: Option<String>,
}

/// Live price and stock of one country offer.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Price {
    /// Service id.
    pub service_id: u32,
    /// Live price in Turkish lira (TRY).
    pub price: f64,
    /// Numbers in stock.
    pub stock: u32,
}

/// An optional price level. Pass `tier` to [`BuyOptions::tier`] to pay that price.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PriceTier {
    /// Tier key.
    pub tier: f64,
    /// Price of the tier (TRY).
    pub price: f64,
    /// Numbers in stock at this price.
    pub stock: u32,
}

/// Price tiers of an offer.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PriceOptions {
    /// Price without a tier.
    pub auto_price: Option<f64>,
    /// Optional price tiers.
    pub tiers: Vec<PriceTier>,
}

/// Balance of the account in Turkish lira (TRY).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Balance {
    /// Current balance.
    pub balance: f64,
    /// Total spent.
    pub total_spent: f64,
}

/// A number you bought.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Order {
    /// Order id for the other order methods.
    pub order_id: u64,
    /// Phone number with the country code and no `+`.
    pub phone_number: String,
    /// Price paid (TRY).
    pub price: Option<f64>,
    /// Unix time when the order expires (20 minutes after purchase).
    pub expires_at: Option<i64>,
}

/// One SMS received for an order.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SmsMessage {
    /// Code in the SMS.
    pub code: Option<String>,
    /// Full text of the SMS.
    pub text: Option<String>,
    /// Time the SMS arrived.
    pub date: Option<String>,
}

/// State of an order and the code if it arrived.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Sms {
    /// Order id.
    pub order_id: u64,
    /// Waiting, received or cancelled.
    pub status: Status,
    /// The code, when `status` is [`Status::Received`].
    pub code: Option<String>,
    /// Every SMS received for the order.
    pub messages: Vec<SmsMessage>,
    /// One more SMS can be requested with [`Client::request_another_sms`](crate::Client::request_another_sms).
    pub can_request_another: bool,
    /// Unix time when the order expires.
    pub expires_at: Option<i64>,
}

/// One row of [`Client::list_orders`](crate::Client::list_orders).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OrderInfo {
    /// Order id.
    pub order_id: u64,
    /// Phone number with the country code and no `+`.
    pub phone_number: String,
    /// Service id.
    pub service_id: u32,
    /// Platform name.
    pub platform: String,
    /// Country name.
    pub country: String,
    /// Waiting, received or cancelled.
    pub status: Status,
    /// The code, if it arrived.
    pub code: Option<String>,
    /// Price paid (TRY).
    pub price: Option<f64>,
    /// Unix time of the purchase.
    pub created_at: Option<i64>,
    /// Unix time when the order expires.
    pub expires_at: Option<i64>,
    /// One more SMS can be requested.
    pub can_request_another: bool,
}

/// Optional parameters of [`Client::buy_number`](crate::Client::buy_number).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BuyOptions {
    /// Highest price you accept (TRY).
    pub max_price: Option<f64>,
    /// A tier from [`Client::get_price_options`](crate::Client::get_price_options).
    pub tier: Option<f64>,
    /// Test mode only: `no_sms`, `no_numbers`, `no_balance` or `price_changed`.
    pub scenario: Option<String>,
}

impl BuyOptions {
    /// No max price, no tier.
    pub fn new() -> Self {
        Self::default()
    }

    /// Highest price you accept (TRY). If the live price is higher, nothing is charged and the
    /// error code is [`ErrorCode::PriceChanged`](crate::ErrorCode::PriceChanged) with
    /// [`Error::new_price`](crate::Error::new_price).
    pub fn max_price(mut self, max_price: f64) -> Self {
        self.max_price = Some(max_price);
        self
    }

    /// Buy at a price tier from [`Client::get_price_options`](crate::Client::get_price_options).
    pub fn tier(mut self, tier: f64) -> Self {
        self.tier = Some(tier);
        self
    }

    /// Test mode only: `no_sms`, `no_numbers`, `no_balance` or `price_changed`.
    pub fn scenario(mut self, scenario: impl Into<String>) -> Self {
        self.scenario = Some(scenario.into());
        self
    }
}

/// Optional parameters of [`Client::wait_for_sms`](crate::Client::wait_for_sms).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WaitOptions {
    /// How long to wait (default 20 minutes).
    pub timeout: Duration,
    /// Time between checks (default 5 seconds).
    pub interval: Duration,
}

impl Default for WaitOptions {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(20 * 60),
            interval: Duration::from_secs(5),
        }
    }
}

impl WaitOptions {
    /// How long to wait.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Time between checks.
    pub fn interval(mut self, interval: Duration) -> Self {
        self.interval = interval;
        self
    }
}
