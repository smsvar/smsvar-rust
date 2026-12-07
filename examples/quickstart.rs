//! Buy a WhatsApp number, wait for the code and close the order.
//!
//!     SMSVAR_API_KEY=sandbox cargo run --example quickstart
//!
//! With the key "sandbox" nothing is charged: the number is fictional and a code arrives after about 15 seconds.

use smsvar::{BuyOptions, Client, ErrorCode, WaitOptions};
use std::time::Duration;

#[tokio::main]
async fn main() -> Result<(), smsvar::Error> {
    let key = std::env::var("SMSVAR_API_KEY").unwrap_or_else(|_| smsvar::SANDBOX_KEY.to_string());
    let client = Client::builder()
        .api_key(key)
        .user_agent("quickstart/1.0")
        .build();

    let platforms = client.list_platforms().await?;
    let whatsapp = platforms
        .iter()
        .find(|p| p.name.eq_ignore_ascii_case("whatsapp"))
        .expect("WhatsApp is on sale");
    let mut offers: Vec<_> = client
        .list_countries(whatsapp.id)
        .await?
        .into_iter()
        .filter(|o| o.stock > 0)
        .collect();
    offers.sort_by(|a, b| {
        (a.recommended.unwrap_or(99), a.price)
            .partial_cmp(&(b.recommended.unwrap_or(99), b.price))
            .unwrap()
    });
    let offer = offers
        .first()
        .expect("no WhatsApp numbers in stock right now");
    println!(
        "Buying {} for at most {:.2} TRY",
        offer.country, offer.price
    );

    let order = match client
        .buy_number(offer.service_id, BuyOptions::new().max_price(offer.price))
        .await
    {
        Ok(order) => order,
        Err(e) if *e.code() == ErrorCode::PriceChanged => {
            println!(
                "The price is now {:.2} TRY; run again to accept it.",
                e.new_price().unwrap_or_default()
            );
            return Ok(());
        }
        Err(e) => return Err(e),
    };
    println!("Number: +{} (order {})", order.phone_number, order.order_id);

    match client
        .wait_for_sms(
            order.order_id,
            WaitOptions::default().timeout(Duration::from_secs(300)),
        )
        .await
    {
        Ok(sms) => {
            println!("Code: {}", sms.code.unwrap_or_default());
            client.finish_order(order.order_id).await?;
        }
        Err(e) if *e.code() == ErrorCode::Timeout => {
            // allowed 2-10 minutes after purchase; the price goes back to the balance
            client.cancel_order(order.order_id).await?;
            println!("No SMS in 5 minutes, the order was cancelled.");
        }
        Err(e) => return Err(e),
    }
    Ok(())
}
