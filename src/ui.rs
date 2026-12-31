use crate::{
    app::TOP_BAR,
    live::Kind,
    symbols::{ABOUT, Symbol},
};
use gpui::{
    AnyElement, AnyView, App, Background, ClickEvent, Context, Div, ElementId, FontWeight, Hsla,
    Image, ImageFormat, Pixels, SharedString, Size, Stateful, Window, div, img, linear_color_stop,
    linear_gradient, prelude::*, px, rgb, svg,
};
use std::{
    borrow::Cow,
    sync::{Arc, LazyLock},
};

pub const CHROME: u32 = 0x070707;
pub const SURFACE: u32 = 0x0d0d0d;
pub const SURFACE_2: u32 = 0x141414;
pub const SURFACE_3: u32 = 0x171717;
pub const ICON: u32 = 0x1a1a1a;
pub const ICON_LINE: u32 = 0x333333;
pub const LINE: u32 = 0x1f1f1f;
pub const LINE_STRONG: u32 = 0x2a2a2a;
pub const AXIS: u32 = 0x4d4d4d;
pub const TEXT: u32 = 0xf5f5f5;
pub const TEXT_2: u32 = 0xd4d4d4;
pub const MUTED: u32 = 0xa6a6a6;
pub const ACCENT: u32 = 0x8fd3f7;
pub const ACTIVE: u32 = 0x0b1a24;
pub const FROST_INK: u32 = 0x04121a;
pub const SCALE_2: u32 = 0xa9ddf8;
pub const SCALE_3: u32 = 0x4a9bd4;
pub const GOOD: u32 = 0x03aceb;
pub const BAD: u32 = 0xff4d5a;

pub const GAP: f32 = 10.;
const DRAWN_WIDTH: f32 = 1600.;
const DRAWN_HEIGHT: f32 = 830.;
const LARGEST: f32 = 1.35;

pub const DISPLAY: &str = "Sora";
pub const BODY: &str = "Mosgi UI Sans";
pub const MONO: &str = "Mosgi UI Mono";

pub fn fonts() -> Vec<Cow<'static, [u8]>> {
    vec![
        Cow::Borrowed(include_bytes!("../assets/fonts/sora-latin.ttf")),
        Cow::Borrowed(include_bytes!("../assets/fonts/mosgi-ui-sans-latin.ttf")),
        Cow::Borrowed(include_bytes!(
            "../assets/fonts/mosgi-ui-mono-400-latin.ttf"
        )),
    ]
}

static LOGO: LazyLock<Arc<Image>> = LazyLock::new(|| {
    let bytes = include_bytes!("../assets/logo.webp").to_vec();
    Arc::new(Image::from_bytes(ImageFormat::Webp, bytes))
});

pub fn scale(window: Size<Pixels>) -> f32 {
    let (across, down): (f32, f32) = (window.width.into(), window.height.into());
    (across / DRAWN_WIDTH)
        .min((down - TOP_BAR) / DRAWN_HEIGHT)
        .clamp(1., LARGEST)
}

pub fn logo(size: f32) -> impl IntoElement {
    img(LOGO.clone()).size(px(size))
}

fn frost() -> Background {
    linear_gradient(
        180.,
        linear_color_stop(rgb(0xe4f5ff), 0.),
        linear_color_stop(rgb(0x6cc4f2), 1.),
    )
}

pub fn title(size: f32) -> Div {
    div()
        .font_family(DISPLAY)
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(size))
}

pub fn mono(size: f32) -> Div {
    div().font_family(MONO).text_size(px(size))
}

pub fn note(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(12.))
        .text_color(rgb(MUTED))
        .child(text.into())
}

pub fn card() -> Div {
    div()
        .rounded(px(14.))
        .border_1()
        .border_color(rgb(LINE))
        .bg(rgb(SURFACE))
}

pub fn button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    frame(id).child(label.into())
}

pub fn pictured_button(
    id: impl Into<ElementId>,
    picture: Option<Div>,
    label: impl Into<SharedString>,
) -> Stateful<Div> {
    frame(id).children(picture).child(label.into())
}

pub fn labelled_button(
    id: impl Into<ElementId>,
    picture: Symbol,
    label: impl Into<SharedString>,
) -> Stateful<Div> {
    frame(id)
        .child(symbol(picture, 15., TEXT))
        .child(label.into())
}

pub fn frame(id: impl Into<ElementId>) -> Stateful<Div> {
    shape(id)
        .border_1()
        .border_color(rgb(LINE_STRONG))
        .bg(rgb(SURFACE))
        .text_color(rgb(TEXT))
        .font_weight(FontWeight::MEDIUM)
        .hover(|style| style.border_color(rgb(ACCENT)))
}

fn shape(id: impl Into<ElementId>) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .h(px(32.))
        .px(px(11.))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .rounded(px(9.))
        .text_size(px(13.))
        .cursor_pointer()
}

pub fn main_button(
    id: impl Into<ElementId>,
    picture: Option<Symbol>,
    label: impl Into<SharedString>,
) -> Stateful<Div> {
    shape(id)
        .children(picture.map(|picture| symbol(picture, 15., FROST_INK)))
        .child(label.into())
        .bg(frost())
        .text_color(rgb(FROST_INK))
        .font_weight(FontWeight::SEMIBOLD)
        .hover(|style| style.opacity(0.88))
}

pub fn choices<T: Copy + PartialEq + 'static>(
    id: &'static str,
    options: &[(T, &'static str)],
    chosen: T,
    pick: impl Fn(T, &mut Window, &mut App) + Clone + 'static,
) -> Div {
    let options: Vec<AnyElement> = options
        .iter()
        .enumerate()
        .map(|(index, &(value, label))| {
            let pick = pick.clone();
            div()
                .id((id, index))
                .h(px(28.))
                .px(px(11.))
                .flex()
                .items_center()
                .rounded(px(7.))
                .text_size(px(12.))
                .font_weight(FontWeight::SEMIBOLD)
                .cursor_pointer()
                .map(|option| {
                    if value == chosen {
                        option.bg(frost()).text_color(rgb(FROST_INK))
                    } else {
                        option
                            .text_color(rgb(MUTED))
                            .hover(|style| style.text_color(rgb(TEXT)))
                    }
                })
                .on_click(move |_: &ClickEvent, window, cx| pick(value, window, cx))
                .child(label)
                .into_any_element()
        })
        .collect();
    div()
        .flex_none()
        .flex()
        .gap(px(3.))
        .p(px(3.))
        .rounded(px(10.))
        .border_1()
        .border_color(rgb(LINE))
        .bg(rgb(SURFACE))
        .children(options)
}

pub fn tile(champion: &str, picture: Option<Arc<Image>>, size: f32) -> Div {
    let corner = px(size * 0.22);
    let inside = match picture {
        Some(picture) => img(picture).size_full().rounded(corner).into_any_element(),
        None => {
            let letters: String = champion.chars().take(2).collect();
            letters.into_any_element()
        }
    };
    title(size * 0.36)
        .flex_none()
        .size(px(size))
        .flex()
        .items_center()
        .justify_center()
        .rounded(corner)
        .border_1()
        .border_color(rgb(ICON_LINE))
        .bg(rgb(ICON))
        .text_color(rgb(TEXT_2))
        .child(inside)
}

pub fn score(kills: usize, deaths: usize, assists: usize, size: f32) -> Div {
    let slash = || div().text_color(rgb(0x757575)).child("/");
    mono(size)
        .flex()
        .gap(px(size * 0.4))
        .child(kills.to_string())
        .child(slash())
        .child(div().text_color(rgb(BAD)).child(deaths.to_string()))
        .child(slash())
        .child(assists.to_string())
}

pub fn ratio(kills: usize, deaths: usize, assists: usize) -> String {
    if kills + assists > 0 && deaths == 0 {
        "No deaths".into()
    } else {
        format!("{:.2} KDA", (kills + assists) as f64 / deaths.max(1) as f64)
    }
}

pub fn tinted(outcome: &str, plain: u32) -> Background {
    let (_, tint) = result(outcome);
    let plain: Hsla = rgb(plain).into();
    let strength = if outcome.is_empty() { 0. } else { 0.18 };
    linear_gradient(
        90.,
        linear_color_stop(plain.blend(tint.opacity(strength)), 0.),
        linear_color_stop(plain, 0.5),
    )
}

pub fn result(result: &str) -> (&'static str, Hsla) {
    match result {
        "Win" => ("Win", rgb(GOOD).into()),
        "Lose" => ("Loss", rgb(BAD).into()),
        _ => ("No result", rgb(MUTED).into()),
    }
}

pub fn colour(kind: Kind) -> u32 {
    match kind {
        Kind::Kill => GOOD,
        Kind::Death => BAD,
        Kind::Assist => SCALE_2,
        Kind::Multikill | Kind::Mark => 0xffffff,
        Kind::Objective => MUTED,
        Kind::GameEnd => TEXT_2,
        Kind::OtherKill | Kind::Structure | Kind::Other => 0x6e6e6e,
    }
}

pub fn about_me(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::Kill | Kind::Death | Kind::Assist | Kind::Multikill | Kind::Mark
    )
}

pub fn clock(seconds: u64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

pub fn game_mode(mode: &str) -> &str {
    match mode {
        "CLASSIC" => "Summoner's Rift",
        "PRACTICETOOL" => "Practice Tool",
        "ARAM" => "ARAM",
        "KIWI" => "ARAM: Mayhem",
        "CHERRY" => "Arena",
        "URF" | "ARURF" => "URF",
        "SWIFTPLAY" => "Swiftplay",
        "BRAWL" => "Brawl",
        "ONEFORALL" => "One for All",
        "ULTBOOK" => "Ultimate Spellbook",
        "NEXUSBLITZ" => "Nexus Blitz",
        "TUTORIAL" => "Tutorial",
        _ => "Other mode",
    }
}

pub fn thousands(number: f64) -> String {
    if number < 1000. {
        format!("{number:.0}")
    } else {
        format!("{:.1}k", number / 1000.)
    }
}

pub fn symbol(symbol: Symbol, size: f32, ink: u32) -> impl IntoElement {
    svg()
        .data(symbol.as_bytes())
        .flex_none()
        .size(px(size))
        .text_color(rgb(ink))
}

pub fn symbol_button(id: impl Into<ElementId>, picture: Symbol) -> Stateful<Div> {
    frame(id)
        .w(px(34.))
        .px_0()
        .child(symbol(picture, 17., TEXT))
}

struct Tip(SharedString);

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(9.))
            .py(px(5.))
            .rounded(px(7.))
            .border_1()
            .border_color(rgb(LINE_STRONG))
            .bg(rgb(SURFACE_3))
            .font_family(BODY)
            .text_size(px(12.))
            .text_color(rgb(TEXT))
            .child(self.0.clone())
    }
}

pub fn explained(id: &'static str, text: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .p(px(3.))
        .child(symbol(ABOUT, 16., MUTED))
        .tooltip(tip(text))
}

pub fn tip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView {
    let text = text.into();
    move |_, cx| cx.new(|_| Tip(text.clone())).into()
}
