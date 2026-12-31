use super::{Packet, TICKS_PER_SECOND, now, wait};
use crate::{
    game::program_path,
    sources::{Source, programs},
};
use std::{
    mem::ManuallyDrop,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{Sender, channel},
    },
    time::Duration,
};
use windows::{
    Win32::{
        Foundation::E_FAIL,
        Media::Audio::*,
        System::{
            Com::{
                BLOB, CLSCTX_ALL, CoCreateInstance,
                StructuredStorage::{
                    PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0,
                },
            },
            Variant::VT_BLOB,
        },
    },
    core::{Error, HRESULT, HSTRING, IUnknown, Interface, Ref, Result, implement},
};

pub const RATE: u32 = 48_000;
pub const CHANNELS: u16 = 2;
const LARGEST_DRIFT: i64 = RATE as i64 / 50;
const QUIET_DELAY: i64 = RATE as i64 / 4;
const BETWEEN_LOOKS: i64 = 5 * TICKS_PER_SECOND;
const LONGEST_GAP: i64 = 60 * RATE as i64;
const ONE_SIDED: i32 = 20;
const MOST_WAITING: u32 = RATE / 20;

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Ready(Sender<()>);

impl IActivateAudioInterfaceCompletionHandler_Impl for Ready_Impl {
    fn ActivateCompleted(&self, _: Ref<IActivateAudioInterfaceAsyncOperation>) -> Result<()> {
        let _ = self.0.send(());
        Ok(())
    }
}

pub struct Input {
    client: IAudioClient,
    packets: IAudioCaptureClient,
    process: Option<u32>,
    peaks: Option<[i32; CHANNELS as usize]>,
}

pub struct Names(Mutex<Vec<String>>);

pub struct Track {
    source: Option<Source>,
    input: Option<Input>,
    number: usize,
    written: i64,
}

fn process_sound(process: u32) -> Result<IAudioClient> {
    unsafe {
        let mut settings = AUDIOCLIENT_ACTIVATION_PARAMS {
            ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
            Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
                ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                    TargetProcessId: process,
                    ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
                },
            },
        };
        let wrapped = ManuallyDrop::new(PROPVARIANT {
            Anonymous: PROPVARIANT_0 {
                Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
                    vt: VT_BLOB,
                    wReserved1: 0,
                    wReserved2: 0,
                    wReserved3: 0,
                    Anonymous: PROPVARIANT_0_0_0 {
                        blob: BLOB {
                            cbSize: size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
                            pBlobData: (&raw mut settings).cast(),
                        },
                    },
                }),
            },
        });
        let (sender, ready) = channel();
        let handler: IActivateAudioInterfaceCompletionHandler = Ready(sender).into();
        let operation = ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some(&*wrapped),
            &handler,
        )?;
        ready
            .recv_timeout(Duration::from_secs(3))
            .map_err(|_| Error::new(E_FAIL, "Windows did not open the sound"))?;
        let mut code = HRESULT(0);
        let mut client: Option<IUnknown> = None;
        operation.GetActivateResult(&mut code, &mut client)?;
        code.ok()?;
        client.ok_or_else(|| Error::from(E_FAIL))?.cast()
    }
}

fn microphone(id: &str) -> Result<IAudioClient> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = if id.is_empty() {
            devices.GetDefaultAudioEndpoint(eCapture, eConsole)?
        } else {
            devices.GetDevice(&HSTRING::from(id))?
        };
        device.Activate(CLSCTX_ALL, None)
    }
}

fn prepare(client: &IAudioClient, kind: u32) -> Result<()> {
    let frame = CHANNELS * 2;
    let format = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: CHANNELS,
        nSamplesPerSec: RATE,
        nAvgBytesPerSec: RATE * u32::from(frame),
        nBlockAlign: frame,
        wBitsPerSample: 16,
        cbSize: 0,
    };
    unsafe {
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            kind | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
            TICKS_PER_SECOND / 5,
            0,
            &format,
            None,
        )
    }
}

pub struct Speakers {
    client: IAudioClient,
    packets: IAudioRenderClient,
}

impl Speakers {
    pub fn open() -> Result<Self> {
        unsafe {
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = devices.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            prepare(&client, 0)?;
            let packets = client.GetService()?;
            client.Start()?;
            Ok(Self { client, packets })
        }
    }

    pub fn play(&self, samples: &[i16]) -> Result<()> {
        unsafe {
            if self.client.GetCurrentPadding()? > MOST_WAITING {
                return Ok(());
            }
            let frames = (samples.len() / usize::from(CHANNELS)) as u32;
            let data = self.packets.GetBuffer(frames)?;
            std::ptr::copy_nonoverlapping(samples.as_ptr(), data.cast(), samples.len());
            self.packets.ReleaseBuffer(frames, 0)
        }
    }
}

impl Drop for Speakers {
    fn drop(&mut self) {
        let _ = unsafe { self.client.Stop() };
    }
}

impl Input {
    pub fn open(source: &Source) -> Result<Self> {
        let (client, process, kind) = match source {
            Source::Microphone(id) => (microphone(id)?, None, 0),
            Source::Game(process) => (
                process_sound(*process)?,
                Some(*process),
                AUDCLNT_STREAMFLAGS_LOOPBACK,
            ),
            Source::Program(program) => {
                let process = programs()
                    .into_iter()
                    .find(|open| open.name == *program)
                    .ok_or_else(|| Error::new(E_FAIL, "the program isn't open"))?
                    .process;
                (
                    process_sound(process)?,
                    Some(process),
                    AUDCLNT_STREAMFLAGS_LOOPBACK,
                )
            }
        };
        unsafe {
            prepare(&client, kind)?;
            let packets = client.GetService()?;
            client.Start()?;
            Ok(Self {
                client,
                packets,
                process,
                peaks: matches!(source, Source::Microphone(_)).then_some([0; 2]),
            })
        }
    }

    fn is_open(&self) -> bool {
        self.process
            .is_none_or(|process| program_path(process).is_some())
    }

    pub fn take(&mut self) -> Result<Option<(i64, Vec<i16>)>> {
        unsafe {
            if self.packets.GetNextPacketSize()? == 0 {
                return Ok(None);
            }
            let mut data = std::ptr::null_mut();
            let (mut frames, mut flags, mut time) = (0, 0, 0);
            self.packets
                .GetBuffer(&mut data, &mut frames, &mut flags, None, Some(&mut time))?;
            let count = frames as usize * usize::from(CHANNELS);
            let mut samples = if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                vec![0; count]
            } else {
                std::slice::from_raw_parts(data.cast::<i16>(), count).to_vec()
            };
            self.packets.ReleaseBuffer(frames)?;
            if let Some(peaks) = &mut self.peaks {
                fill_both_ears(peaks, &mut samples);
            }
            Ok(Some((time as i64, samples)))
        }
    }
}

impl Drop for Input {
    fn drop(&mut self) {
        let _ = unsafe { self.client.Stop() };
    }
}

fn fill_both_ears(peaks: &mut [i32; CHANNELS as usize], samples: &mut [i16]) {
    let (frames, _) = samples.as_chunks_mut::<{ CHANNELS as usize }>();
    for frame in &*frames {
        for (peak, sample) in peaks.iter_mut().zip(frame) {
            *peak = i32::from(*sample).abs().max(*peak);
        }
    }
    let [left, right] = *peaks;
    let heard = usize::from(right > left);
    if left.min(right) * ONE_SIDED < left.max(right) {
        for frame in frames {
            *frame = [frame[heard]; 2];
        }
    }
}

impl Names {
    pub fn new(sources: &[Source]) -> Self {
        let names = sources.iter().map(|source| source.name().to_owned());
        Self(Mutex::new(names.collect()))
    }

    pub fn all(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }

    fn new_program(&self, number: usize) -> Option<Source> {
        let mut names = self.0.lock().unwrap();
        if names.len() != number {
            return None;
        }
        let program = programs()
            .into_iter()
            .find(|program| !names.contains(&program.name))?;
        names.push(program.name.clone());
        Some(Source::Program(program.name))
    }
}

impl Track {
    pub fn open(source: Option<Source>, number: usize) -> Self {
        Self {
            input: source.as_ref().and_then(|source| Input::open(source).ok()),
            source,
            number,
            written: 0,
        }
    }

    pub fn is_missing(&self) -> bool {
        let expected = matches!(self.source, Some(Source::Game(_) | Source::Microphone(_)));
        self.input.is_none() && expected
    }

    pub fn run(mut self, started: i64, names: &Names, stop: &AtomicBool, output: &Sender<Packet>) {
        let frames_at = |time: i64| (time - started) * i64::from(RATE) / TICKS_PER_SECOND;
        let mut next_look = started + BETWEEN_LOOKS;
        while !stop.load(Ordering::Relaxed) {
            wait(10);
            if frames_at(now()) - self.written > LONGEST_GAP {
                stop.store(true, Ordering::Relaxed);
                break;
            }
            if now() >= next_look {
                self.source = self
                    .source
                    .take()
                    .or_else(|| names.new_program(self.number));
                self.input = self
                    .input
                    .take()
                    .filter(Input::is_open)
                    .or_else(|| Input::open(self.source.as_ref()?).ok());
                next_look = now() + BETWEEN_LOOKS;
            }
            while let Some(input) = &mut self.input {
                match input.take() {
                    Ok(Some((time, samples))) => self.place(frames_at(time), samples, output),
                    Ok(None) => break,
                    Err(_) => self.input = None,
                }
            }
            let quiet = frames_at(now()) - QUIET_DELAY - self.written;
            if quiet > QUIET_DELAY {
                self.silence(quiet, output);
            }
        }
    }

    fn place(&mut self, due: i64, mut samples: Vec<i16>, output: &Sender<Packet>) {
        if due > self.written + LARGEST_DRIFT {
            self.silence(due - self.written, output);
        } else if due < self.written - LARGEST_DRIFT {
            let extra = (self.written - due) as usize * usize::from(CHANNELS);
            samples.drain(..extra.min(samples.len()));
        }
        self.send(samples, output);
    }

    fn silence(&mut self, frames: i64, output: &Sender<Packet>) {
        self.send(vec![0; frames as usize * usize::from(CHANNELS)], output);
    }

    fn send(&mut self, samples: Vec<i16>, output: &Sender<Packet>) {
        let frames = samples.len() as i64 / i64::from(CHANNELS);
        if frames > 0 {
            let _ = output.send(Packet::Sound {
                track: self.number,
                at: self.written,
                samples,
            });
            self.written += frames;
        }
    }
}
