use super::LOUDEST;
use crate::library::gain;
use futures::channel::mpsc::UnboundedSender;
use libloading::Library;
use std::{
    ffi::{CStr, CString, c_char, c_int, c_void},
    ptr,
    sync::{Arc, Mutex, MutexGuard, OnceLock},
    thread::{self, JoinHandle},
};

const MIXER: &str = "lavfi-complex";
const LIBRARY: &str = "libmpv-2.dll";

const FORMAT_FLAG: c_int = 3;
const FORMAT_DOUBLE: c_int = 5;

const EVENT_SHUTDOWN: c_int = 1;
const EVENT_END_FILE: c_int = 7;
const EVENT_PLAYBACK_RESTART: c_int = 21;
const EVENT_PROPERTY_CHANGE: c_int = 22;
const END_BY_ERROR: c_int = 4;

type Handle = *mut c_void;

#[repr(C)]
struct RawEvent {
    event_id: c_int,
    error: c_int,
    reply_userdata: u64,
    data: *mut c_void,
}

#[repr(C)]
struct RawProperty {
    name: *const c_char,
    format: c_int,
    data: *mut c_void,
}

#[repr(C)]
struct RawEndFile {
    reason: c_int,
    error: c_int,
}

struct Api {
    create: unsafe extern "C" fn() -> Handle,
    initialize: unsafe extern "C" fn(Handle) -> c_int,
    set_option_string: unsafe extern "C" fn(Handle, *const c_char, *const c_char) -> c_int,
    command_async: unsafe extern "C" fn(Handle, u64, *const *const c_char) -> c_int,
    observe_property: unsafe extern "C" fn(Handle, u64, *const c_char, c_int) -> c_int,
    wait_event: unsafe extern "C" fn(Handle, f64) -> *mut RawEvent,
    error_string: unsafe extern "C" fn(c_int) -> *const c_char,
    terminate_destroy: unsafe extern "C" fn(Handle),
}

impl Api {
    fn load() -> Result<&'static Self, String> {
        static LOADED: OnceLock<Api> = OnceLock::new();
        if let Some(api) = LOADED.get() {
            return Ok(api);
        }
        let path = std::env::current_exe()
            .map_err(|error| error.to_string())?
            .with_file_name(LIBRARY);
        if !path.exists() {
            return Err(format!("{LIBRARY} is missing from the program's folder"));
        }
        unsafe {
            let library: &'static Library = Box::leak(Box::new(
                Library::new(path).map_err(|error| error.to_string())?,
            ));
            macro_rules! symbol {
                ($name:literal) => {
                    *library
                        .get($name.to_bytes_with_nul())
                        .map_err(|error| error.to_string())?
                };
            }
            let api = Self {
                create: symbol!(c"mpv_create"),
                initialize: symbol!(c"mpv_initialize"),
                set_option_string: symbol!(c"mpv_set_option_string"),
                command_async: symbol!(c"mpv_command_async"),
                observe_property: symbol!(c"mpv_observe_property"),
                wait_event: symbol!(c"mpv_wait_event"),
                error_string: symbol!(c"mpv_error_string"),
                terminate_destroy: symbol!(c"mpv_terminate_destroy"),
            };
            Ok(LOADED.get_or_init(|| api))
        }
    }
}

struct Core {
    api: &'static Api,
    handle: Handle,
}

unsafe impl Send for Core {}
unsafe impl Sync for Core {}

impl Core {
    fn new(options: &[(&str, &str)]) -> Result<Self, String> {
        let api = Api::load()?;
        let handle = unsafe { (api.create)() };
        if handle.is_null() {
            return Err("mpv could not be created".into());
        }
        let core = Self { api, handle };
        for (name, value) in options {
            let (c_name, c_value) = (c_text(name), c_text(value));
            let code =
                unsafe { (core.api.set_option_string)(handle, c_name.as_ptr(), c_value.as_ptr()) };
            core.check(code)
                .map_err(|error| format!("{name}={value}: {error}"))?;
        }
        core.check(unsafe { (core.api.initialize)(handle) })?;
        Ok(core)
    }

    fn error(&self, code: c_int) -> String {
        unsafe { CStr::from_ptr((self.api.error_string)(code)) }
            .to_string_lossy()
            .into_owned()
    }

    fn check(&self, code: c_int) -> Result<(), String> {
        if code >= 0 {
            Ok(())
        } else {
            Err(self.error(code))
        }
    }

    fn command(&self, arguments: &[&str]) {
        let owned: Vec<CString> = arguments.iter().map(|argument| c_text(argument)).collect();
        let mut pointers: Vec<*const c_char> = owned.iter().map(|arg| arg.as_ptr()).collect();
        pointers.push(ptr::null());
        unsafe { (self.api.command_async)(self.handle, 0, pointers.as_ptr()) };
    }

    fn seek(&self, seconds: f64, exact: bool) {
        let mode = if exact {
            "absolute+exact"
        } else {
            "absolute+keyframes"
        };
        self.command(&["seek", &format!("{seconds:.4}"), mode]);
    }
}

impl Drop for Core {
    fn drop(&mut self) {
        unsafe { (self.api.terminate_destroy)(self.handle) };
    }
}

fn mixer(levels: &[u32]) -> String {
    if levels.is_empty() {
        return String::new();
    }
    let inputs: String = (0..levels.len())
        .map(|track| format!("[aid{}]", track + 2))
        .collect();
    let weights: Vec<String> = levels
        .iter()
        .map(|level| gain(*level).to_string())
        .collect();
    format!(
        "{inputs}amix=inputs={}:normalize=0:weights={}[ao]",
        levels.len(),
        weights.join(" ")
    )
}

fn c_text(text: &str) -> CString {
    CString::new(text.replace('\0', "")).unwrap_or_default()
}

pub fn convert(file: &str, levels: &[u32], options: &[(&str, &str)]) -> Result<(), String> {
    let mixer = mixer(levels);
    let options = [
        &[("config", "no"), ("ytdl", "no"), (MIXER, &mixer)],
        options,
    ]
    .concat();
    let core = Core::new(&options)?;
    core.command(&["loadfile", file]);
    loop {
        let event = unsafe { &*(core.api.wait_event)(core.handle, -1.) };
        match event.event_id {
            EVENT_SHUTDOWN => return Ok(()),
            EVENT_END_FILE => {
                let end = unsafe { &*event.data.cast::<RawEndFile>() };
                return core.check(end.error);
            }
            _ => {}
        }
    }
}

#[derive(Default)]
pub struct State {
    pub position: f64,
    pub duration: f64,
    pub paused: bool,
    pub problem: Option<String>,
    seeking: bool,
    waiting_seek: Option<(f64, bool)>,
}

pub struct Mpv {
    core: Arc<Core>,
    state: Arc<Mutex<State>>,
    events: Option<JoinHandle<()>>,
}

impl Mpv {
    pub fn play(
        window: isize,
        file: &str,
        levels: &[u32],
        changed: UnboundedSender<()>,
    ) -> Result<Self, String> {
        let core = Arc::new(Core::new(&[
            ("wid", &window.to_string()),
            ("vo", "gpu-next"),
            ("gpu-api", "d3d11"),
            ("hwdec", "auto-safe"),
            ("keep-open", "yes"),
            ("volume-max", &LOUDEST.to_string()),
            ("osc", "no"),
            ("osd-level", "0"),
            ("config", "no"),
            ("ytdl", "no"),
            ("input-default-bindings", "no"),
            ("input-vo-keyboard", "no"),
            ("input-cursor", "no"),
            ("cursor-autohide", "no"),
            (MIXER, &mixer(levels)),
        ])?);
        for (name, format) in [
            (c"time-pos", FORMAT_DOUBLE),
            (c"duration", FORMAT_DOUBLE),
            (c"pause", FORMAT_FLAG),
        ] {
            unsafe { (core.api.observe_property)(core.handle, 0, name.as_ptr(), format) };
        }
        let state = Arc::new(Mutex::new(State::default()));
        let events = thread::spawn({
            let core = core.clone();
            let state = state.clone();
            move || listen(&core, &state, &changed)
        });
        core.command(&["loadfile", file]);
        Ok(Self {
            core,
            state,
            events: Some(events),
        })
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    pub fn toggle_pause(&self) {
        self.core.command(&["cycle", "pause"]);
    }

    pub fn set_paused(&self, paused: bool) {
        let paused = if paused { "yes" } else { "no" };
        self.core.command(&["set", "pause", paused]);
    }

    pub fn set_volume(&self, percent: u32) {
        self.core.command(&["set", "volume", &percent.to_string()]);
    }

    pub fn set_levels(&self, levels: &[u32]) {
        self.core.command(&["set", MIXER, &mixer(levels)]);
    }

    pub fn seek(&self, seconds: f64, exact: bool) {
        let mut state = self.state();
        if state.duration <= 0. {
            return;
        }
        let seconds = seconds.clamp(0., (state.duration - 0.05).max(0.));
        state.position = seconds;
        if state.seeking {
            state.waiting_seek = Some((seconds, exact));
        } else {
            state.seeking = true;
            drop(state);
            self.core.seek(seconds, exact);
        }
    }
}

impl Drop for Mpv {
    fn drop(&mut self) {
        self.core.command(&["quit"]);
        if let Some(events) = self.events.take() {
            let _ = events.join();
        }
    }
}

fn listen(core: &Core, state: &Mutex<State>, changed: &UnboundedSender<()>) {
    loop {
        let event = unsafe { &*(core.api.wait_event)(core.handle, -1.) };
        let mut state = state.lock().unwrap();
        match event.event_id {
            EVENT_SHUTDOWN => return,
            EVENT_END_FILE => {
                let end = unsafe { &*event.data.cast::<RawEndFile>() };
                if end.reason == END_BY_ERROR {
                    state.problem = Some(core.error(end.error));
                }
            }
            EVENT_PLAYBACK_RESTART => {
                state.seeking = false;
                if let Some((seconds, exact)) = state.waiting_seek.take() {
                    state.seeking = true;
                    core.seek(seconds, exact);
                }
            }
            EVENT_PROPERTY_CHANGE => unsafe {
                let property = &*event.data.cast::<RawProperty>();
                if property.data.is_null() {
                    continue;
                }
                match CStr::from_ptr(property.name).to_bytes() {
                    b"time-pos" if !state.seeking => state.position = *property.data.cast::<f64>(),
                    b"duration" => state.duration = *property.data.cast::<f64>(),
                    b"pause" => state.paused = *property.data.cast::<c_int>() != 0,
                    _ => {}
                }
            },
            _ => continue,
        }
        drop(state);
        let _ = changed.unbounded_send(());
    }
}
