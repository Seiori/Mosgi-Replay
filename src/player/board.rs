use super::{ACTIVE, Player};
use crate::{
    header::ROOMY,
    loadout::slot,
    stats::Line,
    ui::{BAD, GOOD, ICON, LINE_STRONG, MUTED, mono, note, score, thousands, tile, tip, title},
};
use gpui::{Div, Stateful, div, prelude::*, px, relative, rgb};

const FACE: f32 = 30.;
const ITEM: f32 = 22.;

impl Player {
    pub fn has_board(&self) -> bool {
        self.players().len() > 1
    }

    pub fn players(&self) -> &[Line] {
        self.shown
            .as_ref()
            .map_or(&[], |shown| shown.played.players.as_slice())
    }

    pub fn board(&self, width: f32) -> Stateful<Div> {
        let players = self.players();
        let most = players.iter().map(|player| player.damage).max();
        let team = |name: &'static str, mine: bool| {
            let rows = players
                .iter()
                .enumerate()
                .filter(|(_, player)| player.mine == mine)
                .map(|(index, player)| self.line(index, player, most.unwrap_or(1), width));
            div()
                .flex_none()
                .pb(px(10.))
                .child(
                    div()
                        .px(px(14.))
                        .py(px(6.))
                        .flex()
                        .justify_between()
                        .child(title(13.).child(name))
                        .when(mine, |row| row.child(note("Score, CS, damage"))),
                )
                .children(rows)
        };
        div()
            .id("board")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .child(team("Your team", true))
            .child(team("Enemy team", false))
    }

    fn line(&self, index: usize, player: &Line, most: u32, width: f32) -> Div {
        let roomy = width >= ROOMY;
        let champion = self.art.get(&player.champion);
        let share = player.damage as f32 / most.max(1) as f32;
        let picture = tile("?", champion.map(|art| art.picture.clone()), FACE)
            .id(("player", index))
            .tooltip(tip(match champion {
                Some(art) => format!("{}\n{}", art.name, player.name),
                None => player.name.clone(),
            }));
        let slots = player.items.iter().enumerate();
        let items = div()
            .flex_none()
            .flex()
            .gap(px(2.))
            .children(slots.map(|(place, item)| {
                let trinket = place + 1 == player.items.len();
                let id = ("board-item", index * player.items.len() + place);
                slot(id, self.art.get(item), ITEM, trinket)
            }));
        let facts = div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(10.))
            .child(div().flex_none().w(px(104.)).child(score(
                player.kills,
                player.deaths,
                player.assists,
                12.,
            )))
            .child(
                mono(12.)
                    .flex_none()
                    .w(px(30.))
                    .text_color(rgb(MUTED))
                    .child(player.minions.to_string()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(mono(12.).child(thousands(player.damage.into())))
                    .child(
                        div().h(px(4.)).rounded(px(2.)).bg(rgb(LINE_STRONG)).child(
                            div()
                                .h_full()
                                .rounded(px(2.))
                                .w(relative(share))
                                .bg(rgb(if player.mine { GOOD } else { BAD })),
                        ),
                    ),
            );
        div()
            .flex_none()
            .px(px(14.))
            .py(px(6.))
            .flex()
            .items_center()
            .gap(px(10.))
            .when(player.me, |line| line.bg(rgb(ACTIVE)))
            .when(!player.me, |line| line.hover(|style| style.bg(rgb(ICON))))
            .child(picture)
            .map(|line| {
                if roomy {
                    line.child(facts).child(items)
                } else {
                    line.child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(5.))
                            .child(facts)
                            .child(items),
                    )
                }
            })
    }
}
