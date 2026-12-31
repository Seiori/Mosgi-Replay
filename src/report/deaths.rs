use super::{Report, Watch};
use crate::{
    player::badge,
    stats::{Death, Played},
    symbols::SKULL,
    ui::{BAD, ICON_LINE, SURFACE_2, card, clock, mono, note, thousands, tip, title},
};
use gpui::{Context, Div, div, img, prelude::*, px, rgb};

const MARK: f32 = 22.;
const PUSHES: usize = 40;

type Corners = [[f64; 2]; 2];

fn corners(map: u32) -> Option<Corners> {
    match map {
        11 => Some([[-120., -120.], [14870., 14980.]]),
        12 => Some([[-28., -19.], [12849., 12858.]]),
        _ => None,
    }
}

pub fn has_map(map: u32) -> bool {
    corners(map).is_some()
}

impl Report {
    fn about_death(&self, played: &Played, death: &Death) -> String {
        let mut text = format!("{}\nKilled by ", clock(death.seconds as u64));
        text += &death
            .killer
            .map_or("the enemy team".into(), |killer| self.name_of(killer));
        text += &match death.helpers {
            0 => String::new(),
            1 => " and 1 other".into(),
            others => format!(" and {others} others"),
        };
        let lead = self.lead_at(played, death.seconds);
        let side = if lead < 0. { "behind" } else { "ahead" };
        text + &format!("\nYour team was {} gold {side}", thousands(lead.abs()))
    }

    pub fn death_map(
        &self,
        played: &Played,
        width: f32,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let [from, to] = corners(played.map)?;
        let size = width - 32. * scale;
        let mark = MARK * scale;
        let spots = played.deaths.iter().map(|death| {
            let share = |side: usize| {
                ((death.place[side] - from[side]) / (to[side] - from[side])) as f32 * size
            };
            [share(0), size - share(1)]
        });
        let spots = apart(spots.collect(), mark, size);
        let marks: Vec<_> = played
            .deaths
            .iter()
            .zip(spots)
            .enumerate()
            .map(|(index, (death, [x, y]))| {
                let seconds = death.seconds;
                mono(12. * scale)
                    .id(("death", index))
                    .absolute()
                    .left(px(x - mark / 2.))
                    .top(px(y - mark / 2.))
                    .size(px(mark))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(rgb(BAD))
                    .text_color(gpui::black())
                    .cursor_pointer()
                    .hover(|style| style.bg(gpui::white()))
                    .tooltip(tip(self.about_death(played, death)))
                    .child((index + 1).to_string())
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(Watch::Fight(seconds))))
            })
            .collect();
        let hint = if marks.is_empty() {
            "You didn't die"
        } else {
            "Click a number to watch it"
        };
        Some(
            card()
                .flex_none()
                .px(px(15. * scale))
                .py(px(12. * scale))
                .flex()
                .flex_col()
                .gap(px(10. * scale))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(title(14. * scale).child("Where you died"))
                        .child(note(hint).text_size(px(12. * scale))),
                )
                .child(
                    div()
                        .relative()
                        .size(px(size))
                        .rounded(px(10.))
                        .bg(rgb(SURFACE_2))
                        .children(
                            self.map
                                .clone()
                                .map(|map| img(map).absolute().size_full().rounded(px(10.))),
                        )
                        .children(marks),
                ),
        )
    }

    pub fn killers(&self, played: &Played, scale: f32, cx: &mut Context<Self>) -> Option<Div> {
        let mut killers: Vec<(Option<usize>, Vec<f64>)> = Vec::new();
        for death in &played.deaths {
            match killers
                .iter_mut()
                .find(|(killer, _)| *killer == death.killer)
            {
                Some((_, deaths)) => deaths.push(death.seconds),
                None => killers.push((death.killer, vec![death.seconds])),
            }
        }
        killers.sort_by_key(|(_, deaths)| std::cmp::Reverse(deaths.len()));
        let most = killers.first()?.1.len();
        let size = 28. * scale;
        let rows: Vec<_> = killers
            .into_iter()
            .enumerate()
            .map(|(index, (killer, deaths))| {
                let count = deaths.len();
                let pips = (0..most).map(|place| {
                    let pip = div().flex_1().h(px(8. * scale)).rounded(px(3.));
                    if place < count { pip.bg(rgb(BAD)) } else { pip }
                });
                let name = killer.map_or("Turrets or minions".into(), |one| self.name_of(one));
                let times = if count == 1 { "time" } else { "times" };
                div()
                    .id(("killer", index))
                    .flex()
                    .items_center()
                    .gap(px(10. * scale))
                    .p(px(3. * scale))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(ICON_LINE)))
                    .tooltip(tip(format!("{name} killed you {count} {times}. Watch")))
                    .child(match killer {
                        Some(killer) => self.face_of(killer, size),
                        None => badge(SKULL, BAD, size),
                    })
                    .child(div().flex_1().flex().gap(px(4.)).children(pips))
                    .child(
                        mono(13. * scale)
                            .w(px(20. * scale))
                            .text_right()
                            .child(count.to_string()),
                    )
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(Watch::Reel(deaths.clone()));
                    }))
            })
            .collect();
        Some(
            card()
                .flex_1()
                .px(px(15. * scale))
                .py(px(12. * scale))
                .flex()
                .flex_col()
                .gap(px(6. * scale))
                .child(title(14. * scale).mb(px(2.)).child("Killed by"))
                .children(rows),
        )
    }
}

fn apart(mut spots: Vec<[f32; 2]>, mark: f32, size: f32) -> Vec<[f32; 2]> {
    for _ in 0..PUSHES {
        for one in 1..spots.len() {
            for other in 0..one {
                let [x, y] = [0, 1].map(|side| spots[one][side] - spots[other][side]);
                let away = x.hypot(y);
                if away >= mark {
                    continue;
                }
                let [x, y] = if away > 0. {
                    [x / away, y / away]
                } else {
                    [1., 0.]
                };
                let push = (mark - away) / 2.;
                spots[one] = [spots[one][0] + x * push, spots[one][1] + y * push];
                spots[other] = [spots[other][0] - x * push, spots[other][1] - y * push];
            }
        }
    }
    let inside = |at: f32| at.clamp(mark / 2., size - mark / 2.);
    spots.into_iter().map(|spot| spot.map(inside)).collect()
}
