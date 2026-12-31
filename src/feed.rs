use crate::{client::installed_folder, library::feed_file};
use jiff::Timestamp;
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeMap, HashMap},
    fs::{self, File},
    io::{self, Write},
    path::Path,
};

const SECRETS: [&str; 6] = [
    "password",
    "jwt",
    "token",
    "chat",
    "spectatorkey",
    "encryption",
];
const CONNECTION: [&str; 9] = [
    "game.time",
    "game.frametime_average",
    "game.frametime_variance",
    "network.rtt_average",
    "network.rtt_jitter",
    "network.packets_lost",
    "network.packets_received",
    "network.disconnects",
    "network.reconnects",
];

#[derive(Default)]
pub struct Feed {
    file: Option<File>,
    waiting: String,
    known: HashMap<&'static str, BTreeMap<String, Value>>,
}

impl Feed {
    pub fn save_beside(&mut self, video: &Path) -> io::Result<()> {
        if self.is_saved() {
            *self = Self::default();
        }
        let mut file = File::create(feed_file(video))?;
        file.write_all(self.waiting.as_bytes())?;
        self.waiting.clear();
        self.file = Some(file);
        Ok(())
    }

    pub fn is_saved(&self) -> bool {
        self.file.is_some()
    }

    pub fn note(
        &mut self,
        source: &'static str,
        video: Option<f64>,
        value: &Value,
    ) -> io::Result<()> {
        let mut now = BTreeMap::new();
        flatten("", value, &mut now);
        let before = self.known.entry(source).or_default();
        let gone = before.keys().filter(|name| !now.contains_key(*name));
        let mut changed: Map<String, Value> =
            gone.map(|name| (name.clone(), Value::Null)).collect();
        changed.extend(
            now.iter()
                .filter(|(name, value)| before.get(*name) != Some(value))
                .map(|(name, value)| (name.clone(), value.clone())),
        );
        *before = now;
        if changed.is_empty() {
            return Ok(());
        }
        let line = json!({
            "at": Timestamp::now().as_second(),
            "video": video.map(|seconds| (seconds * 100.).round() / 100.),
            "from": source,
            "changed": changed,
        });
        let line = format!("{line}\n");
        match &mut self.file {
            Some(file) => file.write_all(line.as_bytes()),
            None => {
                self.waiting.push_str(&line);
                Ok(())
            }
        }
    }
}

fn flatten(name: &str, value: &Value, found: &mut BTreeMap<String, Value>) {
    let inside = |part: &str| {
        if name.is_empty() {
            part.to_owned()
        } else {
            format!("{name}/{part}")
        }
    };
    match value {
        Value::Null => {}
        Value::Object(fields) => {
            for (field, value) in fields {
                let lowercase = field.to_lowercase();
                if !SECRETS.iter().any(|secret| lowercase.contains(secret)) {
                    flatten(&inside(field), value, found);
                }
            }
        }
        Value::Array(values) => {
            for (place, value) in values.iter().enumerate() {
                flatten(&inside(&place.to_string()), value, found);
            }
        }
        _ => {
            found.insert(name.to_owned(), value.clone());
        }
    }
}

pub fn connection() -> Option<Value> {
    let logs = installed_folder()?.join("Logs/GameLogs");
    let newest = fs::read_dir(logs)
        .ok()?
        .filter_map(|folder| Some(folder.ok()?.path()))
        .max()?;
    let name = newest.file_name()?.to_string_lossy();
    let table = fs::read_to_string(newest.join(format!("{name}_netstats.csv"))).ok()?;
    let mut lines = table.lines();
    let columns: Vec<&str> = lines.next()?.split(',').collect();
    Some(
        lines
            .map(|line| {
                columns
                    .iter()
                    .zip(line.split(','))
                    .filter(|(column, _)| CONNECTION.contains(column))
                    .filter_map(|(column, value)| {
                        Some(((*column).to_owned(), json!(value.parse::<f64>().ok()?)))
                    })
                    .collect::<Map<String, Value>>()
            })
            .map(Value::Object)
            .collect(),
    )
}
