use crate::{
    app::Home,
    library::{GIGABYTE, Saved, Settings},
    symbols::{MINUS, PLUS},
    ui::{BAD, LINE, MUTED, SCALE_3, mono, note, symbol_button, tip},
};
use gpui::{Context, Div, Stateful, div, prelude::*, px, relative, rgb};
use std::path::PathBuf;

const STEP: u64 = 10;
const WIDTH: f32 = 240.;
const NEARLY: f64 = 0.9;

#[derive(Clone, Copy)]
pub struct Space {
    pub name: &'static str,
    pub when_full: &'static str,
    pub keeps: bool,
    pub limit: fn(&mut Settings) -> &mut u64,
    pub folder: fn(&mut Settings) -> &mut PathBuf,
}

pub const RECORDINGS: Space = Space {
    name: "Space for recordings",
    when_full: "Your history. When it's full, the oldest recordings are deleted for good.",
    keeps: false,
    limit: |settings| &mut settings.limit_gigabytes,
    folder: |settings| &mut settings.folder,
};
pub const HIGHLIGHTS: Space = Space {
    name: "Space for highlights",
    when_full: "Games and clips you save. Nothing here is deleted unless you delete it.",
    keeps: true,
    limit: |settings| &mut settings.highlights_gigabytes,
    folder: |settings| &mut settings.highlights_folder,
};

impl Space {
    pub fn limit_of(self, mut settings: Settings) -> u64 {
        *(self.limit)(&mut settings)
    }

    pub fn nearly_full(self, used: f64, limit: u64) -> bool {
        self.keeps && used > limit as f64 * NEARLY
    }

    pub fn bar(self, used: f64, limit: u64) -> Div {
        let share = (used / limit as f64).min(1.) as f32;
        let full = self.nearly_full(used, limit);
        div().h(px(6.)).rounded(px(3.)).bg(rgb(LINE)).child(
            div()
                .h_full()
                .w(relative(share))
                .rounded(px(3.))
                .bg(rgb(if full { BAD } else { SCALE_3 })),
        )
    }
}

pub fn highlights_nearly_full(saved: &[Saved], settings: Settings) -> bool {
    HIGHLIGHTS.nearly_full(used(saved), HIGHLIGHTS.limit_of(settings))
}

pub fn used(saved: &[Saved]) -> f64 {
    saved.iter().map(|saved| saved.bytes).sum::<u64>() as f64 / GIGABYTE as f64
}

impl Home {
    pub fn change_limit(&self, space: Space, more: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        symbol_button(
            (space.name, usize::from(more)),
            if more { PLUS } else { MINUS },
        )
        .on_click(cx.listener(move |home, _, _, cx| {
            home.change_settings(
                |settings| {
                    let limit = (space.limit)(settings);
                    *limit = if more {
                        *limit + STEP
                    } else {
                        limit.saturating_sub(STEP).max(STEP)
                    };
                },
                cx,
            );
        }))
    }

    pub fn meter(&self, space: Space, saved: &[Saved], cx: &mut Context<Self>) -> Div {
        let limit = space.limit_of(self.settings());
        let used = used(saved);
        let adjusting = self.adjusting;
        let meter = div()
            .id(space.name)
            .flex_1()
            .min_w_0()
            .px(px(8.))
            .py(px(4.))
            .flex()
            .flex_col()
            .gap(px(5.))
            .rounded(px(8.))
            .cursor_pointer()
            .hover(|style| style.bg(rgb(LINE)))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .when(!adjusting, |line| line.child(note("Space")))
                    .child(
                        mono(12.)
                            .text_color(rgb(MUTED))
                            .child(format!("{used:.1} of {limit} GB")),
                    ),
            )
            .child(space.bar(used, limit))
            .when(!adjusting, |meter| {
                meter.tooltip(tip(format!(
                    "{}\nClick to change the space",
                    space.when_full
                )))
            })
            .on_click(cx.listener(|home, _, _, cx| {
                home.adjusting = !home.adjusting;
                cx.notify();
            }));
        let less = adjusting.then(|| self.change_limit(space, false, cx));
        let more = adjusting.then(|| self.change_limit(space, true, cx));
        div()
            .flex_none()
            .w(px(WIDTH))
            .flex()
            .items_center()
            .gap(px(6.))
            .children(less)
            .child(meter)
            .children(more)
    }
}
