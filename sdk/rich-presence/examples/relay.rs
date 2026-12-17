//! The desktop app's first-party receiver on its own, for harnesses: listens
//! on the given loopback port and prints what the app would report, one JSON
//! line per change (`null` when the game stops reporting).
//!
//!   cargo run -p tawks-rich-presence --features receiver --example relay -- 6473

use tawks_rich_presence::{
    hub::Hub,
    run::{self, CancellationToken},
};

#[tokio::main]
async fn main() {
    let port: u16 = std::env::args()
        .nth(1)
        .and_then(|p| p.parse().ok())
        .unwrap_or(*tawks_rich_presence::first_party::PORTS.start());
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
        .await
        .expect("port in use");
    let hub = Hub::new();
    let mut shown = hub.subscribe();
    tokio::spawn(run::first_party(
        listener,
        hub.clone(),
        CancellationToken::new(),
    ));
    eprintln!("listening on 127.0.0.1:{port}");
    while shown.changed().await.is_ok() {
        let current = shown.borrow_and_update().clone();
        println!("{}", serde_json::to_string(&current).unwrap());
    }
}
