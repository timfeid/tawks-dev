//! Every live activity the receivers know about, and the one to show. A
//! first-party game wins over anything relayed from Discord's protocol; among
//! the rest the latest report wins.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use serde::Serialize;
use tokio::sync::watch;

use crate::schema::{OfflineResult, RichActivity};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    FirstParty,
    Discord,
    ArRpc,
}

/// What the desktop app reports: the game (a Discord application id or a
/// first-party id) and its activity.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Reported {
    pub game_id: String,
    pub activity: RichActivity,
}

/// A finished offline game or season, passed on as it arrives.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OfflineReport {
    pub game_id: String,
    pub result: OfflineResult,
}

struct Entry {
    source: Source,
    reported: Reported,
    sequence: u64,
}

#[derive(Default)]
struct Entries {
    by_key: HashMap<String, Entry>,
    sequence: u64,
}

pub struct Hub {
    entries: Mutex<Entries>,
    shown: watch::Sender<Option<Reported>>,
    results: tokio::sync::broadcast::Sender<OfflineReport>,
}

impl Hub {
    pub fn new() -> Arc<Self> {
        Arc::new(Hub {
            entries: Mutex::new(Entries::default()),
            shown: watch::channel(None).0,
            results: tokio::sync::broadcast::channel(16).0,
        })
    }

    pub fn subscribe_results(&self) -> tokio::sync::broadcast::Receiver<OfflineReport> {
        self.results.subscribe()
    }

    pub fn offline_result(&self, game_id: &str, result: OfflineResult) {
        let _ = self.results.send(OfflineReport {
            game_id: game_id.to_string(),
            result,
        });
    }

    pub fn subscribe(&self) -> watch::Receiver<Option<Reported>> {
        self.shown.subscribe()
    }

    pub fn current(&self) -> Option<Reported> {
        self.shown.borrow().clone()
    }

    /// Sets or, with `None`, clears what the connection `key` reports.
    pub fn set(&self, key: &str, source: Source, game_id: &str, activity: Option<RichActivity>) {
        let mut entries = self.entries.lock().unwrap();
        match activity {
            Some(activity) => {
                entries.sequence += 1;
                let sequence = entries.sequence;
                entries.by_key.insert(
                    key.to_string(),
                    Entry {
                        source,
                        reported: Reported {
                            game_id: game_id.to_string(),
                            activity,
                        },
                        sequence,
                    },
                );
            }
            None => {
                entries.by_key.remove(key);
            }
        }
        self.publish(&entries);
    }

    pub fn remove(&self, key: &str) {
        let mut entries = self.entries.lock().unwrap();
        if entries.by_key.remove(key).is_some() {
            self.publish(&entries);
        }
    }

    pub fn remove_source(&self, source: Source) {
        let mut entries = self.entries.lock().unwrap();
        entries.by_key.retain(|_, entry| entry.source != source);
        self.publish(&entries);
    }

    fn publish(&self, entries: &Entries) {
        let best = entries
            .by_key
            .values()
            .max_by_key(|e| (e.source == Source::FirstParty, e.sequence))
            .map(|e| e.reported.clone());
        self.shown.send_if_modified(|shown| {
            if *shown == best {
                return false;
            }
            *shown = best;
            true
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn activity(details: &str) -> Option<RichActivity> {
        Some(RichActivity {
            details: Some(details.into()),
            ..Default::default()
        })
    }

    #[test]
    fn first_party_wins_then_latest() {
        let hub = Hub::new();
        hub.set("a", Source::Discord, "1", activity("one"));
        hub.set("b", Source::FirstParty, "tawks:pucklab", activity("hut"));
        hub.set("c", Source::Discord, "2", activity("two"));
        assert_eq!(hub.current().unwrap().game_id, "tawks:pucklab");
        hub.remove("b");
        assert_eq!(hub.current().unwrap().game_id, "2");
        hub.set("c", Source::Discord, "2", None);
        assert_eq!(hub.current().unwrap().game_id, "1");
        hub.remove_source(Source::Discord);
        assert!(hub.current().is_none());
    }

    #[test]
    fn unchanged_reports_do_not_notify() {
        let hub = Hub::new();
        let mut seen = hub.subscribe();
        hub.set("a", Source::Discord, "1", activity("one"));
        assert!(seen.has_changed().unwrap());
        seen.borrow_and_update();
        hub.set("a", Source::Discord, "1", activity("one"));
        assert!(!seen.has_changed().unwrap());
    }
}
