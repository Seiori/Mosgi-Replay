use super::{
    ACTIVE, LEAD_IN, Player,
    fights::{Fight, fights, keep_important, multikills, pictured},
    reel::Reel,
};
use crate::{
    header::ROOMY,
    highlights::BEFORE_MOMENT,
    library::{Moment, is_champion},
    live::Kind,
    symbols::{FLAG, HELP, PLAY, SKULL, STAR, STOP, SWORDS, Symbol, TOWER},
    ui::{
        ACCENT, BAD, GOOD, ICON, LINE, LINE_STRONG, MUTED, SURFACE_3, TEXT, TEXT_2, about_me,
        clock, colour, labelled_button, main_button, mono, note, symbol, tile, tip,
    },
};
use gpui::{Context, Div, Stateful, div, prelude::*, px, rgb};

const FACE: f32 = 28.;
const FACES: usize = 7;
const FEWER_FACES: usize = 3;

#[derive(Clone, Copy, PartialEq)]
pub enum Show {
    Everyone,
    Kills,
    Deaths,
    Assists,
    Multikills,
    Objectives,
    Marks,
}

const FILTERS: [(Show, Symbol, Kind, &str); 6] = [
    (Show::Kills, SWORDS, Kind::Kill, "Your kills"),
    (Show::Deaths, SKULL, Kind::Death, "Your deaths"),
    (Show::Assists, HELP, Kind::Assist, "Your assists"),
    (
        Show::Multikills,
        STAR,
        Kind::Multikill,
        "Double kills and better",
    ),
    (
        Show::Objectives,
        TOWER,
        Kind::Structure,
        "Turrets, dragons and other objectives",
    ),
    (Show::Marks, FLAG, Kind::Mark, "Moments you marked"),
];

impl Show {
    fn includes(self, kind: Kind) -> bool {
        match self {
            Show::Everyone => true,
            Show::Kills => kind == Kind::Kill,
            Show::Deaths => kind == Kind::Death,
            Show::Assists => kind == Kind::Assist,
            Show::Multikills => kind == Kind::Multikill,
            Show::Objectives => matches!(kind, Kind::Objective | Kind::Structure),
            Show::Marks => kind == Kind::Mark,
        }
    }
}

impl Player {
    pub fn shown_fights(&self) -> Vec<Fight<'_>> {
        self.fights_of(self.show, self.champion.as_deref())
    }

    fn fights_of(&self, show: Show, champion: Option<&str>) -> Vec<Fight<'_>> {
        let events = &self.saved.details.events;
        let wanted = |fight: &Fight| {
            champion.is_none_or(|name| fight.iter().any(|event| self.involves(event, name)))
        };
        if show == Show::Multikills {
            let mut fights = multikills(events);
            fights.retain(wanted);
            return fights;
        }
        fights(events.iter().filter(|event| {
            show.includes(event.kind) && champion.is_none_or(|name| self.involves(event, name))
        }))
    }

    fn count_of(&self, show: Show) -> usize {
        let fights = self.fights_of(show, self.champion.as_deref());
        match show {
            Show::Multikills => fights.len(),
            _ => fights.iter().map(Vec::len).sum(),
        }
    }

    fn watch_button(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        if let Some(place) = self.reel_place() {
            return Some(
                labelled_button("stop", STOP, format!("Stop, {place}"))
                    .on_click(cx.listener(|player, _, _, cx| player.stop_reel(cx))),
            );
        }
        let reel = self.shown_reel()?;
        let name = match self.show {
            Show::Everyone => "fights",
            Show::Kills => "kills",
            Show::Deaths => "deaths",
            Show::Assists => "assists",
            Show::Multikills => "multikills",
            Show::Objectives => "objectives",
            Show::Marks => "marked moments",
        };
        (reel.count() > 1).then(|| {
            let whose = if self.is_unfiltered() { "your " } else { "" };
            let label = format!("Watch {whose}{} {name}, {}", reel.count(), reel.length());
            main_button("watch", Some(PLAY), label)
                .tooltip(tip("Plays them back to back and skips the rest"))
                .on_click(cx.listener(|player, _, _, cx| {
                    let reel = player.shown_reel();
                    player.start_reel(reel, cx);
                }))
        })
    }

    pub fn shown_reel(&self) -> Option<Reel> {
        let fights = if self.is_unfiltered() {
            self.fights_of(Show::Everyone, Some(self.me()))
        } else {
            self.shown_fights()
        };
        if matches!(self.show, Show::Everyone | Show::Multikills) {
            let ends = |fight: &Fight| (fight[0].seconds, fight[fight.len() - 1].seconds);
            return self.reel_of(fights.iter().map(ends));
        }
        let events = fights.iter().flatten();
        self.reel_of(events.map(|event| (event.seconds, event.seconds)))
    }

    fn is_unfiltered(&self) -> bool {
        self.show == Show::Everyone && self.champion.is_none()
    }

    fn involves(&self, event: &Moment, champion: &str) -> bool {
        if champion == self.me() {
            return about_me(event.kind);
        }
        event
            .sides(self.me())
            .is_some_and(|(killer, victim)| killer == champion || victim == champion)
    }

    fn others(&self) -> Vec<&str> {
        let me = self.saved.details.champion.as_str();
        let mut others: Vec<(&str, usize)> = Vec::new();
        for event in &self.saved.details.events {
            let Some((killer, victim)) = event.sides(me) else {
                continue;
            };
            for name in [killer, victim] {
                if name == me || !is_champion(name) {
                    continue;
                }
                let mine = usize::from(about_me(event.kind));
                match others.iter_mut().find(|(other, _)| *other == name) {
                    Some((_, count)) => *count += mine,
                    None => others.push((name, mine)),
                }
            }
        }
        others.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
        others.into_iter().map(|(name, _)| name).collect()
    }

    pub fn filters(&self, cx: &mut Context<Self>) -> Div {
        let details = &self.saved.details;
        let kinds = FILTERS
            .into_iter()
            .enumerate()
            .filter(|(_, (show, ..))| *show != Show::Marks || details.count(Kind::Mark) > 0)
            .map(|(index, (show, picture, kind, name))| {
                let chosen = self.show == show;
                let count = self.count_of(show);
                div()
                    .id(("filter", index))
                    .flex_1()
                    .h(px(30.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(5.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(rgb(if chosen { ACCENT } else { LINE_STRONG }))
                    .when(chosen, |chip| chip.bg(rgb(ACTIVE)))
                    .when(count == 0 && !chosen, |chip| chip.opacity(0.4))
                    .cursor_pointer()
                    .hover(|style| style.border_color(rgb(ACCENT)))
                    .tooltip(tip(name))
                    .child(symbol(picture, 14., colour(kind)))
                    .child(mono(12.).child(count.to_string()))
                    .on_click(cx.listener(move |player, _, _, cx| {
                        player.show = if chosen { Show::Everyone } else { show };
                        cx.notify();
                    }))
            });
        let enemies = details.enemy_team();
        let mine = details.events.iter().any(|event| about_me(event.kind));
        let (theirs, ours): (Vec<_>, Vec<_>) = mine
            .then_some(self.me())
            .into_iter()
            .chain(self.others())
            .partition(|name| enemies.contains(name));
        let team = |names: Vec<&str>, side: &'static str, edge: u32| {
            div().flex().flex_wrap().gap(px(1.)).children(
                names
                    .into_iter()
                    .enumerate()
                    .map(|(index, name)| self.champion_button((side, index), name, edge, cx))
                    .collect::<Vec<_>>(),
            )
        };
        let teams = div()
            .flex()
            .justify_between()
            .gap(px(12.))
            .child(team(ours, "ally", GOOD))
            .child(team(theirs, "enemy", BAD));
        div()
            .flex_none()
            .px(px(12.))
            .py(px(12.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(div().flex().gap(px(5.)).children(kinds))
            .child(teams)
            .children(self.watch_button(cx))
    }

    fn champion_button(
        &self,
        id: (&'static str, usize),
        name: &str,
        edge: u32,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let chosen = self.champion.as_deref() == Some(name);
        let pick = (!chosen).then(|| name.to_owned());
        div()
            .id(id)
            .rounded(px(8.))
            .border_2()
            .border_color(if chosen {
                rgb(TEXT).into()
            } else {
                gpui::transparent_black()
            })
            .when(self.champion.is_some() && !chosen, |face| face.opacity(0.4))
            .cursor_pointer()
            .hover(|style| style.opacity(1.).border_color(rgb(TEXT)))
            .tooltip(tip(if name == self.me() {
                "Only your events".into()
            } else {
                format!("Only events with {name}")
            }))
            .child(tile(name, self.faces.get(name).cloned(), 25.).border_color(rgb(edge)))
            .on_click(cx.listener(move |player, _, _, cx| {
                player.champion = pick.clone();
                cx.notify();
            }))
    }

    pub fn current_fight(&self) -> Option<(f64, f64)> {
        let lead_in = if self.reel.is_some() {
            BEFORE_MOMENT
        } else {
            LEAD_IN
        };
        let here = self.position() + lead_in + 0.2;
        self.shown_fights()
            .iter()
            .map(|fight| (fight[0].seconds, fight[fight.len() - 1].seconds))
            .rfind(|(start, _)| *start <= here)
    }

    pub fn moments(&self, width: f32, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let current = self.current_fight();
        let enemies = self.saved.details.enemy_team();
        let most = if width >= ROOMY { FACES } else { FEWER_FACES };
        let rows: Vec<_> = self
            .shown_fights()
            .into_iter()
            .enumerate()
            .map(|(index, fight)| {
                let (from, to) = (fight[0].seconds, fight[fight.len() - 1].seconds);
                let playing = current.is_some_and(|(start, _)| start == from);
                let (story, mark) = self.story(&fight, &enemies);
                let mut shown = pictured(&fight);
                let hidden = keep_important(&mut shown, most).len();
                let faces = shown
                    .iter()
                    .map(|moment| self.picture(moment, &enemies, FACE));
                div()
                    .id(("moment", index))
                    .flex_none()
                    .px(px(14.))
                    .py(px(6.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .border_t_1()
                    .border_color(rgb(LINE))
                    .cursor_pointer()
                    .text_size(px(13.))
                    .text_color(rgb(if playing { TEXT } else { TEXT_2 }))
                    .when(playing, |row| row.bg(rgb(ACTIVE)))
                    .hover(|style| style.bg(rgb(SURFACE_3)))
                    .child(
                        mono(12.)
                            .flex_none()
                            .w(px(40.))
                            .text_color(rgb(MUTED))
                            .child(clock(self.time(from))),
                    )
                    .child(
                        div()
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap(px(3.))
                            .children(faces)
                            .when(hidden > 0, |faces| {
                                faces.child(note(format!("+{hidden}")).ml(px(3.)))
                            }),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(story))
                    .children(mark.map(|(picture, ink)| symbol(picture, 15., ink)))
                    .on_click(cx.listener(move |player, _, _, cx| player.open_fight(from, to, cx)))
            })
            .collect();
        let empty = rows.is_empty();
        div()
            .id("moments")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .when(empty, |list| {
                list.child(
                    div()
                        .px(px(14.))
                        .py(px(10.))
                        .border_t_1()
                        .border_color(rgb(LINE))
                        .child(note("No events like that in this one")),
                )
            })
            .children(rows)
    }
}

pub fn badge(picture: Symbol, ink: u32, size: f32) -> Div {
    div()
        .flex_none()
        .size(px(size))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(size * 0.22))
        .bg(rgb(ICON))
        .child(symbol(picture, size * 0.57, ink))
}
