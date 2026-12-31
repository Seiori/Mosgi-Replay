use crate::{
    app::Home,
    library::{GIGABYTE, Quality, RESOLUTIONS, Saved, Settings},
    mark::{self, MarkKey},
    record::Format,
    space::{HIGHLIGHTS, RECORDINGS, Space, used},
    startup,
    ui::{ACCENT, ACTIVE, GAP, LINE_STRONG, SURFACE_2, TEXT},
    ui::{BAD, LINE, MUTED, TEXT_2, button, card, choices, mono, note, title},
};
use gpui::{
    App, Context, Div, FontWeight, IntoElement, PathPromptOptions, SharedString, Window, div,
    point, prelude::*, px, rgb,
};
use std::time::Duration;

const WIDTH: f32 = 860.;
const UNDER_TABS: f32 = 62.;
const SECTIONS: [(&str, usize); 4] = [("Startup", 0), ("Recording", 1), ("Sound", 2), ("Space", 3)];
const TOO_SLOW: &str =
    "This PC may not keep up with these choices. Try a lower resolution or frame rate.";
const KEEPS_UP: f64 = 1.1;
const GAME_SECONDS: f64 = 30. * 60.;
const SOUND_BITS_PER_SECOND: f64 = 1_200_000.;
const ABOUT: &str = concat!(
    "Mosgi Replay ",
    env!("CARGO_PKG_VERSION"),
    ". Free and open source, under the GNU General Public License.\n",
    "Mosgi Replay isn't endorsed by Riot Games and doesn't reflect the views or opinions of Riot \
     Games or anyone officially involved in producing or managing Riot Games properties. Riot \
     Games, and all associated properties are trademarks or registered trademarks of Riot Games, \
     Inc."
);
const ESCAPE: u32 = 0x1b;
const BETWEEN_KEYS: Duration = Duration::from_millis(20);

impl Home {
    pub fn settings_page(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let cards = [
            self.startup_card(cx).into_any_element(),
            self.recording_card(cx).into_any_element(),
            self.sound_card(cx).into_any_element(),
            self.space_card(RECORDINGS, &self.saved, cx)
                .into_any_element(),
            self.space_card(HIGHLIGHTS, &self.highlights, cx)
                .into_any_element(),
        ];
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .id("settings")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.settings_scroll)
                    .on_scroll(cx.listener(|home, _, _, _| home.section = None))
                    .px(px(24.))
                    .pt(px(UNDER_TABS))
                    .pb(px(16.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(14.))
                    .children(
                        cards.map(|card| div().flex_none().w_full().max_w(px(WIDTH)).child(card)),
                    )
                    .child(
                        note(ABOUT)
                            .flex_none()
                            .w_full()
                            .max_w(px(WIDTH))
                            .px(px(16.)),
                    ),
            )
            .child(self.section_tabs(cx))
    }

    fn section_tabs(&self, cx: &mut Context<Self>) -> Div {
        let shown = self.section.unwrap_or_else(|| self.section_in_view());
        let tabs = SECTIONS.into_iter().enumerate();
        let tabs = tabs.map(|(index, (name, card))| {
            div()
                .id(("section", index))
                .h(px(30.))
                .px(px(14.))
                .flex()
                .items_center()
                .rounded_full()
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .cursor_pointer()
                .map(|tab| {
                    if index == shown {
                        tab.bg(rgb(ACTIVE)).text_color(rgb(ACCENT))
                    } else {
                        tab.text_color(rgb(MUTED))
                            .hover(|style| style.text_color(rgb(TEXT)))
                    }
                })
                .child(name)
                .on_click(cx.listener(move |home, _, _, cx| {
                    home.section = Some(index);
                    home.scroll_to(card);
                    cx.notify();
                }))
        });
        div()
            .absolute()
            .top(px(GAP))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(
                div()
                    .occlude()
                    .p(px(4.))
                    .flex()
                    .gap(px(2.))
                    .rounded_full()
                    .border_1()
                    .border_color(rgb(LINE_STRONG))
                    .bg(rgb(SURFACE_2))
                    .shadow_lg()
                    .children(tabs),
            )
    }

    fn scroll_to(&self, card: usize) {
        let scroll = &self.settings_scroll;
        if let Some(card) = scroll.bounds_for_item(card) {
            let down = card.top() - scroll.bounds().top() - px(UNDER_TABS);
            let down = down.clamp(px(0.), scroll.max_offset().y.abs());
            scroll.set_offset(point(px(0.), -down));
        }
    }

    fn section_in_view(&self) -> usize {
        let scroll = &self.settings_scroll;
        let bottom = scroll.max_offset().y.abs();
        if bottom > px(0.) && -scroll.offset().y >= bottom - px(1.) {
            return SECTIONS.len() - 1;
        }
        let line = scroll.bounds().top() + px(UNDER_TABS * 2.) - scroll.offset().y;
        SECTIONS
            .iter()
            .rposition(|(_, card)| {
                let card = scroll.bounds_for_item(*card);
                card.is_some_and(|card| card.top() <= line)
            })
            .unwrap_or(0)
    }

    fn startup_card(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let home = cx.entity();
        card()
            .px(px(16.))
            .pt(px(14.))
            .pb(px(4.))
            .child(title(14.).pb(px(12.)).child("Startup"))
            .child(line(
                "Start with Windows",
                "Waits in the tray when you sign in, so you never have to open it yourself.",
                choices(
                    "startup",
                    &[(true, "On"), (false, "Off")],
                    startup::is_on(),
                    move |on, _, cx| home.update(cx, |home, cx| home.start_with_windows(on, cx)),
                ),
            ))
            .child(line(
                "Update by itself",
                "Gets new versions from GitHub and installs them the next time the app starts.",
                choices(
                    "updates",
                    &[(true, "On"), (false, "Off")],
                    self.settings().updates,
                    self.setter(cx, |settings, updates| settings.updates = updates),
                ),
            ))
    }

    fn recording_card(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let settings = self.settings();
        let status = self.watcher.status();
        let format = settings.format();
        let video = format.video(
            f64::from(format.tallest) * 16. / 9.,
            f64::from(format.tallest),
        );
        let size = (f64::from(video.bitrate) + SOUND_BITS_PER_SECOND) * GAME_SECONDS
            / 8.
            / GIGABYTE as f64;
        let games = settings.limit_gigabytes as f64 / size;
        let tested = Format::TESTED.video(2560., 1440.);
        let too_slow = status.speed > 0. && status.speed * tested.work() / video.work() < KEEPS_UP;
        card()
            .px(px(16.))
            .pt(px(14.))
            .pb(px(4.))
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .justify_between()
                    .pb(px(12.))
                    .child(title(14.).child("Recording"))
                    .child(note("Changes start with your next game")),
            )
            .child(line(
                "Resolution",
                "The tallest the video can be. It's never larger than the game itself.",
                choices(
                    "resolution",
                    &RESOLUTIONS,
                    settings.height,
                    self.setter(cx, |settings, height| settings.height = height),
                ),
            ))
            .child(line(
                "Frame rate",
                "120 looks smoother but makes larger files.",
                choices(
                    "rate",
                    &[(30, "30 fps"), (60, "60 fps"), (120, "120 fps")],
                    settings.rate,
                    self.setter(cx, |settings, rate| settings.rate = rate),
                ),
            ))
            .child(line(
                "Quality",
                "Higher keeps busy team fights sharper.",
                choices(
                    "quality",
                    &[
                        (Quality::Small, "Smaller files"),
                        (Quality::Balanced, "Balanced"),
                        (Quality::Best, "Best"),
                    ],
                    settings.quality,
                    self.setter(cx, |settings, quality| settings.quality = quality),
                ),
            ))
            .child(line(
                "Mark a moment",
                "Press it in a game to mark what just happened. League won't get the key, so \
                 pick one you don't play with.",
                self.mark_key(settings.mark_key, cx),
            ))
            .child(line(
                "A 30-minute game",
                format!(
                    "About {games:.0} games fit in your {} GB",
                    settings.limit_gigabytes
                ),
                mono(16.).child(format!("{size:.1} GB")),
            ))
            .child(line(
                "Recorded by",
                "Picked automatically from what works on this PC.",
                div()
                    .text_color(rgb(TEXT_2))
                    .child(if status.encoder.is_empty() {
                        "Testing".into()
                    } else {
                        status.encoder
                    }),
            ))
            .when(too_slow, |card| {
                card.child(
                    div()
                        .py(px(12.))
                        .border_t_1()
                        .border_color(rgb(LINE))
                        .text_size(px(13.))
                        .text_color(rgb(BAD))
                        .child(TOO_SLOW),
                )
            })
    }

    fn mark_key(&self, key: Option<u32>, cx: &mut Context<Self>) -> Div {
        let choosing = self.choosing_key.is_some();
        let label = match key {
            _ if choosing => "Press a key".into(),
            Some(key) => mark::name(key),
            None => "Choose a key".into(),
        };
        div()
            .flex()
            .gap(px(8.))
            .child(
                button("mark-key", label)
                    .min_w(px(64.))
                    .when(choosing, |button| {
                        button.border_color(rgb(ACCENT)).bg(rgb(ACTIVE))
                    })
                    .on_click(cx.listener(|home, _, window, cx| home.choose_key(window, cx))),
            )
            .when(key.is_some() && !choosing, |row| {
                row.child(button("no-mark-key", "Turn off").on_click(cx.listener(
                    |home, _, _, cx| {
                        home.change_settings(|settings| settings.mark_key = None, cx);
                    },
                )))
            })
    }

    fn choose_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.choosing_key = Some(cx.spawn_in(window, async move |home, cx| {
            let key = loop {
                cx.background_executor().timer(BETWEEN_KEYS).await;
                let looking = home.update_in(cx, |_, window, _| window.is_window_active());
                match (looking, mark::held_key()) {
                    (Ok(true), None) => {}
                    (Ok(true), key) => break key.filter(|key| *key != ESCAPE),
                    _ => break None,
                }
            };
            let _ = home.update(cx, |home, cx| {
                home.choosing_key = None;
                if let Some(key) = key {
                    home.use_key(key, cx);
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn use_key(&mut self, key: u32, cx: &mut Context<Self>) {
        if self.settings().mark_key == Some(key) {
            return;
        }
        if MarkKey::listen(key).is_ok() {
            self.change_settings(|settings| settings.mark_key = Some(key), cx);
        } else {
            let name = mark::name(key);
            self.problem = Some(format!("Another program uses {name}. Pick another key."));
        }
    }

    fn space_card(
        &self,
        space: Space,
        saved: &[Saved],
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let mut settings = self.settings();
        let limit = *(space.limit)(&mut settings);
        let folder = (space.folder)(&mut settings).clone();
        let shown_folder = folder.display().to_string();
        let used = used(saved);
        card()
            .px(px(16.))
            .pt(px(14.))
            .pb(px(4.))
            .child(title(14.).pb(px(12.)).child(space.name))
            .child(line(
                "Limit",
                space.when_full,
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(self.change_limit(space, false, cx))
                    .child(
                        mono(16.)
                            .w(px(72.))
                            .flex()
                            .justify_center()
                            .child(format!("{limit} GB")),
                    )
                    .child(self.change_limit(space, true, cx)),
            ))
            .child(line(
                "Used now",
                format!("{used:.1} of {limit} GB"),
                space.bar(used, limit).w(px(220.)),
            ))
            .child(line(
                "Folder",
                shown_folder,
                div()
                    .flex()
                    .gap(px(8.))
                    .child(
                        button((space.name, 2_u32), "Open").on_click(move |_, _, cx| {
                            cx.open_with_system(&folder);
                        }),
                    )
                    .child(button((space.name, 3_u32), "Change").on_click(cx.listener(
                        move |_, _, _, cx| {
                            let chosen = cx.prompt_for_paths(PathPromptOptions {
                                files: false,
                                directories: true,
                                multiple: false,
                                prompt: None,
                            });
                            cx.spawn(async move |home, cx| {
                                if let Ok(Ok(Some(mut folders))) = chosen.await
                                    && let Some(folder) = folders.pop()
                                {
                                    let _ = home.update(cx, |home, cx| {
                                        home.change_settings(
                                            |settings| *(space.folder)(settings) = folder,
                                            cx,
                                        );
                                        home.list_recordings();
                                    });
                                }
                            })
                            .detach();
                        },
                    ))),
            ))
    }

    pub fn setter<T: 'static>(
        &self,
        cx: &mut Context<Self>,
        change: fn(&mut Settings, T),
    ) -> impl Fn(T, &mut Window, &mut App) + Clone + 'static + use<T> {
        let home = cx.entity();
        move |value, _, cx| {
            home.update(cx, |home, cx| {
                home.change_settings(|settings| change(settings, value), cx);
            });
        }
    }
}

pub fn line(
    name: impl Into<SharedString>,
    hint: impl Into<SharedString>,
    control: impl IntoElement,
) -> Div {
    pictured_line(None, name, hint, control)
}

pub fn pictured_line(
    picture: Option<Div>,
    name: impl Into<SharedString>,
    hint: impl Into<SharedString>,
    control: impl IntoElement,
) -> Div {
    div()
        .py(px(12.))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(14.))
        .border_t_1()
        .border_color(rgb(LINE))
        .children(picture)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(name.into())
                .child(note(hint).text_color(rgb(MUTED))),
        )
        .child(div().flex_none().child(control))
}
