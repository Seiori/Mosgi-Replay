use super::{Report, facts::has_vision};
use crate::{
    loadout::{filled_first, slot},
    stats::{Line, Played},
    ui::{
        ACTIVE, BAD, GOOD, LINE, LINE_STRONG, MUTED, TEXT, card, mono, note, score, thousands, tip,
        title,
    },
};
use gpui::{Div, div, prelude::*, px, relative, rgb};

const FACE: f32 = 32.;
const ITEM: f32 = 23.;
const LINE_HEIGHT: f32 = 46.;
const SPACE: f32 = 9.;
const SCORE: f32 = 112.;
const CS: f32 = 30.;
const GOLD: f32 = 44.;
const VISION: f32 = 36.;

impl Report {
    pub fn everyone(&self, played: &Played, scale: f32) -> Div {
        let vision = has_vision(&played.players);
        card()
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(self.team(played, true, vision, scale))
            .child(self.team(played, false, vision, scale))
    }

    fn team(&self, played: &Played, mine: bool, vision: bool, scale: f32) -> Div {
        let players = &played.players;
        let head = |label: &'static str, width: f32| {
            note(label)
                .text_size(px(11.5 * scale))
                .flex_none()
                .w(px(width * scale))
        };
        let rows = players
            .iter()
            .enumerate()
            .filter(|(_, player)| player.mine == mine)
            .map(|(index, player)| self.full_line(index, player, players, vision, scale));
        div()
            .flex_1()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_none()
                    .px(px(14. * scale))
                    .pt(px(12. * scale))
                    .pb(px(6. * scale))
                    .flex()
                    .items_end()
                    .gap(px(SPACE * scale))
                    .child(
                        title(14. * scale)
                            .flex_none()
                            .w(px(FACE * scale))
                            .whitespace_nowrap()
                            .child(if mine { "Your team" } else { "Enemy team" }),
                    )
                    .child(head("", SCORE))
                    .child(head("CS", CS))
                    .child(head("Gold", GOLD))
                    .when(vision, |row| row.child(head("Vision", VISION)))
                    .child(head("Damage", 0.).flex_1()),
            )
            .children(rows)
    }

    fn full_line(
        &self,
        index: usize,
        player: &Line,
        players: &[Line],
        vision: bool,
        scale: f32,
    ) -> Div {
        let most = |number: fn(&Line) -> u32| players.iter().map(number).max().unwrap_or(0);
        let number = |text: String, width: f32, best: bool| {
            mono(13. * scale)
                .flex_none()
                .w(px(width * scale))
                .text_color(rgb(if best { TEXT } else { MUTED }))
                .child(text)
        };
        let damage = most(|line| line.damage);
        let share = player.damage as f32 / damage.max(1) as f32;
        let art = player.items.map(|item| self.art.get(&item));
        let [bag @ .., trinket] = &art;
        let slots = filled_first(bag).chain([trinket]).enumerate();
        let items = slots.map(|(place, item)| {
            let id = ("page-item", index * art.len() + place);
            slot(id, *item, ITEM * scale, place + 1 == art.len())
        });
        let about = self.about(index, player);
        div()
            .flex_1()
            .min_h(px(LINE_HEIGHT * scale))
            .px(px(14. * scale))
            .flex()
            .items_center()
            .gap(px(SPACE * scale))
            .border_t_1()
            .border_color(rgb(LINE))
            .when(player.me, |line| line.bg(rgb(ACTIVE)))
            .child(
                self.face_of(index, FACE * scale)
                    .id(("page-player", index))
                    .tooltip(tip(about)),
            )
            .child(div().flex_none().w(px(SCORE * scale)).child(score(
                player.kills,
                player.deaths,
                player.assists,
                13. * scale,
            )))
            .child(number(
                player.minions.to_string(),
                CS,
                player.minions == most(|line| line.minions),
            ))
            .child(number(
                thousands(player.gold.into()),
                GOLD,
                player.gold == most(|line| line.gold),
            ))
            .when(vision, |row| {
                row.child(number(
                    player.vision.to_string(),
                    VISION,
                    player.vision == most(|line| line.vision),
                ))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        mono(12. * scale)
                            .text_color(rgb(if player.damage == damage { TEXT } else { MUTED }))
                            .child(thousands(player.damage.into())),
                    )
                    .child(
                        div()
                            .h(px(4. * scale))
                            .rounded(px(2.))
                            .bg(rgb(LINE_STRONG))
                            .child(
                                div()
                                    .h_full()
                                    .rounded(px(2.))
                                    .w(relative(share))
                                    .bg(rgb(if player.mine { GOOD } else { BAD })),
                            ),
                    ),
            )
            .child(div().flex_none().flex().gap(px(2.)).children(items))
    }
}
