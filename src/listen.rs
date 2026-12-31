use crate::{
    app::{Home, Page},
    record::audio::{Input, Speakers},
    sources::Source,
};
use gpui::{Context, Task, Window};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    thread,
    time::Duration,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

const BETWEEN_PACKETS: Duration = Duration::from_millis(10);
const BETWEEN_DRAWINGS: Duration = Duration::from_millis(33);
const LOUDEST: f32 = 32_768.;
const QUIETEST_DECIBELS: f32 = 54.;
const FALL: f32 = 0.05;

#[derive(Default)]
struct Shared {
    peak: AtomicU32,
    aloud: AtomicBool,
    broken: AtomicBool,
    stopped: AtomicBool,
}

pub struct Listener {
    device: String,
    level: f32,
    broken: bool,
    shared: Arc<Shared>,
    _drawing: Task<()>,
}

impl Listener {
    fn start(device: String, cx: &mut Context<Home>) -> Self {
        let shared = Arc::new(Shared::default());
        let (heard, id) = (shared.clone(), device.clone());
        thread::spawn(move || {
            if listen(&id, &heard).is_err() {
                heard.broken.store(true, Ordering::Relaxed);
            }
        });
        let drawing = cx.spawn(async move |home, cx| {
            loop {
                cx.background_executor().timer(BETWEEN_DRAWINGS).await;
                let drawn = home.update(cx, |home, cx| {
                    if home.listener.as_mut().is_some_and(Listener::measure) {
                        cx.notify();
                    }
                });
                if drawn.is_err() {
                    break;
                }
            }
        });
        Self {
            device,
            level: 0.,
            broken: false,
            shared,
            _drawing: drawing,
        }
    }

    fn measure(&mut self) -> bool {
        let (before, was_broken) = (self.level, self.broken);
        let peak = self.shared.peak.swap(0, Ordering::Relaxed) as f32 / LOUDEST;
        let level = 1. + 20. * peak.max(f32::MIN_POSITIVE).log10() / QUIETEST_DECIBELS;
        self.level = level.max(self.level - FALL).clamp(0., 1.);
        self.broken = self.shared.broken.load(Ordering::Relaxed);
        (before - self.level).abs() > 0.002 || was_broken != self.broken
    }

    pub fn level(&self) -> f32 {
        self.level
    }

    pub fn is_broken(&self) -> bool {
        self.broken
    }

    pub fn is_aloud(&self) -> bool {
        self.shared.aloud.load(Ordering::Relaxed)
    }

    pub fn hear(&self, aloud: bool) {
        self.shared.aloud.store(aloud, Ordering::Relaxed);
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.shared.stopped.store(true, Ordering::Relaxed);
    }
}

fn listen(device: &str, shared: &Shared) -> windows::core::Result<()> {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let mut input = Input::open(&Source::Microphone(device.into()))?;
    let mut speakers = None;
    while !shared.stopped.load(Ordering::Relaxed) {
        if !shared.aloud.load(Ordering::Relaxed) {
            speakers = None;
        } else if speakers.is_none() {
            speakers = Speakers::open().ok();
            shared.aloud.store(speakers.is_some(), Ordering::Relaxed);
        }
        while let Some((_, samples)) = input.take()? {
            let peak = samples.iter().map(|sample| sample.unsigned_abs()).max();
            shared
                .peak
                .fetch_max(peak.unwrap_or(0).into(), Ordering::Relaxed);
            if speakers
                .as_ref()
                .is_some_and(|speakers| speakers.play(&samples).is_err())
            {
                speakers = None;
                shared.aloud.store(false, Ordering::Relaxed);
            }
        }
        thread::sleep(BETWEEN_PACKETS);
    }
    Ok(())
}

impl Home {
    pub fn listen_while_shown(&mut self, window: &Window, cx: &mut Context<Self>) {
        let shown = self.setup.is_some() || self.is_on(Page::Settings);
        let chosen = match &self.setup {
            Some(setup) => setup.microphone.clone(),
            None => self.settings().microphone,
        };
        let device = chosen
            .filter(|_| shown && window.is_window_active())
            .map(|microphone| microphone.id);
        if self.listener.as_ref().map(|listener| &listener.device) != device.as_ref() {
            self.listener = device.map(|device| Listener::start(device, cx));
        }
    }
}
