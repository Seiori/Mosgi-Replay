use super::{Held, Player, share_in};
use crate::{
    symbols::{Symbol, ZOOM_IN, ZOOM_OUT},
    ui::{LINE_STRONG, SCALE_3, TEXT, symbol_button, tip},
};
use gpui::{
    Context, Div, MouseButton, MouseDownEvent, Pixels, ScrollDelta, ScrollEvent, Stateful, div,
    prelude::*, px, relative, rgb,
};

pub const OVERVIEW: f32 = 14.;
const CLOSEST: f64 = 60.;
const LINE_ZOOM: f64 = 1.15;
const BUTTON_ZOOM: f64 = 2.;
const LINE_MOVE: f64 = 0.04;
const PIXELS_IN_LINE: f64 = 20.;
const BEHIND: f64 = 0.1;

#[derive(Clone, Copy)]
pub struct View {
    pub from: f64,
    pub length: f64,
}

impl View {
    pub fn share(&self, seconds: f64) -> f64 {
        if self.length > 0. {
            (seconds - self.from) / self.length
        } else {
            0.
        }
    }

    pub fn at(&self, share: f64) -> f64 {
        self.from + share * self.length
    }

    pub fn end(&self) -> f64 {
        self.from + self.length
    }

    pub fn shows(&self, seconds: f64) -> bool {
        (self.from..=self.end()).contains(&seconds)
    }
}

impl Player {
    pub fn view(&self) -> View {
        let duration = self.duration();
        let length = duration / self.zoom;
        View {
            from: self.from.clamp(0., duration - length),
            length,
        }
    }

    pub fn is_zoomed(&self) -> bool {
        self.zoom > 1.
    }

    pub fn seconds_at(&self, x: Pixels) -> f64 {
        self.view().at(share_in(self.timeline.get(), x))
    }

    fn closest(&self) -> f64 {
        (self.duration() / CLOSEST).max(1.)
    }

    fn zoom_by(&mut self, factor: f64, around: f64, cx: &mut Context<Self>) {
        let share = self.view().share(around);
        self.zoom = (self.zoom * factor).clamp(1., self.closest());
        self.from = around - share * self.view().length;
        cx.notify();
    }

    pub fn wheel(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        let (sideways, lines) = match event.delta {
            ScrollDelta::Lines(lines) => (lines.x.into(), lines.y.into()),
            ScrollDelta::Pixels(pixels) => (
                f64::from(pixels.x) / PIXELS_IN_LINE,
                f64::from(pixels.y) / PIXELS_IN_LINE,
            ),
        };
        let view = self.view();
        self.from = view.from - sideways * LINE_MOVE * view.length;
        let around = self.seconds_at(event.position.x);
        self.zoom_by(LINE_ZOOM.powf(lines), around, cx);
    }

    pub fn reveal(&mut self, seconds: f64) {
        let view = self.view();
        if !view.shows(seconds) {
            self.from = seconds - view.length / 2.;
        }
    }

    pub fn follow(&mut self) {
        let here = self.position();
        let view = self.view();
        if view.shows(self.followed) && !view.shows(here) {
            self.from = here - view.length * BEHIND;
        }
        self.followed = here;
    }

    pub fn zoom_buttons(&self, cx: &mut Context<Self>) -> Option<Div> {
        let closest = self.closest();
        let button = |id: &'static str, picture: Symbol, hint: &'static str, factor: f64| {
            symbol_button(id, picture)
                .tooltip(tip(hint))
                .on_click(cx.listener(move |player, _, _, cx| {
                    let (view, here) = (player.view(), player.position());
                    let around = if view.shows(here) { here } else { view.at(0.5) };
                    player.zoom_by(factor, around, cx);
                }))
        };
        (closest > 1.).then(|| {
            div()
                .flex()
                .gap(px(4.))
                .child(
                    button(
                        "zoom-out",
                        ZOOM_OUT,
                        "Zoom out (scroll down)",
                        1. / BUTTON_ZOOM,
                    )
                    .when(!self.is_zoomed(), |button| button.opacity(0.45)),
                )
                .child(
                    button("zoom-in", ZOOM_IN, "Zoom in (scroll up)", BUTTON_ZOOM)
                        .when(self.zoom >= closest, |button| button.opacity(0.45)),
                )
        })
    }

    pub fn overview(&self, here: f64, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let duration = self.duration();
        let view = self.view();
        let share = move |seconds: f64| relative((seconds / duration) as f32);
        self.is_zoomed().then(|| {
            div()
                .id("overview")
                .absolute()
                .top_full()
                .w_full()
                .h(px(OVERVIEW))
                .flex()
                .items_start()
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|player, event: &MouseDownEvent, _, cx| {
                        let view = player.view();
                        let pointed = player.overview_seconds(event.position.x);
                        let held = if view.shows(pointed) {
                            pointed - view.from
                        } else {
                            view.length / 2.
                        };
                        player.held = Some(Held::View(held));
                        player.drag(event.position.x, cx);
                    }),
                )
                .child(
                    div()
                        .relative()
                        .w_full()
                        .h(px(6.))
                        .rounded(px(3.))
                        .bg(rgb(LINE_STRONG))
                        .child(
                            div()
                                .absolute()
                                .left(share(view.from))
                                .w(share(view.length))
                                .h_full()
                                .rounded(px(3.))
                                .bg(rgb(SCALE_3)),
                        )
                        .child(
                            div()
                                .absolute()
                                .left(share(here))
                                .w(px(2.))
                                .h_full()
                                .bg(rgb(TEXT)),
                        ),
                )
        })
    }

    pub fn overview_seconds(&self, x: Pixels) -> f64 {
        share_in(self.timeline.get(), x) * self.duration()
    }
}
