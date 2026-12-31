use super::Report;
use crate::{
    loadout::{filled_first, slot},
    pictures::{EMBLEMS, Emblems},
    stats::{Line, Played, RIFT},
    symbols::{LEFT, RIGHT, SWORDS},
    ui::{
        BAD, GOOD, LINE, LINE_STRONG, MUTED, SURFACE, TEXT, TEXT_2, mono, note, score, symbol,
        thousands, tip, title,
    },
};
use gpui::{
    AnyElement, Background, Div, Hsla, Image, Stateful, div, img, linear_color_stop,
    linear_gradient, prelude::*, px, relative, rgb,
};
use std::sync::Arc;

const TEAMS: [&str; 2] = ["Your team", "Enemy team"];
const EVERYWHERE: usize = 2;
const FACE: f32 = 32.;
const ITEM: f32 = 23.;
const LARGE_ITEM: f32 = 27.;
const ITEM_GAP: f32 = 2.;
const NAMED: f32 = 760.;
const NAME: f32 = 130.;
const SCORE: f32 = 104.;
const CS: f32 = 32.;
const GOLD: f32 = 46.;
const LEAD: f32 = 62.;
const APART: f32 = 12.;
const TIGHT: f32 = 600.;
const TIGHT_ITEM: f32 = 21.;
const TIGHT_APART: f32 = 7.;
const SIDE: f32 = 14.;

struct Layout {
    named: bool,
    tight: bool,
    lanes: bool,
    scale: f32,
}

impl Layout {
    fn item(&self) -> f32 {
        match (self.named, self.tight) {
            (true, _) => LARGE_ITEM,
            (_, true) => TIGHT_ITEM,
            _ => ITEM,
        }
    }

    fn apart(&self) -> gpui::Pixels {
        self.px(if self.tight { TIGHT_APART } else { APART })
    }

    fn px(&self, size: f32) -> gpui::Pixels {
        px(size * self.scale)
    }
}

fn ink(mine: bool) -> u32 {
    if mine { GOOD } else { BAD }
}

fn wash(mine: bool, strength: f32) -> Background {
    let plain: Hsla = rgb(SURFACE).into();
    linear_gradient(
        if mine { 90. } else { 270. },
        linear_color_stop(
            plain.blend(Hsla::from(rgb(ink(mine))).opacity(strength)),
            0.,
        ),
        linear_color_stop(plain, 1.),
    )
}

fn from_middle(mine: bool, mut parts: Vec<AnyElement>) -> Vec<AnyElement> {
    if mine {
        parts.reverse();
    }
    parts
}

impl Report {
    pub fn versus(&self, played: &Played, emblems: &Emblems, width: f32, scale: f32) -> Div {
        let layout = Layout {
            named: width / scale / 2. >= NAMED,
            tight: width / scale / 2. < TIGHT,
            lanes: played.duel.is_some(),
            scale,
        };
        let [ours, theirs] = [true, false].map(|mine| {
            let players = played.players.iter().enumerate();
            let mut team: Vec<usize> = players
                .filter(|(_, player)| player.mine == mine)
                .map(|(index, _)| index)
                .collect();
            if !layout.lanes {
                team.sort_by_key(|index| std::cmp::Reverse(played.players[*index].damage));
            }
            team
        });
        let rows = (0..ours.len().max(theirs.len())).map(|place| {
            let pair = [ours.get(place).copied(), theirs.get(place).copied()];
            self.pair(played, pair, &layout)
        });
        div()
            .flex()
            .flex_col()
            .child(banner(played, emblems, &layout))
            .child(heads(&layout))
            .children(rows)
    }

    fn pair(&self, played: &Played, pair: [Option<usize>; 2], layout: &Layout) -> Div {
        let [ours, theirs] = pair;
        let gold =
            |index: Option<usize>| index.map_or(0., |index| f64::from(played.players[index].gold));
        let lead = gold(ours) - gold(theirs);
        div()
            .flex()
            .items_center()
            .border_t_1()
            .border_color(rgb(LINE))
            .child(self.player(played, ours, true, layout))
            .child(middle(layout).when(layout.lanes, |middle| {
                let ahead = lead > 0.;
                let side = if ahead { LEFT } else { RIGHT };
                let arrow = symbol(side, 11. * layout.scale, ink(ahead));
                let number = mono(12. * layout.scale)
                    .text_color(rgb(ink(ahead)))
                    .child(thousands(lead.abs()));
                if ahead {
                    middle.child(arrow).child(number)
                } else {
                    middle.child(number).child(arrow)
                }
            }))
            .child(self.player(played, theirs, false, layout))
    }

    fn player(&self, played: &Played, index: Option<usize>, mine: bool, layout: &Layout) -> Div {
        let Some(index) = index else {
            return div().flex_1();
        };
        let players = &played.players;
        let player = &players[index];
        let most = |number: fn(&Line) -> u32| players.iter().map(number).max().unwrap_or(0);
        let number = |text: String, width: f32, best: bool| {
            mono(13. * layout.scale)
                .flex_none()
                .w(layout.px(width))
                .flex()
                .justify_center()
                .text_color(rgb(if best { TEXT } else { MUTED }))
                .child(text)
                .into_any_element()
        };
        let about = self.about(index, player);
        let mut parts = vec![
            self.face_of(index, FACE * layout.scale)
                .border_color(rgb(ink(mine)))
                .id(("versus-player", index))
                .tooltip(tip(about.clone()))
                .into_any_element(),
        ];
        if layout.named {
            parts.push(
                div()
                    .id(("versus-name", index))
                    .tooltip(tip(about))
                    .flex_none()
                    .w(layout.px(NAME))
                    .truncate()
                    .when(mine, |name| name.text_right())
                    .text_size(layout.px(13.))
                    .text_color(rgb(if player.me { TEXT } else { TEXT_2 }))
                    .child(player.name.clone())
                    .into_any_element(),
            );
        }
        parts.push(damage(player, most(|line| line.damage), mine, layout).into_any_element());
        parts.push(number(
            thousands(player.gold.into()),
            GOLD,
            player.gold == most(|line| line.gold),
        ));
        parts.push(number(
            player.minions.to_string(),
            CS,
            player.minions == most(|line| line.minions),
        ));
        parts.push(
            div()
                .flex_none()
                .w(layout.px(SCORE))
                .flex()
                .justify_center()
                .child(score(
                    player.kills,
                    player.deaths,
                    player.assists,
                    13. * layout.scale,
                ))
                .into_any_element(),
        );
        parts.push(self.bag(index, player, mine, layout).into_any_element());
        div()
            .flex_1()
            .min_w_0()
            .h(layout.px(42.))
            .px(layout.px(SIDE))
            .flex()
            .items_center()
            .gap(layout.apart())
            .bg(wash(mine, if player.me { 0.34 } else { 0.1 }))
            .children(from_middle(mine, parts))
    }

    fn bag(&self, index: usize, player: &Line, mine: bool, layout: &Layout) -> Div {
        let art = player.items.map(|item| self.art.get(&item));
        let [bag @ .., trinket] = &art;
        let slots = filled_first(bag).chain([trinket]).enumerate();
        let slots = slots.map(|(place, item)| {
            let id = ("versus-item", index * art.len() + place);
            let last = place + 1 == art.len();
            slot(id, *item, layout.item() * layout.scale, last).into_any_element()
        });
        div()
            .flex_none()
            .flex()
            .gap(px(ITEM_GAP))
            .children(from_middle(mine, slots.collect()))
    }
}

fn damage(player: &Line, most: u32, mine: bool, layout: &Layout) -> Div {
    let share = player.damage as f32 / most.max(1) as f32;
    let best = player.damage == most;
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .when(mine, |column| column.items_end())
        .child(
            mono(12. * layout.scale)
                .whitespace_nowrap()
                .text_color(rgb(if best { TEXT } else { MUTED }))
                .child(thousands(player.damage.into())),
        )
        .child(
            div()
                .w_full()
                .h(layout.px(4.))
                .flex()
                .when(mine, |bar| bar.justify_end())
                .rounded(px(2.))
                .bg(rgb(LINE_STRONG))
                .child(
                    div()
                        .h_full()
                        .rounded(px(2.))
                        .w(relative(share))
                        .bg(rgb(ink(mine))),
                ),
        )
}

fn middle(layout: &Layout) -> Div {
    div()
        .flex_none()
        .w(if layout.lanes {
            layout.px(LEAD)
        } else {
            px(1.)
        })
        .flex()
        .items_center()
        .justify_center()
        .gap(layout.px(3.))
}

fn heads(layout: &Layout) -> Div {
    let head = |label: &'static str| {
        note(label)
            .text_size(layout.px(11.))
            .flex_none()
            .flex()
            .justify_center()
    };
    let half = |mine: bool| {
        let bag = (layout.item() * layout.scale + ITEM_GAP) * 7. - ITEM_GAP;
        let mut parts = vec![head("").w(layout.px(FACE)).into_any_element()];
        if layout.named {
            parts.push(head("").w(layout.px(NAME)).into_any_element());
        }
        let damage = note("Damage").text_size(layout.px(11.)).flex_1();
        parts.extend([
            damage
                .when(mine, |damage| damage.text_right())
                .into_any_element(),
            head("Gold").w(layout.px(GOLD)).into_any_element(),
            head("CS").w(layout.px(CS)).into_any_element(),
            head("K / D / A").w(layout.px(SCORE)).into_any_element(),
            head("Items").w(px(bag)).into_any_element(),
        ]);
        div()
            .flex_1()
            .min_w_0()
            .px(layout.px(SIDE))
            .flex()
            .gap(layout.apart())
            .children(from_middle(mine, parts))
    };
    div()
        .py(layout.px(5.))
        .flex()
        .items_center()
        .border_t_1()
        .border_color(rgb(LINE))
        .child(half(true))
        .child(middle(layout).when(layout.lanes, |middle| middle.child(head("Gold lead"))))
        .child(half(false))
}

fn emblem(
    name: &'static str,
    picture: Option<Arc<Image>>,
    count: String,
    layout: &Layout,
) -> Stateful<Div> {
    div()
        .id(name)
        .flex_none()
        .flex()
        .items_center()
        .gap(layout.px(5.))
        .tooltip(tip(name))
        .map(|emblem| match picture {
            Some(picture) => emblem.child(img(picture).size(layout.px(20.))),
            None => emblem.child(note(name).text_size(layout.px(12.))),
        })
        .child(mono(15. * layout.scale).child(count))
}

fn banner(played: &Played, emblems: &Emblems, layout: &Layout) -> Div {
    let gold = played.teams.each_ref().map(|team| team.gold);
    let shown = if played.map == RIFT {
        EMBLEMS.len()
    } else {
        EVERYWHERE
    };
    let half = |mine: bool| {
        let side = usize::from(!mine);
        let team = &played.teams[side];
        let ahead = gold[side] >= gold[1 - side];
        let mut parts = vec![
            title(26. * layout.scale)
                .flex_none()
                .w(layout.px(44.))
                .flex()
                .justify_center()
                .child(team.kills.to_string())
                .into_any_element(),
            emblem(
                "Gold",
                emblems.gold[side].clone(),
                thousands(team.gold.into()),
                layout,
            )
            .text_color(rgb(if ahead { TEXT } else { MUTED }))
            .into_any_element(),
        ];
        let taken = EMBLEMS
            .iter()
            .zip(&emblems.taken)
            .zip(team.taken)
            .take(shown);
        parts.extend(taken.map(|(((_, name), pictures), count)| {
            emblem(name, pictures[side].clone(), count.to_string(), layout)
                .when(count == 0, |taken| taken.opacity(0.4))
                .into_any_element()
        }));
        parts.push(div().flex_1().into_any_element());
        parts.push(
            title(14. * layout.scale)
                .flex_none()
                .text_color(rgb(ink(mine)))
                .child(TEAMS[side])
                .into_any_element(),
        );
        div()
            .flex_1()
            .min_w_0()
            .h(layout.px(50.))
            .px(layout.px(SIDE))
            .flex()
            .items_center()
            .gap(layout.px(16.))
            .bg(wash(mine, 0.3))
            .children(from_middle(mine, parts))
    };
    div()
        .flex()
        .items_center()
        .child(half(true))
        .child(symbol(SWORDS, 18. * layout.scale, MUTED))
        .child(half(false))
}
