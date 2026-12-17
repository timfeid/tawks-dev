//! Native Rust runtime bridge for auto-converted Tawks `.svelte` -> `.forma` components.
//! Connects LIVE to the authenticated Tawks `rspc` backend (`stack.rs`) for ticker, wallet,
//! store catalog, purchase history, and real purchases — with offline fallback only when no API is reachable.

#![allow(dead_code)]

use serde::Deserialize;
use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Duration;

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Wallet {
    #[serde(default)]
    pub rank: i64,
    #[serde(default)]
    pub tier: String,
    #[serde(default, alias = "xp")]
    pub score: i64,
    #[serde(default)]
    pub tickets: i64,
    #[serde(default)]
    pub rank_floor: i64,
    #[serde(default)]
    pub next_rank_at: i64,
    #[serde(default)]
    pub next_rank_tickets: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct StoreProduct {
    #[serde(default)]
    pub product_id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub price: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct StorePurchase {
    #[serde(default)]
    pub purchase_id: String,
    #[serde(default)]
    pub product_id: String,
    #[serde(default)]
    pub status: String,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct TickerGame {
    pub id: i64,
    pub url: String,
    pub away: String,
    pub home: String,
    pub away_score: i64,
    pub home_score: i64,
    pub status: String,
    pub live: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct TickerResponse {
    pub live: bool,
    pub games: Option<Vec<TickerGame>>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TypingUser {
    pub username: String,
}

/// Pass-through wrapper for `<Cosmetic slot="..." userId={...}>...</Cosmetic>` used by
/// auto-converted Svelte components such as `TypingIndicator`.
pub struct Cosmetic;

pub struct CosmeticProps {
    pub slot: forma_core::Prop<String>,
    pub user_id: forma_core::Prop<String>,
    pub children: Option<std::rc::Rc<dyn Fn(forma_core::NodeId)>>,
}

impl Cosmetic {
    pub fn mount(props: CosmeticProps) -> forma_core::NodeId {
        let root = forma_core::el_row();
        Self::mount_into(root, props)
    }

    pub fn mount_into(parent: forma_core::NodeId, props: CosmeticProps) -> forma_core::NodeId {
        let _ = (&props.slot, &props.user_id);
        let wrap = forma_core::el_row();
        forma_core::with_ui(|ui| {
            ui.append_child(parent, wrap);
        });
        if let Some(render) = props.children {
            render(wrap);
        }
        wrap
    }
}

struct RuntimeState {
    wallet: Wallet,
    products: Vec<StoreProduct>,
    purchases: Vec<StorePurchase>,
    toasts: Vec<String>,
}

impl Default for RuntimeState {
    fn default() -> Self {
        Self {
            wallet: Wallet {
                rank: 10,
                tier: "Gold III".into(),
                score: 3539,
                tickets: 1250,
                rank_floor: 3000,
                next_rank_at: 4000,
                next_rank_tickets: 300,
            },
            products: vec![
                StoreProduct {
                    product_id: "card-holo".into(),
                    name: "Holographic Card Foil".into(),
                    description: "Iridescent rainbow sweep across your Tawks profile card".into(),
                    price: 250,
                },
                StoreProduct {
                    product_id: "card-flames".into(),
                    name: "Inferno Aura".into(),
                    description: "Animated ember glow rising behind your name and avatar".into(),
                    price: 400,
                },
                StoreProduct {
                    product_id: "frame-neon".into(),
                    name: "Toxic Neon Frame".into(),
                    description: "Signature #39FF14 halo around your profile card & chat badge".into(),
                    price: 200,
                },
                StoreProduct {
                    product_id: "fx-fireworks".into(),
                    name: "Firework Finale Pack".into(),
                    description: "Multi-color radial celebration burst on rank-ups & wins".into(),
                    price: 600,
                },
                StoreProduct {
                    product_id: "title-glitch".into(),
                    name: "Signal Glitch Crest".into(),
                    description: "Chromatic RGB split title crest for legendary collectors".into(),
                    price: 2000,
                },
            ],
            purchases: vec![StorePurchase {
                purchase_id: "pur-1".into(),
                product_id: "frame-neon".into(),
                status: "fulfilled".into(),
            }],
            toasts: Vec::new(),
        }
    }
}

thread_local! {
    static STATE: RefCell<RuntimeState> = RefCell::new(RuntimeState::default());
}

#[allow(dead_code)]
pub fn reset_runtime_state() {
    STATE.with(|s| *s.borrow_mut() = RuntimeState::default());
    #[cfg(test)]
    crate::sidebar_layout::reset_for_tests();
}

#[allow(dead_code)]
pub fn last_toast() -> Option<String> {
    STATE.with(|s| s.borrow().toasts.last().cloned())
}

pub fn user_is_guest() -> bool {
    crate::stack::is_guest_session()
}

pub fn user_loading() -> bool {
    false
}

pub fn document_visibility_state() -> &'static str {
    "visible"
}

pub fn clear_timeout(_id: i64) {}

pub fn set_timeout(_ms: i64) -> i64 {
    1
}

pub fn toast_success(msg: &str) {
    STATE.with(|s| s.borrow_mut().toasts.push(msg.to_string()));
    crate::toasts::push_toast(crate::toasts::ToastKind::Success, msg);
    forma_core::trigger_confetti();
}

#[allow(dead_code)]
pub fn toast_info(msg: &str) {
    STATE.with(|s| s.borrow_mut().toasts.push(msg.to_string()));
    crate::toasts::push_toast(crate::toasts::ToastKind::Info, msg);
}

#[allow(dead_code)]
pub fn toast_error(msg: &str) {
    STATE.with(|s| s.borrow_mut().toasts.push(format!("ERR: {msg}")));
    crate::toasts::push_toast(crate::toasts::ToastKind::Error, msg);
}

#[cfg(test)]
pub fn take_toasts() -> Vec<String> {
    STATE.with(|s| std::mem::take(&mut s.borrow_mut().toasts))
}

pub fn seed_typing_users() -> HashMap<String, TypingUser> {
    // Only show real typing indicators when connected to a live stack (no fake users!).
    if crate::stack::is_live_api() {
        return HashMap::new();
    }
    let mut map = HashMap::new();
    map.insert(
        "zeddy".into(),
        TypingUser {
            username: "zeddy".into(),
        },
    );
    map
}

#[derive(Deserialize)]
struct RawTickerItem {
    #[serde(default)]
    title: String,
    #[serde(default)]
    detail: Option<String>,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    live: bool,
    #[serde(default)]
    position: i64,
    #[serde(default)]
    niche_id: Option<String>,
}

fn parse_ticker_rows(mut rows: Vec<RawTickerItem>) -> Vec<TickerGame> {
    // Prioritize live games first, then hockey/NHL games, then position order
    rows.sort_by_key(|r| {
        (
            !r.live,
            r.niche_id.as_deref() != Some("hockey"),
            r.position,
        )
    });

    let mut out = Vec::new();
    for (idx, r) in rows.into_iter().take(10).enumerate() {
        let clean = r.title.replace("**", "");
        let parts: Vec<&str> = clean.split('-').map(|s| s.trim()).collect();
        if parts.len() != 2 {
            continue;
        }
        let left: Vec<&str> = parts[0].split_whitespace().collect();
        let right: Vec<&str> = parts[1].split_whitespace().collect();
        let (away, away_score) = if left.len() >= 2 && left[0].parse::<i64>().is_ok() {
            (left[1].to_string(), left[0].parse::<i64>().unwrap_or(0))
        } else {
            (left.first().copied().unwrap_or("").to_string(), 0)
        };
        let (home, home_score) = if right.len() >= 2 && right[1].parse::<i64>().is_ok() {
            (right[0].to_string(), right[1].parse::<i64>().unwrap_or(0))
        } else {
            (right.first().copied().unwrap_or("").to_string(), 0)
        };
        let label = r.label.filter(|s| !s.trim().is_empty());
        let detail = r.detail.filter(|s| !s.trim().is_empty());
        let status = match (label, detail) {
            (Some(l), Some(d)) => format!("{l} · {d}"),
            (Some(l), None) => l,
            (None, Some(d)) => d,
            (None, None) => {
                if r.live {
                    "LIVE".into()
                } else {
                    "Scheduled".into()
                }
            }
        };
        out.push(TickerGame {
            id: (idx + 1) as i64,
            url: r.url.unwrap_or_else(|| "/niche/hockey/tonight".into()),
            away,
            home,
            away_score,
            home_score,
            status,
            live: r.live,
        });
    }
    out
}

/// Fetches live ticker items from authenticated `rspc/ticker_list` on the live Tawks API,
/// falling back to local Postgres or offline seed data only if unreachable.
pub fn fetch_json(url: &str) -> TickerResponse {
    if url == "/api/nhl/live" {
        if let Some(val) = crate::stack::fetch_ticker_list() {
            if let Ok(rows) = serde_json::from_value::<Vec<RawTickerItem>>(val) {
                let games = parse_ticker_rows(rows);
                if !games.is_empty() {
                    return TickerResponse {
                        live: true,
                        games: Some(games),
                    };
                }
            }
        }
        if let Some(games) = load_ticker_items_from_postgres() {
            if !games.is_empty() {
                return TickerResponse {
                    live: true,
                    games: Some(games),
                };
            }
        }
        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_millis(250))
            .build();
        if let Ok(resp) = agent.get("http://127.0.0.1:5174/api/nhl/live").call() {
            if let Ok(parsed) = resp.into_json::<TickerResponse>() {
                if parsed.games.as_ref().is_some_and(|g| !g.is_empty()) {
                    return parsed;
                }
            }
        }
    }
    TickerResponse {
        live: true,
        games: Some(vec![
            TickerGame {
                id: 1,
                url: "/niche/hockey/tonight".into(),
                away: "CBJ".into(),
                home: "NJD".into(),
                away_score: 3,
                home_score: 2,
                status: "3rd 04:12".into(),
                live: true,
            },
            TickerGame {
                id: 2,
                url: "/niche/hockey/tonight".into(),
                away: "ANA".into(),
                home: "SEA".into(),
                away_score: 1,
                home_score: 4,
                status: "2nd 11:05".into(),
                live: true,
            },
        ]),
    }
}

fn load_ticker_items_from_postgres() -> Option<Vec<TickerGame>> {
    let sql = r#"
        SELECT COALESCE(json_agg(row_to_json(t)), '[]'::json)::text FROM (
          SELECT title, detail, label, url, live, position, niche_id
          FROM ticker_items
          ORDER BY live DESC, position ASC
          LIMIT 10
        ) t;
    "#;
    let raw = crate::stack::psql_query(crate::stack::tawks_db_url(), sql)?;
    let rows: Vec<RawTickerItem> = serde_json::from_str(&raw).ok()?;
    Some(parse_ticker_rows(rows))
}

pub mod client {
    use super::*;

    pub fn store_wallet() -> Wallet {
        if let Some(val) = crate::stack::fetch_store_wallet() {
            if let Ok(w) = serde_json::from_value::<Wallet>(val) {
                return w;
            }
        }
        if crate::stack::is_live_api() {
            return Wallet {
                rank: 1,
                tier: "Guest".into(),
                score: 0,
                tickets: 0,
                rank_floor: 0,
                next_rank_at: 100,
                next_rank_tickets: 10,
            };
        }
        STATE.with(|s| s.borrow().wallet.clone())
    }

    pub fn store_list_products() -> Vec<StoreProduct> {
        if let Some(val) = crate::stack::fetch_store_products() {
            if let Ok(parsed) = serde_json::from_value::<Vec<StoreProduct>>(val) {
                return parsed;
            }
        }
        STATE.with(|s| s.borrow().products.clone())
    }

    pub fn store_purchase_history() -> Vec<StorePurchase> {
        if let Some(val) = crate::stack::fetch_store_purchases() {
            if let Ok(parsed) = serde_json::from_value::<Vec<StorePurchase>>(val) {
                return parsed;
            }
        }
        if crate::stack::is_live_api() {
            return Vec::new();
        }
        STATE.with(|s| s.borrow().purchases.clone())
    }

    pub fn store_purchase(product_id: String) {
        if crate::stack::is_live_api() {
            if crate::stack::mutate_store_purchase(&product_id).is_some() {
                toast_success("Purchase complete!");
            } else {
                toast_error("Not enough tickets or purchase unavailable.");
            }
            return;
        }
        STATE.with(|s| {
            let mut st = s.borrow_mut();
            let Some(price) = st
                .products
                .iter()
                .find(|p| p.product_id == product_id)
                .map(|p| p.price)
            else {
                return;
            };
            if st.wallet.tickets >= price {
                st.wallet.tickets -= price;
                let id = format!("pur-{}", st.purchases.len() + 1);
                st.purchases.insert(
                    0,
                    StorePurchase {
                        purchase_id: id,
                        product_id,
                        status: "fulfilled".into(),
                    },
                );
            }
        });
    }
}
