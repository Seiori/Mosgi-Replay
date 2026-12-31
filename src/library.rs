use crate::{
    NAME,
    live::{Kind, STREAKS},
    picks::Pick,
    record::Format,
    sources::Named,
};
use jiff::Zoned;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, Write},
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
};
use windows::{
    Win32::{
        Storage::FileSystem::GetDiskFreeSpaceExW,
        System::Com::CoTaskMemFree,
        UI::Shell::{
            FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_SILENT, FOF_WANTNUKEWARNING,
            FOLDERID_RoamingAppData, FOLDERID_Videos, KF_FLAG_DEFAULT, SHFILEOPSTRUCTW,
            SHFileOperationW, SHGetKnownFolderPath,
        },
        UI::WindowsAndMessaging::{GetSystemMetrics, SM_CYSCREEN},
    },
    core::{GUID, HSTRING, PCWSTR},
};

pub const GIGABYTE: u64 = 1 << 30;
pub const NORMAL: u32 = 100;
pub const FIRST_F_KEY: u32 = 0x6f;
pub const RESOLUTIONS: [(u32, &str); 4] = [
    (720, "720p"),
    (1080, "1080p"),
    (1440, "1440p"),
    (2160, "4K"),
];

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub folder: PathBuf,
    pub limit_gigabytes: u64,
    pub highlights_folder: PathBuf,
    pub highlights_gigabytes: u64,
    pub volume: u32,
    pub height: u32,
    pub rate: u32,
    pub quality: Quality,
    pub microphone: Option<Named>,
    pub microphone_answered: bool,
    pub levels: BTreeMap<String, u32>,
    pub mark_key: Option<u32>,
    pub picks: Vec<Pick>,
    pub startup_answered: bool,
    pub updates: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Quality {
    Small,
    Balanced,
    Best,
}

impl Settings {
    pub fn format(&self) -> Format {
        Format {
            tallest: self.height.clamp(360, 2160),
            rate: self.rate.clamp(24, 120),
            bits_per_pixel: match self.quality {
                Quality::Small => 0.05,
                Quality::Balanced => 0.09,
                Quality::Best => 0.15,
            },
        }
    }

    pub fn is_set_up(&self) -> bool {
        self.startup_answered && (self.microphone_answered || self.microphone.is_some())
    }
}

impl Default for Settings {
    fn default() -> Self {
        let folder = known_folder(&FOLDERID_Videos).join(NAME);
        Self {
            highlights_folder: folder.join("Highlights"),
            highlights_gigabytes: 50,
            folder,
            limit_gigabytes: 50,
            volume: NORMAL,
            height: closest_resolution(),
            rate: 60,
            quality: Quality::Balanced,
            microphone: None,
            microphone_answered: false,
            levels: BTreeMap::new(),
            mark_key: Some(FIRST_F_KEY + 8),
            picks: Vec::new(),
            startup_answered: false,
            updates: true,
        }
    }
}

fn closest_resolution() -> u32 {
    let screen = unsafe { GetSystemMetrics(SM_CYSCREEN) }.unsigned_abs();
    RESOLUTIONS
        .map(|(height, _)| height)
        .into_iter()
        .min_by_key(|height| height.abs_diff(screen))
        .unwrap()
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Details {
    pub highlight: String,
    pub started: String,
    pub game_id: Option<u64>,
    pub champion: String,
    pub champion_key: String,
    pub champion_keys: BTreeMap<String, String>,
    pub enemies: BTreeSet<String>,
    pub player: String,
    pub mode: String,
    pub result: String,
    pub seconds: f64,
    pub width: u32,
    pub height: u32,
    pub rate: u32,
    pub encoder: String,
    pub tracks: Vec<String>,
    pub missed_frames: u64,
    pub problems: Vec<String>,
    pub clock: Vec<[f64; 2]>,
    pub events: Vec<Moment>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Moment {
    pub seconds: f64,
    pub game_seconds: f64,
    pub kind: Kind,
    pub label: String,
}

pub fn gain(level: u32) -> f32 {
    level as f32 / NORMAL as f32
}

pub fn is_champion(name: &str) -> bool {
    !matches!(name, "" | "a turret" | "a minion" | "a monster")
}

impl Moment {
    pub fn streak(&self) -> Option<usize> {
        let place = STREAKS.iter().position(|name| *name == self.label)?;
        Some(place + 2)
    }

    pub fn sides<'a>(&'a self, me: &'a str) -> Option<(&'a str, &'a str)> {
        match self.kind {
            Kind::Kill => Some((me, self.label.strip_prefix("Killed ")?)),
            Kind::Death => Some((self.label.strip_prefix("Killed by ")?, me)),
            Kind::Assist | Kind::OtherKill => self.label.split_once(" killed "),
            _ => None,
        }
    }
}

impl Details {
    pub fn heard(&self, levels: &BTreeMap<String, u32>) -> Vec<u32> {
        if self.tracks.len() < 2 {
            return Vec::new();
        }
        self.tracks
            .iter()
            .map(|track| levels.get(track).copied().unwrap_or(NORMAL))
            .collect()
    }

    pub fn video_time(&self, game: f64) -> f64 {
        self.along_clock(game, |[video, game]| (game, video))
    }

    pub fn game_time(&self, video: f64) -> f64 {
        self.along_clock(video, |[video, game]| (video, game))
            .max(0.)
    }

    fn along_clock(&self, value: f64, sides: fn([f64; 2]) -> (f64, f64)) -> f64 {
        let after = self.clock.partition_point(|point| sides(*point).0 <= value);
        let before = after.checked_sub(1).map(|before| sides(self.clock[before]));
        match (before, self.clock.get(after).copied().map(sides)) {
            (Some((from, start)), Some((to, end))) => {
                start + (end - start) * (value - from) / (to - from)
            }
            (Some((from, start)), None) | (None, Some((from, start))) => start + value - from,
            (None, None) => value,
        }
    }

    pub fn champions(&self) -> impl Iterator<Item = (&str, &str)> {
        let others = self
            .events
            .iter()
            .filter_map(|event| event.sides(&self.champion))
            .flat_map(|(killer, victim)| [killer, victim])
            .filter(|name| *name != self.champion && is_champion(name))
            .map(|name| {
                (
                    name,
                    self.champion_keys.get(name).map_or("", String::as_str),
                )
            });
        std::iter::once((self.champion.as_str(), self.champion_key.as_str())).chain(others)
    }

    pub fn enemy_team(&self) -> BTreeSet<&str> {
        let mut enemies: BTreeSet<&str> = self.enemies.iter().map(String::as_str).collect();
        if !enemies.is_empty() {
            return enemies;
        }
        let mut allies = BTreeSet::from([self.champion.as_str()]);
        loop {
            let known = allies.len() + enemies.len();
            for event in &self.events {
                let Some((killer, victim)) = event
                    .sides(&self.champion)
                    .filter(|(killer, victim)| is_champion(killer) && is_champion(victim))
                else {
                    continue;
                };
                if event.kind == Kind::Assist || allies.contains(killer) || enemies.contains(victim)
                {
                    allies.insert(killer);
                    enemies.insert(victim);
                } else if allies.contains(victim) || enemies.contains(killer) {
                    allies.insert(victim);
                    enemies.insert(killer);
                }
            }
            if allies.len() + enemies.len() == known {
                return enemies;
            }
        }
    }

    pub fn count(&self, kind: Kind) -> usize {
        self.events
            .iter()
            .filter(|event| event.kind == kind)
            .count()
    }
}

#[derive(Clone, Debug)]
pub struct Saved {
    pub video: PathBuf,
    pub details: Details,
    pub bytes: u64,
}

#[derive(Clone)]
pub struct Library {
    settings_file: PathBuf,
    pub settings: Settings,
}

impl Library {
    pub fn open(data: Option<PathBuf>) -> Self {
        let home = data
            .clone()
            .unwrap_or_else(|| known_folder(&FOLDERID_RoamingAppData).join(NAME));
        let settings_file = home.join("settings.json");
        let settings = read(&settings_file).unwrap_or_else(|| {
            let mut settings = data.map_or_else(Settings::default, |data| Settings {
                folder: data.join("Recordings"),
                highlights_folder: data.join("Highlights"),
                ..Settings::default()
            });
            if settings_file.exists() {
                let _ = fs::copy(&settings_file, settings_file.with_extension("json.old"));
                let saved = list(&settings.folder);
                let used = saved.iter().map(|saved| saved.bytes).sum::<u64>() / GIGABYTE;
                let roomy = (used + 10).next_multiple_of(10);
                settings.limit_gigabytes = settings.limit_gigabytes.max(roomy);
            }
            settings
        });
        Self {
            settings_file,
            settings,
        }
    }

    pub fn save_settings(&self) -> io::Result<()> {
        if let Some(folder) = self.settings_file.parent() {
            fs::create_dir_all(folder)?;
        }
        write(
            &self.settings_file,
            &serde_json::to_vec_pretty(&self.settings)?,
        )
    }

    pub fn notification_picture(&self) -> PathBuf {
        self.settings_file.with_file_name("notification.ico")
    }

    pub fn icons_folder(&self) -> PathBuf {
        self.settings_file.with_file_name("icons")
    }

    pub fn updates_folder(&self) -> PathBuf {
        self.settings_file.with_file_name("update")
    }

    pub fn stills_folder(&self) -> PathBuf {
        self.settings_file.with_file_name("stills")
    }

    pub fn new_video(&self, champion: &str) -> io::Result<(PathBuf, String)> {
        fs::create_dir_all(&self.settings.folder)?;
        let now = Zoned::now();
        let champion: String = champion
            .chars()
            .filter(|letter| letter.is_alphanumeric() || *letter == ' ')
            .collect();
        let file = format!("{} {champion}.mp4", now.strftime("%Y-%m-%d %H-%M-%S"));
        let started = now.strftime("%Y-%m-%d %H:%M").to_string();
        Ok((self.settings.folder.join(file), started))
    }

    pub fn recordings(&self) -> Vec<Saved> {
        let mut saved = list(&self.settings.folder);
        saved.retain(|saved| saved.details.highlight.is_empty());
        saved
    }

    pub fn highlights(&self) -> Vec<Saved> {
        let mut saved = list(&self.settings.highlights_folder);
        saved.retain(|saved| !saved.details.highlight.is_empty());
        saved
    }

    pub fn make_room(&self) {
        let mut saved = self.recordings();
        let mut total: u64 = saved.iter().map(|saved| saved.bytes).sum();
        while total > self.settings.limit_gigabytes * GIGABYTE && saved.len() > 1 {
            let Some(oldest) = saved.pop() else { break };
            if fs::remove_file(&oldest.video).is_ok() {
                remove_details(&oldest.video);
            }
            total -= oldest.bytes;
        }
    }

    pub fn has_free(&self, gigabytes: u64) -> bool {
        let folder = HSTRING::from(self.settings.folder.as_path());
        let mut free = 0;
        let known = unsafe { GetDiskFreeSpaceExW(&folder, Some(&mut free), None, None) };
        known.is_err() || free >= gigabytes * GIGABYTE
    }
}

fn list(folder: &Path) -> Vec<Saved> {
    let Ok(files) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut found: Vec<Saved> = files
        .filter_map(|file| {
            let file = file.ok()?.path();
            let video = file.with_extension("mp4");
            if file.extension()? != "json" {
                return None;
            }
            let bytes = video.metadata().ok()?.len();
            let details: Details = read(&file)?;
            if details.started.is_empty() || details.encoder.is_empty() {
                return None;
            }
            Some(Saved {
                bytes,
                details,
                video,
            })
        })
        .collect();
    found.sort_by(|a, b| b.video.cmp(&a.video));
    found
}

pub fn move_to_bin(saved: &Saved) -> bool {
    let files: Vec<u16> = [
        saved.video.clone(),
        details_file(&saved.video),
        match_file(&saved.video),
        feed_file(&saved.video),
    ]
    .iter()
    .filter(|file| file.exists())
    .flat_map(|file| file.as_os_str().encode_wide().chain([0]))
    .chain([0])
    .collect();
    let mut action = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: PCWSTR(files.as_ptr()),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_WANTNUKEWARNING).0 as u16,
        ..Default::default()
    };
    unsafe { SHFileOperationW(&mut action) == 0 && !action.fAnyOperationsAborted.as_bool() }
}

pub fn save_details(video: &Path, details: &Details) -> io::Result<()> {
    write(&details_file(video), &serde_json::to_vec_pretty(details)?)
}

pub fn remove_details(video: &Path) {
    let _ = fs::remove_file(details_file(video));
    let _ = fs::remove_file(match_file(video));
    let _ = fs::remove_file(feed_file(video));
}

pub fn save_match(video: &Path, played: &Value) -> io::Result<()> {
    write(&match_file(video), &serde_json::to_vec(played)?)
}

pub fn match_file(video: &Path) -> PathBuf {
    video.with_extension("match.json")
}

pub fn feed_file(video: &Path) -> PathBuf {
    video.with_extension("live.jsonl")
}

pub fn details_file(video: &Path) -> PathBuf {
    video.with_extension("json")
}

fn read<T: DeserializeOwned>(file: &Path) -> Option<T> {
    serde_json::from_slice(&fs::read(file).ok()?).ok()
}

fn write(file: &Path, contents: &[u8]) -> io::Result<()> {
    let unfinished = file.with_extension("json.new");
    let mut new = fs::File::create(&unfinished)?;
    new.write_all(contents)?;
    new.sync_all()?;
    drop(new);
    fs::rename(unfinished, file)
}

fn known_folder(id: &GUID) -> PathBuf {
    unsafe {
        SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None)
            .map(|path| {
                let folder = path.to_string().unwrap_or_default();
                CoTaskMemFree(Some(path.0.cast()));
                folder
            })
            .unwrap_or_default()
            .into()
    }
}
