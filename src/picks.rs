use crate::{
    app::Home,
    highlights::{AFTER_MOMENT, BEFORE_MOMENT, save_clip},
    library::{Details, Library, Moment, Saved},
    live::Kind,
    symbols::{FLAG, HELP, SKULL, STAR, SWORDS, Symbol},
    ui::{ACCENT, ACTIVE, colour, pictured_button, symbol},
};
use gpui::{Context, Div, div, prelude::*, px, rgb};
use serde::{Deserialize, Serialize};

pub const SAME_KILL: f64 = 0.1;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pick {
    Streak(usize),
    Kill,
    Death,
    Assist,
    Mark,
}

const PICKS: [(Pick, Symbol, Kind, &str); 8] = [
    (Pick::Streak(5), STAR, Kind::Multikill, "Pentas"),
    (Pick::Streak(4), STAR, Kind::Multikill, "Quadras"),
    (Pick::Streak(3), STAR, Kind::Multikill, "Triples"),
    (Pick::Streak(2), STAR, Kind::Multikill, "Doubles"),
    (Pick::Kill, SWORDS, Kind::Kill, "All kills"),
    (Pick::Death, SKULL, Kind::Death, "Deaths"),
    (Pick::Assist, HELP, Kind::Assist, "Assists"),
    (Pick::Mark, FLAG, Kind::Mark, "Marked moments"),
];

impl Pick {
    fn is(self, event: &Moment) -> bool {
        match self {
            Self::Streak(kills) => event.streak() == Some(kills),
            Self::Kill => event.kind == Kind::Kill,
            Self::Death => event.kind == Kind::Death,
            Self::Assist => event.kind == Kind::Assist,
            Self::Mark => event.kind == Kind::Mark,
        }
    }
}

pub fn save_picked(library: &Library, saved: &Saved) -> Result<(), String> {
    let levels = saved.details.heard(&library.settings.levels);
    let mut done = Ok(());
    for (from, to) in clips(&saved.details, &library.settings.picks) {
        if let Err(problem) = save_clip(library, saved, from, to, &levels) {
            done = Err(problem);
        }
    }
    done
}

fn clips(details: &Details, picks: &[Pick]) -> Vec<(f64, f64)> {
    let mut parts: Vec<(f64, f64)> = details
        .events
        .iter()
        .enumerate()
        .filter(|(_, event)| picks.iter().any(|pick| pick.is(event)))
        .map(|(index, event)| {
            let (first, last) = match event.streak() {
                Some(kills) => whole_streak(&details.events, index, kills),
                None => (event.seconds, event.seconds),
            };
            (
                (first - BEFORE_MOMENT).max(0.),
                (last + AFTER_MOMENT).min(details.seconds),
            )
        })
        .collect();
    parts.sort_by(|(a, _), (b, _)| a.total_cmp(b));
    let mut clips: Vec<(f64, f64)> = Vec::new();
    for (from, to) in parts {
        match clips.last_mut() {
            Some((_, end)) if from <= *end => *end = end.max(to),
            _ => clips.push((from, to)),
        }
    }
    clips
}

fn whole_streak(events: &[Moment], index: usize, mut kills: usize) -> (f64, f64) {
    let mut last = events[index].seconds;
    let first = events
        .iter()
        .filter(|event| event.kind == Kind::Kill && event.seconds <= last + SAME_KILL)
        .rev()
        .take(kills)
        .last()
        .map_or(last, |event| event.seconds);
    for event in &events[index + 1..] {
        match event.streak() {
            Some(more) if more > kills => (kills, last) = (more, event.seconds),
            Some(_) => break,
            None => {}
        }
    }
    (first, last)
}

impl Home {
    pub fn pick_buttons(&self, cx: &mut Context<Self>) -> Div {
        let picked = self.settings().picks;
        let options = PICKS.into_iter().enumerate();
        let options = options.map(|(index, (pick, picture, kind, name))| {
            let chosen = picked.contains(&pick);
            let picture = div().child(symbol(picture, 15., colour(kind)));
            pictured_button(("pick", index), Some(picture), name)
                .when(chosen, |option| {
                    option.border_color(rgb(ACCENT)).bg(rgb(ACTIVE))
                })
                .on_click(cx.listener(move |home, _, _, cx| {
                    home.change_settings(
                        |settings| {
                            if chosen {
                                settings.picks.retain(|picked| *picked != pick);
                            } else {
                                settings.picks.push(pick);
                            }
                        },
                        cx,
                    );
                }))
        });
        div().flex().flex_wrap().gap(px(8.)).children(options)
    }
}
