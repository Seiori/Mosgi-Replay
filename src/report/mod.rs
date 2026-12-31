mod deaths;
pub mod facts;
mod page;
mod scoreboard;
mod versus;

use crate::{
    library::Details,
    pictures::{Art, Drawn, map_picture},
    stats::{Line, Played, Shown},
    ui::tile,
};
use deaths::has_map;
use gpui::{AppContext, Bounds, Context, Div, EventEmitter, Image, Pixels, RenderImage};
use std::{cell::Cell, collections::HashMap, rc::Rc, sync::Arc};

#[derive(Clone)]
pub enum Watch {
    Fight(f64),
    Moment(f64),
    Reel(Vec<f64>),
}

pub struct Report {
    details: Details,
    shown: Option<Shown>,
    art: HashMap<Art, Drawn>,
    face: Option<Arc<Image>>,
    map: Option<Arc<RenderImage>>,
    charts: [Rc<Cell<Bounds<Pixels>>>; 2],
    pointed: Option<f64>,
}

impl EventEmitter<Watch> for Report {}

impl Report {
    pub fn new(
        details: Details,
        shown: Option<Shown>,
        art: HashMap<Art, Drawn>,
        face: Option<Arc<Image>>,
    ) -> Self {
        Self {
            details,
            shown,
            art,
            face,
            map: None,
            charts: Default::default(),
            pointed: None,
        }
    }

    pub fn load_map(&self, cx: &mut Context<Self>) {
        let map = self.shown.as_ref().map(|shown| shown.played.map);
        let Some(map) = map.filter(|map| has_map(*map)) else {
            return;
        };
        let picture = cx.background_spawn(async move { map_picture(map) });
        cx.spawn(async move |this, cx| {
            let picture = picture.await;
            let _ = this.update(cx, |report, cx| {
                report.map = picture;
                cx.notify();
            });
        })
        .detach();
    }

    pub fn played(&self) -> Option<Rc<Played>> {
        let played = &self.shown.as_ref()?.played;
        played.has_everyone().then(|| played.clone())
    }

    fn players(&self) -> &[Line] {
        self.shown
            .as_ref()
            .map_or(&[], |shown| shown.played.players.as_slice())
    }

    fn name_of(&self, index: usize) -> String {
        let player = &self.players()[index];
        match self.art.get(&player.champion) {
            Some(art) => art.name.to_string(),
            None => player.name.clone(),
        }
    }

    fn about(&self, index: usize, player: &Line) -> String {
        let name = self.name_of(index);
        if player.tag.is_empty() {
            format!("{name}\n{}", player.name)
        } else {
            format!("{name}\n{} #{}", player.name, player.tag)
        }
    }

    fn face_of(&self, index: usize, size: f32) -> Div {
        let picture = self.art.get(&self.players()[index].champion);
        let picture = picture.map(|art| art.picture.clone());
        tile(&self.name_of(index), picture, size)
    }
}
