use super::{
    ACTIVE, Held, LOUDEST_SOURCE, Player, Tab, share_in,
    volume::{level_at, slider},
};
use crate::{
    header::header,
    icons::source_icon,
    library::NORMAL,
    symbols::{EXPAND, LEVELS, SILENT, SOUND},
    ui::{
        ACCENT, BAD, LINE, MUTED, TEXT, button, card, labelled_button, mono, note, symbol_button,
        tip, title,
    },
};
use gpui::{Context, Div, Pixels, Stateful, div, prelude::*, px, rgb};

const STEP: u32 = 5;
const ICON_SIZE: f32 = 36.;

impl Player {
    pub fn side(&self, width: f32, wide: bool, cx: &mut Context<Self>) -> Div {
        let tab = match self.tab {
            Tab::Match if !self.has_board() => Tab::Events,
            Tab::Sound if !self.has_sources() => Tab::Events,
            tab => tab,
        };
        let name = |one: Tab, label: &'static str, cx: &mut Context<Self>| {
            title(13.)
                .id(label)
                .h_full()
                .flex()
                .items_center()
                .border_b_2()
                .map(|name| {
                    if one == tab {
                        name.border_color(rgb(ACCENT))
                    } else {
                        name.border_color(gpui::transparent_black())
                            .text_color(rgb(MUTED))
                            .cursor_pointer()
                            .hover(|style| style.text_color(rgb(TEXT)))
                    }
                })
                .child(label)
                .on_click(cx.listener(move |player, _, _, cx| {
                    player.tab = one;
                    cx.notify();
                }))
        };
        let events = name(Tab::Events, "Events", cx);
        let board = self.has_board().then(|| name(Tab::Match, "Match", cx));
        let sound = self.has_sources().then(|| name(Tab::Sound, "Sound", cx));
        let tabs = div()
            .flex_none()
            .h(px(46.))
            .px(px(14.))
            .flex()
            .items_center()
            .gap(px(18.))
            .border_b_1()
            .border_color(rgb(LINE))
            .child(events)
            .children(board)
            .children(sound)
            .child(div().flex_1())
            .when(tab == Tab::Match, |tabs| {
                tabs.child(
                    labelled_button("open-page", EXPAND, "Full page")
                        .h(px(30.))
                        .tooltip(tip("Open the match page (M)"))
                        .on_click(cx.listener(|player, _, window, cx| {
                            player.open_page(window, cx);
                        })),
                )
            });
        let panel = card()
            .flex_none()
            .w(px(width))
            .h_full()
            .overflow_hidden()
            .flex()
            .flex_col()
            .when(!wide, |panel| {
                let details = &self.saved.details;
                let face = self.faces.get(&details.champion).cloned();
                panel.child(header(details, self.shown.as_ref(), face, width, 1.))
            })
            .child(tabs);
        match tab {
            Tab::Events => panel.child(self.filters(cx)).child(self.moments(width, cx)),
            Tab::Match => panel.child(self.board(width)),
            Tab::Sound => panel.child(self.about_sounds(cx)).child(self.sounds(cx)),
        }
    }

    pub fn sound_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        symbol_button("levels", LEVELS)
            .tooltip(tip("Volume of each sound"))
            .when(self.tab == Tab::Sound, |button| {
                button.border_color(rgb(ACCENT)).bg(rgb(ACTIVE))
            })
            .on_click(cx.listener(|player, _, _, cx| {
                player.tab = match player.tab {
                    Tab::Sound => Tab::Events,
                    _ => Tab::Sound,
                };
                cx.notify();
            }))
    }

    pub fn has_sources(&self) -> bool {
        self.saved.details.tracks.len() > 1
    }

    pub fn is_silent(&self) -> bool {
        let heard = self.saved.details.heard(&self.levels);
        self.volume == 0 || !heard.is_empty() && heard.iter().all(|level| *level == 0)
    }

    fn about_sounds(&self, cx: &mut Context<Self>) -> Div {
        let heard = self.saved.details.heard(&self.levels);
        let about = if heard.iter().all(|level| *level == 0) {
            note("Everything here is muted.").text_color(rgb(BAD))
        } else {
            note("Clips you save will sound like this.")
        };
        div()
            .flex_none()
            .h(px(52.))
            .px(px(14.))
            .flex()
            .items_center()
            .justify_between()
            .child(about)
            .when(heard.iter().any(|level| *level != NORMAL), |row| {
                row.child(
                    button("all-normal", "Reset")
                        .tooltip(tip("Everything back to 100%"))
                        .on_click(cx.listener(|player, _, _, cx| {
                            for source in &player.saved.details.tracks {
                                player.levels.insert(source.clone(), NORMAL);
                            }
                            player.use_levels(cx);
                            player.keep_volume(cx);
                        })),
                )
            })
    }

    fn sounds(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let heard = self.saved.details.heard(&self.levels);
        let rows: Vec<_> = heard
            .into_iter()
            .enumerate()
            .map(|(index, level)| self.source(index, level, cx))
            .collect();
        div()
            .id("sounds")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .children(rows)
    }

    fn source(&self, index: usize, level: u32, cx: &mut Context<Self>) -> Div {
        let name = self.saved.details.tracks[index].as_str();
        let muted = level == 0;
        div()
            .flex_none()
            .px(px(14.))
            .py(px(12.))
            .flex()
            .items_center()
            .gap(px(12.))
            .border_t_1()
            .border_color(rgb(LINE))
            .child(
                source_icon(name, self.icons.get(name).cloned(), ICON_SIZE)
                    .when(muted, |icon| icon.opacity(0.35)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .gap(px(8.))
                            .text_size(px(13.))
                            .when(muted, |line| line.text_color(rgb(MUTED)))
                            .child(div().min_w_0().truncate().child(name.to_owned()))
                            .child(mono(12.).flex_none().child(if muted {
                                "Muted".into()
                            } else {
                                format!("{level}%")
                            })),
                    )
                    .child(slider(
                        ("level", index),
                        level,
                        LOUDEST_SOURCE,
                        &self.slider,
                        Held::Level(index),
                        cx,
                    )),
            )
            .child(
                symbol_button(("mute", index), if muted { SILENT } else { SOUND })
                    .tooltip(tip(if muted { "Hear this" } else { "Mute this" }))
                    .on_click(cx.listener(move |player, _, _, cx| {
                        let source = player.saved.details.tracks[index].clone();
                        let level = if muted {
                            player.before_mute.remove(&source).unwrap_or(NORMAL)
                        } else {
                            player.before_mute.insert(source.clone(), level);
                            0
                        };
                        player.levels.insert(source, level);
                        player.use_levels(cx);
                        player.keep_volume(cx);
                    })),
            )
    }

    pub fn set_level(&mut self, source: usize, x: Pixels) {
        let Some(source) = self.saved.details.tracks.get(source) else {
            return;
        };
        let level = level_at(share_in(self.slider.get(), x), LOUDEST_SOURCE, STEP);
        self.levels.insert(source.clone(), level);
    }
}
