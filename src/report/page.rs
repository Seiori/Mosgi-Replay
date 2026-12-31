use super::{
    Report, Watch,
    facts::{Fact, commas, facts_of},
};
use crate::{
    header::header,
    player::{View, gold, share_in},
    stats::{Duel, Played},
    symbols::PLAY,
    ui::{
        GAP, ICON, LINE, LINE_STRONG, MUTED, TEXT, TEXT_2, card, clock, mono, note, symbol, title,
    },
};
use gpui::{
    Bounds, Context, Div, MouseMoveEvent, Pixels, Stateful, canvas, div, prelude::*, px, relative,
    rgb,
};
use std::{cell::Cell, rc::Rc};

const TWO_COLUMNS: f32 = 1020.;
const THREE_COLUMNS: f32 = 1380.;
const LEFT: f32 = 390.;
const RIGHT: f32 = 600.;

type Lead = fn(&Played) -> &[(f64, f64)];

fn team_lead(played: &Played) -> &[(f64, f64)] {
    &played.gold
}

fn duel_lead(played: &Played) -> &[(f64, f64)] {
    played.duel.as_ref().map_or(&[], |duel| &duel.gold)
}

impl Report {
    pub fn page(&self, room: [f32; 2], scale: f32, cx: &mut Context<Self>) -> Stateful<Div> {
        let [across, down] = room;
        let narrow = across / scale < TWO_COLUMNS;
        let three = across / scale >= THREE_COLUMNS;
        let left = if narrow {
            across
        } else {
            (LEFT * scale).floor()
        };
        let face = self.face.clone();
        let header = card().flex_none().child(
            header(&self.details, self.shown.as_ref(), face, left - 2., scale).rounded(px(13.)),
        );
        let column = || div().flex_1().min_w_0().flex().flex_col().gap(px(GAP));
        let whole = div().id("match-page").size_full().overflow_y_scroll();
        let Some(played) = self.played() else {
            return whole.child(header);
        };
        let map_width = (LEFT * scale).floor();
        let map = self.death_map(&played, map_width, scale, cx);
        let killers = self.killers(&played, scale, cx);
        let alone = three && played.duel.is_none();
        let gold = self.team_gold(&played, alone, scale, cx);
        let facts = self.standing_out(&played, scale, cx);
        let duel = played
            .duel
            .as_ref()
            .map(|duel| self.against(&played, duel, scale, cx));
        let everyone = self.everyone(&played, scale);
        if narrow {
            return whole.child(
                column()
                    .child(header)
                    .child(facts)
                    .child(gold)
                    .child(everyone)
                    .children(duel)
                    .child(
                        div()
                            .flex()
                            .gap(px(GAP))
                            .children(map.map(|map| map.w(px(map_width))))
                            .children(killers),
                    ),
            );
        }
        let first = div()
            .flex_none()
            .w(px(left))
            .flex()
            .flex_col()
            .gap(px(GAP))
            .child(header)
            .children(map)
            .children(killers);
        let rest = if alone {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .gap(px(GAP))
                .child(column().child(facts).child(gold))
                .child(everyone.flex_none().w(px(RIGHT * scale)))
        } else if three {
            column().child(gold).child(
                div()
                    .flex_1()
                    .flex()
                    .gap(px(GAP))
                    .child(column().child(facts).children(duel))
                    .child(everyone.flex_none().w(px(RIGHT * scale))),
            )
        } else {
            column()
                .child(gold)
                .child(facts)
                .children(duel)
                .child(everyone)
        };
        whole.child(
            div()
                .min_h(px(down))
                .flex()
                .gap(px(GAP))
                .child(first)
                .child(rest),
        )
    }

    fn team_gold(
        &self,
        played: &Rc<Played>,
        tall: bool,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        self.chart_card("Team gold", played, team_lead, scale)
            .map(|card| {
                if tall {
                    card.flex_1()
                } else {
                    card.flex_none()
                }
            })
            .child(
                self.chart(0, played, team_lead, cx)
                    .min_h(px(96. * scale))
                    .when(tall, |chart| chart.flex_1()),
            )
            .child(self.minutes(played, scale))
    }

    fn against(&self, played: &Rc<Played>, duel: &Duel, scale: f32, cx: &mut Context<Self>) -> Div {
        let name = self.name_of(duel.against);
        let compared = duel.minions.iter().map(|(minute, seconds, minions)| {
            let numbers = minions.map(|minions| minions.to_string());
            (format!("CS at {minute}"), numbers, vec![*seconds], false)
        });
        let gold = duel.minions.iter().filter_map(|(minute, seconds, _)| {
            let video = self.details.video_time(*seconds);
            let lead = gold::at(&duel.gold, video)?;
            let sign = if lead < 0. { "-" } else { "+" };
            let numbers = [format!("{sign}{}", commas(lead.abs())), String::new()];
            Some((
                format!("Gold lead at {minute}"),
                numbers,
                vec![*seconds],
                false,
            ))
        });
        let mut fights: Vec<f64> = duel.kills.iter().chain(&duel.deaths).copied().collect();
        fights.sort_by(f64::total_cmp);
        let kills = [&duel.kills, &duel.deaths].map(|kills| kills.len().to_string());
        let kills = (
            "Kills on each other".to_owned(),
            kills,
            fights.clone(),
            true,
        );
        let numbers: Vec<_> = compared
            .chain(gold)
            .chain((!fights.is_empty()).then_some(kills))
            .enumerate()
            .map(|(index, (label, [mine, theirs], seconds, reel))| {
                div()
                    .id(("compared", index))
                    .px(px(8. * scale))
                    .py(px(4. * scale))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(ICON)))
                    .child(note(label).text_size(px(12. * scale)))
                    .child(
                        mono(18. * scale)
                            .flex()
                            .items_end()
                            .gap(px(8. * scale))
                            .child(mine)
                            .when(!theirs.is_empty(), |row| {
                                let theirs = format!("to {theirs}");
                                row.child(
                                    mono(13. * scale)
                                        .pb(px(2.8 * scale))
                                        .text_color(rgb(MUTED))
                                        .child(theirs),
                                )
                            }),
                    )
                    .on_click(cx.listener(move |report, _, _, cx| {
                        cx.emit(if reel {
                            Watch::Reel(seconds.clone())
                        } else {
                            Watch::Moment(report.details.video_time(seconds[0]))
                        });
                    }))
            })
            .collect();
        self.chart_card(
            &format!("Your gold against {name}"),
            played,
            duel_lead,
            scale,
        )
        .flex_1()
        .child(
            self.chart(1, played, duel_lead, cx)
                .flex_1()
                .min_h(px(120. * scale)),
        )
        .child(self.minutes(played, scale))
        .child(
            div()
                .flex()
                .flex_wrap()
                .justify_between()
                .mx(px(-8. * scale))
                .children(numbers),
        )
    }

    fn chart_card(&self, name: &str, played: &Played, lead: Lead, scale: f32) -> Div {
        let reading = self.pointed.and_then(|pointed| {
            let when = clock(self.details.game_time(pointed) as u64);
            let (lead, ink) = gold::lead(lead(played), pointed)?;
            let lead = div().text_color(rgb(ink)).child(lead);
            let when = div().text_color(rgb(MUTED)).child(format!(" at {when}"));
            Some(mono(13. * scale).flex().child(lead).child(when))
        });
        card()
            .px(px(16. * scale))
            .py(px(12. * scale))
            .flex()
            .flex_col()
            .gap(px(6. * scale))
            .child(
                div()
                    .h(px(22. * scale))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(title(14. * scale).child(name.to_owned()))
                    .child(reading.unwrap_or_else(|| {
                        note("Click anywhere to watch from there").text_size(px(12. * scale))
                    })),
            )
    }

    fn game(&self, played: &Played) -> View {
        let details = &self.details;
        let from = details.video_time(0.).max(0.);
        View {
            from,
            length: details.video_time(played.seconds) - from,
        }
    }

    fn chart(
        &self,
        index: usize,
        played: &Rc<Played>,
        lead: Lead,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let view = self.game(played);
        let range @ [lowest, highest] = gold::fitted(lead(played));
        let marked = self.pointed.unwrap_or(f64::NEG_INFINITY);
        let place: Rc<Cell<Bounds<Pixels>>> = self.charts[index].clone();
        let (drawn, pointed, clicked) = (place.clone(), place.clone(), place);
        let played = played.clone();
        div()
            .id(("chart", index))
            .relative()
            .cursor_pointer()
            .on_mouse_move(cx.listener(move |report, event: &MouseMoveEvent, _, cx| {
                report.pointed = Some(view.at(share_in(pointed.get(), event.position.x)));
                cx.notify();
            }))
            .on_hover(cx.listener(|report, over, _, cx| {
                if !over {
                    report.pointed = None;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |_, event: &gpui::ClickEvent, _, cx| {
                let video = view.at(share_in(clicked.get(), event.position().x));
                cx.emit(Watch::Moment(video));
            }))
            .child(
                div()
                    .absolute()
                    .top(px(gold::EDGE))
                    .bottom(px(gold::EDGE))
                    .w_full()
                    .child(
                        div()
                            .absolute()
                            .top(relative((highest / (highest - lowest)) as f32))
                            .w_full()
                            .h(px(1.))
                            .bg(rgb(LINE_STRONG)),
                    ),
            )
            .child(
                canvas(
                    move |bounds, _, _| drawn.set(bounds),
                    move |bounds, _, window, _| {
                        gold::paint(lead(&played), view, marked, range, bounds, window);
                    },
                )
                .absolute()
                .size_full(),
            )
    }

    fn minutes(&self, played: &Played, scale: f32) -> Div {
        let view = self.game(played);
        let step = if played.seconds > 1500. { 10 } else { 5 };
        let last = (played.seconds / 60.) as usize;
        let labels = (0..=last).step_by(step).map(|minute| {
            let video = self.details.video_time(minute as f64 * 60.);
            let label = mono(11. * scale)
                .whitespace_nowrap()
                .absolute()
                .left(relative(view.share(video) as f32))
                .text_color(rgb(MUTED))
                .child(minute.to_string());
            if minute == 0 {
                label
            } else {
                label.ml(px(-6. * scale))
            }
        });
        div().relative().h(px(16. * scale)).children(labels)
    }

    fn standing_out(&self, played: &Played, scale: f32, cx: &mut Context<Self>) -> Div {
        let facts: Vec<_> = facts_of(&self.details, played)
            .into_iter()
            .enumerate()
            .map(|(index, Fact { text, watch, .. })| {
                let row = div()
                    .id(("fact", index))
                    .px(px(16. * scale))
                    .py(px(7. * scale))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .border_t_1()
                    .border_color(rgb(LINE))
                    .text_size(px(13. * scale))
                    .text_color(rgb(TEXT_2))
                    .child(div().flex_1().min_w_0().child(text));
                let Some(watch) = watch else {
                    return row;
                };
                row.cursor_pointer()
                    .hover(|style| style.bg(rgb(ICON)).text_color(rgb(TEXT)))
                    .child(symbol(PLAY, 16. * scale, MUTED))
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(watch.clone())))
            })
            .collect();
        card()
            .flex_none()
            .overflow_hidden()
            .child(
                title(14. * scale)
                    .px(px(16. * scale))
                    .pt(px(12. * scale))
                    .pb(px(9. * scale))
                    .child("What stands out"),
            )
            .children(facts)
    }
}
