use crate::client::installed_folder;
use gpui::{Image, ImageFormat, RenderImage, SharedString};
use image::{Frame, Rgba, RgbaImage, imageops::thumbnail};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{Cursor, Read, Seek, SeekFrom},
    mem,
    path::Path,
    sync::Arc,
};
use twox_hash::XxHash64;

const ASSETS: &str = "plugins/rcp-be-lol-game-data/global/default/";
const HEADER: usize = 272;
const ENTRY: usize = 32;
const STORED: u8 = 0;
const ZSTD: u8 = 3;
const PNG: &[u8] = b"\x89PNG";
const HISTORY: &str = "rcp-fe-lol-match-history";
const MAP_SIZE: u32 = 900;
const MAP_DARK: [f32; 3] = [9., 13., 17.];
const MAP_LIGHT: [f32; 3] = [150., 190., 215.];

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Art {
    Champion(u32),
    Item(u32),
    Spell(u32),
    Rune(u32),
}

pub const EMBLEMS: [(&str, &str); 5] = [
    ("tower", "Towers"),
    ("inhibitor", "Inhibitors"),
    ("dragon", "Dragons"),
    ("herald", "Heralds"),
    ("baron", "Barons"),
];

const COINS: &str = "icon_gold";
const TEAMS: [[u8; 3]; 2] = [[10, 150, 170], [190, 30, 55]];

pub struct Emblems {
    pub taken: [[Option<Arc<Image>>; 2]; EMBLEMS.len()],
    pub gold: [Option<Arc<Image>>; 2],
}

type Sort = fn(u32) -> Art;

const LISTS: [(&str, Sort); 4] = [
    ("v1/items.json", Art::Item),
    ("v1/summoner-spells.json", Art::Spell),
    ("v1/perks.json", Art::Rune),
    ("v1/perkstyles.json", Art::Rune),
];

impl Art {
    fn exists(self) -> bool {
        let (Art::Champion(id) | Art::Item(id) | Art::Spell(id) | Art::Rune(id)) = self;
        id != 0
    }
}

#[derive(Clone)]
pub struct Drawn {
    pub name: SharedString,
    pub picture: Arc<Image>,
}

#[derive(Default)]
pub struct Pictures {
    champions: HashMap<String, Option<Arc<Image>>>,
    art: HashMap<Art, Option<Drawn>>,
}

impl Pictures {
    pub fn champion(&self, champion: &str) -> Option<Arc<Image>> {
        self.champions.get(champion)?.clone()
    }

    pub fn art(&self, art: Art) -> Option<Drawn> {
        self.art.get(&art)?.clone()
    }

    pub fn load<'a>(
        &mut self,
        champions: impl Iterator<Item = (&'a str, &'a str)>,
        art: impl Iterator<Item = Art>,
    ) {
        let champions: HashMap<_, _> = champions
            .filter(|(name, _)| !self.champions.contains_key(*name))
            .collect();
        let art: HashSet<Art> = art
            .filter(|art| art.exists() && !self.art.contains_key(art))
            .collect();
        if champions.is_empty() && art.is_empty() {
            return;
        }
        let Some(mut league) = League::open() else {
            return;
        };
        for (name, key) in champions {
            self.champions
                .insert(name.into(), league.champion(name, key));
        }
        if !art.is_empty() {
            let known = league.art();
            for art in art {
                let drawn = known.get(&art).and_then(|(name, path)| {
                    Some(Drawn {
                        name: name.into(),
                        picture: league.picture(path)?,
                    })
                });
                self.art.insert(art, drawn);
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Listed {
    id: u32,
    name: String,
    icon_path: String,
}

struct League {
    packs: Vec<Pack>,
    champions: HashMap<String, String>,
    portraits: HashMap<Art, (String, String)>,
}

impl League {
    fn open() -> Option<Self> {
        let folder = installed_folder()?.join("Plugins/rcp-be-lol-game-data");
        let mut packs: Vec<Pack> = fs::read_dir(folder)
            .ok()?
            .filter_map(|file| Pack::open(&file.ok()?.path()))
            .collect();
        let list = read(&mut packs, "v1/champion-summary.json")?;
        let mut champions = HashMap::new();
        let mut portraits = HashMap::new();
        for champion in serde_json::from_slice::<Vec<Value>>(&list).ok()? {
            let Some(path) = champion["squarePortraitPath"]
                .as_str()
                .and_then(inside_pack)
            else {
                continue;
            };
            if let (Some(id), Some(name)) = (champion["id"].as_u64(), champion["name"].as_str()) {
                portraits.insert(Art::Champion(id as u32), (name.to_owned(), path.clone()));
            }
            for name in ["name", "alias"] {
                if let Some(name) = champion[name].as_str() {
                    champions
                        .entry(name.to_lowercase())
                        .or_insert_with(|| path.clone());
                }
            }
        }
        Some(Self {
            packs,
            champions,
            portraits,
        })
    }

    fn champion(&mut self, name: &str, key: &str) -> Option<Arc<Image>> {
        let path = self
            .champions
            .get(&key.to_lowercase())
            .or_else(|| self.champions.get(&name.to_lowercase()))?
            .clone();
        self.picture(&path)
    }

    fn art(&mut self) -> HashMap<Art, (String, String)> {
        let mut known = mem::take(&mut self.portraits);
        for (list, kind) in LISTS {
            for listed in self.list(list).unwrap_or_default() {
                if let Some(path) = inside_pack(&listed.icon_path) {
                    known.insert(kind(listed.id), (listed.name, path));
                }
            }
        }
        known
    }

    fn list(&mut self, path: &str) -> Option<Vec<Listed>> {
        let mut list: Value = serde_json::from_slice(&read(&mut self.packs, path)?).ok()?;
        if let Some(styles) = list.get_mut("styles") {
            list = styles.take();
        }
        serde_json::from_value(list).ok()
    }

    fn picture(&mut self, path: &str) -> Option<Arc<Image>> {
        let bytes = read(&mut self.packs, path)?;
        bytes
            .starts_with(PNG)
            .then(|| Arc::new(Image::from_bytes(ImageFormat::Png, bytes)))
    }
}

pub fn emblems() -> Emblems {
    let mut pack = history_pack();
    let taken = EMBLEMS.map(|(name, _)| {
        ["100", "200"].map(|side| {
            let bytes = from_history(pack.as_mut()?, &format!("{name}-{side}"))?;
            Some(Arc::new(Image::from_bytes(ImageFormat::Png, bytes)))
        })
    });
    let coins = pack.as_mut().and_then(|pack| from_history(pack, COINS));
    Emblems {
        taken,
        gold: TEAMS.map(|ink| in_colour(coins.as_ref()?, ink)),
    }
}

fn in_colour(coins: &[u8], [red, green, blue]: [u8; 3]) -> Option<Arc<Image>> {
    let both = image::load_from_memory(coins).ok()?.to_rgba8();
    let (width, height) = (both.width(), both.height() / 2);
    let drawn = RgbaImage::from_fn(width, width, |x, y| {
        let above = (width - height) / 2;
        let inside = y.checked_sub(above).filter(|y| *y < height);
        let seen = inside.map_or(0, |y| both.get_pixel(x, y).0[3]);
        Rgba([red, green, blue, seen])
    });
    let mut bytes = Cursor::new(Vec::new());
    drawn.write_to(&mut bytes, image::ImageFormat::Png).ok()?;
    let bytes = bytes.into_inner();
    Some(Arc::new(Image::from_bytes(ImageFormat::Png, bytes)))
}

fn history_pack() -> Option<Pack> {
    Pack::open(&installed_folder()?.join(format!("Plugins/{HISTORY}/assets.wad")))
}

fn from_history(pack: &mut Pack, name: &str) -> Option<Vec<u8>> {
    let path = format!("plugins/{HISTORY}/global/default/{name}.png");
    pack.read(XxHash64::oneshot(0, path.as_bytes()))
}

pub fn map_picture(map: u32) -> Option<Arc<RenderImage>> {
    let bytes = from_history(&mut history_pack()?, &format!("map{map}"))?;
    let drawn = image::load_from_memory(&bytes).ok()?.to_rgb8();
    let small = thumbnail(&drawn, MAP_SIZE, MAP_SIZE);
    let picture = RgbaImage::from_fn(MAP_SIZE, MAP_SIZE, |x, y| {
        let brightest = small.get_pixel(x, y).0.into_iter().max().unwrap_or(0);
        let light = (f32::from(brightest) / 200.).min(1.);
        let [red, green, blue] = std::array::from_fn(|part| {
            (MAP_DARK[part] + (MAP_LIGHT[part] - MAP_DARK[part]) * light) as u8
        });
        Rgba([blue, green, red, 255])
    });
    Some(Arc::new(RenderImage::new([Frame::new(picture)])))
}

fn inside_pack(path: &str) -> Option<String> {
    let path = path.strip_prefix("/lol-game-data/assets/")?;
    Some(path.to_lowercase())
}

fn read(packs: &mut [Pack], path: &str) -> Option<Vec<u8>> {
    let name = XxHash64::oneshot(0, format!("{ASSETS}{path}").as_bytes());
    packs.iter_mut().find_map(|pack| pack.read(name))
}

struct Pack {
    file: File,
    entries: Vec<u8>,
}

impl Pack {
    fn open(path: &Path) -> Option<Self> {
        if path.extension()? != "wad" {
            return None;
        }
        let mut file = File::open(path).ok()?;
        let mut header = [0; HEADER];
        file.read_exact(&mut header).ok()?;
        if !header.starts_with(b"RW\x03") {
            return None;
        }
        let count = number(&header, HEADER - 4)?;
        let mut entries = Vec::new();
        file.by_ref()
            .take(count * ENTRY as u64)
            .read_to_end(&mut entries)
            .ok()?;
        Some(Self { file, entries })
    }

    fn read(&mut self, name: u64) -> Option<Vec<u8>> {
        let entry = self
            .entries
            .as_chunks::<ENTRY>()
            .0
            .iter()
            .find(|entry| entry[..8] == name.to_le_bytes())?;
        let (start, length, kind) = (number(entry, 8)?, number(entry, 12)?, entry[20] & 15);
        self.file.seek(SeekFrom::Start(start)).ok()?;
        let mut stored = self.file.by_ref().take(length);
        let mut bytes = Vec::new();
        match kind {
            STORED => stored.read_to_end(&mut bytes).ok()?,
            ZSTD => ruzstd::decoding::StreamingDecoder::new(stored)
                .ok()?
                .read_to_end(&mut bytes)
                .ok()?,
            _ => return None,
        };
        Some(bytes)
    }
}

fn number(bytes: &[u8], at: usize) -> Option<u64> {
    let bytes = bytes.get(at..at + 4)?.try_into().ok()?;
    Some(u32::from_le_bytes(bytes).into())
}
