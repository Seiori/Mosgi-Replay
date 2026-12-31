pub mod audio;
mod capture;
pub mod encoder;
pub mod file;
pub mod mix;

use crate::sources::Source;
use audio::{Names, Track};
use capture::Capture;
use encoder::EncoderChoice;
use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    thread::{self, JoinHandle},
    time::Duration,
};
use windows::{
    Win32::{
        Foundation::HWND,
        Media::MediaFoundation::{
            IMFAttributes, IMFSample, MF_VERSION, MFCreateAttributes, MFSTARTUP_FULL, MFStartup,
        },
        System::{
            Com::{COINIT_MULTITHREADED, CoInitializeEx},
            Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
        },
    },
    core::Result,
};

pub const TICKS_PER_SECOND: i64 = 10_000_000;
const WIDEST: f64 = 4096.;
const SPARE_TRACKS: usize = 2;

#[derive(Clone, Copy)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy)]
pub struct Video {
    pub size: Size,
    pub rate: u32,
    pub bitrate: u32,
}

#[derive(Clone, Copy)]
pub struct Format {
    pub tallest: u32,
    pub rate: u32,
    pub bits_per_pixel: f64,
}

impl Format {
    pub const TESTED: Self = Self {
        tallest: 1440,
        rate: 60,
        bits_per_pixel: 0.09,
    };

    pub fn video(&self, width: f64, height: f64) -> Video {
        let scale = (f64::from(self.tallest) / height)
            .min(WIDEST / width)
            .min(1.);
        let even = |value: f64| ((value * scale / 2.).round() as u32 * 2).max(128);
        let size = Size {
            width: even(width),
            height: even(height),
        };
        let pixels = f64::from(size.width) * f64::from(size.height);
        let pictures = f64::from(self.rate + 60) / 2.;
        Video {
            size,
            rate: self.rate,
            bitrate: (pixels * pictures * self.bits_per_pixel) as u32,
        }
    }
}

impl Video {
    pub fn work(&self) -> f64 {
        f64::from(self.size.width) * f64::from(self.size.height) * f64::from(self.rate)
    }
}

#[derive(Clone, Copy)]
pub struct Target {
    pub window: isize,
    pub process: u32,
}

impl Target {
    fn handle(&self) -> HWND {
        HWND(self.window as _)
    }
}

pub struct Shared<T>(pub T);

unsafe impl<T> Send for Shared<T> {}

pub enum Packet {
    Video(Shared<IMFSample>),
    Sound {
        track: usize,
        at: i64,
        samples: Vec<i16>,
    },
}

#[derive(Default)]
struct Progress {
    stop: AtomicBool,
    sent: AtomicU64,
    missed: AtomicU64,
}

pub struct Recording {
    progress: Arc<Progress>,
    started: i64,
    pub video: Video,
    names: Arc<Names>,
    pub missing: Vec<String>,
    threads: Vec<JoinHandle<std::result::Result<(), String>>>,
}

pub struct Finished {
    pub seconds: f64,
    pub missed_frames: u64,
    pub problems: Vec<String>,
}

pub fn prepare_thread() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let _ = MFStartup(MF_VERSION, MFSTARTUP_FULL);
    }
}

pub fn new_attributes() -> Result<IMFAttributes> {
    let mut attributes = None;
    unsafe { MFCreateAttributes(&mut attributes, 1)? };
    Ok(attributes.unwrap())
}

pub fn now() -> i64 {
    let (mut count, mut frequency) = (0, 0);
    unsafe {
        let _ = QueryPerformanceCounter(&mut count);
        let _ = QueryPerformanceFrequency(&mut frequency);
    }
    (count as i128 * TICKS_PER_SECOND as i128 / frequency as i128) as i64
}

impl Recording {
    pub fn start(
        target: Target,
        choice: &EncoderChoice,
        format: Format,
        sources: Vec<Source>,
        path: &Path,
    ) -> Result<Self> {
        prepare_thread();
        let capture = Capture::new(target, choice, format)?;
        let video = capture.video();
        let progress = Arc::new(Progress::default());
        let started = now();
        let (packets, incoming) = mpsc::channel();

        let names = Arc::new(Names::new(&sources));
        let sounds = sources.len() + SPARE_TRACKS;
        let mut missing = Vec::new();
        let mut threads = Vec::new();
        let encoder = choice.start(capture.device(), video, packets.clone())?;
        for number in 0..sounds {
            let source = sources.get(number);
            let track = Shared(Track::open(source.cloned(), number));
            if track.0.is_missing() {
                missing.extend(source.map(|source| source.name().to_owned()));
            }
            let names = names.clone();
            let progress = progress.clone();
            let packets = packets.clone();
            threads.push(thread::spawn(move || {
                prepare_thread();
                let track = track;
                track.0.run(started, &names, &progress.stop, &packets);
                Ok(())
            }));
        }
        drop(packets);
        threads.push(thread::spawn({
            let capture = Shared(capture);
            let progress = progress.clone();
            move || {
                prepare_thread();
                let capture = capture;
                let result = capture.0.run(started, &progress, &encoder.frames);
                progress.stop.store(true, Ordering::Relaxed);
                let encoded = encoder.finish();
                thread::spawn(move || {
                    prepare_thread();
                    let capture = capture;
                    capture.0.close();
                });
                result.map_err(|error| format!("capture: {}", error.message()))?;
                encoded.map_err(|error| format!("encoder: {}", error.message()))
            }
        }));
        threads.push(thread::spawn({
            let path = path.to_owned();
            let progress = progress.clone();
            move || {
                prepare_thread();
                file::write(&path, video, sounds, &incoming).map_err(|error| {
                    progress.stop.store(true, Ordering::Relaxed);
                    format!("file: {}", error.message())
                })
            }
        }));
        Ok(Self {
            progress,
            started,
            video,
            names,
            missing,
            threads,
        })
    }

    pub fn tracks(&self) -> Vec<String> {
        self.names.all()
    }

    pub fn position(&self) -> f64 {
        (now() - self.started) as f64 / TICKS_PER_SECOND as f64
    }

    pub fn ended(&self) -> bool {
        self.progress.stop.load(Ordering::Relaxed)
    }

    pub fn finish(self) -> Finished {
        self.progress.stop.store(true, Ordering::Relaxed);
        let mut problems = Vec::new();
        for thread in self.threads {
            match thread.join() {
                Ok(Ok(())) => {}
                Ok(Err(problem)) => problems.push(problem),
                Err(_) => problems.push("a recording thread crashed".into()),
            }
        }
        Finished {
            seconds: self.progress.sent.load(Ordering::Relaxed) as f64 / f64::from(self.video.rate),
            missed_frames: self.progress.missed.load(Ordering::Relaxed),
            problems,
        }
    }
}

pub fn wait(milliseconds: u64) {
    thread::sleep(Duration::from_millis(milliseconds));
}
