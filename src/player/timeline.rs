use super::{
    ClipState, Held, Player,
    fights::{Fight, fights, keep_important, pictured},
};
use crate::{
    library::Moment,
    stats::Played,
    ui::{ACCENT, LINE_STRONG, SURFACE_2, TEXT, TEXT_2, clock, mono, tip},
};
use gpui::{
    Context, CursorStyle, Div, MouseButton, MouseDownEvent, Stateful, div, prelude::*, px,
    relative, rgb, rgba,
};
use std::{collections::BTreeSet, rc::Rc};

const MORE: f32 = 26.;
const GAP: f32 = 2.;
const LANES: usize = 2;
const TALL: f32 = 140.;
const SHOWN: usize = 4;
pub const RULER: f32 = 32.;
const ROOMY: f32 = 1400.;
const HANDLE: f32 = 3.;
const REACH: f32 = 8.;
const NAMED: usize = 7;

struct Group<'a> {
    left: f32,
    right: f32,
    lane: usize,
    moments: Fight<'a>,
}

#[derive(Clone, Copy)]
pub struct Room {
    pub width: f32,
    pub chart: f32,
}

impl Room {
    fn face(self) -> f32 {
        if self.width > ROOMY { 26. } else { 22. }
    }

    fn lanes(self) -> usize {
        if self.chart < TALL { 1 } else { LANES }
    }

    pub fn lane(self) -> f32 {
        self.face() + GAP
    }

    fn group(self, count: usize) -> f32 {
        let more = if count > SHOWN { MORE } else { 0. };
        (self.face() + 1.) * count.min(SHOWN) as f32 + more
    }
}

impl Player {
    pub fn timeline(&self, here: f64, room: Room, cx: &mut Context<Self>) -> Div {
        let enemies = self.saved.details.enemy_team();
        let (mine, theirs) = self.by_team(&enemies);
        let chart = self
            .chart(&mine, &theirs, here, room, cx)
            .children(self.selected(room))
            .children(self.playhead(here, room))
            .children(self.markers(&mine, &enemies, true, room, cx))
            .children(self.markers(&theirs, &enemies, false, room, cx))
            .children(self.clip_edges(room, cx));
        div()
            .relative()
            .on_scroll(cx.listener(|player, event, _, cx| player.wheel(event, cx)))
            .child(chart)
            .children(self.overview(here, cx))
    }

    fn by_team(&self, enemies: &BTreeSet<&str>) -> (Fight<'_>, Fight<'_>) {
        let (mut mine, mut theirs) = (Vec::new(), Vec::new());
        if self.is_clip() {
            return (mine, theirs);
        }
        for moment in self.shown_fights().into_iter().flatten() {
            match self.is_ours(moment, enemies) {
                Some(true) => mine.push(moment),
                Some(false) => theirs.push(moment),
                None => {}
            }
        }
        (mine, theirs)
    }

    pub fn gold(&self) -> Option<Rc<Played>> {
        let played = &self.shown.as_ref()?.played;
        (!played.gold.is_empty()).then(|| played.clone())
    }

    fn groups<'a>(&self, moments: &[&'a Moment], room: Room) -> Vec<Group<'a>> {
        let width = room.width;
        let view = self.view();
        let seen = moments.iter().filter(|moment| view.shows(moment.seconds));
        let mut groups: Vec<Group> = Vec::new();
        let place = |moment: &Moment| view.share(moment.seconds) as f32 * width;
        let mut bunches: Vec<Vec<&Moment>> = Vec::new();
        for fight in fights(seen.copied()) {
            let mut bunch: Vec<&Moment> = Vec::new();
            for moment in pictured(&fight) {
                let taken = room.group(bunch.len()) + GAP;
                if bunch
                    .first()
                    .is_some_and(|first| place(moment) >= place(first) + taken)
                {
                    bunches.push(std::mem::take(&mut bunch));
                }
                bunch.push(moment);
            }
            bunches.push(bunch);
        }
        for moments in bunches {
            let wide = room.group(moments.len());
            let left = (place(moments[0]) - room.face() / 2.)
                .min(width - wide)
                .max(0.);
            let taken = |lane: usize| {
                let mut last = groups.iter().rev().filter(|group| group.lane == lane);
                last.next().map_or(0., |group| group.right)
            };
            let (lane, end) = (0..room.lanes())
                .map(|lane| (lane, taken(lane)))
                .min_by(|(a, first), (b, second)| {
                    let blocked = |end: f32| if end > left { end } else { 0. };
                    blocked(*first).total_cmp(&blocked(*second)).then(a.cmp(b))
                })
                .unwrap_or_default();
            if end <= left {
                groups.push(Group {
                    left,
                    right: left + wide + GAP,
                    lane,
                    moments,
                });
            } else if let Some(group) = groups.iter_mut().rfind(|group| group.lane == lane) {
                group.moments.extend(moments);
                let wide = room.group(group.moments.len());
                group.left = group.left.min(width - wide);
                group.right = group.left + wide + GAP;
            }
        }
        groups
    }

    fn markers(
        &self,
        moments: &[&Moment],
        enemies: &BTreeSet<&str>,
        mine: bool,
        room: Room,
        cx: &mut Context<Self>,
    ) -> Vec<Stateful<Div>> {
        let playing = self.current_fight();
        let side = if mine { "mine" } else { "theirs" };
        let groups = self.groups(moments, room).into_iter().enumerate();
        groups
            .map(|(index, group)| {
                let mut shown = group.moments;
                let hidden = keep_important(&mut shown, SHOWN);
                let faces: Vec<_> = shown
                    .into_iter()
                    .enumerate()
                    .map(|(place, moment)| {
                        let seconds = moment.seconds;
                        let current =
                            playing.is_some_and(|(from, to)| (from..=to).contains(&seconds));
                        self.picture(moment, enemies, room.face())
                            .id(("marker", place))
                            .cursor_pointer()
                            .when(current, |face| face.border_color(gpui::white()))
                            .hover(|style| style.border_color(rgb(TEXT)))
                            .tooltip(tip(self.about(moment)))
                            .on_click(cx.listener(move |player, _, _, cx| {
                                player.open_fight(seconds, seconds, cx)
                            }))
                    })
                    .collect();
                let more = hidden.first().map(|first| {
                    let seconds = first.seconds;
                    let named = hidden.iter().take(NAMED).map(|moment| self.about(moment));
                    let rest = hidden.len().saturating_sub(NAMED);
                    let rest = (rest > 0).then(|| format!("and {rest} more"));
                    let names: Vec<String> = named.chain(rest).collect();
                    mono(11.)
                        .id("more")
                        .w(px(MORE))
                        .h(px(room.face()))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(5.))
                        .border_1()
                        .border_color(rgb(LINE_STRONG))
                        .bg(rgb(SURFACE_2))
                        .text_color(rgb(TEXT_2))
                        .cursor_pointer()
                        .hover(|style| style.border_color(rgb(TEXT)))
                        .tooltip(tip(names.join("\n")))
                        .child(format!("+{}", hidden.len()))
                        .on_click(cx.listener(move |player, _, _, cx| {
                            player.open_fight(seconds, seconds, cx)
                        }))
                });
                let away = px(room.lane() * group.lane as f32);
                div()
                    .id((side, index))
                    .absolute()
                    .left(px(group.left))
                    .map(|faces| {
                        if mine {
                            faces.top(away)
                        } else {
                            faces.top(px(room.chart - room.face()) - away)
                        }
                    })
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .flex()
                    .gap(px(1.))
                    .children(faces)
                    .children(more)
            })
            .collect()
    }

    fn selected(&self, room: Room) -> Option<Div> {
        let view = self.view();
        let (start, end) = self.clip_start.zip(self.clip_end)?;
        let share = |seconds: f64| view.share(seconds).clamp(0., 1.) as f32;
        (end > view.from && start < view.end()).then(|| {
            div()
                .absolute()
                .top_0()
                .left(relative(share(start)))
                .w(relative(share(end) - share(start)))
                .h(px(room.chart))
                .bg(rgba(0x8fd3f738))
        })
    }

    fn clip_edges(&self, room: Room, cx: &mut Context<Self>) -> Vec<Stateful<Div>> {
        let view = self.view();
        [(self.clip_start, true), (self.clip_end, false)]
            .into_iter()
            .filter_map(|(edge, starts)| Some((edge.filter(|edge| view.shows(*edge))?, starts)))
            .map(|(edge, starts)| {
                self.clip_edge(edge, starts, cx)
                    .top_0()
                    .left(relative(view.share(edge) as f32))
                    .h(px(room.chart))
            })
            .collect()
    }

    fn about(&self, moment: &Moment) -> String {
        format!("{} at {}", moment.label, clock(self.time(moment.seconds)))
    }

    fn clip_edge(&self, edge: f64, starts: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let name = if starts { "clip-start" } else { "clip-end" };
        div()
            .id(name)
            .group(name)
            .absolute()
            .w(px(REACH))
            .flex()
            .when(starts, |handle| handle.ml(px(-REACH)).justify_end())
            .cursor(CursorStyle::ResizeLeftRight)
            .tooltip(tip(if starts {
                "Drag to move the start"
            } else {
                "Drag to move the end"
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |player, event: &MouseDownEvent, _, cx| {
                    let offset = edge - player.seconds_at(event.position.x);
                    player.held = Some(if starts {
                        Held::ClipStart(offset)
                    } else {
                        Held::ClipEnd(offset)
                    });
                    player.clip = ClipState::Idle;
                    player.reel = None;
                    player.set_paused(true);
                    player.drag(event.position.x, cx);
                    cx.stop_propagation();
                }),
            )
            .child(
                div()
                    .w(px(HANDLE))
                    .h_full()
                    .map(|bar| {
                        if starts {
                            bar.rounded_l(px(HANDLE))
                        } else {
                            bar.rounded_r(px(HANDLE))
                        }
                    })
                    .bg(rgb(ACCENT))
                    .group_hover(name, |style| style.bg(gpui::white())),
            )
    }
}
