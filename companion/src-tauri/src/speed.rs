//! How long the steps took lately, kept in memory only, for the settings
//! page: a player who finds the translation slow can see where the time goes.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;

/// How many of each are kept.
const KEEP: usize = 20;

#[derive(Clone, Copy, Debug)]
pub enum Step {
    /// Capturing a region and reading its text.
    Reading,
    /// One answer from the AI, retries included.
    Answer,
    /// From a line appearing in the overlay to its translation.
    Translated,
    /// The reply assistant's answer.
    Reply,
    /// The companion's answer, look-ups included.
    Ask,
    /// The AI's look at the screen when 问伴侣 opens.
    Look,
}

#[derive(Default)]
pub struct Speed {
    /// Milliseconds, by step, newest last.
    samples: Mutex<[VecDeque<u32>; 6]>,
}

/// Typical (median) and slowest of the recent ones, in milliseconds.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct SpeedView {
    pub reading: Option<[u32; 2]>,
    pub answer: Option<[u32; 2]>,
    pub translated: Option<[u32; 2]>,
    pub reply: Option<[u32; 2]>,
    pub ask: Option<[u32; 2]>,
    pub look: Option<[u32; 2]>,
}

impl Speed {
    pub fn note(&self, step: Step, took: Duration) {
        let mut samples = self.samples.lock().unwrap_or_else(|e| e.into_inner());
        let list = &mut samples[step as usize];
        list.push_back(took.as_millis().min(u32::MAX as u128) as u32);
        while list.len() > KEEP {
            list.pop_front();
        }
    }

    pub fn view(&self) -> SpeedView {
        let samples = self.samples.lock().unwrap_or_else(|e| e.into_inner());
        let of = |list: &VecDeque<u32>| {
            let mut sorted: Vec<u32> = list.iter().copied().collect();
            sorted.sort_unstable();
            Some([*sorted.get(sorted.len() / 2)?, *sorted.last()?])
        };
        SpeedView {
            reading: of(&samples[0]),
            answer: of(&samples[1]),
            translated: of(&samples[2]),
            reply: of(&samples[3]),
            ask: of(&samples[4]),
            look: of(&samples[5]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typical_and_slowest() {
        let speed = Speed::default();
        assert_eq!(speed.view(), SpeedView::default());
        for ms in [900, 100, 300] {
            speed.note(Step::Answer, Duration::from_millis(ms));
        }
        assert_eq!(speed.view().answer, Some([300, 900]));
        assert_eq!(speed.view().reading, None);
        // Only the recent ones count.
        for _ in 0..KEEP {
            speed.note(Step::Answer, Duration::from_millis(50));
        }
        assert_eq!(speed.view().answer, Some([50, 50]));
    }
}
