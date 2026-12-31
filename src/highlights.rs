use crate::{
    clip::copy_part,
    library::{
        Details, GIGABYTE, Library, NORMAL, Saved, details_file, feed_file, gain, match_file,
        save_details,
    },
    live::Kind,
};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub const BEFORE_MOMENT: f64 = 10.;
pub const AFTER_MOMENT: f64 = 5.;
pub const FULL_GAME: &str = "Full game";
const FULL: &str = "Highlights are full. Delete some, or give them more space.";

pub fn saved_game(library: &Library, saved: &Saved) -> PathBuf {
    library
        .settings
        .highlights_folder
        .join(format!("{} full game.mp4", game(saved)))
}

pub fn is_saved(library: &Library, saved: &Saved) -> bool {
    let video = saved_game(library, saved);
    video.exists() && details_file(&video).exists()
}

pub fn save_game(library: &Library, saved: &Saved) -> Result<PathBuf, String> {
    if is_saved(library, saved) {
        return Err("This game is already in your highlights.".into());
    }
    prepare(library, saved.bytes)?;
    let video = saved_game(library, saved);
    let _ = fs::remove_file(&video);
    fs::hard_link(&saved.video, &video)
        .or_else(|_| fs::copy(&saved.video, &video).map(drop))
        .map_err(|error| undo(&video, error.to_string()))?;
    let _ = fs::copy(match_file(&saved.video), match_file(&video));
    let _ = fs::copy(feed_file(&saved.video), feed_file(&video));
    let details = Details {
        highlight: FULL_GAME.into(),
        ..saved.details.clone()
    };
    finish(video, &details)
}

pub fn save_clip(
    library: &Library,
    saved: &Saved,
    from: f64,
    to: f64,
    levels: &[u32],
) -> Result<PathBuf, String> {
    let share = (to - from) / saved.details.seconds.max(to);
    prepare(library, (saved.bytes as f64 * share) as u64)?;
    let name = format!("at {}m{:02}s", from as u64 / 60, from as u64 % 60);
    let video = unused(
        &library.settings.highlights_folder,
        &format!("{} {name}", game(saved)),
    );
    let levels = levels
        .iter()
        .any(|level| *level != NORMAL)
        .then(|| levels.iter().map(|level| gain(*level)).collect());
    let from = copy_part(&saved.video, from, to, levels, &video)
        .map_err(|error| undo(&video, error.message()))?;
    finish(video, &part(&saved.details, from, to))
}

pub fn part(details: &Details, from: f64, to: f64) -> Details {
    let mut part = Details {
        game_id: None,
        clock: Vec::new(),
        tracks: Vec::new(),
        seconds: to - from,
        ..details.clone()
    };
    part.events
        .retain(|event| (from..=to).contains(&event.seconds));
    for event in &mut part.events {
        event.seconds -= from;
    }
    part.highlight = best_moment(&part);
    part
}

pub fn unused(folder: &Path, name: &str) -> PathBuf {
    let mut video = folder.join(format!("{name}.mp4"));
    let mut number = 2;
    while video.exists() {
        video = folder.join(format!("{name} ({number}).mp4"));
        number += 1;
    }
    video
}

fn game(saved: &Saved) -> String {
    let name = saved.video.file_stem().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

fn prepare(library: &Library, bytes: u64) -> Result<(), String> {
    let used: u64 = library.highlights().iter().map(|saved| saved.bytes).sum();
    if used + bytes > library.settings.highlights_gigabytes * GIGABYTE {
        return Err(FULL.into());
    }
    fs::create_dir_all(&library.settings.highlights_folder)
        .map_err(|error| format!("The highlights folder can't be used: {error}"))
}

fn finish(video: PathBuf, details: &Details) -> Result<PathBuf, String> {
    save_details(&video, details).map_err(|error| undo(&video, error.to_string()))?;
    Ok(video)
}

fn undo(video: &Path, problem: String) -> String {
    let _ = fs::remove_file(video);
    problem
}

fn best_moment(details: &Details) -> String {
    let of = |kind| {
        details
            .events
            .iter()
            .filter(move |event| event.kind == kind)
    };
    let kills = details.count(Kind::Kill);
    if let Some(multikill) = of(Kind::Multikill).max_by_key(|event| event.streak()) {
        return multikill.label.clone();
    }
    if kills > 1 {
        return format!("{kills} kills");
    }
    [
        Kind::Kill,
        Kind::Death,
        Kind::Assist,
        Kind::Objective,
        Kind::Mark,
    ]
    .into_iter()
    .find_map(|kind| of(kind).next())
    .map_or("Clip".into(), |event| event.label.clone())
}
