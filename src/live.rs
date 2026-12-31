use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    time::Duration,
};
use ureq::{Agent, tls::TlsConfig};

const ADDRESS: &str = "https://127.0.0.1:2999/liveclientdata/allgamedata";

pub const STREAKS: [&str; 4] = ["Double kill", "Triple kill", "Quadra kill", "Penta kill"];

pub struct LiveGame(Agent);

pub struct Snapshot {
    pub everything: Value,
    pub seconds: f64,
    pub mode: String,
    pub player: Option<Player>,
    pub champions: BTreeMap<String, String>,
    pub enemies: BTreeSet<String>,
    pub events: Vec<Event>,
}

pub struct Player {
    pub name: String,
    pub champion: String,
    pub key: String,
}

pub struct Event {
    pub id: i64,
    pub seconds: f64,
    pub kind: Kind,
    pub label: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Kill,
    Death,
    Assist,
    Multikill,
    OtherKill,
    Objective,
    Structure,
    Mark,
    GameEnd,
    Other,
}

pub fn local_agent(seconds: u64) -> Agent {
    let trust_this_computer = TlsConfig::builder().disable_verification(true).build();
    Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(seconds)))
        .proxy(None)
        .max_redirects(0)
        .tls_config(trust_this_computer)
        .build()
        .into()
}

impl LiveGame {
    pub fn new() -> Self {
        Self(local_agent(1))
    }

    pub fn read(&self) -> Option<Snapshot> {
        let text = self
            .0
            .get(ADDRESS)
            .call()
            .ok()?
            .body_mut()
            .read_to_string()
            .ok()?;
        parse(serde_json::from_str(&text).ok()?)
    }
}

fn text(value: &Value, name: &str) -> Option<String> {
    value[name]
        .as_str()
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

fn player_name(value: &Value) -> Option<String> {
    text(value, "riotIdGameName")
        .or_else(|| text(value, "riotId"))
        .or_else(|| text(value, "summonerName"))
        .map(|name| name.split('#').next().unwrap_or_default().to_owned())
}

fn champion_key(player: &Value) -> String {
    let key = text(player, "rawChampionName").unwrap_or_default();
    key.rsplit('_')
        .find(|part| *part != "Name")
        .unwrap_or_default()
        .into()
}

fn parse(data: Value) -> Option<Snapshot> {
    let game = &data["gameData"];
    let players = data["allPlayers"].as_array()?;
    let champions: HashMap<String, String> = players
        .iter()
        .filter_map(|player| Some((player_name(player)?, text(player, "championName")?)))
        .collect();
    let name = player_name(&data["activePlayer"]);
    let mine = players
        .iter()
        .find(|player| name.is_some() && player_name(player) == name);
    let team = mine.and_then(|mine| text(mine, "team"));
    let player = mine.and_then(|mine| {
        Some(Player {
            champion: text(mine, "championName")?,
            key: champion_key(mine),
            name: name?,
        })
    });
    let me = player.as_ref().map_or("", |player| &player.name);
    let enemies = players
        .iter()
        .filter(|player| team.is_some() && text(player, "team") != team)
        .filter_map(|player| text(player, "championName"))
        .collect();
    let events = data["events"]["Events"]
        .as_array()?
        .iter()
        .filter_map(|event| read_event(event, me, &champions))
        .collect();
    Some(Snapshot {
        seconds: game["gameTime"].as_f64()?,
        mode: text(game, "gameMode").unwrap_or_default(),
        player,
        champions: players
            .iter()
            .filter_map(|player| Some((text(player, "championName")?, champion_key(player))))
            .collect(),
        enemies,
        events,
        everything: data,
    })
}

fn read_event(event: &Value, me: &str, champions: &HashMap<String, String>) -> Option<Event> {
    let who = |name: &str| {
        let name = text(event, name).unwrap_or_default();
        champions.get(&name).cloned().unwrap_or_else(|| {
            match name.split('_').next().unwrap_or_default() {
                "Turret" => "a turret".into(),
                "Minion" => "a minion".into(),
                "SRU" => "a monster".into(),
                _ => name,
            }
        })
    };
    let is_me = |name: &str| !me.is_empty() && event[name].as_str() == Some(me);
    let (kind, label) = match event["EventName"].as_str()? {
        "ChampionKill" if is_me("KillerName") => {
            (Kind::Kill, format!("Killed {}", who("VictimName")))
        }
        "ChampionKill" if is_me("VictimName") => {
            (Kind::Death, format!("Killed by {}", who("KillerName")))
        }
        "ChampionKill" => {
            let label = format!("{} killed {}", who("KillerName"), who("VictimName"));
            let helped = event["Assisters"]
                .as_array()
                .is_some_and(|names| names.iter().any(|name| name.as_str() == Some(me)));
            (
                if helped {
                    Kind::Assist
                } else {
                    Kind::OtherKill
                },
                label,
            )
        }
        "Multikill" if is_me("KillerName") => {
            let kills = event["KillStreak"].as_u64()?.clamp(2, 5) as usize;
            (Kind::Multikill, STREAKS[kills - 2].into())
        }
        "DragonKill" => {
            let dragon = text(event, "DragonType").unwrap_or_default();
            (
                Kind::Objective,
                format!("{dragon} dragon").trim().to_owned(),
            )
        }
        "HeraldKill" => (Kind::Objective, "Rift Herald".into()),
        "HordeKill" => (Kind::Objective, "Voidgrub".into()),
        "BaronKill" => (Kind::Objective, "Baron".into()),
        "AtakhanKill" => (Kind::Objective, "Atakhan".into()),
        "TurretKilled" => (Kind::Structure, "Turret destroyed".into()),
        "InhibKilled" => (Kind::Structure, "Inhibitor destroyed".into()),
        "GameEnd" => (Kind::GameEnd, text(event, "Result").unwrap_or_default()),
        "Ace" => (Kind::Other, "Ace".into()),
        "FirstBlood" => (Kind::Other, "First blood".into()),
        _ => return None,
    };
    Some(Event {
        id: event["EventID"].as_i64()?,
        seconds: event["EventTime"].as_f64()?,
        kind,
        label,
    })
}
