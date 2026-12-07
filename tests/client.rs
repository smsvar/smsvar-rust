//! Tests against the mock API (tests/mock_server.py; every test starts its own copy, needs python3).
//! Set SMSVAR_MOCK_URL (for example http://127.0.0.1:8787/api/) to use a running mock instead,
//! together with `cargo test -- --test-threads=1`.

use serde_json::Value;
use smsvar::{BuyOptions, Client, Error, ErrorCode, Lang, Status, WaitOptions};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

struct Mock {
    child: Option<Child>,
    base: String,
}

impl Mock {
    fn start() -> Self {
        if let Ok(base) = std::env::var("SMSVAR_MOCK_URL") {
            return Mock { child: None, base };
        }
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let python = std::env::var("PYTHON").unwrap_or_else(|_| "python3".to_string());
        let child = Command::new(python)
            .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/mock_server.py"))
            .arg(port.to_string())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("python3 is needed for the mock server");
        for _ in 0..100 {
            if TcpStream::connect(("127.0.0.1", port)).is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Mock {
            child: Some(child),
            base: format!("http://127.0.0.1:{port}/api/"),
        }
    }

    fn client(&self, key: &str) -> Client {
        Client::builder().api_key(key).base_url(&self.base).build()
    }

    async fn last(&self) -> Value {
        let url = format!("{}__last", self.base.trim_end_matches("api/"));
        serde_json::from_str(&reqwest::get(url).await.unwrap().text().await.unwrap()).unwrap()
    }
}

impl Drop for Mock {
    fn drop(&mut self) {
        if let Some(child) = &mut self.child {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn code<T: std::fmt::Debug>(result: Result<T, Error>, expected: ErrorCode) -> Error {
    let error = result.expect_err("expected an error");
    assert_eq!(*error.code(), expected, "{error}");
    error
}

#[tokio::test]
async fn platforms() {
    let m = Mock::start();
    let platforms = m.client("").list_platforms().await.unwrap();
    assert_eq!(
        (platforms[0].id, platforms[0].name.as_str()),
        (3, "Whatsapp")
    );
}

#[tokio::test]
async fn countries() {
    let m = Mock::start();
    let offers = m.client("").list_countries(3).await.unwrap();
    assert_eq!(offers.len(), 4);
    let best = offers.iter().find(|o| o.recommended == Some(1)).unwrap();
    assert_eq!(
        (best.service_id, best.iso2.as_deref(), best.stock),
        (1146, Some("ID"), 1520)
    );
    let kenya = offers.iter().find(|o| o.country == "Kenya").unwrap();
    assert_eq!(
        (kenya.price, kenya.stock, kenya.recommended),
        (20.1, 40, None)
    );
    assert!(m.client("").list_countries(99).await.unwrap().is_empty());
}

#[tokio::test]
async fn price_and_options() {
    let m = Mock::start();
    assert_eq!(m.client("").get_price(1146).await.unwrap().price, 27.26);
    code(
        m.client("").get_price(424242).await,
        ErrorCode::ServiceNotFound,
    );
    let options = m.client("TESTKEY").get_price_options(1146).await.unwrap();
    assert_eq!(options.auto_price, Some(27.26));
    assert_eq!(
        options.tiers.iter().map(|t| t.tier).collect::<Vec<_>>(),
        vec![0.1, 0.25]
    );
}

#[tokio::test]
async fn balance() {
    let m = Mock::start();
    let b = m.client("TESTKEY").get_balance().await.unwrap();
    assert_eq!((b.balance, b.total_spent), (250.0, 1240.5));
}

#[tokio::test]
async fn invalid_key() {
    let m = Mock::start();
    code(
        m.client("WRONG").get_balance().await,
        ErrorCode::InvalidApiKey,
    );
    code(
        m.client("WRONG").list_orders(None, 0).await,
        ErrorCode::InvalidApiKey,
    );
    code(m.client("").get_balance().await, ErrorCode::InvalidApiKey);
}

#[tokio::test]
async fn restricted() {
    let m = Mock::start();
    let e = code(
        m.client("RESTRICTED").get_balance().await,
        ErrorCode::AccountRestricted,
    );
    assert_eq!(e.http_status(), Some(403));
    assert_eq!(e.response()["error"], "account_restricted");
}

#[tokio::test]
async fn busy_answer() {
    let m = Mock::start();
    let before = m.last().await["count"].as_i64().unwrap();
    let reader = Client::builder().api_key("BUSYKEY").base_url(&m.base).max_retries(1).build();
    let e = code(reader.get_balance().await, ErrorCode::TemporarilyUnavailable);
    assert_eq!(e.http_status(), Some(503));
    assert_eq!(m.last().await["count"].as_i64().unwrap() - before, 2);
    let buyer = Client::builder().api_key("BUSYKEY").base_url(&m.base).max_retries(2).build();
    code(buyer.buy_number(1146, BuyOptions::new()).await, ErrorCode::TemporarilyUnavailable);
    assert_eq!(m.last().await["count"].as_i64().unwrap() - before, 3);
}

#[tokio::test]
async fn html_response() {
    let m = Mock::start();
    let client = Client::builder()
        .api_key("HTMLKEY")
        .base_url(&m.base)
        .max_retries(0)
        .build();
    let e = code(client.get_balance().await, ErrorCode::InvalidResponse);
    assert_eq!(e.http_status(), Some(503));
    assert!(e.message().contains("firewall"), "{e}");
}

#[tokio::test]
async fn price_changed() {
    let m = Mock::start();
    let e = code(
        m.client("TESTKEY")
            .buy_number(1146, BuyOptions::new().max_price(10.0))
            .await,
        ErrorCode::PriceChanged,
    );
    assert_eq!(e.new_price(), Some(27.26));
}

#[tokio::test]
async fn buy_errors() {
    let m = Mock::start();
    let c = m.client("TESTKEY");
    code(
        c.buy_number(7001, BuyOptions::new()).await,
        ErrorCode::NoNumbers,
    );
    let e = code(
        c.buy_number(9000, BuyOptions::new()).await,
        ErrorCode::InsufficientBalance,
    );
    assert_eq!((e.price(), e.balance()), (Some(300.0), Some(250.0)));
    code(
        c.buy_number(1146, BuyOptions::new().tier(0.3)).await,
        ErrorCode::TierUnavailable,
    );
    code(
        c.buy_number(1146, BuyOptions::new().max_price(0.0)).await,
        ErrorCode::InvalidArgument,
    );
}

#[tokio::test]
async fn buy_and_wait() {
    let m = Mock::start();
    let c = m.client("TESTKEY");
    let order = c
        .buy_number(1146, BuyOptions::new().max_price(40.0))
        .await
        .unwrap();
    assert!(order.order_id > 0);
    assert_eq!(
        (order.phone_number.as_str(), order.price, order.expires_at),
        ("6281234567890", Some(27.26), Some(1796413472))
    );
    assert_eq!(m.last().await["query"]["max_price"], "40");
    let wait = WaitOptions::default()
        .timeout(Duration::from_secs(10))
        .interval(Duration::from_millis(50));
    let sms = c.wait_for_sms(order.order_id, wait).await.unwrap();
    assert_eq!(sms.status, Status::Received);
    assert_eq!(
        (
            sms.code.as_deref(),
            sms.messages.len(),
            sms.can_request_another
        ),
        (Some("482913"), 1, true)
    );
    assert_eq!(
        sms.messages[0].text.as_deref(),
        Some("Your WhatsApp code: 482-913")
    );
    c.finish_order(order.order_id).await.unwrap();
}

#[tokio::test]
async fn tier_buy() {
    let m = Mock::start();
    let order = m
        .client("TESTKEY")
        .buy_number(1146, BuyOptions::new().tier(0.25))
        .await
        .unwrap();
    assert_eq!(order.price, Some(43.62));
    assert_eq!(m.last().await["query"]["tier"], "0.25");
}

#[tokio::test]
async fn cancel() {
    let m = Mock::start();
    let c = m.client("TESTKEY");
    let e = code(c.cancel_order(601).await, ErrorCode::CancelTooEarly);
    assert_eq!(e.retry_after(), Some(Duration::from_secs(42)));
    code(c.cancel_order(603).await, ErrorCode::AlreadyCompleted);
    c.cancel_order(602).await.unwrap();
}

#[tokio::test]
async fn cancelled_and_timeout() {
    let m = Mock::start();
    let c = m.client("TESTKEY");
    assert_eq!(c.get_sms(777).await.unwrap().status, Status::Cancelled);
    let fast = WaitOptions::default().interval(Duration::from_millis(50));
    code(c.wait_for_sms(777, fast).await, ErrorCode::OrderCancelled);
    code(
        c.wait_for_sms(888, fast.timeout(Duration::from_millis(300)))
            .await,
        ErrorCode::Timeout,
    );
    code(c.get_sms(404).await, ErrorCode::OrderNotFound);
}

#[tokio::test]
async fn minimal_sms() {
    let m = Mock::start();
    let sms = m.client("TESTKEY").get_sms(555).await.unwrap();
    assert_eq!(
        (
            sms.order_id,
            sms.status,
            sms.code.as_deref(),
            sms.messages.len(),
            sms.can_request_another,
            sms.expires_at
        ),
        (555, Status::Received, Some("1234"), 0, false, None)
    );
}

#[tokio::test]
async fn finish_and_repeat() {
    let m = Mock::start();
    let c = m.client("TESTKEY");
    code(c.finish_order(605).await, ErrorCode::FinishNotAllowed);
    code(
        c.request_another_sms(606).await,
        ErrorCode::RepeatNotAvailable,
    );
    c.request_another_sms(607).await.unwrap();
}

#[tokio::test]
async fn orders() {
    let m = Mock::start();
    let c = m.client("TESTKEY");
    let orders = c.list_orders(Some(2), 0).await.unwrap();
    assert_eq!(orders.len(), 2);
    assert_eq!(
        (
            orders[1].order_id,
            orders[1].status,
            orders[1].code.as_deref(),
            orders[1].price
        ),
        (123457, Status::Received, Some("482913"), Some(27.26))
    );
    assert_eq!(
        (orders[0].status, orders[0].code.as_deref()),
        (Status::Waiting, None)
    );
    assert_eq!(
        m.last().await["query"],
        serde_json::json!({"limit": "2", "offset": "0", "lang": "en"})
    );
    let rows = c.list_orders(None, 0).await.unwrap();
    assert_eq!(
        (
            rows[2].status,
            rows[2].price,
            rows[2].expires_at,
            rows[2].platform.as_str()
        ),
        (Status::Cancelled, None, None, "Telegram")
    );
}

#[tokio::test]
async fn user_agent_and_lang() {
    let m = Mock::start();
    let c = Client::builder()
        .api_key("TESTKEY")
        .base_url(&m.base)
        .user_agent("my-app/2.0")
        .lang(Lang::Tr)
        .build();
    c.get_balance().await.unwrap();
    let last = m.last().await;
    assert_eq!(
        last["user_agent"],
        format!("my-app/2.0 smsvar-rust/{}", smsvar::VERSION)
    );
    assert_eq!(last["query"]["lang"], "tr");
}

#[tokio::test]
async fn network_error() {
    let c = Client::builder()
        .api_key("SECRETKEY")
        .base_url("http://127.0.0.1:9/api/")
        .max_retries(0)
        .timeout(Duration::from_secs(2))
        .build();
    let e = code(c.get_balance().await, ErrorCode::NetworkError);
    let mut source: Option<&dyn std::error::Error> = Some(&e);
    while let Some(s) = source {
        assert!(
            !s.to_string().contains("SECRETKEY"),
            "API key in error: {s}"
        );
        assert!(
            !format!("{s:?}").contains("SECRETKEY"),
            "API key in error: {s:?}"
        );
        source = s.source();
    }
}

#[tokio::test]
async fn timeout() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}/api/", listener.local_addr().unwrap());
    let c = Client::builder()
        .api_key("TESTKEY")
        .base_url(base)
        .max_retries(0)
        .timeout(Duration::from_millis(300))
        .build();
    let e = code(c.get_balance().await, ErrorCode::NetworkError);
    assert!(e.message().contains("timed out"), "{e}");
    drop(listener);
}

#[test]
fn error_codes() {
    assert_eq!(
        ErrorCode::from_code("price_changed"),
        ErrorCode::PriceChanged
    );
    assert_eq!(ErrorCode::PriceChanged.as_str(), "price_changed");
    assert_eq!(
        ErrorCode::from_code("new_code"),
        ErrorCode::Other("new_code".to_string())
    );
    assert_eq!(
        ErrorCode::Other("new_code".to_string()).to_string(),
        "new_code"
    );
}
