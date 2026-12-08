//! How many tokens the AI has used, as the provider reports it with every
//! answer, kept in usage.json in the app's config folder. Only numbers: no
//! messages and no keys.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::providers::Protocol;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Tally {
    pub requests: u64,
    /// Input that was neither read from the cache nor written to it.
    pub input: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub output: u64,
    /// Estimated US dollars, for the requests whose price is known.
    pub dollars: f64,
    /// Requests whose price is not known.
    pub unpriced: u64,
}

impl Tally {
    /// What one answer used.
    pub fn of(protocol: Protocol, model: &str, answer: &Value) -> Option<Tally> {
        let usage = answer.get("usage")?;
        let number = |pointer: &str| usage.pointer(pointer).and_then(Value::as_u64).unwrap_or(0);
        let mut tally = match protocol {
            Protocol::Anthropic => Tally {
                input: number("/input_tokens"),
                cache_read: number("/cache_read_input_tokens"),
                cache_write: number("/cache_creation_input_tokens"),
                output: number("/output_tokens"),
                ..Tally::default()
            },
            Protocol::OpenAi => {
                let cached = number("/prompt_tokens_details/cached_tokens");
                Tally {
                    input: number("/prompt_tokens").saturating_sub(cached),
                    cache_read: cached,
                    output: number("/completion_tokens"),
                    ..Tally::default()
                }
            }
        };
        tally.requests = 1;
        match price(protocol, model) {
            Some([input, cache_read, cache_write, output]) => {
                tally.dollars = (tally.input as f64 * input
                    + tally.cache_read as f64 * cache_read
                    + tally.cache_write as f64 * cache_write
                    + tally.output as f64 * output)
                    / 1e6;
            }
            None => tally.unpriced = 1,
        }
        Some(tally)
    }

    fn add(&mut self, other: &Tally) {
        self.requests += other.requests;
        self.input += other.input;
        self.cache_read += other.cache_read;
        self.cache_write += other.cache_write;
        self.output += other.output;
        self.dollars += other.dollars;
        self.unpriced += other.unpriced;
    }
}

/// US dollars per million tokens, as of December 2026: input, cache read,
/// cache write (5 minutes), output. Our prompts are far below the 100K tokens
/// from which Haiku costs more.
fn price(protocol: Protocol, model: &str) -> Option<[f64; 4]> {
    match (protocol, model) {
        (Protocol::Anthropic, "claude-haiku-5-5") => Some([0.10, 0.01, 0.125, 0.50]),
        (Protocol::Anthropic, "claude-sonnet-5-5") => Some([2.0, 0.10, 2.5, 10.0]),
        _ => None,
    }
}

/// Quarters of an hour: the page adds up today's, in any time zone.
const SLOT: u64 = 15 * 60;
const KEEP_SLOTS: u64 = 4 * 48;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Usage {
    /// When counting began, in seconds since 1970.
    pub since: u64,
    pub total: Tally,
    /// The last two days, by when each slot begins.
    pub recent: BTreeMap<u64, Tally>,
}

impl Usage {
    fn add(&mut self, tally: &Tally, now: u64) {
        if self.since == 0 {
            self.since = now;
        }
        self.total.add(tally);
        self.recent.entry(now / SLOT * SLOT).or_default().add(tally);
        self.recent.retain(|at, _| at + KEEP_SLOTS * SLOT > now);
    }
}

pub struct Meter {
    path: PathBuf,
    usage: Mutex<Usage>,
}

impl Meter {
    pub fn load(path: PathBuf) -> Meter {
        let usage = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        Meter { path, usage: Mutex::new(usage) }
    }

    pub fn add(&self, tally: &Tally) {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let mut usage = self.usage.lock().unwrap_or_else(|e| e.into_inner());
        usage.add(tally, now);
        // Not worth failing a translation for.
        if let (Some(folder), Ok(text)) = (self.path.parent(), serde_json::to_string(&*usage)) {
            let temporary = self.path.with_extension("json.tmp");
            let _ = std::fs::create_dir_all(folder);
            if std::fs::write(&temporary, text).is_ok() {
                let _ = std::fs::rename(&temporary, &self.path);
            }
        }
    }

    pub fn get(&self) -> Usage {
        self.usage.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn claude_usage() {
        let answer = json!({"usage": {"input_tokens": 1000, "cache_read_input_tokens": 2000, "cache_creation_input_tokens": 400, "output_tokens": 100}});
        let tally = Tally::of(Protocol::Anthropic, "claude-haiku-5-5", &answer).unwrap();
        assert_eq!((tally.input, tally.cache_read, tally.cache_write, tally.output), (1000, 2000, 400, 100));
        // 1000 × 0.10 + 2000 × 0.01 + 400 × 0.125 + 100 × 0.50 = 220
        assert!((tally.dollars - 220.0 / 1e6).abs() < 1e-12);
        assert_eq!(tally.unpriced, 0);
    }

    #[test]
    fn other_usage() {
        let answer = json!({"usage": {"prompt_tokens": 1000, "completion_tokens": 50, "prompt_tokens_details": {"cached_tokens": 600}}});
        let tally = Tally::of(Protocol::OpenAi, "x", &answer).unwrap();
        assert_eq!((tally.input, tally.cache_read, tally.output, tally.unpriced), (400, 600, 50, 1));
        assert_eq!(Tally::of(Protocol::OpenAi, "x", &json!({})), None);
    }

    #[test]
    fn adding_up_and_saving() {
        let one = Tally { requests: 1, input: 10, ..Tally::default() };
        let mut usage = Usage::default();
        usage.add(&one, 1_000_000);
        usage.add(&one, 1_000_001);
        usage.add(&one, 1_000_000 + 3 * 24 * 3600);
        assert_eq!((usage.total.requests, usage.recent.len(), usage.since), (3, 1, 1_000_000));

        let path = std::env::temp_dir().join(format!("wl-usage-{}.json", crate::config::new_id(0)));
        Meter::load(path.clone()).add(&one);
        assert_eq!(Meter::load(path.clone()).get().total, one);
        std::fs::remove_file(path).ok();
    }
}
