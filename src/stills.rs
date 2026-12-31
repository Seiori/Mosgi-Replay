use crate::{
    library::{Details, Saved},
    live::Kind,
    player::mpv::convert,
};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

const FIRST: &str = "00000001.jpg";

pub struct Stills {
    folder: PathBuf,
    ready: HashSet<PathBuf>,
    tried: HashSet<PathBuf>,
    drawing: bool,
}

pub struct Order {
    pub video: PathBuf,
    still: PathBuf,
    seconds: f64,
}

impl Stills {
    pub fn new(folder: PathBuf) -> Self {
        Self {
            folder,
            ready: HashSet::new(),
            tried: HashSet::new(),
            drawing: false,
        }
    }

    pub fn get(&self, video: &Path) -> Option<PathBuf> {
        let still = self.file(video);
        self.ready.contains(&still).then_some(still)
    }

    pub fn list(&mut self, videos: &[Saved]) {
        self.tried
            .retain(|video| videos.iter().any(|saved| saved.video == *video));
        let wanted: HashSet<PathBuf> = videos.iter().map(|saved| self.file(&saved.video)).collect();
        self.ready.clear();
        for file in fs::read_dir(&self.folder).into_iter().flatten().flatten() {
            let file = file.path();
            if wanted.contains(&file) {
                self.ready.insert(file);
            } else if file.extension().is_some_and(|kind| kind == "jpg") {
                let _ = fs::remove_file(file);
            }
        }
    }

    pub fn next(&mut self, videos: &[Saved]) -> Option<Order> {
        if self.drawing {
            return None;
        }
        let next = videos.iter().find(|saved| {
            !self.tried.contains(&saved.video) && !self.ready.contains(&self.file(&saved.video))
        })?;
        self.drawing = true;
        self.tried.insert(next.video.clone());
        Some(Order {
            video: next.video.clone(),
            still: self.file(&next.video),
            seconds: best_second(&next.details),
        })
    }

    pub fn finished(&mut self, order: &Order, drawn: bool) {
        self.drawing = false;
        if drawn {
            self.ready.insert(order.still.clone());
        }
    }

    fn file(&self, video: &Path) -> PathBuf {
        let mut name = video.file_stem().unwrap_or_default().to_owned();
        name.push(".jpg");
        self.folder.join(name)
    }
}

impl Order {
    pub fn draw(&self) -> bool {
        let folder = self.still.with_extension("new");
        let options = [
            ("vo", "image"),
            ("vo-image-format", "jpg"),
            ("vo-image-jpeg-quality", "88"),
            ("vo-image-outdir", &folder.to_string_lossy()),
            ("vf", "scale=960:-2"),
            ("start", &self.seconds.to_string()),
            ("hr-seek", "no"),
            ("frames", "1"),
            ("audio", "no"),
        ];
        let _ = fs::create_dir_all(&folder);
        let drawn = convert(&self.video.to_string_lossy(), &[], &options).is_ok()
            && fs::rename(folder.join(FIRST), &self.still).is_ok();
        let _ = fs::remove_dir_all(folder);
        drawn
    }
}

fn best_second(details: &Details) -> f64 {
    let of = |kind| {
        let events = details.events.iter();
        events.filter(move |event| event.kind == kind)
    };
    of(Kind::Multikill)
        .max_by_key(|event| event.streak())
        .or_else(|| {
            [Kind::Kill, Kind::Mark, Kind::Assist, Kind::Death]
                .into_iter()
                .find_map(|kind| of(kind).next())
        })
        .map_or(details.seconds / 2., |event| event.seconds)
}
