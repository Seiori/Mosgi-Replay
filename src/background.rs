use crate::{
    NAME,
    app::{Home, Page, darken_title_bar, window_handle},
    icons::Icons,
    library::{Library, Saved},
    notify,
    space::{highlights_nearly_full, used},
    tray::{self, Wish},
    ui::fonts,
    updates,
    watcher::{Stage, Watcher},
};
use futures::{
    StreamExt,
    channel::mpsc::{self, UnboundedSender},
};
use gpui::{
    App, Bounds, Context, DisplayId, GraphicalEnvironment, QuitMode, Result, Task, TitlebarOptions,
    Window, WindowBounds, WindowHandle, WindowOptions, WindowingRequest, prelude::*, px, size,
};
use std::{
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tray_icon::TrayIcon;
use windows::{
    UI::Notifications::ToastNotification,
    Win32::{
        Foundation::{HANDLE, HWND},
        UI::WindowsAndMessaging::IsIconic,
    },
};

const MINUTE: Duration = Duration::from_secs(60);
const HOUR: Duration = Duration::from_secs(60 * 60);
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

struct Background {
    watcher: Rc<Watcher>,
    stage: Stage,
    busy: Arc<AtomicBool>,
    tray: Option<TrayIcon>,
    wishes: UnboundedSender<Wish>,
    window: Option<WindowHandle<Home>>,
    bounds: WindowBounds,
    display: Option<DisplayId>,
    notification: Option<ToastNotification>,
    _changes: Task<()>,
    _wishes: Task<()>,
    _updates: Option<Task<()>>,
}

pub fn run(library: Library, signals: Vec<(HANDLE, Wish)>, hidden: bool) {
    gpui_platform::application()
        .with_quit_mode(QuitMode::Explicit)
        .with_windowing(WindowingRequest::Headless)
        .run(move |cx: &mut App| {
            cx.text_system()
                .add_fonts(fonts())
                .expect("the built-in fonts load");
            let background = cx.new(|cx| Background::new(library, signals, hidden, cx));
            cx.on_app_quit(move |cx| {
                background.update(cx, |background, _| {
                    background.tray = None;
                    background.watcher.stop();
                });
                async {}
            })
            .detach();
        });
}

impl Background {
    fn new(
        library: Library,
        signals: Vec<(HANDLE, Wish)>,
        hidden: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        let (sender, mut changes) = mpsc::unbounded();
        let (wish, mut wishes) = mpsc::unbounded();
        for (signal, meaning) in signals {
            tray::listen(signal, meaning, wish.clone());
        }
        let tray = tray::add(wish.clone());
        if !hidden || tray.is_none() {
            let _ = wish.unbounded_send(Wish::Open);
        }
        let background = cx.weak_entity();
        cx.on_window_closed(move |cx, _| {
            let _ = background.update(cx, |background, cx| background.closed(cx));
        })
        .detach();
        Self {
            watcher: Rc::new(Watcher::start(library, sender)),
            stage: Stage::default(),
            busy: Arc::new(AtomicBool::new(true)),
            _updates: updates::is_installed().then(|| Self::look_for_updates(cx)),
            tray,
            wishes: wish,
            window: None,
            bounds: WindowBounds::Windowed(Bounds::centered(None, size(px(1280.), px(860.)), cx)),
            display: None,
            notification: None,
            _changes: cx.spawn(async move |this, cx| {
                while changes.next().await.is_some() {
                    if this.update(cx, Self::refresh).is_err() {
                        break;
                    }
                }
            }),
            _wishes: cx.spawn(async move |this, cx| {
                while let Some(wish) = wishes.next().await {
                    if matches!(wish, Wish::Quit) {
                        cx.update(|cx| cx.quit());
                        break;
                    }
                    let Ok((open, opening)) = this.update(cx, |background, cx| {
                        let open = background.window;
                        (open, open.is_none().then(|| background.open(cx)))
                    }) else {
                        break;
                    };
                    let window = match opening {
                        Some(opening) => opening.await.ok(),
                        None => open,
                    };
                    let Some(window) = window else { continue };
                    let _ = window.update(cx, |home, window, cx| {
                        if open.is_some() {
                            home.list_recordings();
                        }
                        if matches!(wish, Wish::Highlights) {
                            home.turn_to(Page::Highlights, cx);
                        }
                        window.activate_window();
                        cx.notify();
                    });
                }
            }),
        }
    }

    fn look_for_updates(cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(MINUTE).await;
                let Ok((library, busy)) = this.update(cx, |background, _| {
                    (background.watcher.library(), background.busy.clone())
                }) else {
                    break;
                };
                if !library.settings.updates || busy.load(Ordering::Relaxed) {
                    continue;
                }
                let folder = library.updates_folder();
                let fetched = cx
                    .background_spawn(async move { updates::fetch(&folder, &busy) })
                    .await;
                let next = if fetched.is_ok() { DAY } else { HOUR };
                if let Ok(update) = fetched {
                    let _ = this.update(cx, |background, cx| {
                        background.watcher.offer(update);
                        background.refresh(cx);
                    });
                }
                cx.background_executor().timer(next).await;
            }
        })
    }

    fn open(&mut self, cx: &mut Context<Self>) -> Task<Result<WindowHandle<Home>>> {
        let screen = GraphicalEnvironment::detect();
        cx.request_windowing(WindowingRequest::Windowed(screen))
            .detach();
        let (background, watcher) = (cx.entity(), self.watcher.clone());
        let options = WindowOptions {
            window_bounds: Some(self.bounds),
            display_id: self.display,
            window_min_size: Some(size(px(1100.), px(600.))),
            titlebar: Some(TitlebarOptions {
                title: Some(NAME.into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        cx.open_window(options, move |window, cx| {
            darken_title_bar(window);
            background.update(cx, |background, cx| background.follow(window, cx));
            cx.new(|cx| Home::new(watcher, window, cx))
        })
    }

    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.window = window.window_handle().downcast();
        cx.observe_window_bounds(window, |background, window, cx| {
            background.measure(window, cx)
        })
        .detach();
        cx.observe_window_visibility(window, |background, _, window, _| {
            if background.tray.is_some() && is_minimized(window) {
                window.remove_window();
            }
        })
        .detach();
    }

    fn measure(&mut self, window: &Window, cx: &App) {
        let bounds = window.window_bounds();
        if !is_minimized(window) && !matches!(bounds, WindowBounds::Fullscreen(_)) {
            self.bounds = bounds;
            self.display = window.display(cx).map(|display| display.id());
        }
    }

    fn closed(&mut self, cx: &mut Context<Self>) {
        self.window = None;
        if self.tray.is_none() {
            cx.quit();
        } else {
            cx.request_windowing(WindowingRequest::Headless).detach();
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let stage = self.watcher.status().stage;
        self.busy.store(!stage.is_idle(), Ordering::Relaxed);
        if let Some(tray) = &self.tray
            && self.stage.title() != stage.title()
        {
            let _ = tray.set_tooltip(Some(format!("{NAME}: {}", stage.title())));
        }
        if self.stage == Stage::Saving && stage != Stage::Saving {
            self.after_a_game();
        }
        self.stage = stage;
        if let Some(window) = self.window {
            let _ = window.update(cx, |home, window, cx| home.refresh(window, cx));
        }
    }

    fn after_a_game(&mut self) {
        let library = self.watcher.library();
        if let Some(Saved { details, .. }) = library.recordings().first() {
            Icons::new(library.icons_folder()).load(details.tracks.iter().map(String::as_str));
        }
        let highlights = library.highlights();
        if library.settings.picks.is_empty()
            || !highlights_nearly_full(&highlights, library.settings.clone())
        {
            return;
        }
        let shown = notify::show(
            "Highlights are nearly full",
            &format!(
                "{:.0} of {} GB used. Delete some, or give them more space.",
                used(&highlights),
                library.settings.highlights_gigabytes
            ),
            &library.notification_picture(),
            self.wishes.clone(),
        );
        self.notification = shown.ok();
    }
}

fn is_minimized(window: &Window) -> bool {
    let handle = window_handle(window);
    handle.is_some_and(|handle| unsafe { IsIconic(HWND(handle as _)) }.as_bool())
}
