mod board;
mod chart;
mod controls;
mod fights;
pub mod gold;
mod moments;
pub mod mpv;
mod reel;
mod sound;
mod surface;
mod timeline;
mod volume;
mod zoom;

use crate::{
    app::{Home, TOP_BAR, window_handle},
    highlights::{AFTER_MOMENT, BEFORE_MOMENT, FULL_GAME, is_saved, save_clip, save_game},
    library::{Library, NORMAL, Saved},
    pictures::{Art, Drawn},
    report::{Report, Watch},
    share::{LONGEST, put_on_clipboard, small_copy},
    stats::Shown,
    ui::{ACTIVE, CHROME, GAP, card, scale},
};
pub use fights::multikills;
use futures::{StreamExt, channel::mpsc};
use gpui::{
    Bounds, Context, Entity, EventEmitter, FocusHandle, Image, KeyDownEvent, MouseButton,
    MouseMoveEvent, Pixels, Size, Subscription, Task, WeakEntity, Window, canvas, div, prelude::*,
    px, rgb,
};
pub use moments::{Show, badge};
use mpv::Mpv;
use reel::Reel;
use std::{
    cell::Cell,
    collections::{BTreeMap, HashMap},
    mem,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::Duration,
};
use surface::Surface;
use timeline::{RULER, Room};
pub use zoom::View;

const LEAD_IN: f64 = 5.;
const SHORTEST_CLIP: f64 = 1.;
const LOUDEST: u32 = 400;
const LOUDEST_SOURCE: u32 = 200;
const PADDING: f32 = 16.;
const CHART: f32 = 0.13;
const CLIP_CHART: f32 = 18.;
const LEAST_CHART: f32 = 120.;
const MOST_CHART: f32 = 260.;
const BUTTONS: f32 = 60.;
const FASTEST_DRAWING: f64 = 1. / 60.;
const SLOWEST_DRAWING: f64 = 0.1;
const NARROWEST_SIDE: f32 = 340.;

#[derive(Clone)]
pub enum Opening {
    Video,
    Reel(Show),
    At(Watch),
}

pub enum PlayerEvent {
    Closed,
    VolumeChanged,
}

#[derive(Clone, Copy)]
enum Held {
    Playhead(f64),
    ClipStart(f64),
    ClipEnd(f64),
    View(f64),
    Volume,
    Level(usize),
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Events,
    Match,
    Sound,
}

enum ClipState {
    Idle,
    Working(&'static str),
    Done(&'static str, PathBuf),
    Failed(String),
}

pub struct Player {
    library: Library,
    kept: bool,
    mpv: Result<Mpv, String>,
    surface: Option<Rc<Surface>>,
    saved: Saved,
    faces: HashMap<String, Arc<Image>>,
    icons: HashMap<String, Arc<Image>>,
    shown: Option<Shown>,
    art: HashMap<Art, Drawn>,
    pointed: Option<f64>,
    timeline: Rc<Cell<Bounds<Pixels>>>,
    held: Option<Held>,
    zoom: f64,
    from: f64,
    followed: f64,
    show: Show,
    champion: Option<String>,
    volume: u32,
    heard_at: u32,
    levels: BTreeMap<String, u32>,
    before_mute: BTreeMap<String, u32>,
    tab: Tab,
    reel: Option<Reel>,
    opening: Opening,
    page: Option<(Entity<Report>, Subscription)>,
    resume: bool,
    slider: Rc<Cell<Bounds<Pixels>>>,
    volume_slider: Rc<Cell<Bounds<Pixels>>>,
    clip_start: Option<f64>,
    clip_end: Option<f64>,
    clip: ClipState,
    focus: FocusHandle,
    home: WeakEntity<Home>,
    _changes: Task<()>,
}

impl EventEmitter<PlayerEvent> for Player {}

impl Player {
    pub fn new(
        home: WeakEntity<Home>,
        library: Library,
        saved: Saved,
        faces: HashMap<String, Arc<Image>>,
        icons: HashMap<String, Arc<Image>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let volume = library.settings.volume;
        let levels = library.settings.levels.clone();
        let heard = saved.details.heard(&levels);
        let (sender, mut changes) = mpsc::unbounded();
        let mut surface = None;
        let mpv = open(window).and_then(|opened| {
            let opened = surface.insert(Rc::new(opened));
            Mpv::play(
                opened.window(),
                &saved.video.to_string_lossy(),
                &heard,
                sender,
            )
        });
        if let Ok(mpv) = &mpv {
            mpv.set_volume(volume);
        }
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Self {
            kept: !saved.details.highlight.is_empty() || is_saved(&library, &saved),
            library,
            show: Show::Everyone,
            champion: None,
            mpv,
            surface,
            saved,
            faces,
            icons,
            shown: None,
            art: HashMap::new(),
            pointed: None,
            timeline: Rc::default(),
            held: None,
            zoom: 1.,
            from: 0.,
            followed: 0.,
            volume,
            heard_at: if volume == 0 { NORMAL } else { volume },
            levels,
            before_mute: BTreeMap::new(),
            tab: Tab::Events,
            reel: None,
            opening: Opening::Video,
            page: None,
            resume: false,
            slider: Rc::default(),
            volume_slider: Rc::default(),
            clip_start: None,
            clip_end: None,
            clip: ClipState::Idle,
            focus,
            home,
            _changes: cx.spawn(async move |this, cx| {
                while changes.next().await.is_some() {
                    while changes.try_recv().is_ok() {}
                    let done = this.update(cx, |player, cx| {
                        player.begin(cx);
                        player.follow();
                        player.follow_reel(cx);
                        cx.notify();
                        player.next_drawing()
                    });
                    let Ok(next) = done else { break };
                    cx.background_executor().timer(next).await;
                }
            }),
        }
    }

    fn next_drawing(&self) -> Duration {
        let across = f64::from(self.timeline.get().size.width).max(1.);
        Duration::from_secs_f64(
            (self.view().length / across).clamp(FASTEST_DRAWING, SLOWEST_DRAWING),
        )
    }

    pub fn video(&self) -> &Path {
        &self.saved.video
    }

    fn is_clip(&self) -> bool {
        !matches!(self.saved.details.highlight.as_str(), "" | FULL_GAME)
    }

    pub fn open_at(&mut self, opening: Opening) {
        if let Opening::Reel(show) = opening {
            self.show = show;
        }
        self.opening = opening;
    }

    fn begin(&mut self, cx: &mut Context<Self>) {
        if self.duration() <= 0. {
            return;
        }
        match mem::replace(&mut self.opening, Opening::Video) {
            Opening::Video => {}
            Opening::Reel(_) => {
                let reel = self.shown_reel();
                self.start_reel(reel, cx);
            }
            Opening::At(watch) => self.watch(&watch, cx),
        }
    }

    fn watch(&mut self, watch: &Watch, cx: &mut Context<Self>) {
        self.leave_page(cx);
        match watch {
            Watch::Fight(seconds) => {
                let video = self.saved.details.video_time(*seconds);
                self.open_fight(video, video, cx);
                self.set_paused(false);
            }
            Watch::Moment(video) => {
                self.stop_reel(cx);
                self.seek(*video);
                self.set_paused(false);
            }
            Watch::Reel(moments) => {
                let reel = self.game_reel(moments);
                self.start_reel(reel, cx);
            }
        }
    }

    fn on_page(&self) -> bool {
        self.page.is_some()
    }

    fn open_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.has_board() {
            return;
        }
        if window.is_fullscreen() {
            window.toggle_fullscreen();
        }
        let details = self.saved.details.clone();
        let (shown, art) = (self.shown.clone(), self.art.clone());
        let face = self.faces.get(&details.champion).cloned();
        let report = cx.new(|cx| {
            let report = Report::new(details, shown, art, face);
            report.load_map(cx);
            report
        });
        let watch = cx.subscribe(&report, |player, _, watch, cx| player.watch(watch, cx));
        self.page = Some((report, watch));
        self.pointed = None;
        self.resume = self.mpv.as_ref().is_ok_and(|mpv| !mpv.state().paused);
        self.set_paused(true);
        cx.notify();
    }

    fn leave_page(&mut self, cx: &mut Context<Self>) {
        self.page = None;
        self.pointed = None;
        cx.notify();
    }

    fn back_to_video(&mut self, cx: &mut Context<Self>) {
        self.leave_page(cx);
        self.set_paused(!self.resume);
    }

    pub fn show_match(
        &mut self,
        shown: Option<Shown>,
        art: HashMap<Art, Drawn>,
        cx: &mut Context<Self>,
    ) {
        if let Some(shown) = &shown {
            shown.played.fill_result(&mut self.saved.details);
        }
        self.shown = shown;
        self.art = art;
        cx.notify();
    }

    fn position(&self) -> f64 {
        self.mpv.as_ref().map_or(0., |mpv| mpv.state().position)
    }

    fn duration(&self) -> f64 {
        self.mpv
            .as_ref()
            .map_or(0., |mpv| mpv.state().duration)
            .max(0.)
    }

    fn seek(&mut self, seconds: f64) {
        self.reveal(seconds);
        self.preview(seconds, true);
    }

    fn preview(&self, seconds: f64, exact: bool) {
        if let Ok(mpv) = &self.mpv {
            mpv.seek(seconds, exact);
        }
    }

    fn set_paused(&self, paused: bool) {
        if let Ok(mpv) = &self.mpv {
            mpv.set_paused(paused);
        }
    }

    fn toggle_pause(&self) {
        if let Ok(mpv) = &self.mpv {
            mpv.toggle_pause();
        }
    }

    fn drag(&mut self, x: Pixels, cx: &mut Context<Self>) {
        let Some(held) = self.held else {
            return;
        };
        let pointed = self.seconds_at(x);
        match held {
            Held::Playhead(_) => {
                self.held = Some(Held::Playhead(pointed));
                self.preview(pointed, self.is_zoomed());
            }
            Held::ClipStart(offset) => {
                let latest = self.clip_end.unwrap_or(self.duration()) - SHORTEST_CLIP;
                let start = (pointed + offset).min(latest).max(0.);
                self.clip_start = Some(start);
                self.preview(start, true);
            }
            Held::ClipEnd(offset) => {
                let earliest = self.clip_start.unwrap_or(0.) + SHORTEST_CLIP;
                let end = (pointed + offset).max(earliest).min(self.duration());
                self.clip_end = Some(end);
                self.preview(end, true);
            }
            Held::View(offset) => self.from = self.overview_seconds(x) - offset,
            Held::Volume => self.drag_volume(x),
            Held::Level(source) => self.set_level(source, x),
        }
        cx.notify();
    }

    fn let_go(&mut self, cx: &mut Context<Self>) {
        match self.held.take() {
            Some(Held::Playhead(seconds)) => {
                self.reel = None;
                self.seek(seconds);
            }
            Some(Held::Volume) => self.keep_volume(cx),
            Some(Held::Level(_)) => {
                self.use_levels(cx);
                self.keep_volume(cx);
            }
            _ => return,
        }
        cx.notify();
    }

    fn open_fight(&mut self, from: f64, to: f64, cx: &mut Context<Self>) {
        self.select(from, to, cx);
        self.seek(from - LEAD_IN);
        self.reveal(from);
    }

    fn select(&mut self, from: f64, to: f64, cx: &mut Context<Self>) {
        self.reel = None;
        self.clip_start = Some((from - BEFORE_MOMENT).max(0.));
        self.clip_end = Some((to + AFTER_MOMENT).min(self.duration()));
        self.clip = ClipState::Idle;
        cx.notify();
    }

    fn step_moment(&mut self, forward: bool, cx: &mut Context<Self>) {
        if self.is_clip() || self.step_reel(forward, cx) {
            return;
        }
        let here = self.position() + LEAD_IN;
        let fights = self.shown_fights();
        let mut spans = fights
            .iter()
            .map(|fight| (fight[0].seconds, fight[fight.len() - 1].seconds));
        let next = if forward {
            spans.find(|(from, _)| *from > here + 0.5)
        } else {
            spans.rfind(|(from, _)| *from < here - 1.5)
        };
        if let Some((from, to)) = next {
            self.open_fight(from, to, cx);
        }
    }

    fn set_start(&mut self, cx: &mut Context<Self>) {
        let here = self.position();
        self.reel = None;
        self.clip_start = Some(here);
        if self.clip_end.is_some_and(|end| end < here + SHORTEST_CLIP) {
            self.clip_end = None;
        }
        self.clip = ClipState::Idle;
        cx.notify();
    }

    fn set_end(&mut self, cx: &mut Context<Self>) {
        let here = self.position();
        self.reel = None;
        self.clip_end = Some(here);
        if self
            .clip_start
            .is_some_and(|start| start > here - SHORTEST_CLIP)
        {
            self.clip_start = None;
        }
        self.clip = ClipState::Idle;
        cx.notify();
    }

    fn selection(&self) -> Option<(f64, f64)> {
        let (start, end) = (self.clip_start?, self.clip_end?);
        (end - start >= SHORTEST_CLIP).then_some((start, end))
    }

    fn save_clip(&mut self, cx: &mut Context<Self>) {
        let Some((start, end)) = self.selection() else {
            return;
        };
        let levels = self.saved.details.heard(&self.levels);
        self.save(
            move |library, saved| save_clip(library, saved, start, end, &levels),
            cx,
        );
    }

    fn save_game(&mut self, cx: &mut Context<Self>) {
        self.save(save_game, cx);
    }

    fn save(
        &mut self,
        work: impl FnOnce(&Library, &Saved) -> Result<PathBuf, String> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let finish = |clip| ClipState::Done("Saved to Highlights", clip);
        self.work("Saving...", work, finish, cx);
    }

    fn shareable(&self) -> Option<(f64, f64)> {
        let (start, end) = self.selection().unwrap_or((0., self.duration()));
        (SHORTEST_CLIP..=LONGEST)
            .contains(&(end - start))
            .then_some((start, end))
    }

    fn share(&mut self, cx: &mut Context<Self>) {
        let Some((start, end)) = self.shareable() else {
            return;
        };
        let levels = self.saved.details.heard(&self.levels);
        self.work(
            "Making a small copy...",
            move |_, saved| small_copy(saved, start, end, &levels),
            |copy| match put_on_clipboard(&copy) {
                Ok(()) => ClipState::Done("Copied, ready to paste", copy),
                Err(error) => ClipState::Failed(error.message()),
            },
            cx,
        );
    }

    fn work(
        &mut self,
        doing: &'static str,
        work: impl FnOnce(&Library, &Saved) -> Result<PathBuf, String> + Send + 'static,
        finish: impl FnOnce(PathBuf) -> ClipState + 'static,
        cx: &mut Context<Self>,
    ) {
        if matches!(self.clip, ClipState::Working(_)) {
            return;
        }
        self.clip = ClipState::Working(doing);
        let (library, saved) = (self.library.clone(), self.saved.clone());
        let work = cx.background_spawn(async move { work(&library, &saved) });
        let home = self.home.clone();
        cx.spawn(async move |this, cx| {
            let done = work.await.map_or_else(ClipState::Failed, finish);
            let problem = match &done {
                ClipState::Failed(problem) => Some(problem.clone()),
                _ => None,
            };
            let _ = this.update(cx, |player, cx| {
                player.clip = done;
                player.kept |= is_saved(&player.library, &player.saved);
                cx.notify();
            });
            let _ = home.update(cx, |home, cx| home.show_saved(problem, cx));
        })
        .detach();
        cx.notify();
    }

    fn use_levels(&mut self, cx: &mut Context<Self>) {
        if let Ok(mpv) = &self.mpv {
            mpv.set_levels(&self.saved.details.heard(&self.levels));
        }
        cx.notify();
    }

    fn keep_volume(&mut self, cx: &mut Context<Self>) {
        cx.emit(PlayerEvent::VolumeChanged);
        cx.notify();
    }

    pub fn volume(&self) -> u32 {
        self.volume
    }

    pub fn levels(&self) -> &BTreeMap<String, u32> {
        &self.levels
    }

    fn toggle_wide(&mut self, window: &mut Window) {
        if !window.is_fullscreen() && self.tab == Tab::Sound {
            self.tab = Tab::Events;
        }
        window.toggle_fullscreen();
    }

    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.on_page() {
            self.back_to_video(cx);
            return;
        }
        if window.is_fullscreen() {
            window.toggle_fullscreen();
        }
        cx.emit(PlayerEvent::Closed);
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let step = if event.keystroke.modifiers.shift {
            1.
        } else {
            5.
        };
        if self.on_page() {
            if matches!(event.keystroke.key.as_str(), "escape" | "m") {
                self.back_to_video(cx);
            }
            return;
        }
        match event.keystroke.key.as_str() {
            "space" => self.toggle_pause(),
            "left" => self.seek((self.position() - step).max(0.)),
            "right" => self.seek((self.position() + step).min(self.duration())),
            "up" => self.step_moment(false, cx),
            "down" => self.step_moment(true, cx),
            "i" => self.set_start(cx),
            "o" => self.set_end(cx),
            "s" => self.save_clip(cx),
            "c" => self.share(cx),
            "f" => self.toggle_wide(window),
            "m" if !self.is_clip() => self.open_page(window, cx),
            "escape" if window.is_fullscreen() => self.toggle_wide(window),
            "escape" => self.close(window, cx),
            _ => {}
        }
    }
}

impl Render for Player {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = self.page.as_ref().map(|(report, _)| {
            let size = window.viewport_size();
            let (across, down): (f32, f32) = (size.width.into(), size.height.into());
            let room = [across - GAP * 2., down - TOP_BAR - GAP * 2.];
            let page = report.update(cx, |report, cx| report.page(room, scale(size), cx));
            div().size_full().p(px(GAP)).child(page)
        });
        if let (Some(_), Some(surface)) = (&page, &self.surface) {
            surface.hide();
        }
        let surface = self.surface.clone();
        let wide = window.is_fullscreen();
        let layout = self.layout(window.viewport_size(), wide);
        let video = div()
            .id("video")
            .on_click(cx.listener(|player, _, _, _| player.toggle_pause()))
            .children(surface.map(|surface| {
                canvas(
                    move |bounds, window, _| surface.place(bounds, window.scale_factor()),
                    |_, _, _, _| {},
                )
                .size_full()
            }));
        div()
            .size_full()
            .flex()
            .flex_col()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .on_mouse_move(cx.listener(|player, event: &MouseMoveEvent, _, cx| {
                if event.pressed_button != Some(MouseButton::Left) {
                    player.let_go(cx);
                } else {
                    player.drag(event.position.x, cx);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|player, _, _, cx| player.let_go(cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|player, _, _, cx| player.let_go(cx)),
            )
            .map(|view| {
                if let Some(page) = page {
                    view.child(page)
                } else if wide {
                    let side =
                        (self.tab == Tab::Sound).then(|| self.side(NARROWEST_SIDE, wide, cx));
                    view.child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .flex()
                            .child(video.flex_1().min_w_0().h_full())
                            .children(side),
                    )
                    .child(
                        div().flex_none().bg(rgb(CHROME)).child(self.controls(
                            wide,
                            layout.room,
                            cx,
                        )),
                    )
                } else {
                    view.child(
                        div()
                            .size_full()
                            .p(px(GAP))
                            .flex()
                            .gap(px(GAP))
                            .child(
                                div()
                                    .flex_none()
                                    .w(px(layout.width))
                                    .flex()
                                    .flex_col()
                                    .gap(px(GAP))
                                    .child(if self.is_clip() {
                                        video.flex_1().min_h_0().w_full()
                                    } else {
                                        video.flex_none().w_full().h(px(layout.height))
                                    })
                                    .child(card().flex_none().child(self.controls(
                                        wide,
                                        layout.room,
                                        cx,
                                    ))),
                            )
                            .when(!self.is_clip(), |view| {
                                view.child(self.side(layout.side, wide, cx))
                            }),
                    )
                }
            })
    }
}

#[derive(Clone, Copy)]
struct Layout {
    width: f32,
    height: f32,
    side: f32,
    room: Room,
}

impl Player {
    fn layout(&self, window: Size<Pixels>, wide: bool) -> Layout {
        let (across, down): (f32, f32) = (window.width.into(), window.height.into());
        let details = &self.saved.details;
        let shape = if details.height > 0 {
            details.width as f32 / details.height as f32
        } else {
            16. / 9.
        };
        if self.is_clip() {
            let edges = if wide { 0. } else { GAP * 2. + 2. };
            return Layout {
                width: across - GAP * 2.,
                height: 0.,
                side: 0.,
                room: Room {
                    width: across - edges - PADDING * 2.,
                    chart: CLIP_CHART,
                },
            };
        }
        let chart = (down * CHART).max(LEAST_CHART).floor();
        let free = down - TOP_BAR - GAP * 3. - chart - RULER - BUTTONS;
        let width = (across - GAP * 3. - NARROWEST_SIDE)
            .min(free * shape)
            .floor();
        let height = (width / shape).round();
        Layout {
            width,
            height,
            side: across - GAP * 3. - width,
            room: if wide {
                Room {
                    width: across - PADDING * 2.,
                    chart,
                }
            } else {
                Room {
                    width: width - PADDING * 2. - 2.,
                    chart: (chart + free - height).floor().min(MOST_CHART),
                }
            },
        }
    }
}

pub fn share_in(bounds: Bounds<Pixels>, x: Pixels) -> f64 {
    ((x - bounds.left()) / bounds.size.width)
        .clamp(0., 1.)
        .into()
}

fn open(window: &Window) -> Result<Surface, String> {
    let handle = window_handle(window).ok_or("the window can't show video")?;
    Surface::new(handle).map_err(|error| error.message())
}
