use crate::{
    library::{Details, Saved, match_file},
    pictures::{Art, Drawn, Pictures},
};
use serde::Deserialize;
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
};

const ARENA: &str = "CHERRY";
pub const RIFT: u32 = 11;
const TEAM: usize = 5;
const JUNGLE: usize = 1;
const SMITE: u32 = 11;
const COMPARED: [(&str, f64); 2] = [("10", 600.), ("15", 900.)];

pub struct Played {
    pub result: &'static str,
    pub level: u32,
    pub minions: u32,
    pub minions_a_minute: f64,
    pub damage: u32,
    pub damage_share: Option<f64>,
    pub kill_share: Option<f64>,
    pub spells: [Art; 2],
    pub runes: [Art; 2],
    pub items: [Art; 6],
    pub trinket: Art,
    pub role_item: Art,
    pub gold: Vec<(f64, f64)>,
    pub taken: Vec<(f64, bool)>,
    pub barons: Vec<(f64, bool)>,
    pub first_blood: Option<f64>,
    pub deaths: Vec<Death>,
    pub duel: Option<Duel>,
    pub map: u32,
    pub seconds: f64,
    pub players: Vec<Line>,
    pub teams: [Team; 2],
}

pub struct Team {
    pub kills: u32,
    pub gold: u32,
    pub taken: [u32; 5],
}

pub struct Death {
    pub seconds: f64,
    pub killer: Option<usize>,
    pub helpers: usize,
    pub place: [f64; 2],
}

pub struct Duel {
    pub against: usize,
    pub gold: Vec<(f64, f64)>,
    pub minions: Vec<(&'static str, f64, [u32; 2])>,
    pub kills: Vec<f64>,
    pub deaths: Vec<f64>,
}

pub struct Line {
    pub name: String,
    pub tag: String,
    pub champion: Art,
    pub mine: bool,
    pub me: bool,
    pub kills: usize,
    pub deaths: usize,
    pub assists: usize,
    pub minions: u32,
    pub damage: u32,
    pub gold: u32,
    pub vision: u32,
    pub items: [Art; 7],
}

#[derive(Clone)]
pub struct Shown {
    pub played: Rc<Played>,
    pub spells: [Option<Drawn>; 2],
    pub runes: [Option<Drawn>; 2],
    pub items: [Option<Drawn>; 6],
    pub trinket: Option<Drawn>,
    pub role_item: Option<Drawn>,
}

impl Played {
    pub fn has_everyone(&self) -> bool {
        self.players.len() > 1
    }

    pub fn fill_result(&self, details: &mut Details) {
        if details.result.is_empty() {
            details.result = self.result.into();
        }
    }
}

#[derive(Default)]
pub struct Matches(HashMap<PathBuf, Rc<Played>>);

impl Matches {
    pub fn load(&mut self, saved: &mut [Saved]) {
        for saved in saved {
            if !self.0.contains_key(&saved.video)
                && let Some(played) = read(&saved.video, &saved.details)
            {
                self.0.insert(saved.video.clone(), Rc::new(played));
            }
            if let Some(played) = self.0.get(&saved.video) {
                played.fill_result(&mut saved.details);
            }
        }
    }

    pub fn with_everyone(&self, video: &Path) -> Option<&Played> {
        let played = self.0.get(video)?;
        played.has_everyone().then_some(played)
    }

    pub fn has_everyone(&self, video: &Path) -> bool {
        self.with_everyone(video).is_some()
    }

    pub fn art(&self) -> impl Iterator<Item = Art> {
        self.0.values().flat_map(|played| {
            [played.trinket, played.role_item]
                .into_iter()
                .chain(played.items)
                .chain(played.spells)
                .chain(played.runes)
                .chain(played.players.iter().map(|player| player.champion))
        })
    }

    pub fn board_art(&self, video: &Path) -> Vec<Art> {
        let players = self.0.get(video).map(|played| &played.players);
        players
            .into_iter()
            .flatten()
            .flat_map(|player| player.items.into_iter().chain([player.champion]))
            .collect()
    }

    pub fn show(&self, video: &Path, pictures: &Pictures) -> Option<Shown> {
        let played = self.0.get(video)?.clone();
        let art = |art| pictures.art(art);
        Some(Shown {
            spells: played.spells.map(art),
            runes: played.runes.map(art),
            items: played.items.map(art),
            trinket: art(played.trinket),
            role_item: art(played.role_item),
            played,
        })
    }
}

#[derive(Deserialize)]
struct File {
    game: Game,
    timeline: Timeline,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Game {
    map_id: u32,
    game_mode: String,
    game_duration: f64,
    participants: Vec<Participant>,
    participant_identities: Vec<Identity>,
    teams: Vec<Side>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Side {
    team_id: u32,
    tower_kills: u32,
    inhibitor_kills: u32,
    dragon_kills: u32,
    rift_herald_kills: u32,
    baron_kills: u32,
}

impl Side {
    fn taken(&self) -> [u32; 5] {
        [
            self.tower_kills,
            self.inhibitor_kills,
            self.dragon_kills,
            self.rift_herald_kills,
            self.baron_kills,
        ]
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Participant {
    participant_id: u32,
    team_id: u32,
    champion_id: u32,
    spell1_id: u32,
    spell2_id: u32,
    stats: Stats,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Stats {
    win: bool,
    game_ended_in_early_surrender: bool,
    champ_level: u32,
    kills: u32,
    deaths: u32,
    assists: u32,
    total_minions_killed: u32,
    neutral_minions_killed: u32,
    total_damage_dealt_to_champions: u32,
    gold_earned: u32,
    vision_score: u32,
    item0: u32,
    item1: u32,
    item2: u32,
    item3: u32,
    item4: u32,
    item5: u32,
    item6: u32,
    role_bound_item: u32,
    perk0: u32,
    perk_sub_style: u32,
}

impl Stats {
    fn minions(&self) -> u32 {
        self.total_minions_killed + self.neutral_minions_killed
    }

    fn items(&self) -> [Art; 7] {
        [
            self.item0, self.item1, self.item2, self.item3, self.item4, self.item5, self.item6,
        ]
        .map(Art::Item)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Identity {
    participant_id: u32,
    player: Name,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Name {
    game_name: String,
    #[serde(default)]
    tag_line: String,
}

#[derive(Deserialize)]
struct Timeline {
    frames: Vec<Frame>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Frame {
    timestamp: f64,
    participant_frames: HashMap<String, Purse>,
    events: Vec<Taken>,
}

impl Frame {
    fn of(&self, player: u32) -> Option<&Purse> {
        let mut purses = self.participant_frames.values();
        purses.find(|purse| purse.participant_id == player)
    }
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Taken {
    r#type: String,
    timestamp: f64,
    killer_id: u32,
    victim_id: u32,
    assisting_participant_ids: Vec<u32>,
    team_id: u32,
    monster_type: String,
    position: Position,
}

#[derive(Default, Deserialize)]
struct Position {
    x: f64,
    y: f64,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Purse {
    participant_id: u32,
    total_gold: f64,
    minions_killed: u32,
    jungle_minions_killed: u32,
}

fn read(video: &Path, details: &Details) -> Option<Played> {
    let File { game, timeline } =
        serde_json::from_slice(&fs::read(match_file(video)).ok()?).ok()?;
    let me = game
        .participant_identities
        .iter()
        .find(|identity| identity.player.game_name == details.player)?
        .participant_id;
    let me = game
        .participants
        .iter()
        .find(|player| player.participant_id == me)?;
    let teams: HashMap<u32, u32> = game
        .participants
        .iter()
        .map(|player| (player.participant_id, player.team_id))
        .collect();
    let two_teams = game.game_mode != ARENA && teams.values().any(|team| *team != me.team_id);
    let gold = timeline
        .frames
        .iter()
        .filter(|_| two_teams)
        .map(|frame| {
            let ahead = frame
                .participant_frames
                .values()
                .map(|purse| match teams.get(&purse.participant_id) {
                    Some(team) if *team == me.team_id => purse.total_gold,
                    Some(_) => -purse.total_gold,
                    None => 0.,
                })
                .sum();
            (details.video_time(frame.timestamp / 1000.), ahead)
        })
        .collect();
    let events = || timeline.frames.iter().flat_map(|frame| &frame.events);
    let kills = || events().filter(|event| event.r#type == "CHAMPION_KILL");
    let index_of = |id: u32| {
        let mut players = game.participants.iter();
        players.position(|player| player.participant_id == id)
    };
    let barons = events()
        .filter(|event| event.monster_type == "BARON_NASHOR")
        .filter_map(|event| {
            let mine = *teams.get(&event.killer_id)? == me.team_id;
            Some((event.timestamp / 1000., mine))
        })
        .collect();
    let deaths = kills()
        .filter(|kill| kill.victim_id == me.participant_id)
        .map(|kill| Death {
            seconds: kill.timestamp / 1000.,
            killer: index_of(kill.killer_id),
            helpers: kill.assisting_participant_ids.len(),
            place: [kill.position.x, kill.position.y],
        })
        .collect();
    let first_blood = kills()
        .next()
        .filter(|kill| kill.killer_id == me.participant_id)
        .map(|kill| kill.timestamp / 1000.);
    let duel = opponent(&game, me).map(|against| {
        let them = game.participants[against].participant_id;
        let between = |killer: u32, victim: u32| {
            kills()
                .filter(|kill| kill.killer_id == killer && kill.victim_id == victim)
                .map(|kill| kill.timestamp / 1000.)
                .collect()
        };
        let pairs = || {
            timeline.frames.iter().filter_map(|frame| {
                let pair = [frame.of(me.participant_id)?, frame.of(them)?];
                Some((frame.timestamp / 1000., pair))
            })
        };
        Duel {
            against,
            gold: pairs()
                .map(|(seconds, [mine, theirs])| {
                    let ahead = mine.total_gold - theirs.total_gold;
                    (details.video_time(seconds), ahead)
                })
                .collect(),
            minions: COMPARED
                .into_iter()
                .filter_map(|(name, minute)| {
                    let (_, pair) = pairs().find(|(seconds, _)| *seconds >= minute)?;
                    let minions =
                        |purse: &Purse| purse.minions_killed + purse.jungle_minions_killed;
                    Some((name, minute, pair.map(minions)))
                })
                .collect(),
            kills: between(me.participant_id, them),
            deaths: between(them, me.participant_id),
        }
    });
    let taken = events()
        .filter_map(|event| {
            let mine = match event.r#type.as_str() {
                "BUILDING_KILL" => event.team_id != me.team_id,
                "ELITE_MONSTER_KILL" => *teams.get(&event.killer_id)? == me.team_id,
                _ => return None,
            };
            Some((event.timestamp / 1000., mine))
        })
        .collect();
    let stats = &me.stats;
    let result = match (two_teams && !stats.game_ended_in_early_surrender, stats.win) {
        (true, true) => "Win",
        (true, false) => "Lose",
        (false, _) => "",
    };
    let share = |part: u32, of: fn(&Stats) -> u32| {
        let team = game
            .participants
            .iter()
            .filter(|player| player.team_id == me.team_id);
        let whole: u32 = team.map(|player| of(&player.stats)).sum();
        (two_teams && whole > 0).then(|| f64::from(part) / f64::from(whole))
    };
    let players = game
        .participants
        .iter()
        .filter(|_| two_teams)
        .map(|player| {
            let stats = &player.stats;
            let mut names = game.participant_identities.iter();
            let (name, tag) = names
                .find(|identity| identity.participant_id == player.participant_id)
                .map(|Identity { player, .. }| (player.game_name.clone(), player.tag_line.clone()))
                .unwrap_or_default();
            Line {
                name,
                tag,
                champion: Art::Champion(player.champion_id),
                mine: player.team_id == me.team_id,
                me: player.participant_id == me.participant_id,
                kills: stats.kills as usize,
                deaths: stats.deaths as usize,
                assists: stats.assists as usize,
                minions: stats.minions(),
                damage: stats.total_damage_dealt_to_champions,
                gold: stats.gold_earned,
                vision: stats.vision_score,
                items: stats.items(),
            }
        })
        .collect();
    let sides = [true, false].map(|mine| {
        let ours = |team: u32| (team == me.team_id) == mine;
        let players = || {
            let players = game.participants.iter();
            players.filter(|player| ours(player.team_id))
        };
        Team {
            kills: players().map(|player| player.stats.kills).sum(),
            gold: players().map(|player| player.stats.gold_earned).sum(),
            taken: game
                .teams
                .iter()
                .find(|team| ours(team.team_id))
                .map_or([0; 5], Side::taken),
        }
    });
    let minions = stats.minions();
    let [items @ .., trinket] = stats.items();
    let damage = stats.total_damage_dealt_to_champions;
    Some(Played {
        result,
        level: stats.champ_level,
        minions,
        minions_a_minute: f64::from(minions) / (game.game_duration / 60.).max(1.),
        damage,
        damage_share: share(damage, |stats| stats.total_damage_dealt_to_champions),
        kill_share: share(stats.kills + stats.assists, |stats| stats.kills),
        spells: [me.spell1_id, me.spell2_id].map(Art::Spell),
        runes: [stats.perk0, stats.perk_sub_style].map(Art::Rune),
        items,
        trinket,
        role_item: Art::Item(stats.role_bound_item),
        gold,
        taken,
        barons,
        first_blood,
        deaths,
        duel,
        map: game.map_id,
        seconds: game.game_duration,
        players,
        teams: sides,
    })
}

fn opponent(game: &Game, me: &Participant) -> Option<usize> {
    let team = |mine: bool| {
        let players = game.participants.iter().enumerate();
        players
            .filter(|(_, player)| (player.team_id == me.team_id) == mine)
            .collect::<Vec<_>>()
    };
    let in_order = |team: &[(usize, &Participant)]| {
        team.len() == TEAM
            && team.iter().enumerate().all(|(place, (_, player))| {
                [player.spell1_id, player.spell2_id].contains(&SMITE) == (place == JUNGLE)
            })
    };
    let (ours, theirs) = (team(true), team(false));
    let place = ours
        .iter()
        .position(|(_, player)| player.participant_id == me.participant_id)?;
    (in_order(&ours) && in_order(&theirs)).then(|| theirs[place].0)
}
