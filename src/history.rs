use crate::{
    app::Home,
    highlights::saved_game,
    library::Saved,
    live::Kind,
    loadout::{about_score, damage, farm, items, portrait, spells_and_runes},
    one_line::one_line,
    pictures::emblems,
    player::{Opening, Show, multikills},
    recordings::file_size,
    report::{Report, facts::Fact},
    stats::Shown,
    symbols::{DELETE, DOWN, FOLDER, HELP, KEEP, KEPT, PLAY, SKULL, STAR, SWORDS, Symbol, UP},
    ui::{
        ACCENT, BAD, LINE, LINE_STRONG, MUTED, SURFACE, SURFACE_3, button, card, colour, frame,
        game_mode, main_button, mono, note, score, symbol, symbol_button, tile, tinted, tip, title,
    },
};
use gpui::{
    App, ClickEvent, Context, Div, ElementId, FontWeight, Stateful, Window, div, prelude::*, px,
    rgb,
};
use std::path::PathBuf;

const ROOMY: f32 = 1400.;
const NUMBERS: f32 = 1200.;
const TAG: f32 = 24.;
const ABOUT_GAME: f32 = 112.;
const PORTRAIT: f32 = 58.;
const CHAMPION: f32 = 124.;
const SCORE: f32 = 116.;
const ABOUT_SCORE: f32 = 156.;
const FACE: f32 = 26.;
const TEAM: usize = 5;

const REELS: [(Show, Kind, Symbol, &str); 4] = [
    (Show::Kills, Kind::Kill, SWORDS, "Watch your kills"),
    (Show::Deaths, Kind::Death, SKULL, "Watch your deaths"),
    (Show::Assists, Kind::Assist, HELP, "Watch your assists"),
    (
        Show::Multikills,
        Kind::Multikill,
        STAR,
        "Watch your multikills",
    ),
];

pub struct Preview {
    video: PathBuf,
    complete: bool,
    report: Report,
}

impl Home {
    pub fn follow_choice(&mut self) {
        let chosen = self
            .saved
            .iter()
            .find(|saved| Some(&saved.video) == self.chosen.as_ref());
        let Some(saved) = chosen.cloned() else {
            self.preview = None;
            return;
        };
        let complete = self.matches.has_everyone(&saved.video);
        let known = self.preview.as_ref();
        if known.is_some_and(|open| open.video == saved.video && open.complete == complete) {
            return;
        }
        self.emblems.get_or_insert_with(emblems);
        let (shown, art) = self.match_of(&saved.video);
        self.preview = Some(Preview {
            report: Report::new(saved.details, shown, art, None),
            video: saved.video,
            complete,
        });
    }

    fn opener(
        saved: &Saved,
        opening: Opening,
        cx: &Context<Self>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + use<> {
        let (home, saved) = (cx.entity(), saved.clone());
        move |_, window, cx| {
            home.update(cx, |home, cx| {
                home.play(saved.clone(), opening.clone(), window, cx);
            });
        }
    }

    pub fn game(
        &self,
        index: usize,
        saved: &Saved,
        width: f32,
        scale: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        let details = &saved.details;
        let open = self.preview.as_ref();
        let open = open.filter(|open| open.video == saved.video);
        let room = width / scale;
        let shown = self.matches.show(&saved.video, &self.pictures);
        let time = details.started.split(' ').nth(1).unwrap_or_default();
        let face = self.pictures.champion(&details.champion);
        let facts = self.tags.get(&saved.video).map_or(&[][..], Vec::as_slice);
        let tags = (!facts.is_empty()).then(|| {
            let tags = facts.iter().enumerate();
            let hidden: Vec<String> = facts.iter().map(name_of).collect();
            one_line(
                tags.map(|(place, fact)| tag(place, saved, fact, scale, cx)),
                TAG * scale,
                move |shown| {
                    pill("more-tags", scale)
                        .bg(rgb(LINE_STRONG))
                        .child(format!("+{}", hidden.len() - shown))
                        .tooltip(tip(hidden[shown..].join("\n")))
                        .into_any_element()
                },
            )
        });
        let item = scale
            * match room {
                NUMBERS.. => 25.,
                _ => 23.,
            };
        let played = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(7. * scale))
            .child(
                div()
                    .h(px(27. * scale))
                    .flex()
                    .items_center()
                    .gap(px(14. * scale))
                    .child(full_score(saved, shown.as_ref(), scale))
                    .children(
                        shown
                            .as_ref()
                            .filter(|_| room >= NUMBERS)
                            .map(|shown| numbers(shown, scale)),
                    )
                    .children(shown.as_ref().map(|shown| items(shown, item))),
            )
            .children(tags);
        let small = |text: String| {
            mono(12. * scale)
                .text_color(rgb(MUTED))
                .whitespace_nowrap()
                .child(text)
        };
        let picked = saved.video.clone();
        let game = saved.clone();
        let line = div()
            .flex()
            .items_center()
            .gap(px(16. * scale))
            .child(
                div()
                    .flex_none()
                    .w(px(ABOUT_GAME * scale))
                    .child(
                        title(13. * scale)
                            .truncate()
                            .child(game_mode(&details.mode).to_owned()),
                    )
                    .child(small(time.into()))
                    .child(small(format!("{:.0} min", (details.seconds / 60.).max(1.)))),
            )
            .child(
                div()
                    .flex_none()
                    .w(px(CHAMPION * scale))
                    .flex()
                    .items_center()
                    .gap(px(8. * scale))
                    .child(
                        portrait(&details.champion, face, shown.as_ref(), PORTRAIT * scale)
                            .id("champion")
                            .tooltip(tip(details.champion.clone())),
                    )
                    .children(
                        shown
                            .as_ref()
                            .map(|shown| spells_and_runes(shown, PORTRAIT * scale)),
                    ),
            )
            .child(played)
            .children(shown.as_ref().and_then(|shown| self.teams(shown, scale)))
            .child(self.actions(index, saved, room >= ROOMY, cx))
            .child(symbol(
                if open.is_some() { UP } else { DOWN },
                18. * scale,
                MUTED,
            ));
        card()
            .flex_none()
            .overflow_hidden()
            .when(open.is_some(), |card| card.border_color(rgb(LINE_STRONG)))
            .child(
                div()
                    .id(("game", index))
                    .px(px(16. * scale))
                    .py(px(12. * scale))
                    .rounded(px(13.))
                    .bg(tinted(&details.result, SURFACE))
                    .cursor_pointer()
                    .hover(|style| style.bg(tinted(&details.result, SURFACE_3)))
                    .on_click(cx.listener(move |home, event: &ClickEvent, window, cx| {
                        if event.click_count() > 1 {
                            home.play(game.clone(), Opening::Video, window, cx);
                        } else {
                            let open = home.chosen.as_ref() == Some(&picked);
                            home.chosen = (!open).then(|| picked.clone());
                            home.deleting = None;
                            cx.notify();
                        }
                    }))
                    .child(line),
            )
            .children(open.map(|open| self.preview_of(saved, open, width, scale, cx)))
    }

    fn teams(&self, shown: &Shown, scale: f32) -> Option<Div> {
        let players = &shown.played.players;
        shown.played.has_everyone().then(|| {
            let team = |mine: bool| {
                let players = players
                    .iter()
                    .enumerate()
                    .filter(|(_, player)| player.mine == mine)
                    .take(TEAM);
                div()
                    .flex()
                    .gap(px(4. * scale))
                    .children(players.map(|(index, player)| {
                        let art = self.pictures.art(player.champion);
                        let name = art.as_ref().map(|art| art.name.to_string());
                        let name = name.unwrap_or_default();
                        tile(&name, art.map(|art| art.picture), FACE * scale)
                            .id(("teammate", index))
                            .when(player.me, |face| face.border_color(rgb(ACCENT)))
                            .tooltip(tip(format!(
                                "{name}, {}/{}/{}",
                                player.kills, player.deaths, player.assists
                            )))
                    }))
            };
            div()
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(5. * scale))
                .child(team(true))
                .child(team(false))
        })
    }

    fn actions(
        &self,
        index: usize,
        saved: &Saved,
        roomy: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let watch = main_button(
            ("watch", index),
            Some(PLAY),
            if roomy { "Watch" } else { "" },
        );
        div()
            .id(("actions", index))
            .block_mouse_except_scroll()
            .flex_none()
            .flex()
            .gap(px(6.))
            .child(watch.on_click(Self::opener(saved, Opening::Video, cx)))
            .child(self.keep_button(index, saved, cx))
            .children(self.file_buttons(index, saved, cx))
    }

    pub fn file_buttons(
        &self,
        index: usize,
        saved: &Saved,
        cx: &mut Context<Self>,
    ) -> [Stateful<Div>; 2] {
        let video = saved.video.clone();
        let target = saved.clone();
        let asking = self.deleting.as_ref() == Some(&saved.video);
        let delete = if asking {
            button(("delete", index), "Sure?")
                .border_color(rgb(BAD))
                .text_color(rgb(BAD))
        } else {
            symbol_button(("delete", index), DELETE).tooltip(tip("Move to the Recycle Bin"))
        };
        [
            symbol_button(("show", index), FOLDER)
                .tooltip(tip(format!("Show file, {}", file_size(saved.bytes))))
                .on_click(move |_, _, cx| cx.reveal_path(&video)),
            delete.on_click(cx.listener(move |home, _, _, cx| home.delete(&target, cx))),
        ]
    }

    fn keep_button(&self, index: usize, saved: &Saved, cx: &Context<Self>) -> Stateful<Div> {
        let kept = saved_game(&self.library(), saved);
        if self.highlights.iter().any(|saved| saved.video == kept) {
            return symbol_button(("keep", index), KEPT)
                .cursor_default()
                .tooltip(tip("This game is in your highlights"));
        }
        let saving = self.saving.as_ref() == Some(&saved.video);
        let game = saved.clone();
        symbol_button(("keep", index), KEEP)
            .when(saving, |button| button.opacity(0.45))
            .tooltip(tip("Save the full game to your highlights"))
            .on_click(cx.listener(move |home, _, _, cx| home.save_game(game.clone(), cx)))
    }

    fn preview_of(
        &self,
        saved: &Saved,
        open: &Preview,
        width: f32,
        scale: f32,
        cx: &Context<Self>,
    ) -> Div {
        let details = &saved.details;
        let reels = REELS.into_iter().enumerate();
        let reels = reels.filter_map(|(index, (show, kind, picture, about))| {
            let count = if show == Show::Multikills {
                multikills(&details.events).len()
            } else {
                details.count(kind)
            };
            (count > 0).then(|| {
                frame(("reel", index))
                    .child(symbol(picture, 15., colour(kind)))
                    .child(mono(13.).child(count.to_string()))
                    .tooltip(tip(format!("{about}, back to back")))
                    .on_click(Self::opener(saved, Opening::Reel(show), cx))
            })
        });
        let reels: Vec<_> = reels.collect();
        let report = &open.report;
        let board = report
            .played()
            .zip(self.emblems.as_ref())
            .map(|(played, emblems)| report.versus(&played, emblems, width, scale));
        div()
            .border_t_1()
            .border_color(rgb(LINE))
            .child(
                div()
                    .px(px(16. * scale))
                    .py(px(10. * scale))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(note("Watch back to back").pr(px(6.)))
                    .children(reels),
            )
            .child(match board {
                Some(board) => board.border_t_1().border_color(rgb(LINE)),
                None => note(
                    "No scoreboard for this game. It comes from the League client \
                              a little after the game ends.",
                )
                .px(px(16. * scale))
                .pb(px(12. * scale)),
            })
    }
}

fn full_score(saved: &Saved, shown: Option<&Shown>, scale: f32) -> Stateful<Div> {
    let details = &saved.details;
    let (kills, deaths, assists) = (
        details.count(Kind::Kill),
        details.count(Kind::Death),
        details.count(Kind::Assist),
    );
    div()
        .id("score")
        .flex_none()
        .w(px(SCORE * scale))
        .flex()
        .child(score(kills, deaths, assists, 17. * scale))
        .tooltip(tip(about_score(kills, deaths, assists, shown)))
}

fn numbers(shown: &Shown, scale: f32) -> Div {
    let facts = [("farm", farm(shown)), ("damage", damage(shown))];
    div()
        .flex_none()
        .w(px(ABOUT_SCORE * scale))
        .flex()
        .gap(px(12. * scale))
        .children(facts.map(|(id, [value, about])| {
            mono(12. * scale)
                .id(id)
                .whitespace_nowrap()
                .text_color(rgb(MUTED))
                .tooltip(tip(about))
                .child(value)
        }))
}

fn name_of(fact: &Fact) -> String {
    let name = fact.tags.join(", ").replace(", Top ", ", ");
    match fact.times {
        ..=1 => name,
        times => format!("{name} ×{times}"),
    }
}

fn pill(id: impl Into<ElementId>, scale: f32) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .h(px(TAG * scale))
        .px(px(9. * scale))
        .flex()
        .items_center()
        .gap(px(5. * scale))
        .rounded_full()
        .whitespace_nowrap()
        .text_size(px(12. * scale))
        .font_weight(FontWeight::MEDIUM)
}

fn tag(index: usize, saved: &Saved, fact: &Fact, scale: f32, cx: &Context<Home>) -> Stateful<Div> {
    let ink = fact.ink();
    let tint = |strength: f32| rgb(ink).opacity(strength);
    let about = if fact.watch.is_some() {
        format!("{}\nClick to watch", fact.text)
    } else {
        fact.text.clone()
    };
    pill(("tag", index), scale)
        .bg(tint(0.14))
        .child(symbol(fact.picture, 14. * scale, ink))
        .child(name_of(fact))
        .tooltip(tip(about))
        .when_some(fact.watch.clone(), |tag, watch| {
            tag.block_mouse_except_scroll()
                .cursor_pointer()
                .hover(|style| style.bg(tint(0.3)))
                .on_click(Home::opener(saved, Opening::At(watch), cx))
        })
}
