use crate::{
    app::Home,
    highlights::FULL_GAME,
    library::Saved,
    player::Opening,
    recordings::{counted, day, day_name, empty},
    share::{LONGEST, put_on_clipboard, small_copy},
    space::HIGHLIGHTS,
    symbols::{PLAY, SHARE},
    ui::{
        ACCENT, BAD, GAP, LINE, SURFACE_2, TEXT, button, card, clock, explained, mono, note, scale,
        symbol, symbol_button, tile, tip, title,
    },
};
use gpui::{
    Context, Div, ObjectFit, Pixels, Size, Stateful, div, image_cache, img, prelude::*, px,
    retain_all, rgb, uniform_list,
};
use std::{ops::Range, path::PathBuf};

const NEARLY_FULL: &str = "Highlights are nearly full. Nothing here is deleted for you, so \
                           delete some or give them more space.";
const CLIPPED: &str = "When a game ends, the events you pick here are saved as clips by themselves.\n\
                       Events close together become one clip.";
const CLIP: f32 = 350.;
const FACE: f32 = 32.;
const CORNER: f32 = 13.;
const PICTURE: f32 = 9. / 16.;
const MOST_ACROSS: f32 = 6.;

pub struct Sharing {
    video: PathBuf,
    done: bool,
}

impl Home {
    fn share(&mut self, saved: Saved, cx: &mut Context<Self>) {
        if self.sharing.as_ref().is_some_and(|sharing| !sharing.done) {
            return;
        }
        self.problem = None;
        self.sharing = Some(Sharing {
            video: saved.video.clone(),
            done: false,
        });
        let levels = saved.details.heard(&self.settings().levels);
        let work =
            cx.background_spawn(
                async move { small_copy(&saved, 0., saved.details.seconds, &levels) },
            );
        cx.spawn(async move |home, cx| {
            let made = work.await;
            let _ = home.update(cx, |home, cx| {
                let copied =
                    made.and_then(|copy| put_on_clipboard(&copy).map_err(|error| error.message()));
                match copied {
                    Ok(()) => {
                        if let Some(sharing) = &mut home.sharing {
                            sharing.done = true;
                        }
                    }
                    Err(problem) => {
                        home.sharing = None;
                        home.problem = Some(format!("That clip could not be shared: {problem}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn share_button(&self, index: usize, saved: &Saved, cx: &mut Context<Self>) -> Stateful<Div> {
        let button = symbol_button(("share", index), SHARE);
        if saved.details.seconds > LONGEST {
            return button
                .opacity(0.45)
                .cursor_default()
                .tooltip(tip("Too long to share. Open it and pick up to 2 minutes."));
        }
        let sharing = self.sharing.as_ref();
        let busy = sharing.is_some_and(|sharing| !sharing.done);
        let explained = sharing.is_some_and(|sharing| sharing.video == saved.video);
        let clip = saved.clone();
        button
            .when(busy, |button| button.opacity(0.45))
            .when(!explained, |button| {
                button.tooltip(tip("Copy a small version for Discord"))
            })
            .on_click(cx.listener(move |home, _, _, cx| home.share(clip.clone(), cx)))
    }

    fn full_warning(&self, cx: &mut Context<Self>) -> Option<Div> {
        self.highlights_nearly_full().then(|| {
            card()
                .flex_none()
                .px(px(16.))
                .py(px(10.))
                .flex()
                .items_center()
                .gap(px(12.))
                .border_color(rgb(BAD))
                .child(div().flex_1().min_w_0().child(NEARLY_FULL))
                .child(
                    button("more-space", "Add 10 GB").on_click(cx.listener(|home, _, _, cx| {
                        home.change_settings(|settings| settings.highlights_gigabytes += 10, cx);
                    })),
                )
        })
    }

    pub fn highlights_page(&self, window: Size<Pixels>, cx: &mut Context<Self>) -> Div {
        let page = div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(GAP))
            .p(px(GAP));
        let page = page
            .child(
                card()
                    .flex_none()
                    .px(px(16.))
                    .py(px(12.))
                    .flex()
                    .items_center()
                    .gap(px(20.))
                    .child(
                        div()
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(title(14.).child("Automatic clips"))
                            .child(explained("about-clips", CLIPPED)),
                    )
                    .child(self.pick_buttons(cx).flex_1().min_w_0()),
            )
            .children(self.full_warning(cx));
        let footer = self.saved_so_far(cx);
        if self.highlights.is_empty() {
            return page
                .child(empty(
                    "No highlights yet",
                    "Save a game or a clip to keep it here, or pick events above.",
                ))
                .child(footer);
        }
        let room = f32::from(window.width) - GAP * 2.;
        let wanted = CLIP * scale(window) + GAP;
        let across = ((room + GAP) / wanted).floor().clamp(1., MOST_ACROSS);
        let each = ((room - GAP * (across - 1.)) / across).floor();
        let across = across as usize;
        let rows = self.highlights.len().div_ceil(across);
        let clips = cx.processor(move |home: &mut Self, rows: Range<usize>, _, cx| {
            rows.map(|row| {
                let clips = home.highlights.iter().enumerate();
                div().pb(px(GAP)).flex().gap(px(GAP)).children(
                    clips.skip(row * across).take(across).map(|(index, saved)| {
                        card()
                            .flex_none()
                            .w(px(each))
                            .overflow_hidden()
                            .child(home.clip(index, saved, each - 2., cx))
                    }),
                )
            })
            .collect()
        });
        page.child(
            image_cache(retain_all("stills"))
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .child(uniform_list("clips", rows, clips).flex_1().min_h_0()),
        )
        .child(footer)
    }

    fn saved_so_far(&self, cx: &mut Context<Self>) -> Div {
        let saved = self.highlights.iter();
        let games = saved
            .filter(|saved| saved.details.highlight == FULL_GAME)
            .count();
        let clips = self.highlights.len() - games;
        let counts = [(clips, "clip"), (games, "full game")];
        let counts = counts.map(|(count, one)| counted(count, one)).join(" and ");
        card()
            .flex_none()
            .px(px(16.))
            .py(px(8.))
            .flex()
            .items_center()
            .justify_between()
            .child(note(format!("{counts} saved")))
            .child(self.meter(HIGHLIGHTS, &self.highlights, cx))
    }

    fn clip(
        &self,
        index: usize,
        saved: &Saved,
        width: f32,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let details = &saved.details;
        let day = day_name(day(&details.started));
        let time = details.started.split(' ').nth(1).unwrap_or_default();
        let open = saved.clone();
        let name = title(13.).truncate().child(details.highlight.clone());
        let face = tile(
            &details.champion,
            self.pictures.champion(&details.champion),
            FACE,
        );
        let picture = div()
            .id(("still", index))
            .group("still")
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .rounded_t(px(CORNER))
            .bg(rgb(SURFACE_2))
            .cursor_pointer()
            .children(self.stills.get(&saved.video).map(|still| {
                img(still)
                    .absolute()
                    .size_full()
                    .rounded_t(px(CORNER))
                    .object_fit(ObjectFit::Cover)
            }))
            .w(px(width))
            .h(px((width * PICTURE).floor()))
            .child(
                div()
                    .size(px(48.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(gpui::black().opacity(0.7))
                    .child(symbol(PLAY, 24., TEXT))
                    .opacity(0.)
                    .group_hover("still", |style| style.opacity(1.)),
            )
            .child(
                mono(12.)
                    .absolute()
                    .right(px(7.))
                    .bottom(px(7.))
                    .px(px(6.))
                    .py(px(1.))
                    .rounded(px(5.))
                    .bg(gpui::black().opacity(0.75))
                    .child(clock(details.seconds as u64)),
            )
            .on_click(cx.listener(move |home, _, window, cx| {
                home.play(open.clone(), Opening::Video, window, cx);
            }));
        let state = self.sharing.as_ref();
        let state = state.filter(|sharing| sharing.video == saved.video);
        let below = match state {
            Some(Sharing { done: true, .. }) => {
                note("Copied, ready to paste").text_color(rgb(ACCENT))
            }
            Some(_) => note("Making a small copy..."),
            None => note(format!("{day}, {time}")),
        };
        let about = div()
            .flex()
            .items_center()
            .gap(px(9.))
            .child(face)
            .child(div().flex_1().min_w_0().child(name).child(below.truncate()));
        div()
            .id(("clip", index))
            .flex_none()
            .w(px(width))
            .flex()
            .flex_col()
            .child(picture)
            .child(
                about
                    .px(px(12.))
                    .py(px(10.))
                    .border_t_1()
                    .border_color(rgb(LINE))
                    .child(self.share_button(index, saved, cx))
                    .children(self.file_buttons(index, saved, cx)),
            )
    }
}
