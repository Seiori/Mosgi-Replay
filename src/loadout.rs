use crate::{
    pictures::Drawn,
    stats::Shown,
    ui::{ICON, ICON_LINE, TEXT, mono, ratio, thousands, tile, tip},
};
use gpui::{Div, ElementId, Image, Stateful, div, img, prelude::*, px, relative, rgb};
use std::sync::Arc;

pub const GAP: f32 = 3.;

pub fn portrait(
    champion: &str,
    picture: Option<Arc<Image>>,
    shown: Option<&Shown>,
    size: f32,
) -> Div {
    let level = shown.map(|shown| {
        mono(size * 0.25)
            .line_height(relative(1.3))
            .absolute()
            .bottom(px(-4.))
            .right(px(-4.))
            .px(px(size * 0.07))
            .rounded(px(5.))
            .border_1()
            .border_color(rgb(ICON_LINE))
            .bg(gpui::black())
            .text_color(rgb(TEXT))
            .child(shown.played.level.to_string())
    });
    div()
        .flex_none()
        .relative()
        .child(tile(champion, picture, size))
        .children(level)
}

pub fn spells_and_runes(shown: &Shown, height: f32) -> Div {
    let size = (height - GAP) / 2.;
    let pair = |name: &'static str, pair: &[Option<Drawn>; 2], round: bool| {
        let slots = pair.iter().enumerate();
        div()
            .flex()
            .flex_col()
            .gap(px(GAP))
            .children(slots.map(|(index, art)| slot((name, index), art.as_ref(), size, round)))
            .into_any_element()
    };
    let runes = shown.runes.iter().any(Option::is_some);
    div()
        .flex_none()
        .flex()
        .gap(px(GAP))
        .child(pair("spell", &shown.spells, false))
        .children(runes.then(|| pair("rune", &shown.runes, true)))
}

pub fn filled_first<T>(bag: &[Option<T>]) -> impl Iterator<Item = &Option<T>> {
    let filled = bag.iter().filter(|item| item.is_some());
    filled.chain(bag.iter().filter(|item| item.is_none()))
}

pub fn about_score(kills: usize, deaths: usize, assists: usize, shown: Option<&Shown>) -> String {
    let ratio = ratio(kills, deaths, assists);
    match shown.and_then(|shown| shown.played.kill_share) {
        Some(share) => format!("{ratio}, in {:.0}% of kills", share * 100.),
        None => ratio,
    }
}

pub fn items(shown: &Shown, size: f32) -> Div {
    let extra = shown.role_item.as_ref();
    div()
        .flex_none()
        .flex()
        .gap(px(GAP))
        .children(
            filled_first(&shown.items)
                .enumerate()
                .map(|(index, item)| slot(("item", index), item.as_ref(), size, false)),
        )
        .child(slot("trinket", shown.trinket.as_ref(), size, true))
        .children(extra.map(|item| slot("role-item", Some(item), size, false)))
}

pub fn farm(shown: &Shown) -> [String; 2] {
    let played = &shown.played;
    [
        format!("{} CS", played.minions),
        format!("{:.1} a minute", played.minions_a_minute),
    ]
}

pub fn damage(shown: &Shown) -> [String; 2] {
    let played = &shown.played;
    [
        format!("{} damage", thousands(played.damage.into())),
        played
            .damage_share
            .map(|share| format!("{:.0}% of your team's", share * 100.))
            .unwrap_or_default(),
    ]
}

pub fn slot(
    id: impl Into<ElementId>,
    art: Option<&Drawn>,
    size: f32,
    round: bool,
) -> Stateful<Div> {
    let corner = px(if round { size / 2. } else { size * 0.2 });
    div()
        .id(id)
        .flex_none()
        .size(px(size))
        .rounded(corner)
        .bg(rgb(ICON))
        .border_1()
        .border_color(rgb(ICON_LINE))
        .when(art.is_none(), |slot| slot.opacity(0.5))
        .when_some(art, |slot, art| {
            slot.tooltip(tip(art.name.clone()))
                .child(img(art.picture.clone()).size_full().rounded(corner))
        })
}
