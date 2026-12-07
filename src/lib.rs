//! Official Rust client for the [SMSVAR](https://smsvar.com) SMS verification API.
//!
//! Buy a one-time virtual number for WhatsApp, Telegram, Google and many other apps,
//! read the SMS code and cancel or close the order:
//!
//! ```no_run
//! use smsvar::{BuyOptions, Client, WaitOptions};
//!
//! # async fn run() -> Result<(), smsvar::Error> {
//! let client = Client::new(std::env::var("SMSVAR_API_KEY").unwrap_or_default());
//! let order = client.buy_number(1146, BuyOptions::new().max_price(40.0)).await?;
//! println!("Number: {}", order.phone_number);
//! let sms = client.wait_for_sms(order.order_id, WaitOptions::default()).await?;
//! println!("Code: {}", sms.code.unwrap_or_default());
//! client.finish_order(order.order_id).await?;
//! # Ok(())
//! # }
//! ```
//!
//! Use [`Client::sandbox`] (the key `sandbox`) to try every method for free: numbers are
//! fictional, a code arrives after about 15 seconds and nothing is charged.
//!
//! Every failure is an [`Error`]; branch on [`Error::code`]:
//!
//! ```no_run
//! # use smsvar::{BuyOptions, Client, ErrorCode};
//! # async fn run(client: Client) {
//! match client.buy_number(1146, BuyOptions::new().max_price(30.0)).await {
//!     Ok(order) => println!("{}", order.phone_number),
//!     Err(e) if *e.code() == ErrorCode::PriceChanged => println!("new price: {:?}", e.new_price()),
//!     Err(e) => println!("{e}"),
//! }
//! # }
//! ```
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod client;
mod error;
mod models;

pub use client::{Client, ClientBuilder, Lang, DEFAULT_BASE_URL, SANDBOX_KEY, VERSION};
pub use error::{Error, ErrorCode};
pub use models::{
    Balance, BuyOptions, CountryOffer, Order, OrderInfo, Platform, Price, PriceOptions, PriceTier,
    Sms, SmsMessage, Status, WaitOptions,
};
