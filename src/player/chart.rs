use super::{
    Held, Player, gold,
    timeline::{RULER, Room},
    zoom::View,
};
use crate::{
    library::Moment,
    ui::{AXIS, LINE, LINE_STRONG, MUTED, SURFACE_2, TEXT, TEXT_2, clock, colour, mono},
};
use gpui::{
    Bounds, ContentMask, Context, Div, Hsla, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels,
    Stateful, Window, canvas, div, fill, point, prelude::*, px, relative, rgb, rgba, size,
};

const TRACK: f32 = 14.;
const BETWEEN_TIMES: f64 = 100.;
const TIME_STEPS: [f64; 8] = [5., 10., 30., 60., 120., 300., 600., 1200.];
const LEAD: f32 = 96.;
const LEAD_AND_TIME: f32 = 146.;
const DOT: f32 = 5.;

struct Stem {
    seconds: f64,
    mine: bool,
    ink: u32,
}

impl Player {
    pub fn chart(
        &self,
        mine: &[&Moment],
        theirs: &[&Moment],
        here: f64,
        room: Room,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let view = self.view();
        let gold = self.gold();
        let plain = self.is_clip();
        let range = gold.as_ref().map(|played| gold::fitted(&played.gold));
        let marked = self.pointed.unwrap_or(here);
        let times = self.times(view, room);
        let shares: Vec<f32> = times.iter().map(|(share, _)| *share).collect();
        let stems: Vec<Stem> = [(mine, true), (theirs, false)]
            .into_iter()
            .flat_map(|(moments, mine)| moments.iter().map(move |moment| (moment, mine)))
            .filter(|(moment, _)| view.shows(moment.seconds))
            .map(|(moment, mine)| Stem {
                seconds: moment.seconds,
                mine,
                ink: colour(moment.kind),
            })
            .collect();
        let inside = room.chart - room.lane() * 2.;
        let guides = range.into_iter().flat_map(|range| {
            gold::steps(range).into_iter().map(move |value| {
                let sign = if value < 0. { "-" } else { "+" };
                mono(10.)
                    .absolute()
                    .left(px(4.))
                    .top(px(room.lane() + gold::down(value, range, inside) - 13.))
                    .text_color(rgb(0x757575))
                    .child(format!("{sign}{}k", value.abs() / 1000.))
            })
        });
        let guides: Vec<_> = guides.collect();
        let timeline = self.timeline.clone();
        div()
            .id("timeline")
            .relative()
            .h(px(room.chart + RULER))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|player, event: &MouseDownEvent, _, cx| {
                    player.held = Some(Held::Playhead(player.seconds_at(event.position.x)));
                    player.drag(event.position.x, cx);
                }),
            )
            .on_mouse_move(cx.listener(|player, event: &MouseMoveEvent, _, cx| {
                player.pointed = Some(player.seconds_at(event.position.x));
                cx.notify();
            }))
            .on_hover(cx.listener(|player, over, _, cx| {
                if !over {
                    player.pointed = None;
                    cx.notify();
                }
            }))
            .child(
                canvas(
                    move |bounds, _, _| timeline.set(bounds),
                    move |bounds, _, window, _| {
                        if plain {
                            return;
                        }
                        let x = |share: f32| bounds.left() + bounds.size.width * share;
                        for share in shares {
                            let line = Bounds::new(
                                point(x(share), bounds.top()),
                                size(px(1.), px(room.chart)),
                            );
                            window.paint_quad(fill(line, rgb(LINE)));
                        }
                        let inner = Bounds::new(
                            point(bounds.left(), bounds.top() + px(room.lane())),
                            size(bounds.size.width, px(inside)),
                        );
                        let across = |value: f64, ink: u32, window: &mut Window| {
                            let down =
                                range.map_or(inside / 2., |range| gold::down(value, range, inside));
                            let line = Bounds::new(
                                point(inner.left(), inner.top() + px(down)),
                                size(inner.size.width, px(1.)),
                            );
                            window.paint_quad(fill(line, rgb(ink)));
                        };
                        for value in range.map(gold::steps).unwrap_or_default() {
                            across(value, LINE, window);
                        }
                        across(0., AXIS, window);
                        if let Some((played, range)) = gold.as_ref().zip(range) {
                            gold::paint(&played.gold, view, marked, range, inner, window);
                            let mut watched = bounds;
                            watched.size.width *= view.share(here).clamp(0., 1.) as f32;
                            window.with_content_mask(
                                Some(ContentMask { bounds: watched }),
                                |window| {
                                    gold::paint(&played.gold, view, marked, range, inner, window);
                                },
                            );
                        }
                        for stem in stems {
                            let lead = gold
                                .as_ref()
                                .and_then(|played| gold::at(&played.gold, stem.seconds));
                            let down = range.map_or(inside / 2., |range| {
                                gold::down(lead.unwrap_or(0.), range, inside)
                            });
                            paint_stem(
                                &stem,
                                x(view.share(stem.seconds) as f32),
                                px(down),
                                inner,
                                window,
                            );
                        }
                    },
                )
                .absolute()
                .size_full(),
            )
            .children(guides)
            .child(self.ruler(times, here, room))
    }

    fn times(&self, view: View, room: Room) -> Vec<(f32, String)> {
        let details = &self.saved.details;
        if view.length <= 0. {
            return Vec::new();
        }
        let fits = |step: &f64| step / view.length * f64::from(room.width) >= BETWEEN_TIMES;
        let step = TIME_STEPS.into_iter().find(fits).unwrap_or(3600.);
        let first = (details.game_time(view.from) / step).ceil().max(0.) as u32;
        (first..)
            .map(|count| f64::from(count) * step)
            .map(|game| (details.video_time(game), clock(game as u64)))
            .take_while(|(video, _)| *video <= view.end())
            .filter(|(video, _)| *video >= view.from)
            .map(|(video, name)| (view.share(video) as f32, name))
            .collect()
    }

    fn ruler(&self, times: Vec<(f32, String)>, here: f64, room: Room) -> Div {
        let view = self.view();
        let share = view.share(here).clamp(0., 1.) as f32;
        let reading = self.reading(here, room);
        let names = times
            .into_iter()
            .map(|(share, name)| (share * room.width, name))
            .filter(|(left, _)| *left + 40. < room.width)
            .filter(|(left, _)| {
                let covered = |(from, width, _): &(f32, f32, Div)| {
                    *left + 28. > *from && *left - 20. < from + width
                };
                !reading.as_ref().is_some_and(covered)
            })
            .map(|(left, name)| {
                mono(11.)
                    .absolute()
                    .top(px(TRACK + 1.))
                    .left(px((left - 14.).max(0.)))
                    .text_color(rgb(MUTED))
                    .child(name)
            });
        div()
            .absolute()
            .top(px(room.chart))
            .w_full()
            .h(px(RULER))
            .children(names)
            .child(
                div()
                    .absolute()
                    .top(px((TRACK - 4.) / 2.))
                    .w_full()
                    .h(px(4.))
                    .rounded(px(2.))
                    .bg(rgb(LINE_STRONG))
                    .child(
                        div()
                            .h_full()
                            .rounded(px(2.))
                            .bg(rgb(TEXT_2))
                            .w(relative(share)),
                    ),
            )
            .children(reading.map(|(_, _, reading)| reading))
    }

    fn reading(&self, here: f64, room: Room) -> Option<(f32, f32, Div)> {
        let view = self.view();
        let marked = self.pointed.unwrap_or(here);
        if !view.shows(marked) {
            return None;
        }
        let lead = self
            .gold()
            .and_then(|played| gold::lead(&played.gold, marked));
        let when = self.pointed.map(|seconds| clock(self.time(seconds)));
        if lead.is_none() && when.is_none() {
            return None;
        }
        let width = match (&lead, &when) {
            (Some(_), Some(_)) => LEAD_AND_TIME,
            (Some(_), None) => LEAD,
            _ => LEAD / 2.,
        };
        let left = view.share(marked) as f32 * room.width - width / 2.;
        let left = left.clamp(0., (room.width - width).max(0.));
        Some((
            left,
            width,
            mono(12.)
                .absolute()
                .top(px(TRACK - 1.))
                .left(px(left))
                .w(px(width))
                .h(px(19.))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(8.))
                .rounded(px(6.))
                .border_1()
                .border_color(rgb(LINE_STRONG))
                .bg(rgb(SURFACE_2))
                .children(when.map(|when| div().text_color(rgb(TEXT)).child(when)))
                .children(lead.map(|(lead, ink)| div().text_color(rgb(ink)).child(lead))),
        ))
    }

    pub fn playhead(&self, here: f64, room: Room) -> Option<Div> {
        let view = self.view();
        let stick = !self.is_clip();
        view.shows(here).then(|| {
            div()
                .absolute()
                .top_0()
                .left(px(view.share(here) as f32 * room.width - TRACK / 2.))
                .w(px(TRACK))
                .h(px(room.chart + TRACK))
                .flex()
                .flex_col()
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .w(px(2.))
                        .when(stick, |line| line.bg(rgba(0xffffffc0))),
                )
                .child(
                    div()
                        .flex_none()
                        .size(px(TRACK))
                        .rounded_full()
                        .bg(gpui::white()),
                )
        })
    }
}

fn paint_stem(stem: &Stem, x: Pixels, down: Pixels, inner: Bounds<Pixels>, window: &mut Window) {
    let curve = inner.top() + down;
    let (top, bottom) = if stem.mine {
        (inner.top(), curve)
    } else {
        (curve, inner.bottom())
    };
    let ink: Hsla = rgb(stem.ink).into();
    let line = Bounds::new(point(x, top), size(px(1.), bottom - top));
    window.paint_quad(fill(line, ink.opacity(0.45)));
    let dot = Bounds::new(
        point(x - px(DOT / 2.), curve - px(DOT / 2.)),
        size(px(DOT), px(DOT)),
    );
    window.paint_quad(fill(dot, ink).corner_radii(px(DOT / 2.)));
}
