# SMSVAR Rust SDK

Official Rust client for the [SMSVAR](https://smsvar.com) SMS verification API. Buy a one-time virtual number for WhatsApp, Telegram, Google and many other apps, read the SMS code and cancel or close the order from your code.

- Async (Tokio + reqwest), rustls by default, `native-tls` as an option
- Typed results that implement `serde::Serialize`
- One error type with stable error codes (`ErrorCode`)
- Test mode: try every call for free with the key `sandbox`

## Install

```bash
cargo add smsvar --git https://github.com/smsvar/smsvar-rust --tag v1.0.0
cargo add tokio --features macros,rt-multi-thread
```

For the platform TLS library instead of rustls: `smsvar = { git = "https://github.com/smsvar/smsvar-rust", tag = "v1.0.0", default-features = false, features = ["native-tls"] }`.

## Quick start

```rust
use smsvar::{BuyOptions, Client, WaitOptions};

#[tokio::main]
async fn main() -> Result<(), smsvar::Error> {
    let client = Client::new(std::env::var("SMSVAR_API_KEY").unwrap_or_default());   // Profile page of the panel

    // 1. Find the platform and a country
    let whatsapp = client.list_platforms().await?.into_iter().find(|p| p.name == "Whatsapp").unwrap();
    let offer = client.list_countries(whatsapp.id).await?.into_iter().find(|o| o.recommended == Some(1)).unwrap();

    // 2. Buy the number; nothing is charged if the live price is above max_price
    let order = client.buy_number(offer.service_id, BuyOptions::new().max_price(offer.price)).await?;
    println!("Number: {}", order.phone_number);

    // 3. Wait for the code, then close the order
    let sms = client.wait_for_sms(order.order_id, WaitOptions::default()).await?;
    println!("Code: {}", sms.code.unwrap_or_default());
    client.finish_order(order.order_id).await?;
    Ok(())
}
```

`Client` is cheap to clone; clones share the connection pool.

## Test mode

```rust
let client = Client::sandbox();                                           // same as Client::new("sandbox")
let order = client.buy_number(1146, BuyOptions::new()).await?;            // fictional number, no charge
let sms = client.wait_for_sms(order.order_id, WaitOptions::default()).await?;   // code arrives after about 15 seconds
```

Test mode uses the real catalog and the same rules and response shapes as live orders, but no account, balance or real number. `list_orders` returns sample orders; orders bought in test mode are not listed. Use `BuyOptions::scenario` for the other outcomes:

| `scenario` | Result |
| --- | --- |
| `no_sms` | No code arrives; the order can be cancelled 2 to 10 minutes after purchase and expires at 20 minutes. |
| `no_numbers` | `NoNumbers` error |
| `no_balance` | `InsufficientBalance` error |
| `price_changed` | `PriceChanged` error with `new_price()` |

## Methods

| Method | API endpoint | Returns |
| --- | --- | --- |
| `list_platforms()` | `getCategories` | `Vec<Platform>` |
| `list_countries(platform_id)` | `getServicesLive/{id}` | `Vec<CountryOffer>` with live price and stock |
| `get_price(service_id)` | `getServiceDetails/{id}` | `Price` |
| `get_price_options(service_id)` | `getServiceOffers/{id}` | `PriceOptions` |
| `get_balance()` | `getBalance` | `Balance` |
| `buy_number(service_id, BuyOptions)` | `getNumber/{id}` | `Order` |
| `get_sms(order_id)` | `getMessage/{id}` | `Sms` |
| `wait_for_sms(order_id, WaitOptions)` | polls `getMessage` | `Sms` |
| `request_another_sms(order_id)` | `requestAnotherSms/{id}` | `()` |
| `finish_order(order_id)` | `finishActivation/{id}` | `()` |
| `cancel_order(order_id)` | `cancelNumber/{id}` | `()` |
| `list_orders(limit, offset)` | `getActivations` | `Vec<OrderInfo>` |

Catalog methods work without an API key. Prices are `f64` Turkish lira (TRY). Phone numbers include the country code without `+`. Times are Unix seconds.

## Errors

Every failure is `smsvar::Error`. Match on `code()`; `message()` follows the client language.

```rust
use smsvar::ErrorCode;

match client.buy_number(1146, BuyOptions::new().max_price(30.0)).await {
    Ok(order) => println!("{}", order.phone_number),
    Err(e) => match e.code() {
        ErrorCode::PriceChanged => println!("New price: {:?}", e.new_price()),   // buy again with it as max_price to accept it
        ErrorCode::InsufficientBalance => println!("Price {:?}, balance {:?}", e.price(), e.balance()),
        _ => println!("{e}"),
    },
}
```

`http_status()` and `response()` give the HTTP status and the raw JSON body.

| Code | Meaning |
| --- | --- |
| `InvalidApiKey` | Wrong or reset API key |
| `AccountRestricted` | The account is restricted (HTTP 403); contact support |
| `ServiceNotFound` | Unknown service id |
| `NoNumbers` | No numbers in stock for this offer right now |
| `PriceChanged` | Live price is above `max_price`; nothing was charged (`new_price()`) |
| `TierUnavailable` | The price tier is no longer available |
| `InsufficientBalance` | Balance is lower than the price (`price()`, `balance()`) |
| `OrderNotFound` | No such order in this account |
| `CancelTooEarly` | Cancelling opens 2 minutes after purchase (`retry_after()`) |
| `CancelWindowClosed` | 10 minutes have passed; an order without a code is refunded when it expires |
| `AlreadyCompleted` | The code has arrived; the order cannot be cancelled |
| `AlreadyCancelled` | The order is already cancelled |
| `FinishNotAllowed` | Only orders with a code can be finished |
| `RepeatNotAvailable` | Another SMS cannot be requested for this order |
| `OrderExpired` | The order has expired |
| `TemporarilyUnavailable`, `InternalError` | Try again in a few minutes |
| `Timeout`, `OrderCancelled` | Returned by `wait_for_sms` |
| `NetworkError`, `InvalidResponse` | The API could not be reached or did not answer with JSON |
| `InvalidArgument` | An argument is not valid, for example a max price of 0 |

`ErrorCode::as_str()` gives the code as sent by the API (`"price_changed"`); unknown codes arrive as `ErrorCode::Other`.

## Order rules

- An order lasts 20 minutes. If no code arrives, it is cancelled automatically and the price is refunded to your SMSVAR balance.
- An order without a code can be cancelled from 2 to 10 minutes after purchase.
- An order that has received a code cannot be cancelled. While it is active you can request one more SMS for free.
- Refunds go to the SMSVAR balance only.
- `get_sms` asks the provider at most every 5 seconds; poll every 5 to 10 seconds.
- `buy_number`, `cancel_order`, `finish_order` and `request_another_sms` are never retried automatically. If `buy_number` times out, check `list_orders` before buying again.

## Options

```rust
let client = Client::builder()
    .api_key("YOUR_API_KEY")
    .lang(smsvar::Lang::En)                  // message language: Tr, En, Zh, Pt, Es
    .timeout(Duration::from_secs(30))        // per request
    .max_retries(2)                          // for read-only calls on network errors, HTTP 429 and 5xx
    .user_agent("my-app/1.0")                // sent before smsvar-rust/x.y.z
    .build();
```

`http_client(reqwest::Client)` uses your own client, for example with a proxy. Keep the API key on the server; anyone who sees it can spend your balance.

## Development

```bash
cargo test                                         # every test starts tests/mock_server.py (needs python3)
SMSVAR_API_KEY=sandbox cargo run --example quickstart
```

## Links

- API documentation: https://smsvar.com/en/sms-verification-api
- MCP server for AI assistants: https://smsvar.com/mcp
- OpenAPI: https://smsvar.com/openapi.json
- Support: https://smsvar.com/en/contact

## Türkçe

SMSVAR SMS onay API'sinin resmi Rust kütüphanesi. Kurulum için yukarıdaki Install bölümüne bakın, belge: https://smsvar.com/sms-onay-api. Ücretsiz denemek için anahtar yerine `sandbox` yazın.

## License

MIT © IRODEV LTD
