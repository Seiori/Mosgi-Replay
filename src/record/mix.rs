use super::audio::{CHANNELS, RATE};
use std::collections::VecDeque;

const JOINED: i64 = RATE as i64 / 100;

struct Part {
    gain: f32,
    reached: i64,
}

pub struct Mix {
    parts: Vec<Part>,
    start: i64,
    waiting: VecDeque<f32>,
}

impl Mix {
    pub fn new(gains: impl IntoIterator<Item = f32>) -> Self {
        Self {
            parts: gains
                .into_iter()
                .map(|gain| Part { gain, reached: 0 })
                .collect(),
            start: 0,
            waiting: VecDeque::new(),
        }
    }

    pub fn add(&mut self, part: usize, at: i64, samples: &[i16]) -> Option<(i64, Vec<i16>)> {
        let channels = i64::from(CHANNELS);
        let Part { gain, reached } = self.parts[part];
        let at = if (at - reached).abs() < JOINED {
            reached
        } else {
            at
        };
        let skipped = (self.start - at).max(0) * channels;
        let samples = samples.get(skipped as usize..).unwrap_or_default();
        let first = ((at.max(self.start) - self.start) * channels) as usize;
        let end = first + samples.len();
        if self.waiting.len() < end {
            self.waiting.resize(end, 0.);
        }
        for (sum, sample) in self.waiting.range_mut(first..end).zip(samples) {
            *sum += f32::from(*sample) * gain;
        }
        self.parts[part].reached = reached.max(self.start + end as i64 / channels);
        let ready = self.parts.iter().map(|part| part.reached).min()?;
        self.take(ready)
    }

    pub fn rest(&mut self) -> Option<(i64, Vec<i16>)> {
        self.take(self.start + self.waiting.len() as i64 / i64::from(CHANNELS))
    }

    fn take(&mut self, until: i64) -> Option<(i64, Vec<i16>)> {
        let at = self.start;
        if until <= at {
            return None;
        }
        let count = (until - at) as usize * usize::from(CHANNELS);
        self.start = until;
        Some((
            at,
            self.waiting.drain(..count).map(|sum| sum as i16).collect(),
        ))
    }
}
