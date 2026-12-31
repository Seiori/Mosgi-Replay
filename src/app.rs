use crate::{
    NAME,
    gallery::Sharing,
    highlights::save_game,
    history::Preview,
    icons::Icons,
    library::{Library, Saved, Settings, move_to_bin, save_details},
    listen::Listener,
    pictures::{Art, Drawn, Emblems, Pictures},
    player::{Opening, Player, PlayerEvent},
    recordings::Row,
    report::facts::{Fact, tagged},
    setup::Setup,
    sources::Named,
    space::highlights_nearly_full,
    startup,
    stats::{Matches, Shown},
    stills::Stills,
    symbols::BACK,
    ui::{
        BAD, BODY, CHROME, GAP, LINE, LINE_STRONG, MUTED, SURFACE_2, TEXT, card, clock, logo,
        main_button, mono, note, symbol_button, tip, title,
    },
    watcher::{Stage, Status, Watcher},
};
use gpui::{
    Context, Div, Entity, FontWeight, ListAlignment, ListState, Point, ScrollHandle, Subscription,
    Task, Window, div, prelude::*, px, rgb,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    collections::{BTreeSet, HashMap},
    path::{Path, PathBuf},
    rc::Rc,
};
use windows::Win32::{
    Foundation::{COLORREF, HWND},
    Graphics::Dwm::{DWMWA_CAPTION_COLOR, DwmSetWindowAttribute},
};

pub const TOP_BAR: f32 = 41.;

#[derive(Clone, Copy, PartialEq)]
pub enum Page {
    Recordings,
    Highlights,
    Settings,
}

pub struct Home {
    pub watcher: Rc<Watcher>,
    pub saved: Vec<Saved>,
    pub highlights: Vec<Saved>,
    pub saving: Option<PathBuf>,
    pub chosen: Option<PathBuf>,
    pub preview: Option<Preview>,
    pub tags: HashMap<PathBuf, Vec<Fact>>,
    pub wanted: BTreeSet<&'static str>,
    pub all_filters: bool,
    pub adjusting: bool,
    pub rows: Vec<Row>,
    pub scroll: ListState,
    pub settings_scroll: ScrollHandle,
    pub section: Option<usize>,
    pub deleting: Option<PathBuf>,
    pub sharing: Option<Sharing>,
    pub problem: Option<String>,
    pub pictures: Pictures,
    pub matches: Matches,
    pub emblems: Option<Emblems>,
    pub microphones: Vec<Named>,
    pub usual_microphone: Option<String>,
    pub picking_microphone: bool,
    pub listener: Option<Listener>,
    pub choosing_key: Option<Task<()>>,
    pub setup: Option<Setup>,
    pub icons: Icons,
    pub stills: Stills,
    stage: Stage,
    page: Page,
    player: Option<(Entity<Player>, Subscription)>,
}

pub fn window_handle(window: &Window) -> Option<isize> {
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get()),
        _ => None,
    }
}

pub fn darken_title_bar(window: &Window) {
    if let Some(handle) = window_handle(window) {
        let colour = COLORREF(CHROME);
        let _ = unsafe {
            DwmSetWindowAttribute(
                HWND(handle as _),
                DWMWA_CAPTION_COLOR,
                (&raw const colour).cast(),
                size_of::<COLORREF>() as u32,
            )
        };
    }
}

impl Home {
    pub fn new(watcher: Rc<Watcher>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let library = watcher.library();
        cx.observe_window_activation(window, |_, _, cx| cx.notify())
            .detach();
        let mut home = Self {
            saved: Vec::new(),
            highlights: Vec::new(),
            saving: None,
            chosen: None,
            preview: None,
            tags: HashMap::new(),
            wanted: BTreeSet::new(),
            all_filters: false,
            adjusting: false,
            rows: Vec::new(),
            scroll: ListState::new(0, ListAlignment::Top, px(400.)),
            settings_scroll: ScrollHandle::new(),
            section: None,
            deleting: None,
            sharing: None,
            problem: None,
            pictures: Pictures::default(),
            matches: Matches::default(),
            emblems: None,
            microphones: Vec::new(),
            usual_microphone: None,
            picking_microphone: false,
            listener: None,
            choosing_key: None,
            setup: (!library.settings.is_set_up()).then(Setup::new),
            icons: Icons::new(library.icons_folder()),
            stills: Stills::new(library.stills_folder()),
            stage: watcher.status().stage,
            watcher,
            page: Page::Recordings,
            player: None,
        };
        home.list_microphones();
        home.list_recordings();
        home.draw_stills(cx);
        home
    }

    pub fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let stage = self.watcher.status().stage;
        let ticking = matches!(
            (&self.stage, &stage),
            (Stage::Recording { .. }, Stage::Recording { .. })
        );
        if !ticking {
            self.list_recordings();
            if matches!(stage, Stage::Recording { .. }) {
                self.player = None;
                self.leave_full_screen(window);
            }
            if let Some((player, _)) = &self.player {
                let (player, video) = (player.clone(), player.read(cx).video().to_owned());
                let (shown, art) = self.match_of(&video);
                player.update(cx, |player, cx| player.show_match(shown, art, cx));
            }
        }
        self.stage = stage;
        self.draw_stills(cx);
        cx.notify();
    }

    pub fn highlights_nearly_full(&self) -> bool {
        highlights_nearly_full(&self.highlights, self.settings())
    }

    pub fn draw_stills(&mut self, cx: &mut Context<Self>) {
        if !self.watcher.status().stage.is_idle() {
            return;
        }
        let Some(order) = self.stills.next(&self.highlights) else {
            return;
        };
        let work = cx.background_spawn(async move {
            let drawn = order.draw();
            (order, drawn)
        });
        cx.spawn(async move |home, cx| {
            let (order, drawn) = work.await;
            let _ = home.update(cx, |home, cx| {
                home.stills.finished(&order, drawn);
                home.draw_stills(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn leave_full_screen(&self, window: &Window) {
        if self.player.is_none() && window.is_fullscreen() {
            window.toggle_fullscreen();
        }
    }

    pub fn list_recordings(&mut self) {
        let unfinished = self.watcher.status().unfinished;
        let library = self.library();
        self.saved = library.recordings();
        self.highlights = library.highlights();
        self.saved
            .retain(|saved| Some(&saved.video) != unfinished.as_ref());
        self.load_details();
    }

    fn load_details(&mut self) {
        self.matches.load(&mut self.saved);
        self.matches.load(&mut self.highlights);
        self.fill_results();
        self.tags = self
            .saved
            .iter()
            .map(|saved| {
                let played = self.matches.with_everyone(&saved.video);
                (saved.video.clone(), tagged(&saved.details, played))
            })
            .collect();
        self.forget_old_filters();
        self.stills.list(&self.highlights);
        self.pictures.load(
            champions(&self.saved).chain(champions(&self.highlights)),
            self.matches.art(),
        );
    }

    fn fill_results(&mut self) {
        for clip in &mut self.highlights {
            let (clip, video) = (&mut clip.details, &clip.video);
            if clip.result.is_empty()
                && let Some(game) = self.saved.iter().find(|game| {
                    game.details.started == clip.started && !game.details.result.is_empty()
                })
            {
                clip.result = game.details.result.clone();
                let _ = save_details(video, clip);
            }
        }
    }

    pub fn library(&self) -> Library {
        self.watcher.library()
    }

    pub fn settings(&self) -> Settings {
        self.library().settings
    }

    pub fn change_settings(&mut self, change: impl FnOnce(&mut Settings), cx: &mut Context<Self>) {
        let saved = self.watcher.change_settings(change);
        self.problem = saved
            .err()
            .map(|error| format!("Your settings could not be saved: {error}"));
        cx.notify();
    }

    pub fn start_with_windows(&mut self, on: bool, cx: &mut Context<Self>) {
        let done = if on {
            startup::turn_on()
        } else {
            startup::turn_off()
        };
        self.change_settings(|settings| settings.startup_answered = true, cx);
        if let Err(error) = done {
            self.problem = Some(format!("Windows didn't allow that: {}", error.message()));
        }
    }

    pub fn play(
        &mut self,
        saved: Saved,
        opening: Opening,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pictures
            .load(saved.details.champions(), std::iter::empty());
        let faces = saved
            .details
            .champions()
            .filter_map(|(name, _)| Some((name.to_owned(), self.pictures.champion(name)?)))
            .collect();
        self.icons
            .load(saved.details.tracks.iter().map(String::as_str));
        let icons = saved
            .details
            .tracks
            .iter()
            .filter_map(|source| Some((source.clone(), self.icons.get(source)?)))
            .collect();
        let (shown, art) = self.match_of(&saved.video);
        let home = cx.weak_entity();
        let player = cx.new(|cx| {
            let mut player = Player::new(home, self.library(), saved, faces, icons, window, cx);
            player.show_match(shown, art, cx);
            player.open_at(opening);
            player
        });
        let events = cx.subscribe(&player, |home, player, event, cx| match event {
            PlayerEvent::Closed => {
                home.player = None;
                cx.notify();
            }
            PlayerEvent::VolumeChanged => {
                let player = player.read(cx);
                let (volume, levels) = (player.volume(), player.levels().clone());
                home.change_settings(
                    |settings| {
                        settings.volume = volume;
                        settings.levels = levels;
                    },
                    cx,
                );
            }
        });
        self.player = Some((player, events));
        cx.notify();
    }

    pub fn show_saved(&mut self, problem: Option<String>, cx: &mut Context<Self>) {
        self.problem = problem.filter(|_| self.player.is_none());
        self.list_recordings();
        self.draw_stills(cx);
        cx.notify();
    }

    pub fn match_of(&mut self, video: &Path) -> (Option<Shown>, HashMap<Art, Drawn>) {
        let wanted = self.matches.board_art(video);
        self.pictures
            .load(std::iter::empty(), wanted.iter().copied());
        let art = wanted
            .into_iter()
            .filter_map(|art| Some((art, self.pictures.art(art)?)))
            .collect();
        (self.matches.show(video, &self.pictures), art)
    }

    pub fn save_game(&mut self, saved: Saved, cx: &mut Context<Self>) {
        if self.saving.is_some() {
            return;
        }
        self.saving = Some(saved.video.clone());
        self.problem = None;
        let library = self.library();
        let work = cx.background_spawn(async move { save_game(&library, &saved) });
        cx.spawn(async move |home, cx| {
            let done = work.await;
            let _ = home.update(cx, |home, cx| {
                home.saving = None;
                home.show_saved(done.err(), cx);
            });
        })
        .detach();
        cx.notify();
    }

    pub fn delete(&mut self, saved: &Saved, cx: &mut Context<Self>) {
        self.problem = None;
        if self.deleting.as_ref() == Some(&saved.video) {
            self.deleting = None;
            if !move_to_bin(saved) {
                self.problem = Some("That video could not be deleted.".into());
            }
            self.list_recordings();
        } else {
            self.deleting = Some(saved.video.clone());
        }
        cx.notify();
    }

    pub fn is_on(&self, page: Page) -> bool {
        self.page == page && self.player.is_none()
    }

    pub fn turn_to(&mut self, page: Page, cx: &mut Context<Self>) {
        self.page = page;
        self.player = None;
        self.deleting = None;
        self.all_filters = false;
        self.adjusting = false;
        self.sharing = None;
        self.problem = None;
        self.choosing_key = None;
        self.picking_microphone = false;
        if page == Page::Settings {
            self.settings_scroll.set_offset(Point::default());
            self.section = None;
            self.list_microphones();
        }
        cx.notify();
    }

    fn top_bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let tab = |page: Page, label: &'static str| {
            let chosen = self.page == page;
            div()
                .id(label)
                .h(px(30.))
                .px(px(12.))
                .flex()
                .items_center()
                .rounded(px(9.))
                .border_1()
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .cursor_pointer()
                .map(|tab| {
                    if chosen {
                        tab.bg(rgb(SURFACE_2)).border_color(rgb(LINE_STRONG))
                    } else {
                        tab.border_color(gpui::transparent_black())
                            .text_color(rgb(MUTED))
                            .hover(|style| style.text_color(rgb(TEXT)))
                    }
                })
                .on_click(cx.listener(move |home, _, _, cx| home.turn_to(page, cx)))
                .child(label)
                .when(
                    page == Page::Highlights && self.highlights_nearly_full(),
                    |tab| {
                        tab.gap(px(6.))
                            .child(div().size(px(6.)).rounded_full().bg(rgb(BAD)))
                    },
                )
        };
        let player = self.player.as_ref().map(|(player, _)| player.downgrade());
        let Status { stage, update, .. } = self.watcher.status();
        let update = update.filter(|_| stage.is_idle() && self.settings().updates);
        let update = update.map(|update| {
            main_button("update", None, "Update ready")
                .h(px(28.))
                .tooltip(tip(format!(
                    "Version {}\nThe app closes, updates and opens again",
                    update.version
                )))
                .on_click(
                    cx.listener(move |home, _, _, cx| match update.install(false) {
                        Ok(()) => cx.quit(),
                        Err(error) => {
                            home.problem =
                                Some(format!("The update could not be started: {error}"));
                            cx.notify();
                        }
                    }),
                )
        });
        let status = div()
            .id("status")
            .flex()
            .items_center()
            .gap(px(8.))
            .tooltip(tip(about(&stage)))
            .child(div().size(px(8.)).rounded_full().bg(rgb(stage.colour())))
            .child(note(stage.title()))
            .when_some(recorded(&stage), |status, seconds| {
                status.child(mono(12.).child(clock(seconds)))
            });
        let back = player.map(|player| {
            symbol_button("back", BACK)
                .h(px(30.))
                .mr(px(-14.))
                .tooltip(tip("Back (Esc)"))
                .on_click(move |_, window, cx| {
                    let _ = player.update(cx, |player, cx| player.close(window, cx));
                })
        });
        div()
            .flex_none()
            .h(px(TOP_BAR))
            .px(px(12.))
            .flex()
            .items_center()
            .gap(px(28.))
            .children(back)
            .bg(rgb(CHROME))
            .border_b_1()
            .border_color(rgb(LINE))
            .child(
                title(17.)
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .font_weight(FontWeight::BOLD)
                    .child(logo(26.))
                    .child(NAME),
            )
            .when(self.setup.is_none(), |bar| {
                bar.child(
                    div()
                        .flex()
                        .gap(px(4.))
                        .child(tab(Page::Recordings, "Recordings"))
                        .child(tab(Page::Highlights, "Highlights"))
                        .child(tab(Page::Settings, "Settings")),
                )
            })
            .child(
                div()
                    .ml_auto()
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .children(update)
                    .child(status),
            )
    }

    fn notice(&self) -> Option<Div> {
        let problem = self.problem.clone().or(self.watcher.status().problem)?;
        Some(
            card()
                .flex_none()
                .mx(px(GAP))
                .mt(px(GAP))
                .px(px(16.))
                .py(px(11.))
                .text_size(px(13.))
                .text_color(rgb(BAD))
                .child(problem),
        )
    }
}

impl Render for Home {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.listen_while_shown(window, cx);
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(gpui::black())
            .text_color(rgb(TEXT))
            .text_size(px(14.))
            .font_family(BODY)
            .map(|view| match (&self.player, self.page) {
                (Some((player, _)), _) => view
                    .when(!window.is_fullscreen(), |view| view.child(self.top_bar(cx)))
                    .child(div().flex_1().min_h_0().child(player.clone())),
                (None, page) => {
                    let size = window.viewport_size();
                    if page == Page::Recordings {
                        self.follow_choice();
                    }
                    let view = view.child(self.top_bar(cx)).children(self.notice());
                    match page {
                        _ if let Some(setup) = &self.setup => {
                            view.child(self.setup_page(setup, cx))
                        }
                        Page::Recordings => view.child(self.recordings_page(size, cx)),
                        Page::Highlights => view.child(self.highlights_page(size, cx)),
                        Page::Settings => view.child(self.settings_page(cx)),
                    }
                }
            })
    }
}

fn recorded(stage: &Stage) -> Option<u64> {
    match stage {
        Stage::Recording { seconds, .. } => Some(*seconds),
        _ => None,
    }
}

fn about(stage: &Stage) -> String {
    match stage {
        Stage::TestingEncoders => "Testing this PC".into(),
        Stage::NoEncoder => "No working video encoder was found on this PC".into(),
        Stage::Waiting => "Starts by itself when you enter a League game".into(),
        Stage::Loading => "Waiting for the loading screen to finish".into(),
        Stage::Watching => "This is a replay or a game you're watching".into(),
        Stage::Saving => "Finishing the video".into(),
        Stage::Recording { moments, .. } => {
            format!("You can close this window and it keeps recording\nEvents so far: {moments}")
        }
    }
}

fn champions(saved: &[Saved]) -> impl Iterator<Item = (&str, &str)> {
    saved.iter().map(|saved| {
        let details = &saved.details;
        (details.champion.as_str(), details.champion_key.as_str())
    })
}
