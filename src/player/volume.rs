use super::{Held, LOUDEST, Player, Tab, share_in};
use crate::{
    library::NORMAL,
    symbols::{SILENT, SOUND},
    ui::{ACCENT, BAD, LINE_STRONG, MUTED, SCALE_3, TEXT, TEXT_2, mono, symbol, tip},
};
use gpui::{
    Bounds, Context, Div, ElementId, MouseButton, MouseDownEvent, Pixels, Stateful, canvas, div,
    prelude::*, px, relative, rgb,
};
use std::{cell::Cell, rc::Rc};

const STEP: u32 = 10;
const KNOB: f32 = 14.;
const NORMAL_PART: f32 = 0.75;
const BREAK: f32 = 3.;
const SNAP: f64 = 0.03;

fn share_of(level: u32, loudest: u32) -> f32 {
    let (level, loudest, normal) = (level as f32, loudest as f32, NORMAL as f32);
    if level <= normal {
        level / normal * NORMAL_PART
    } else {
        NORMAL_PART + (level - normal) / (loudest - normal) * (1. - NORMAL_PART)
    }
}

pub fn level_at(share: f64, loudest: u32, step: u32) -> u32 {
    let (normal, part) = (f64::from(NORMAL), f64::from(NORMAL_PART));
    if (share - part).abs() < SNAP {
        return NORMAL;
    }
    let level = if share <= part {
        share / part * normal
    } else {
        normal + (share - part) / (1. - part) * (f64::from(loudest) - normal)
    };
    (level / f64::from(step)).round() as u32 * step
}

impl Player {
    pub fn volume_control(&self, wide: bool, narrow: bool, cx: &mut Context<Self>) -> Div {
        let silent = self.is_silent();
        let (picture, ink, about) = if self.volume == 0 {
            (SILENT, BAD, "Turn the sound on")
        } else if silent {
            (SILENT, BAD, "Everything is muted, see Sound")
        } else {
            (SOUND, TEXT_2, "Mute")
        };
        let ink_of_number = match self.volume {
            0 => BAD,
            1..=NORMAL => MUTED,
            _ => ACCENT,
        };
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(4.))
            .child(
                div()
                    .id("mute-all")
                    .p(px(4.))
                    .rounded(px(7.))
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(LINE_STRONG)))
                    .child(symbol(picture, 18., ink))
                    .tooltip(tip(about))
                    .on_click(cx.listener(|player, _, _, cx| player.toggle_volume(cx))),
            )
            .child(div().w(px(if narrow { 62. } else { 128. })).child(slider(
                "volume",
                self.volume,
                LOUDEST,
                &self.volume_slider,
                Held::Volume,
                cx,
            )))
            .when(!narrow, |row| {
                row.child(
                    mono(12.)
                        .w(px(38.))
                        .text_color(rgb(ink_of_number))
                        .child(format!("{}%", self.volume)),
                )
            })
            .when(wide && self.has_sources(), |row| {
                row.child(self.sound_button(cx))
            })
    }

    pub fn drag_volume(&mut self, x: Pixels) {
        self.set_volume(level_at(
            share_in(self.volume_slider.get(), x),
            LOUDEST,
            STEP,
        ));
    }

    fn set_volume(&mut self, volume: u32) {
        self.volume = volume;
        if volume > 0 {
            self.heard_at = volume;
        }
        if let Ok(mpv) = &self.mpv {
            mpv.set_volume(volume);
        }
    }

    fn toggle_volume(&mut self, cx: &mut Context<Self>) {
        if self.volume == 0 {
            self.set_volume(self.heard_at);
        } else if self.is_silent() {
            self.tab = Tab::Sound;
        } else {
            self.set_volume(0);
        }
        self.keep_volume(cx);
    }
}

pub fn slider(
    id: impl Into<ElementId>,
    level: u32,
    loudest: u32,
    place: &Rc<Cell<Bounds<Pixels>>>,
    held: Held,
    cx: &mut Context<Player>,
) -> Stateful<Div> {
    let place = place.clone();
    let share = share_of(level, loudest);
    let boosted = share > NORMAL_PART;
    div()
        .id(id)
        .relative()
        .mx(px(KNOB / 2.))
        .h(px(24.))
        .flex()
        .items_center()
        .cursor_pointer()
        .tooltip(tip("Full is 100%. The thin part makes it louder still."))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |player, event: &MouseDownEvent, _, cx| {
                player.held = Some(held);
                player.drag(event.position.x, cx);
            }),
        )
        .child(
            canvas(move |bounds, _, _| place.set(bounds), |_, _, _, _| {})
                .absolute()
                .size_full(),
        )
        .child(
            div()
                .flex_none()
                .w(relative(NORMAL_PART))
                .h(px(6.))
                .rounded(px(3.))
                .bg(rgb(LINE_STRONG))
                .child(
                    div()
                        .h_full()
                        .rounded(px(3.))
                        .bg(rgb(SCALE_3))
                        .w(relative((share / NORMAL_PART).min(1.))),
                ),
        )
        .child(
            div()
                .flex_1()
                .ml(px(BREAK))
                .h(px(if boosted { 6. } else { 2. }))
                .rounded(px(3.))
                .bg(rgb(LINE_STRONG))
                .child(div().h_full().rounded(px(3.)).bg(rgb(ACCENT)).w(relative(
                    ((share - NORMAL_PART) / (1. - NORMAL_PART)).max(0.),
                ))),
        )
        .child(
            div()
                .absolute()
                .left(relative(share))
                .ml(px(-KNOB / 2.))
                .size(px(KNOB))
                .rounded_full()
                .bg(rgb(if share == 0. { MUTED } else { TEXT })),
        )
}
