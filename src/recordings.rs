use crate::{
    app::Home,
    library::{GIGABYTE, Saved},
    one_line::one_line,
    space::RECORDINGS,
    symbols::Symbol,
    ui::{ACCENT, ACTIVE, GAP, MUTED, button, card, frame, mono, note, scale, symbol, tip, title},
};
use gpui::{AnyElement, Context, Div, Pixels, Size, div, list, prelude::*, px, rgb};
use jiff::{Zoned, civil::Date};
use std::{collections::BTreeSet, path::PathBuf};

const ORDER: [&str; 17] = [
    "Penta kill",
    "Quadra kill",
    "Triple kill",
    "Double kill",
    "Marked",
    "First blood",
    "Top damage",
    "Top kills",
    "Top CS",
    "Top gold",
    "Top vision",
    "Comeback",
    "Lost lead",
    "Baron swing",
    "Died while ahead",
    "Outnumbered",
    "Costly deaths",
];

struct Tag {
    name: &'static str,
    picture: Symbol,
    ink: u32,
    games: usize,
}

#[derive(PartialEq)]
pub enum Row {
    Day(String),
    Game(PathBuf),
}

impl Home {
    pub fn recordings_page(&mut self, window: Size<Pixels>, cx: &mut Context<Self>) -> Div {
        let page = div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(GAP))
            .p(px(GAP));
        if self.saved.is_empty() {
            let folder = self.settings().folder;
            if folder
                .ancestors()
                .last()
                .is_some_and(|drive| !drive.exists())
            {
                return page.child(empty(
                    "Your recordings can't be found",
                    "The drive they are on isn't connected.",
                ));
            }
            return page.child(empty(
                "No recordings yet",
                "Leave this running and play a game. It will show up here.",
            ));
        }
        let scale = scale(window);
        let width = f32::from(window.width) - GAP * 2.;
        self.list_rows();
        let rows = cx.processor(move |home: &mut Self, index: usize, _, cx| {
            home.row(index, width, scale, cx)
        });
        page.child(self.filters(cx))
            .child(list(self.scroll.clone(), rows).flex_1().min_h_0())
    }

    fn shown(&self) -> impl Iterator<Item = &Saved> + Clone {
        let saved = self.saved.iter();
        saved.filter(|saved| self.has_tags(saved, &self.wanted))
    }

    fn list_rows(&mut self) {
        let (mut rows, mut last) = (Vec::new(), None);
        for saved in self.shown() {
            let today = day(&saved.details.started);
            if last != Some(today) {
                rows.push(Row::Day(today.into()));
                last = Some(today);
            }
            rows.push(Row::Game(saved.video.clone()));
        }
        let same = |(a, b): &(&Row, &Row)| a == b;
        let before = self.rows.iter().zip(&rows).take_while(same).count();
        let most = self.rows.len().min(rows.len()) - before;
        let ends = self.rows.iter().rev().zip(rows.iter().rev());
        let after = ends.take(most).take_while(same).count();
        let (old, new) = (self.rows.len() - after, rows.len() - after);
        if old > before || new > before {
            self.scroll.splice(before..old, new - before);
            self.rows = rows;
        }
    }

    fn row(&self, index: usize, width: f32, scale: f32, cx: &mut Context<Self>) -> AnyElement {
        let row = match self.rows.get(index) {
            Some(Row::Day(name)) => {
                let games = self.shown();
                day_row(
                    name,
                    games.filter(|saved| day(&saved.details.started) == name),
                    scale,
                )
            }
            Some(Row::Game(video)) => {
                let saved = self.saved.iter().find(|saved| saved.video == *video);
                div().children(saved.map(|saved| self.game(index, saved, width, scale, cx)))
            }
            None => div(),
        };
        row.pb(px(8. * scale)).into_any_element()
    }

    fn has_tags(&self, saved: &Saved, wanted: &BTreeSet<&'static str>) -> bool {
        let facts = self.tags.get(&saved.video).map_or(&[][..], Vec::as_slice);
        let has = |tag: &&str| facts.iter().any(|fact| fact.tags.contains(tag));
        wanted.iter().all(has)
    }

    pub fn forget_old_filters(&mut self) {
        let known: BTreeSet<_> = self
            .known_tags(self.saved.iter())
            .iter()
            .map(|tag| tag.name)
            .collect();
        self.wanted.retain(|tag| known.contains(tag));
    }

    fn known_tags<'a>(&self, games: impl Iterator<Item = &'a Saved>) -> Vec<Tag> {
        let mut known: Vec<Tag> = Vec::new();
        for fact in games
            .filter_map(|saved| self.tags.get(&saved.video))
            .flatten()
        {
            for name in &fact.tags {
                match known.iter_mut().find(|tag| tag.name == *name) {
                    Some(tag) => tag.games += 1,
                    None => known.push(Tag {
                        name,
                        picture: fact.picture,
                        ink: fact.ink(),
                        games: 1,
                    }),
                }
            }
        }
        known.sort_by_key(|tag| ORDER.iter().position(|name| *name == tag.name));
        known
    }

    fn filters(&self, cx: &mut Context<Self>) -> Div {
        let left = self.known_tags(self.shown());
        let tags = self.known_tags(self.saved.iter()).into_iter().map(|tag| {
            let name = tag.name;
            let chosen = self.wanted.contains(name);
            let games = left
                .iter()
                .find(|tag| tag.name == name)
                .map_or(0, |tag| tag.games);
            frame(name)
                .h(px(30.))
                .px(px(10.))
                .text_size(px(12.5))
                .child(symbol(tag.picture, 14., tag.ink))
                .child(name)
                .child(mono(12.).text_color(rgb(MUTED)).child(games.to_string()))
                .when(chosen, |tag| tag.border_color(rgb(ACCENT)).bg(rgb(ACTIVE)))
                .when(games == 0, |tag| tag.opacity(0.4))
                .on_click(cx.listener(move |home, _, _, cx| {
                    if !home.wanted.remove(name) {
                        home.wanted.insert(name);
                    }
                    cx.notify();
                }))
        });
        let tags: Vec<_> = tags.collect();
        let home = cx.entity();
        let all = self.all_filters;
        let more = move |label: String, chosen: bool| {
            let home = home.clone();
            button("more-filters", label)
                .h(px(30.))
                .when(chosen, |more| {
                    more.border_color(rgb(ACCENT)).bg(rgb(ACTIVE))
                })
                .on_click(move |_, _, cx| {
                    home.update(cx, |home, cx| {
                        home.all_filters = !all;
                        cx.notify();
                    });
                })
        };
        let tags = if all {
            div()
                .flex()
                .flex_wrap()
                .gap(px(6.))
                .children(tags)
                .child(more("Less".into(), false))
                .into_any_element()
        } else {
            let names = self.known_tags(self.saved.iter());
            let chosen = names.iter().map(|tag| self.wanted.contains(tag.name));
            let chosen: Vec<bool> = chosen.collect();
            one_line(tags, 30., move |shown| {
                let hidden = &chosen[shown..];
                more(format!("+{}", hidden.len()), hidden.contains(&true))
                    .tooltip(tip("Show all"))
                    .into_any_element()
            })
            .into_any_element()
        };
        let filtered = !self.wanted.is_empty();
        let count = if filtered {
            format!(
                "{} of {}",
                self.shown().count(),
                counted(self.saved.len(), "game")
            )
        } else {
            counted(self.saved.len(), "game")
        };
        card()
            .flex_none()
            .px(px(16.))
            .py(px(10.))
            .flex()
            .items_center()
            .gap(px(20.))
            .child(title(14.).flex_none().child(count))
            .child(div().flex_1().min_w_0().child(tags))
            .when(filtered, |bar| {
                bar.child(button("clear", "Clear").h(px(30.)).on_click(cx.listener(
                    |home, _, _, cx| {
                        home.wanted.clear();
                        cx.notify();
                    },
                )))
            })
            .child(self.meter(RECORDINGS, &self.saved, cx))
    }
}

pub fn empty(name: &'static str, about: &'static str) -> Div {
    card()
        .flex_1()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .child(title(16.).child(name))
        .child(note(about))
}

pub fn file_size(bytes: u64) -> String {
    let gigabytes = bytes as f64 / GIGABYTE as f64;
    if gigabytes < 1. {
        format!("{:.0} MB", gigabytes * 1024.)
    } else {
        format!("{gigabytes:.1} GB")
    }
}

pub fn day(started: &str) -> &str {
    started.split(' ').next().unwrap_or_default()
}

pub fn day_name(day: &str) -> String {
    let Ok(date) = day.parse::<Date>() else {
        return day.into();
    };
    let today = Zoned::now().date();
    if date == today {
        "Today".into()
    } else if today.yesterday().is_ok_and(|yesterday| date == yesterday) {
        "Yesterday".into()
    } else {
        date.strftime("%A %-d %B").to_string()
    }
}

pub fn counted(count: usize, one: &str) -> String {
    match count {
        1 => format!("1 {one}"),
        _ => format!("{count} {one}s"),
    }
}

fn day_row<'a>(day: &str, games: impl Iterator<Item = &'a Saved> + Clone, scale: f32) -> Div {
    let count = |result: &str| {
        let games = games.clone();
        games.filter(|saved| saved.details.result == result).count()
    };
    let wins = |count: usize, one: &str, many: &str| match count {
        0 => None,
        1 => Some(format!("1 {one}")),
        _ => Some(format!("{count} {many}")),
    };
    let summary: Vec<String> = [
        wins(count("Win"), "win", "wins"),
        wins(count("Lose"), "loss", "losses"),
    ]
    .into_iter()
    .flatten()
    .collect();
    div()
        .flex_none()
        .px(px(6. * scale))
        .pt(px(6. * scale))
        .flex()
        .items_baseline()
        .gap(px(12. * scale))
        .child(title(15. * scale).child(day_name(day)))
        .child(note(summary.join(", ")).text_size(px(12.5 * scale)))
}
