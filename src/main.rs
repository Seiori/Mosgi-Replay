#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod background;
mod client;
mod clip;
mod feed;
mod gallery;
mod game;
mod header;
mod highlights;
mod history;
mod icons;
mod library;
mod listen;
mod live;
mod loadout;
mod mark;
mod notify;
mod one_line;
mod picks;
mod pictures;
mod player;
mod record;
mod recordings;
mod report;
mod settings;
mod setup;
mod share;
mod sounds;
mod sources;
mod space;
mod startup;
mod stats;
mod stills;
mod symbols;
mod tray;
mod ui;
mod updates;
mod watcher;

use library::Library;
use tray::Wish;
use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError},
        System::Threading::{CreateEventW, EVENT_MODIFY_STATE, OpenEventW, SetEvent},
        UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
    },
    core::HSTRING,
};

pub const NAME: &str = "Mosgi Replay";
const QUIT_ATTEMPTS: u32 = 600;

fn main() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let (arguments, hidden) = match arguments.split_last() {
        Some((&startup::HIDDEN, others)) => (others, true),
        _ => (&arguments[..], false),
    };
    match *arguments {
        ["--quit"] => quit(None),
        ["--data", folder, "--quit"] => quit(Some(folder)),
        ["--data", folder] => open(Some(folder), hidden),
        _ => {
            startup::follow_program();
            open(None, hidden)
        }
    }
}

fn open(data: Option<&str>, hidden: bool) {
    let started_again = unsafe { CreateEventW(None, false, false, &signal_name(data, Wish::Open)) };
    let already_open = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    let Ok(started_again) = started_again else {
        return;
    };
    if already_open {
        if !hidden {
            let _ = unsafe { SetEvent(started_again) };
        }
        return;
    }
    let mut signals = vec![(started_again, Wish::Open)];
    if let Ok(quit) = unsafe { CreateEventW(None, false, false, &signal_name(data, Wish::Quit)) } {
        signals.push((quit, Wish::Quit));
    }
    let library = Library::open(data.map(Into::into));
    if library.settings.updates
        && updates::is_installed()
        && let Some(update) = updates::waiting(&library.updates_folder())
        && update.install(hidden).is_ok()
    {
        return;
    }
    background::run(library, signals, hidden);
}

fn quit(data: Option<&str>) {
    let name = signal_name(data, Wish::Quit);
    for attempt in 0..QUIT_ATTEMPTS {
        let Ok(quit) = (unsafe { OpenEventW(EVENT_MODIFY_STATE, false, &name) }) else {
            return;
        };
        if attempt == 0 {
            let _ = unsafe { SetEvent(quit) };
        }
        let _ = unsafe { CloseHandle(quit) };
        record::wait(100);
    }
}

fn signal_name(data: Option<&str>, wish: Wish) -> HSTRING {
    let data = data.unwrap_or_default().replace('\\', "/");
    HSTRING::from(match wish {
        Wish::Open | Wish::Highlights => format!("{NAME} {data}"),
        Wish::Quit => format!("{NAME} quit {data}"),
    })
}
