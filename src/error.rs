use serde_json::{Map, Value};
use std::fmt;
use std::sync::Arc;
use std::time::Duration;

/// Stable error codes. Unknown codes from newer API versions arrive as [`ErrorCode::Other`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ErrorCode {
    /// Wrong or reset API key.
    InvalidApiKey,
    /// The account is restricted (HTTP 403); contact support.
    AccountRestricted,
    /// Unknown service id.
    ServiceNotFound,
    /// The service is not on sale right now.
    ServiceUnavailable,
    /// No numbers in stock for this offer right now.
    NoNumbers,
    /// The price tier is no longer available.
    TierUnavailable,
    /// The live price is above the max price; nothing was charged ([`Error::new_price`]).
    PriceChanged,
    /// The balance is lower than the price ([`Error::price`], [`Error::balance`]).
    InsufficientBalance,
    /// Try again in a few minutes.
    TemporarilyUnavailable,
    /// Try again in a few minutes.
    InternalError,
    /// No such order in this account.
    OrderNotFound,
    /// The order has expired.
    OrderExpired,
    /// The code has arrived; the order cannot be cancelled.
    AlreadyCompleted,
    /// The order is already cancelled.
    AlreadyCancelled,
    /// Cancelling opens 2 minutes after purchase ([`Error::retry_after`]).
    CancelTooEarly,
    /// 10 minutes have passed; an order without a code is refunded when it expires.
    CancelWindowClosed,
    /// The order cannot be cancelled.
    CancelNotAllowed,
    /// The order could not be cancelled; contact support.
    CancelFailed,
    /// Another SMS cannot be requested for this order.
    RepeatNotAvailable,
    /// Another SMS could not be requested right now.
    RepeatFailed,
    /// Only orders with a code can be finished.
    FinishNotAllowed,
    /// Not supported for this order.
    NotSupported,
    /// A parameter is not valid.
    InvalidParameter,
    /// `wait_for_sms`: no SMS within the timeout.
    Timeout,
    /// `wait_for_sms`: the order was cancelled or expired.
    OrderCancelled,
    /// The API could not be reached.
    NetworkError,
    /// The API did not answer with JSON.
    InvalidResponse,
    /// HTTP 4xx/5xx without an error code.
    HttpError,
    /// A failed response without an error code.
    RequestFailed,
    /// An argument of the call is not valid (for example a max price of 0).
    InvalidArgument,
    /// A code this version does not know.
    Other(String),
}

const CODES: &[(&str, ErrorCode)] = &[
    ("invalid_api_key", ErrorCode::InvalidApiKey),
    ("account_restricted", ErrorCode::AccountRestricted),
    ("service_not_found", ErrorCode::ServiceNotFound),
    ("service_unavailable", ErrorCode::ServiceUnavailable),
    ("no_numbers", ErrorCode::NoNumbers),
    ("tier_unavailable", ErrorCode::TierUnavailable),
    ("price_changed", ErrorCode::PriceChanged),
    ("insufficient_balance", ErrorCode::InsufficientBalance),
    ("temporarily_unavailable", ErrorCode::TemporarilyUnavailable),
    ("internal_error", ErrorCode::InternalError),
    ("order_not_found", ErrorCode::OrderNotFound),
    ("order_expired", ErrorCode::OrderExpired),
    ("already_completed", ErrorCode::AlreadyCompleted),
    ("already_cancelled", ErrorCode::AlreadyCancelled),
    ("cancel_too_early", ErrorCode::CancelTooEarly),
    ("cancel_window_closed", ErrorCode::CancelWindowClosed),
    ("cancel_not_allowed", ErrorCode::CancelNotAllowed),
    ("cancel_failed", ErrorCode::CancelFailed),
    ("repeat_not_available", ErrorCode::RepeatNotAvailable),
    ("repeat_failed", ErrorCode::RepeatFailed),
    ("finish_not_allowed", ErrorCode::FinishNotAllowed),
    ("not_supported", ErrorCode::NotSupported),
    ("invalid_parameter", ErrorCode::InvalidParameter),
    ("timeout", ErrorCode::Timeout),
    ("order_cancelled", ErrorCode::OrderCancelled),
    ("network_error", ErrorCode::NetworkError),
    ("invalid_response", ErrorCode::InvalidResponse),
    ("http_error", ErrorCode::HttpError),
    ("request_failed", ErrorCode::RequestFailed),
    ("invalid_argument", ErrorCode::InvalidArgument),
];

impl ErrorCode {
    /// The code as sent by the API, for example `"price_changed"`.
    pub fn as_str(&self) -> &str {
        if let ErrorCode::Other(code) = self {
            return code;
        }
        CODES
            .iter()
            .find(|(_, c)| c == self)
            .map(|(s, _)| *s)
            .unwrap_or("")
    }

    /// Parses a code sent by the API.
    pub fn from_code(code: &str) -> Self {
        CODES
            .iter()
            .find(|(s, _)| *s == code)
            .map(|(_, c)| c.clone())
            .unwrap_or_else(|| ErrorCode::Other(code.to_string()))
    }
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Returned for every failed request. Branch on [`Error::code`]; [`Error::message`] is
/// human-readable and follows the client language.
#[derive(Debug, Clone)]
pub struct Error {
    code: ErrorCode,
    message: String,
    http_status: Option<u16>,
    response: Map<String, Value>,
    source: Option<Arc<dyn std::error::Error + Send + Sync>>,
}

impl Error {
    pub(crate) fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            http_status: None,
            response: Map::new(),
            source: None,
        }
    }

    pub(crate) fn with_status(mut self, status: u16) -> Self {
        self.http_status = Some(status);
        self
    }

    pub(crate) fn with_response(mut self, response: Map<String, Value>) -> Self {
        self.response = response;
        self
    }

    pub(crate) fn with_source(
        mut self,
        source: impl std::error::Error + Send + Sync + 'static,
    ) -> Self {
        self.source = Some(Arc::new(source));
        self
    }

    /// Stable error code.
    pub fn code(&self) -> &ErrorCode {
        &self.code
    }

    /// Human-readable message in the client language.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// HTTP status of the response; `None` when no response was received.
    pub fn http_status(&self) -> Option<u16> {
        self.http_status
    }

    /// Raw JSON body of the error response.
    pub fn response(&self) -> &Map<String, Value> {
        &self.response
    }

    /// Current price for [`ErrorCode::PriceChanged`]; buy again with it as max price to accept it.
    pub fn new_price(&self) -> Option<f64> {
        self.number("new_price")
            .or_else(|| self.number("yeni_fiyat"))
    }

    /// Time until the order can be cancelled, for [`ErrorCode::CancelTooEarly`].
    pub fn retry_after(&self) -> Option<Duration> {
        self.number("retry_after")
            .filter(|s| *s >= 0.0)
            .map(Duration::from_secs_f64)
    }

    /// Price of the number, for [`ErrorCode::InsufficientBalance`].
    pub fn price(&self) -> Option<f64> {
        self.number("price")
    }

    /// Balance at the time of the request, for [`ErrorCode::InsufficientBalance`].
    pub fn balance(&self) -> Option<f64> {
        self.number("balance")
    }

    fn number(&self, key: &str) -> Option<f64> {
        crate::client::float(self.response.get(key))
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.message, self.code)
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.source
            .as_ref()
            .map(|s| s.as_ref() as &(dyn std::error::Error + 'static))
    }
}
