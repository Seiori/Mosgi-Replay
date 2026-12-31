use crate::{
    library::Details,
    live::Kind,
    loadout::{GAP, about_score, damage, farm, items, portrait, spells_and_runes},
    stats::Shown,
    ui::{SURFACE, TEXT_2, game_mode, mono, result, score, tinted, tip},
};
use gpui::{Div, Image, div, prelude::*, px, relative, rgb};
use std::sync::Arc;

pub const ROOMY: f32 = 460.;

const ONE_ROW: f32 = 680.;
const HEIGHT: f32 = 58.;
const TOP_LINE: f32 = 26.;
const LARGEST_ITEM: f32 = 36.;
const ITEMS: f32 = 8.;
const SIDES: f32 = 14.;
const BETWEEN: f32 = 10.;
const SCORE_AND_FACTS: f32 = 262.;

pub fn header(
    details: &Details,
    shown: Option<&Shown>,
    face: Option<Arc<Image>>,
    width: f32,
    scale: f32,
) -> Div {
    let roomy = width >= ROOMY * scale;
    let (kills, deaths, assists) = (
        details.count(Kind::Kill),
        details.count(Kind::Death),
        details.count(Kind::Assist),
    );
    let about_game = [
        details.champion.as_str(),
        result(&details.result).0,
        game_mode(&details.mode),
        &details.started,
    ]
    .join("\n");
    let height = HEIGHT * scale;
    let one_row = width >= ONE_ROW * scale;
    let runes = shown.is_some_and(|shown| shown.runes.iter().any(Option::is_some));
    let spells = if runes { height + GAP } else { height / 2. };
    let before = height + spells + BETWEEN * 2. * scale;
    let room = width - SIDES * 2. - before - if one_row { SCORE_AND_FACTS * scale } else { 0. };
    let largest = if one_row {
        LARGEST_ITEM * scale
    } else {
        height - (TOP_LINE + 4.) * scale
    };
    let item = ((room + GAP) / ITEMS - GAP).min(largest).floor();
    let bag = shown.map(|shown| items(shown, item));
    let size = match (one_row, roomy) {
        (true, _) => 20.,
        (_, true) => 18.,
        _ => 14.,
    };
    let kills = div()
        .id("about-kills")
        .flex_none()
        .child(score(kills, deaths, assists, size * scale))
        .tooltip(tip(about_score(kills, deaths, assists, shown)));
    let facts = shown.map(|shown| {
        let facts = [("farm", farm(shown)), ("damage", damage(shown))];
        div()
            .flex_none()
            .flex()
            .map(|facts| {
                if roomy && !one_row {
                    facts.gap(px(12. * scale))
                } else {
                    facts.flex_col().items_end()
                }
            })
            .children(facts.map(|(id, [value, about])| {
                mono(scale * if roomy { 13. } else { 11. })
                    .line_height(relative(1.2))
                    .text_color(rgb(TEXT_2))
                    .id(id)
                    .tooltip(tip(about))
                    .child(value)
            }))
    });
    let told = if one_row {
        div()
            .items_center()
            .justify_between()
            .child(kills)
            .children(bag)
            .children(facts)
    } else {
        div()
            .flex_col()
            .map(|told| {
                if bag.is_some() {
                    told.justify_between()
                } else {
                    told.justify_center()
                }
            })
            .child(
                div()
                    .h(px(TOP_LINE * scale))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(kills)
                    .children(facts),
            )
            .children(bag)
    };
    div()
        .flex_none()
        .px(px(SIDES))
        .py(px(12.))
        .flex()
        .items_center()
        .gap(px(BETWEEN * scale))
        .rounded_t(px(13.))
        .bg(tinted(&details.result, SURFACE))
        .child(
            portrait(&details.champion, face, shown, height)
                .id("about-game")
                .tooltip(tip(about_game)),
        )
        .children(shown.map(|shown| spells_and_runes(shown, height)))
        .child(told.flex_1().min_w_0().h(px(height)).flex())
}
