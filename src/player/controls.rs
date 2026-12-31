use super::{ClipState, Held, PADDING, Player, timeline::Room, zoom::OVERVIEW};
use crate::{
    symbols::{CLIP, EXPAND, FOLDER, KEEP, KEPT, NEXT, PAUSE, PLAY, PREVIOUS, SHARE, STOP, Symbol},
    ui::{
        ACCENT, AXIS, BAD, MUTED, clock, labelled_button, main_button, mono, note, symbol_button,
        tip,
    },
};
use gpui::{Context, Div, Stateful, div, prelude::*, px, rgb};

const NARROW: f32 = 800.;
const CENTRED: f32 = 1200.;

impl Player {
    fn clip_controls(&self, narrow: bool, cx: &mut Context<Self>) -> Div {
        let problem = self.mpv.as_ref().map_or_else(
            |problem| Some(problem.clone()),
            |mpv| mpv.state().problem.clone(),
        );
        let (text, ink) = match (&self.clip, self.selection()) {
            _ if problem.is_some() => (
                format!("Can't play this: {}", problem.unwrap_or_default()),
                BAD,
            ),
            (ClipState::Working(doing), _) => ((*doing).into(), MUTED),
            (ClipState::Done(done, _), _) => ((*done).into(), ACCENT),
            (ClipState::Failed(problem), _) => (format!("Didn't work: {problem}"), BAD),
            (ClipState::Idle, Some(_)) => (String::new(), MUTED),
            (ClipState::Idle, None) => match (self.clip_start, self.clip_end) {
                (Some(start), _) => (format!("From {}", clock(self.time(start))), MUTED),
                (_, Some(end)) => (format!("Until {}", clock(self.time(end))), MUTED),
                _ => (String::new(), MUTED),
            },
        };
        let working = matches!(self.clip, ClipState::Working(_));
        let finished = match &self.clip {
            ClipState::Done(_, clip) => Some(clip.clone()),
            _ => None,
        };
        let length = self.selection().map(|(start, end)| match end - start {
            ..60. => format!("{:.0} s", end - start),
            length => clock(length as u64),
        });
        let length = length.unwrap_or_default();
        let save = if narrow {
            format!("Save {length}")
        } else {
            format!("Save {length} clip")
        };
        let labelled = |id: &'static str, picture: Symbol, label: &str| {
            if narrow {
                symbol_button(id, picture)
            } else {
                labelled_button(id, picture, label.to_owned())
            }
        };
        let pick: Stateful<Div> = if self.selection().is_none() {
            labelled("pick", CLIP, "Clip")
                .tooltip(tip("Pick 15 seconds here, then drag the edges"))
                .on_click(cx.listener(|player, _, _, cx| {
                    let here = player.position();
                    player.select(here, here, cx);
                }))
        } else if working {
            labelled("save", CLIP, &save).opacity(0.45)
        } else {
            main_button("save", Some(CLIP), save)
                .tooltip(tip("Save to Highlights (S)"))
                .on_click(cx.listener(|player, _, _, cx| player.save_clip(cx)))
        };
        let share = self.shareable().map(|_| {
            let share = labelled("share", SHARE, "Share");
            if working {
                share.opacity(0.45)
            } else {
                share
                    .tooltip(tip("Copy a small version for Discord (C)"))
                    .on_click(cx.listener(|player, _, _, cx| player.share(cx)))
            }
        });
        let keep = self.saved.details.highlight.is_empty().then(|| {
            let (picture, about) = if self.kept {
                (KEPT, "Full game saved")
            } else {
                (KEEP, "Save full game")
            };
            let save = symbol_button("save-game", picture).tooltip(tip(about));
            if self.kept || working {
                save.opacity(0.45)
            } else {
                save.on_click(cx.listener(|player, _, _, cx| player.save_game(cx)))
            }
        });
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .flex_1()
            .min_w_0()
            .justify_end()
            .child(note(text).min_w_0().truncate().text_color(rgb(ink)))
            .children(finished.map(|clip| {
                symbol_button("show-clip", FOLDER)
                    .tooltip(tip("Show file"))
                    .on_click(move |_, _, cx| cx.reveal_path(&clip))
            }))
            .child(pick)
            .children(share)
            .children(keep)
    }

    pub fn controls(&self, wide: bool, room: Room, cx: &mut Context<Self>) -> Div {
        let duration = self.duration();
        let narrow = room.width < NARROW;
        let roomy = !narrow || matches!(self.clip, ClipState::Idle) && self.reel.is_none();
        let paused = self.mpv.as_ref().is_ok_and(|mpv| mpv.state().paused);
        let here = match self.held {
            Some(Held::Playhead(seconds)) => seconds,
            _ => self.position().clamp(0., duration),
        };
        let play = symbol_button("play", if paused { PLAY } else { PAUSE })
            .w(px(48.))
            .tooltip(tip(if paused {
                "Play (Space)"
            } else {
                "Pause (Space)"
            }))
            .on_click(cx.listener(|player, _, _, _| player.toggle_pause()));
        let step = |id: &'static str, picture: Symbol, hint: &'static str, forward: bool| {
            symbol_button(id, picture)
                .tooltip(tip(hint))
                .on_click(cx.listener(move |player, _, _, cx| player.step_moment(forward, cx)))
        };
        let previous = step("previous", PREVIOUS, "Previous event (Up)", false);
        let next = step("next", NEXT, "Next event (Down)", true);
        let time = mono(13.)
            .flex_none()
            .flex()
            .gap(px(6.))
            .child(clock(self.time(here)))
            .when(!narrow, |time| {
                time.child(div().text_color(rgb(AXIS)).child("/")).child(
                    div()
                        .text_color(rgb(MUTED))
                        .child(clock(self.time(duration))),
                )
            });
        let clip = self.is_clip();
        let transport = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.))
            .when(!clip, |row| row.child(previous))
            .child(play)
            .when(!clip, |row| row.child(next))
            .children(self.reel_place().map(|place| {
                labelled_button("stop-reel", STOP, place)
                    .tooltip(tip("Stop skipping and keep watching"))
                    .border_color(rgb(ACCENT))
                    .on_click(cx.listener(|player, _, _, cx| player.stop_reel(cx)))
            }));
        let centred = room.width >= CENTRED;
        let heard = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(if narrow { 6. } else { 12. }))
            .child(time)
            .when(roomy, |heard| {
                heard.child(self.volume_control(wide, narrow, cx))
            });
        div()
            .px(px(PADDING))
            .pt(px(6.))
            .pb(px(8.))
            .flex()
            .flex_col()
            .gap(px(OVERVIEW))
            .child(self.timeline(here, room, cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(if narrow { 8. } else { 16. }))
                    .map(|row| {
                        if centred {
                            row.child(heard.flex_1()).child(transport)
                        } else {
                            row.child(transport).child(heard)
                        }
                    })
                    .child(
                        self.clip_controls(narrow, cx)
                            .children((!narrow).then(|| self.zoom_buttons(cx)).flatten())
                            .child(
                                symbol_button("fullscreen", EXPAND)
                                    .tooltip(tip("Full screen (F)"))
                                    .on_click(cx.listener(|player, _, window, _| {
                                        player.toggle_wide(window)
                                    })),
                            ),
                    ),
            )
    }
}
