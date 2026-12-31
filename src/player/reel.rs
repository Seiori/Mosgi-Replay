use super::{ClipState, Player};
use crate::highlights::{AFTER_MOMENT, BEFORE_MOMENT};
use gpui::Context;

const ENDING: f64 = 0.3;

pub struct Reel {
    moments: Vec<f64>,
    spans: Vec<(f64, f64)>,
    at: usize,
}

impl Reel {
    pub fn count(&self) -> usize {
        self.moments.len()
    }

    pub fn length(&self) -> String {
        let seconds: f64 = self.spans.iter().map(|(start, end)| end - start).sum();
        if seconds < 60. {
            format!("{seconds:.0} s")
        } else {
            format!("{:.0} min", seconds / 60.)
        }
    }
}

impl Player {
    pub fn reel_of(&self, moments: impl IntoIterator<Item = (f64, f64)>) -> Option<Reel> {
        let duration = self.duration();
        let mut reel = Reel {
            moments: Vec::new(),
            spans: Vec::new(),
            at: 0,
        };
        for (from, to) in moments {
            let start = (from - BEFORE_MOMENT).max(0.);
            let end = (to + AFTER_MOMENT).min(duration);
            if end <= start {
                continue;
            }
            reel.moments.push(from);
            match reel.spans.last_mut() {
                Some(last) if start <= last.1 => last.1 = last.1.max(end),
                _ => reel.spans.push((start, end)),
            }
        }
        (!reel.spans.is_empty()).then_some(reel)
    }

    pub fn game_reel(&self, moments: &[f64]) -> Option<Reel> {
        let video = |seconds: &f64| self.saved.details.video_time(*seconds);
        self.reel_of(moments.iter().map(video).map(|seconds| (seconds, seconds)))
    }

    pub fn start_reel(&mut self, reel: Option<Reel>, cx: &mut Context<Self>) {
        self.reel = reel;
        self.leave_page(cx);
        self.play_part(0, cx);
        self.set_paused(false);
    }

    pub fn stop_reel(&mut self, cx: &mut Context<Self>) {
        self.reel = None;
        cx.notify();
    }

    pub fn play_part(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(reel) = &mut self.reel else {
            return;
        };
        let Some(&(start, end)) = reel.spans.get(at) else {
            self.set_paused(true);
            self.stop_reel(cx);
            return;
        };
        reel.at = at;
        if !matches!(self.clip, ClipState::Working(_)) {
            self.clip = ClipState::Idle;
            self.clip_start = Some(start);
            self.clip_end = Some(end);
        }
        self.seek(start);
        cx.notify();
    }

    pub fn step_reel(&mut self, forward: bool, cx: &mut Context<Self>) -> bool {
        let Some(at) = self.reel.as_ref().map(|reel| reel.at) else {
            return false;
        };
        let next = if forward {
            at + 1
        } else {
            at.saturating_sub(1)
        };
        self.play_part(next, cx);
        true
    }

    pub fn follow_reel(&mut self, cx: &mut Context<Self>) {
        let Some(reel) = &self.reel else {
            return;
        };
        let here = self.position();
        let finished = |(_, end): &(f64, f64)| here >= end.min(self.duration() - ENDING);
        if !finished(&reel.spans[reel.at]) {
            return;
        }
        let left = reel.spans[reel.at..]
            .iter()
            .take_while(|span| finished(span));
        let next = reel.at + left.count();
        self.play_part(next, cx);
    }

    pub fn reel_place(&self) -> Option<String> {
        let reel = self.reel.as_ref()?;
        let begun = self.position().max(reel.spans[reel.at].0) + BEFORE_MOMENT + 0.1;
        let passed = reel.moments.partition_point(|moment| *moment <= begun);
        Some(format!("{} of {}", passed.max(1), reel.count()))
    }
}
