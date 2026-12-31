use crate::live::local_agent;
use serde_json::{Map, Value, json};
use std::{fs, path::PathBuf};
use ureq::{Agent, Error};

pub struct Client(Agent);

pub enum Missing {
    ClientClosed,
    NotReady,
}

impl Client {
    pub fn new() -> Self {
        Self(local_agent(5))
    }

    pub fn read(&self, path: &str) -> Option<Value> {
        self.get(path).ok()
    }

    pub fn finished_game(&self, id: u64) -> Result<Value, Missing> {
        let game = self.get(&format!("lol-match-history/v1/games/{id}"))?;
        let timeline = self.get(&format!("lol-match-history/v1/game-timelines/{id}"))?;
        if is_empty(&game["participants"]) || is_empty(&timeline["frames"]) {
            return Err(Missing::NotReady);
        }
        let ranks = self.ranks(&game["participantIdentities"]);
        Ok(json!({ "game": game, "timeline": timeline, "ranks": ranks }))
    }

    fn ranks(&self, players: &Value) -> Map<String, Value> {
        players
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|player| player["player"]["puuid"].as_str())
            .filter_map(|player| {
                let ranked = self.read(&format!("lol-ranked/v1/ranked-stats/{player}"))?;
                let queues = &ranked["queueMap"];
                let rank = json!({
                    "solo": queues["RANKED_SOLO_5x5"],
                    "flex": queues["RANKED_FLEX_SR"],
                });
                Some((player.to_owned(), rank))
            })
            .collect()
    }

    fn get(&self, path: &str) -> Result<Value, Missing> {
        let address = address().ok_or(Missing::ClientClosed)?;
        let mut reply =
            self.0
                .get(format!("{address}/{path}"))
                .call()
                .map_err(|error| match error {
                    Error::StatusCode(_) => Missing::NotReady,
                    _ => Missing::ClientClosed,
                })?;
        let text = reply
            .body_mut()
            .read_to_string()
            .map_err(|_| Missing::ClientClosed)?;
        serde_json::from_str(&text).map_err(|_| Missing::NotReady)
    }
}

fn is_empty(list: &Value) -> bool {
    list.as_array().is_none_or(Vec::is_empty)
}

fn address() -> Option<String> {
    let lock = fs::read_to_string(installed_folder()?.join("lockfile")).ok()?;
    let mut parts = lock.trim().split(':').skip(2);
    let (port, password, protocol) = (parts.next()?, parts.next()?, parts.next()?);
    Some(format!("{protocol}://riot:{password}@127.0.0.1:{port}"))
}

pub fn installed_folder() -> Option<PathBuf> {
    let file =
        PathBuf::from(std::env::var_os("ProgramData")?).join("Riot Games/RiotClientInstalls.json");
    let installs: Value = serde_json::from_slice(&fs::read(file).ok()?).ok()?;
    let folders: Vec<PathBuf> = installs["associated_client"]
        .as_object()?
        .keys()
        .map(PathBuf::from)
        .filter(|folder| folder.join("LeagueClient.exe").exists())
        .collect();
    let open = folders
        .iter()
        .find(|folder| folder.join("lockfile").exists());
    open.or(folders.first()).cloned()
}
