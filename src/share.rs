use crate::{
    NAME,
    highlights::{part, unused},
    library::Saved,
    player::mpv::convert,
};
use std::{
    env, fs,
    path::{Path, PathBuf},
    time::Duration,
};
use windows::{
    Win32::{
        System::{
            Com::IDataObject,
            Ole::{OleFlushClipboard, OleSetClipboard},
        },
        UI::Shell::{BHID_DataObject, IShellItem, SHCreateItemFromParsingName},
    },
    core::{HSTRING, Result as WindowsResult},
};

pub const LONGEST: f64 = 120.;

const LARGEST: u64 = 20_000_000;
const WANTED: f64 = 19_000_000.;
const SOUND_BITS: f64 = 128_000.;
const MOST_BITS: f64 = 16_000_000.;
const FULL_HD_BITS: f64 = 4_000_000.;
const FASTEST: u32 = 60;
const KEPT_FOR: Duration = Duration::from_hours(24);

pub fn small_copy(saved: &Saved, from: f64, to: f64, levels: &[u32]) -> Result<PathBuf, String> {
    let folder = env::temp_dir().join(NAME);
    fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    remove_old(&folder);
    let details = part(&saved.details, from, to);
    let name: String = format!("{} {}", details.champion, details.highlight)
        .chars()
        .filter(|letter| letter.is_alphanumeric() || *letter == ' ')
        .collect();
    let copy = unused(&folder, &name);
    let mut bits = (WANTED * 8. / (to - from) - SOUND_BITS).min(MOST_BITS);
    loop {
        let tallest = if bits < FULL_HD_BITS { 720 } else { 1080 };
        let picture = format!(
            "fps={},scale=-2:{},format=yuv420p",
            details.rate.min(FASTEST),
            details.height.min(tallest)
        );
        let encoding = format!(
            "b={bits:.0},maxrate={:.0},bufsize={:.0},preset=medium",
            bits * 1.5,
            bits * 2.
        );
        convert(
            &saved.video.to_string_lossy(),
            levels,
            &[
                ("start", &from.to_string()),
                ("end", &to.to_string()),
                ("hwdec", "auto-copy"),
                ("vf", &picture),
                ("o", &copy.to_string_lossy()),
                ("of", "mp4"),
                ("ofopts", "movflags=+faststart"),
                ("ovc", "libx264"),
                ("ovcopts", &encoding),
                ("oac", "aac"),
                ("oacopts", &format!("b={SOUND_BITS}")),
            ],
        )?;
        match fs::metadata(&copy).map(|made| made.len()) {
            Ok(1..=LARGEST) => return Ok(copy),
            Ok(1..) => bits *= 0.9,
            _ => return Err("the copy came out empty".into()),
        }
    }
}

pub fn put_on_clipboard(file: &Path) -> WindowsResult<()> {
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(file), None)?;
        let data: IDataObject = item.BindToHandler(None, &BHID_DataObject)?;
        OleSetClipboard(&data)?;
        OleFlushClipboard()
    }
}

fn remove_old(folder: &Path) {
    for file in fs::read_dir(folder).into_iter().flatten().flatten() {
        let age = file.metadata().and_then(|about| about.modified());
        if age.is_ok_and(|made| made.elapsed().is_ok_and(|age| age > KEPT_FOR)) {
            let _ = fs::remove_file(file.path());
        }
    }
}
