use crate::{
    client::{Client, Missing},
    feed::{self, Feed},
    game::{GAME, find_window},
    library::{
        Details, Library, Moment, Saved, Settings, match_file, remove_details, save_details,
        save_match,
    },
    live::{Kind, LiveGame, Player, Snapshot},
    mark::{self, MarkKey},
    picks::save_picked,
    record::{
        Recording, Target,
        encoder::{self, EncoderChoice},
        wait,
    },
    sources::sources,
    ui::{ACCENT, BAD, GOOD, MUTED},
    updates::Update,
};
use futures::channel::mpsc::UnboundedSender;
use serde_json::Value;
use std::{
    cell::Cell,
    collections::{HashSet, VecDeque},
    io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const AFTER_THE_END: f64 = 8.;
const FURTHEST_DRIFT: f64 = 1.;
const LOADED: f64 = 0.1;
const REACTION: f64 = 5.;
const FREE_TO_START: u64 = 5;
const FREE_TO_CONTINUE: u64 = 1;
const TRIES: u32 = 40;
const BETWEEN_TRIES: Duration = Duration::from_secs(15);
const AFTER_A_GAME: Duration = Duration::from_secs(300);

const SESSION: &str = "lol-gameflow/v1/session";
const CHAMP_SELECT: &str = "lol-champ-select/v1/session";
const LOBBY: &str = "lol-lobby/v2/lobby";
const RANK: &str = "lol-ranked/v1/current-ranked-stats";
const RANK_CHANGE: &str = "lol-ranked/v1/current-lp-change-notification";
const END: &str = "lol-end-of-game/v1/eog-stats-block";

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Stage {
    #[default]
    TestingEncoders,
    NoEncoder,
    Waiting,
    Loading,
    Watching,
    Recording {
        champion: String,
        seconds: u64,
        moments: usize,
    },
    Saving,
}

impl Stage {
    pub fn title(&self) -> String {
        match self {
            Self::TestingEncoders => "Getting ready".into(),
            Self::NoEncoder => "Can't record".into(),
            Self::Waiting => "Ready to record".into(),
            Self::Loading => "Game found".into(),
            Self::Watching => "Not recording".into(),
            Self::Recording { champion, .. } => format!("Recording {champion}"),
            Self::Saving => "Saving".into(),
        }
    }

    pub fn is_idle(&self) -> bool {
        matches!(self, Self::Waiting | Self::NoEncoder)
    }

    pub fn colour(&self) -> u32 {
        match self {
            Self::Waiting => GOOD,
            Self::Loading | Self::Saving => ACCENT,
            Self::NoEncoder | Self::Recording { .. } => BAD,
            Self::TestingEncoders | Self::Watching => MUTED,
        }
    }
}

#[derive(Clone, Default)]
pub struct Status {
    pub stage: Stage,
    pub encoder: String,
    pub speed: f64,
    pub problem: Option<String>,
    pub unfinished: Option<PathBuf>,
    pub update: Option<Update>,
}

pub struct Watcher {
    library: Arc<Mutex<Library>>,
    status: Arc<Mutex<Status>>,
    quit: Arc<AtomicBool>,
    thread: Cell<Option<JoinHandle<()>>>,
}

struct Worker {
    library: Arc<Mutex<Library>>,
    status: Arc<Mutex<Status>>,
    quit: Arc<AtomicBool>,
    changed: UnboundedSender<()>,
    live: LiveGame,
    client: Client,
}

struct Story {
    details: Details,
    seen: HashSet<i64>,
    last: Option<(f64, f64)>,
    end: Option<f64>,
}

struct Unsaved {
    video: PathBuf,
    game: u64,
    tries: u32,
    next: Instant,
}

impl Watcher {
    pub fn start(library: Library, changed: UnboundedSender<()>) -> Self {
        let library = Arc::new(Mutex::new(library));
        let status = Arc::new(Mutex::new(Status::default()));
        let quit = Arc::new(AtomicBool::new(false));
        let worker = Worker {
            library: library.clone(),
            status: status.clone(),
            quit: quit.clone(),
            changed,
            live: LiveGame::new(),
            client: Client::new(),
        };
        Self {
            library,
            status,
            quit,
            thread: Cell::new(Some(thread::spawn(move || worker.run()))),
        }
    }

    pub fn status(&self) -> Status {
        self.status.lock().unwrap().clone()
    }

    pub fn library(&self) -> Library {
        self.library.lock().unwrap().clone()
    }

    pub fn offer(&self, update: Option<Update>) {
        self.status.lock().unwrap().update = update;
    }

    pub fn change_settings(&self, change: impl FnOnce(&mut Settings)) -> io::Result<()> {
        let mut library = self.library.lock().unwrap();
        change(&mut library.settings);
        library.save_settings()
    }

    pub fn stop(&self) {
        self.quit.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Worker {
    fn run(&self) {
        let mut choice = loop {
            match encoder::find_best() {
                Ok(Some(choice)) => break choice,
                Ok(None) => {}
                Err(error) => self.problem(error.message()),
            }
            self.show(Stage::NoEncoder);
            self.pause(600);
            if self.quitting() {
                return;
            }
        };
        self.change(|status| {
            status.problem = None;
            status.speed = choice.speed;
            status.encoder = if choice.hardware {
                choice.graphics_card.clone()
            } else {
                "Processor".into()
            }
        });
        let mut feed = Feed::default();
        let mut ended = None;
        let mut unsaved = self.unsaved_matches();
        while !self.quitting() {
            let Some(target) = find_window(GAME) else {
                self.show(Stage::Waiting);
                self.save_a_match(&mut unsaved);
                self.follow_client(&mut feed, ended);
                self.pause(20);
                continue;
            };
            match self.live.read() {
                Some(snapshot) if over(&snapshot) => self.show(Stage::Waiting),
                Some(snapshot) if snapshot.seconds < LOADED => self.show(Stage::Loading),
                Some(Snapshot {
                    player: Some(player),
                    mode,
                    ..
                }) => {
                    let recorded = self.record(target, &mut choice, player, mode, &mut feed);
                    ended = Some(Instant::now());
                    if let Err(problem) = recorded {
                        self.problem(problem);
                        self.show(Stage::Waiting);
                        self.pause(50);
                    }
                    unsaved = self.unsaved_matches();
                }
                Some(_) => self.show(Stage::Watching),
                None => self.show(Stage::Loading),
            }
            self.pause(10);
        }
    }

    fn record(
        &self,
        target: Target,
        choice: &mut EncoderChoice,
        player: Player,
        mode: String,
        feed: &mut Feed,
    ) -> Result<(), String> {
        let library = self.library();
        let (video, started) = library
            .new_video(&player.champion)
            .map_err(|error| format!("The recordings folder can't be used: {error}"))?;
        if !library.has_free(FREE_TO_START) {
            return Err(format!(
                "This game isn't being recorded: the drive has less than {FREE_TO_START} GB free. \
                 Make some room, or pick another folder in Settings."
            ));
        }
        let format = library.settings.format();
        let sources = sources(target.process, library.settings.microphone.as_ref());
        let recording = match Recording::start(target, choice, format, sources, &video) {
            Ok(recording) => recording,
            Err(error) => {
                if let Ok(Some(found)) = encoder::find_best() {
                    *choice = found;
                }
                return Err(format!("Recording could not start: {}", error.message()));
            }
        };
        let mut story = Story::new(Details {
            started,
            champion: player.champion.clone(),
            champion_key: player.key,
            player: player.name,
            mode,
            width: recording.video.size.width,
            height: recording.video.size.height,
            rate: recording.video.rate,
            encoder: choice.name.clone(),
            tracks: recording.tracks(),
            ..Details::default()
        });
        self.change(|status| {
            status.unfinished = Some(video.clone());
            status.problem = (!recording.missing.is_empty()).then(|| {
                format!(
                    "No sound yet from: {}. It keeps trying while you play.",
                    recording.missing.join(", ")
                )
            });
        });
        self.keep(&video, &story.details);
        if let Err(error) = feed.save_beside(&video) {
            self.problem(format!("The game's numbers can't be saved: {error}"));
        }
        self.ask_client(feed, &[("rank", RANK)]);
        let mark_key = library.settings.mark_key.and_then(|key| {
            MarkKey::listen(key)
                .map_err(|_| {
                    self.problem(format!(
                        "Another program uses {}, so it can't mark moments. \
                         Pick another key in Settings.",
                        mark::name(key)
                    ));
                })
                .ok()
        });
        while !self.quitting()
            && !recording.ended()
            && library.has_free(FREE_TO_CONTINUE)
            && story.end.is_none_or(|end| recording.position() < end)
        {
            if story.details.game_id.is_none()
                && let Some(session) = self.client.read(SESSION)
            {
                story.details.game_id =
                    session["gameData"]["gameId"].as_u64().filter(|id| *id != 0);
                self.note(feed, "session", Some(recording.position()), &session);
            }
            let tracks = recording.tracks();
            if tracks != story.details.tracks {
                story.details.tracks = tracks;
                self.keep(&video, &story.details);
            }
            let before = recording.position();
            if let Some(snapshot) = self.live.read() {
                let after = recording.position();
                let video_time = (before + after) / 2.;
                self.note(feed, "game", Some(video_time), &snapshot.everything);
                if story.add(snapshot, video_time) {
                    story.details.seconds = after;
                    self.keep(&video, &story.details);
                }
            }
            self.show(Stage::Recording {
                champion: player.champion.clone(),
                seconds: recording.position() as u64,
                moments: story.details.events.len(),
            });
            for _ in 0..10 {
                if !self.quitting() && !recording.ended() {
                    wait(100);
                }
                if mark_key.as_ref().is_some_and(MarkKey::pressed) {
                    story.mark(recording.position());
                    self.keep(&video, &story.details);
                    mark::confirm();
                }
            }
        }
        drop(mark_key);
        self.change(|status| status.problem = None);
        self.show(Stage::Saving);
        story.details.tracks = recording.tracks();
        let finished = recording.finish();
        if !video.exists() {
            remove_details(&video);
            self.change(|status| status.unfinished = None);
            return match finished.problems.join(", ") {
                none if none.is_empty() => Ok(()),
                problems => Err(format!("The game could not be recorded: {problems}")),
            };
        }
        let mut details = story.details;
        details.seconds = finished.seconds;
        details.missed_frames = finished.missed_frames;
        details.problems = finished.problems;
        if !details.problems.is_empty() {
            self.problem(format!(
                "The last recording had a problem: {}",
                details.problems.join(", ")
            ));
        }
        self.keep(&video, &details);
        let library = self.library();
        let saved = Saved {
            bytes: video.metadata().map_or(0, |file| file.len()),
            video,
            details,
        };
        if let Err(problem) = save_picked(&library, &saved) {
            self.problem(format!("A highlight could not be saved: {problem}"));
        }
        library.make_room();
        self.change(|status| status.unfinished = None);
        Ok(())
    }

    fn unsaved_matches(&self) -> VecDeque<Unsaved> {
        let library = self.library();
        library
            .recordings()
            .into_iter()
            .chain(library.highlights())
            .filter(|saved| !match_file(&saved.video).exists())
            .filter_map(|saved| {
                Some(Unsaved {
                    game: saved.details.game_id?,
                    video: saved.video,
                    tries: 0,
                    next: Instant::now(),
                })
            })
            .collect()
    }

    fn follow_client(&self, feed: &mut Feed, ended: Option<Instant>) {
        if let Some(picks) = self.client.read(CHAMP_SELECT) {
            if feed.is_saved() {
                *feed = Feed::default();
            }
            self.note(feed, "champ_select", None, &picks);
            self.ask_client(feed, &[("lobby", LOBBY)]);
        } else if feed.is_saved() && ended.is_some_and(|ended| ended.elapsed() < AFTER_A_GAME) {
            let after = [("end", END), ("rank_change", RANK_CHANGE), ("rank", RANK)];
            self.ask_client(feed, &after);
            if let Some(connection) = feed::connection() {
                self.note(feed, "connection", None, &connection);
            }
        }
    }

    fn ask_client(&self, feed: &mut Feed, pages: &[(&'static str, &str)]) {
        for (source, page) in pages {
            if let Some(answer) = self.client.read(page) {
                self.note(feed, source, None, &answer);
            }
        }
    }

    fn note(&self, feed: &mut Feed, source: &'static str, video: Option<f64>, value: &Value) {
        if let Err(error) = feed.note(source, video, value) {
            self.problem(format!("The game's numbers could not be saved: {error}"));
        }
    }

    fn save_a_match(&self, unsaved: &mut VecDeque<Unsaved>) {
        let Some(mut one) = unsaved.pop_front_if(|one| one.next <= Instant::now()) else {
            return;
        };
        if !one.video.exists() {
            return;
        }
        match self.client.finished_game(one.game) {
            Ok(played) => {
                for same in self.unsaved_matches() {
                    if same.game == one.game
                        && let Err(error) = save_match(&same.video, &played)
                    {
                        self.problem(format!("The match stats could not be saved: {error}"));
                    }
                }
                self.change(|_| {});
                return;
            }
            Err(Missing::NotReady) => one.tries += 1,
            Err(Missing::ClientClosed) => {}
        }
        if one.tries < TRIES {
            one.next = Instant::now() + BETWEEN_TRIES;
            unsaved.push_back(one);
        }
    }

    fn keep(&self, video: &Path, details: &Details) {
        if let Err(error) = save_details(video, details) {
            self.problem(format!("The event times could not be saved: {error}"));
        }
    }

    fn library(&self) -> Library {
        self.library.lock().unwrap().clone()
    }

    fn quitting(&self) -> bool {
        self.quit.load(Ordering::Relaxed)
    }

    fn pause(&self, tenths: u32) {
        for _ in 0..tenths {
            if !self.quitting() {
                wait(100);
            }
        }
    }

    fn change(&self, action: impl FnOnce(&mut Status)) {
        action(&mut self.status.lock().unwrap());
        let _ = self.changed.unbounded_send(());
    }

    fn problem(&self, problem: impl Into<String>) {
        self.change(|status| status.problem = Some(problem.into()));
    }

    fn show(&self, stage: Stage) {
        if self.status.lock().unwrap().stage != stage {
            self.change(|status| status.stage = stage);
        }
    }
}

impl Story {
    fn new(details: Details) -> Self {
        Self {
            details,
            seen: HashSet::new(),
            last: None,
            end: None,
        }
    }

    fn add(&mut self, snapshot: Snapshot, video: f64) -> bool {
        let now = (snapshot.seconds, video);
        let last = self.last.replace(now);
        let place = |game: f64| match last {
            Some((last_game, last_video)) if game >= last_game && now.0 > last_game => {
                let share = (game - last_game) / (now.0 - last_game);
                last_video + share * (now.1 - last_video)
            }
            _ => game + now.1 - now.0,
        };
        let details = &mut self.details;
        details.champion_keys.extend(snapshot.champions);
        details.enemies.extend(snapshot.enemies);
        if details.clock.is_empty() || (details.video_time(now.0) - now.1).abs() > FURTHEST_DRIFT {
            let points = last.into_iter().chain([now]);
            details
                .clock
                .extend(points.map(|(game, video)| [video, game]));
            details.clock.dedup();
        }
        let mut changed = false;
        for event in snapshot.events {
            if !self.seen.insert(event.id) {
                continue;
            }
            changed = true;
            if event.kind == Kind::GameEnd {
                details.result = event.label.clone();
                self.end = Some(video + AFTER_THE_END);
            }
            let seconds = place(event.seconds);
            if seconds >= 0. {
                insert(
                    &mut details.events,
                    Moment {
                        seconds,
                        game_seconds: event.seconds,
                        kind: event.kind,
                        label: event.label,
                    },
                );
            }
        }
        changed
    }

    fn mark(&mut self, video: f64) {
        let seconds = (video - REACTION).max(0.);
        let ahead = self.last.map_or(0., |(game, video)| game - video);
        insert(
            &mut self.details.events,
            Moment {
                seconds,
                game_seconds: seconds + ahead,
                kind: Kind::Mark,
                label: "Marked moment".into(),
            },
        );
    }
}

fn insert(events: &mut Vec<Moment>, moment: Moment) {
    let place = events.partition_point(|event| event.seconds <= moment.seconds);
    events.insert(place, moment);
}

fn over(snapshot: &Snapshot) -> bool {
    snapshot
        .events
        .iter()
        .any(|event| event.kind == Kind::GameEnd)
}
