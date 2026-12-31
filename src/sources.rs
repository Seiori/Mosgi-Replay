use crate::game::{GAME, program_path};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use windows::{
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Foundation::CloseHandle,
        Media::Audio::{
            AudioSessionStateExpired, DEVICE_STATE_ACTIVE, IAudioSessionControl2,
            IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, eCapture,
            eConsole, eRender,
        },
        Storage::EnhancedStorage::PKEY_FileDescription,
        System::{
            Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, STGM_READ},
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
                TH32CS_SNAPPROCESS,
            },
        },
        UI::Shell::{IShellItem2, SHCreateItemFromParsingName},
    },
    core::{HSTRING, Interface, PWSTR, Result},
};

pub const GAME_SOUND: &str = "Game";
pub const MICROPHONE: &str = "Microphone";
const MOST_PROGRAMS: usize = 8;
const LEAGUE_CLIENTS: [&str; 2] = ["leagueclient", "riot"];

pub struct Program {
    pub name: String,
    pub path: String,
    pub process: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Named {
    pub id: String,
    pub name: String,
}

impl Named {
    pub fn usual() -> Self {
        Self {
            id: String::new(),
            name: "Windows default".into(),
        }
    }
}

#[derive(Clone)]
pub enum Source {
    Game(u32),
    Microphone(String),
    Program(String),
}

impl Source {
    pub fn name(&self) -> &str {
        match self {
            Self::Game(_) => GAME_SOUND,
            Self::Microphone(_) => MICROPHONE,
            Self::Program(name) => name,
        }
    }
}

pub fn sources(game: u32, microphone: Option<&Named>) -> Vec<Source> {
    let microphone = microphone.map(|device| Source::Microphone(device.id.clone()));
    let programs = programs().into_iter().take(MOST_PROGRAMS);
    std::iter::once(Source::Game(game))
        .chain(microphone)
        .chain(programs.map(|program| Source::Program(program.name)))
        .collect()
}

pub fn microphones() -> Vec<Named> {
    std::iter::once(Named::usual())
        .chain(connected().unwrap_or_default())
        .collect()
}

pub fn usual_microphone() -> Option<String> {
    let device = unsafe {
        let devices: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        devices.GetDefaultAudioEndpoint(eCapture, eConsole).ok()?
    };
    Some(describe(&device).ok()?.name)
}

fn connected() -> Result<Vec<Named>> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let devices = devices.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
        (0..devices.GetCount()?)
            .map(|index| describe(&devices.Item(index)?))
            .collect()
    }
}

fn describe(device: &IMMDevice) -> Result<Named> {
    unsafe {
        let name = device
            .OpenPropertyStore(STGM_READ)?
            .GetValue(&PKEY_Device_FriendlyName)?
            .to_string();
        Ok(Named {
            id: take_text(device.GetId()?),
            name,
        })
    }
}

fn take_text(text: PWSTR) -> String {
    unsafe {
        let owned = text.to_string().unwrap_or_default();
        CoTaskMemFree(Some(text.0.cast()));
        owned
    }
}

pub fn programs() -> Vec<Program> {
    let mut programs: Vec<Program> = Vec::new();
    let processes = processes();
    for process in heard_processes().unwrap_or_default() {
        let process = main_process(process, &processes);
        let Some(path) = program_path(process) else {
            continue;
        };
        let file = path.rsplit('\\').next().unwrap_or_default().to_lowercase();
        if process == std::process::id()
            || file == GAME.to_lowercase()
            || LEAGUE_CLIENTS.iter().any(|client| file.starts_with(client))
            || path.to_lowercase().contains("\\windows\\")
        {
            continue;
        }
        let name = description(&path).unwrap_or_else(|| file.trim_end_matches(".exe").into());
        if !programs.iter().any(|program| program.name == name) {
            programs.push(Program {
                name,
                path,
                process,
            });
        }
    }
    programs
}

fn heard_processes() -> Result<Vec<u32>> {
    let mut found = Vec::new();
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let devices = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        for device in 0..devices.GetCount()? {
            let manager: IAudioSessionManager2 =
                devices.Item(device)?.Activate(CLSCTX_ALL, None)?;
            let sessions = manager.GetSessionEnumerator()?;
            for session in 0..sessions.GetCount()? {
                let session: IAudioSessionControl2 = sessions.GetSession(session)?.cast()?;
                if session.GetState()? != AudioSessionStateExpired {
                    found.extend(session.GetProcessId());
                }
            }
        }
    }
    Ok(found)
}

fn description(path: &str) -> Option<String> {
    unsafe {
        let file: IShellItem2 = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        let name = take_text(file.GetString(&PKEY_FileDescription).ok()?);
        Some(name.trim().to_owned()).filter(|name| !name.is_empty())
    }
}

fn processes() -> HashMap<u32, (u32, String)> {
    let mut found = HashMap::new();
    unsafe {
        let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return found;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut next = Process32FirstW(list, &mut entry);
        while next.is_ok() {
            let length = entry.szExeFile.iter().position(|unit| *unit == 0);
            let name = String::from_utf16_lossy(&entry.szExeFile[..length.unwrap_or(0)]);
            found.insert(entry.th32ProcessID, (entry.th32ParentProcessID, name));
            next = Process32NextW(list, &mut entry);
        }
        let _ = CloseHandle(list);
    }
    found
}

fn main_process(mut process: u32, processes: &HashMap<u32, (u32, String)>) -> u32 {
    for _ in 0..processes.len() {
        match processes.get(&process) {
            Some((parent, name))
                if processes
                    .get(parent)
                    .is_some_and(|(_, other)| other == name) =>
            {
                process = *parent;
            }
            _ => break,
        }
    }
    process
}
