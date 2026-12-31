use super::Player;
use crate::{
    library::{Moment, is_champion},
    live::Kind,
    picks::SAME_KILL,
    symbols::{CROWN, FLAG, HELP, SKULL, STAR, SWORDS, Symbol, TOWER},
    ui::{BAD, GOOD, MUTED, SCALE_2, TEXT_2, about_me, tile},
};
use gpui::{Div, prelude::*, rgb};
use std::collections::BTreeSet;

const QUIET: f64 = 20.;
const LONGEST: f64 = 60.;
const SAME_EVENT: f64 = 1.;
const THEIR_KILL: u32 = 0x1f5a78;
const OUR_LOSS: u32 = 0x7a2f37;

pub type Fight<'a> = Vec<&'a Moment>;

pub fn multikills(events: &[Moment]) -> Vec<Fight<'_>> {
    let mut fights = fights(events.iter().filter(|event| about_me(event.kind)));
    fights.retain(|fight| fight.iter().any(|event| event.kind == Kind::Multikill));
    fights
}

pub fn fights<'a>(moments: impl Iterator<Item = &'a Moment>) -> Vec<Fight<'a>> {
    let mut fights: Vec<Fight> = Vec::new();
    for moment in moments {
        match fights.last_mut() {
            Some(fight)
                if moment.seconds - fight[fight.len() - 1].seconds <= QUIET
                    && moment.seconds - fight[0].seconds <= LONGEST =>
            {
                fight.push(moment);
            }
            _ => fights.push(vec![moment]),
        }
    }
    fights
}

pub fn pictured<'a>(fight: &[&'a Moment]) -> Fight<'a> {
    let extra = |moment: &&Moment| matches!(moment.kind, Kind::Multikill | Kind::Other);
    if fight.iter().all(extra) {
        return fight[..1].to_vec();
    }
    let shown = fight.iter().filter(|moment| !extra(moment));
    shown.copied().collect()
}

pub fn keep_important<'a>(moments: &mut Fight<'a>, most: usize) -> Fight<'a> {
    let mut hidden = Vec::new();
    while moments.len() > most {
        let least = moments
            .iter()
            .rposition(|moment| !about_me(moment.kind))
            .unwrap_or(moments.len() - 1);
        hidden.insert(0, moments.remove(least));
    }
    hidden
}

impl Player {
    pub fn me(&self) -> &str {
        &self.saved.details.champion
    }

    pub fn time(&self, video: f64) -> u64 {
        self.saved.details.game_time(video) as u64
    }

    pub fn is_ours(&self, moment: &Moment, enemies: &BTreeSet<&str>) -> Option<bool> {
        let away = |seconds: f64| (seconds - moment.game_seconds).abs();
        match moment.kind {
            Kind::Kill | Kind::Assist | Kind::Multikill | Kind::Mark => Some(true),
            Kind::Death => Some(false),
            Kind::OtherKill => Some(enemies.contains(moment.sides(self.me())?.1)),
            Kind::GameEnd => Some(moment.label == "Win"),
            Kind::Objective | Kind::Structure => {
                let taken = &self.shown.as_ref()?.played.taken;
                taken
                    .iter()
                    .filter(|(seconds, _)| away(*seconds) < SAME_EVENT)
                    .min_by(|(a, _), (b, _)| away(*a).total_cmp(&away(*b)))
                    .map(|(_, ours)| *ours)
            }
            Kind::Other => {
                let mut events = self.saved.details.events.iter();
                let kill = events.find(|event| {
                    event.sides(self.me()).is_some() && away(event.game_seconds) < SAME_KILL
                })?;
                self.is_ours(kill, enemies)
            }
        }
    }

    pub fn picture(&self, moment: &Moment, enemies: &BTreeSet<&str>, size: f32) -> Div {
        let ours = self.is_ours(moment, enemies);
        let side = match ours {
            Some(true) => GOOD,
            Some(false) => BAD,
            None => MUTED,
        };
        let badge = |picture: Symbol, ink: u32| super::moments::badge(picture, ink, size);
        if let Some((killer, victim)) = moment.sides(self.me()) {
            let (name, edge) = match moment.kind {
                Kind::Death => (killer, BAD),
                Kind::Assist => (victim, SCALE_2),
                Kind::OtherKill if ours == Some(true) => (victim, THEIR_KILL),
                Kind::OtherKill => (victim, OUR_LOSS),
                _ => (victim, GOOD),
            };
            return match name {
                "a turret" => badge(TOWER, edge),
                _ if !is_champion(name) => badge(SKULL, edge),
                _ => tile(name, self.faces.get(name).cloned(), size)
                    .border_2()
                    .border_color(rgb(edge)),
            };
        }
        match moment.kind {
            Kind::Mark => badge(FLAG, 0xffffff),
            Kind::Structure => badge(TOWER, side),
            Kind::Objective => badge(CROWN, side),
            Kind::Multikill => badge(STAR, 0xffffff),
            _ => badge(STAR, TEXT_2),
        }
    }

    pub fn story(
        &self,
        fight: &[&Moment],
        enemies: &BTreeSet<&str>,
    ) -> (String, Option<(Symbol, u32)>) {
        let of = |kind: Kind| fight.iter().filter(move |moment| moment.kind == kind);
        let victim = |moment: &Moment| {
            let sides = moment.sides(self.me());
            sides.map_or(String::new(), |(_, victim)| victim.to_owned())
        };
        let (kills, assists) = (of(Kind::Kill).count(), of(Kind::Assist).count());
        let multikill = of(Kind::Multikill).max_by_key(|moment| moment.streak());
        let won = match (multikill, kills, assists) {
            (Some(multikill), ..) => Some((multikill.label.clone(), STAR, 0xffffff)),
            (None, 2.., _) => Some((format!("{kills} kills"), SWORDS, GOOD)),
            (None, 1, _) => of(Kind::Kill)
                .next()
                .map(|kill| (format!("Killed {}", victim(kill)), SWORDS, GOOD)),
            (None, 0, 2..) => Some((format!("{assists} assists"), HELP, SCALE_2)),
            (None, 0, 1) => of(Kind::Assist)
                .next()
                .map(|assist| (format!("Helped kill {}", victim(assist)), HELP, SCALE_2)),
            _ => None,
        };
        let died = of(Kind::Death).next();
        match (won, died) {
            (Some((won, ..)), Some(death)) => {
                let first = fight
                    .iter()
                    .find(|moment| moment.kind != Kind::Death && about_me(moment.kind));
                let label = if first.is_some_and(|first| death.seconds < first.seconds) {
                    let (start, rest) = won.split_at(1);
                    format!("Died, then {}{rest}", start.to_lowercase())
                } else {
                    format!("{won}, then died")
                };
                (label, Some((SKULL, BAD)))
            }
            (Some((won, picture, ink)), None) => (won, Some((picture, ink))),
            (None, Some(death)) => {
                let killer = death.sides(self.me()).map_or("", |(killer, _)| killer);
                (format!("Died to {killer}"), Some((SKULL, BAD)))
            }
            (None, None) => (self.others_story(fight, enemies), None),
        }
    }

    fn others_story(&self, fight: &[&Moment], enemies: &BTreeSet<&str>) -> String {
        if let Some(mark) = fight.iter().find(|moment| moment.kind == Kind::Mark) {
            return mark.label.clone();
        }
        let kills = fight.iter().filter(|moment| moment.kind == Kind::OtherKill);
        let (ours, theirs): (Fight, Fight) =
            kills.partition(|kill| self.is_ours(kill, enemies) == Some(true));
        match (ours.len(), theirs.len()) {
            (0, 0) => {}
            (1, 0) => return ours[0].label.clone(),
            (0, 1) => return theirs[0].label.clone(),
            (ours, 0) => return format!("Your team got {ours} kills"),
            (0, theirs) => return format!("They got {theirs} kills"),
            (ours, theirs) => return format!("Fight, {ours} for {theirs}"),
        }
        let first = match fight[0].kind {
            Kind::GameEnd => "Game over".into(),
            _ => fight[0].label.clone(),
        };
        match pictured(fight).len() {
            0 | 1 => first,
            count => format!("{first} and {} more", count - 1),
        }
    }
}
