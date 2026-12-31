use crate::{
    app::Home,
    icons::source_icon,
    listen::Listener,
    settings::line,
    sources::{MICROPHONE, Named, microphones, usual_microphone},
    symbols::DOWN,
    ui::{
        ACCENT, ACTIVE, BAD, GOOD, LINE, LINE_STRONG, MUTED, SURFACE_2, SURFACE_3, TEXT, button,
        card, frame, note, symbol, tip, title,
    },
};
use gpui::{
    Context, Div, SharedString, Stateful, anchored, deferred, div, prelude::*, px, relative, rgb,
};

const ICON_SIZE: f32 = 32.;
const PICKER: f32 = 390.;
const METER: f32 = 260.;
const TEST: &str = "Talk, and the bar should move.";
const BROKEN: &str = "Windows can't open this microphone.";
const HEAR: &str = "Plays your voice back to you, best with headphones on";

type Choose = fn(&mut Home, Option<Named>, &mut Context<Home>);

impl Home {
    pub fn sound_card(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let chosen = self.settings().microphone;
        card()
            .px(px(16.))
            .pt(px(14.))
            .pb(px(4.))
            .child(title(14.).pb(px(12.)).child("Sound"))
            .child(
                div()
                    .py(px(12.))
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .border_t_1()
                    .border_color(rgb(LINE))
                    .child(source_icon(MICROPHONE, None, ICON_SIZE))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(MICROPHONE)
                            .child(note("Your own voice, on its own track.")),
                    )
                    .child(
                        self.microphone_picker(chosen.as_ref(), cx, |home, microphone, cx| {
                            home.change_settings(
                                |settings| {
                                    settings.microphone = microphone;
                                    settings.microphone_answered = true;
                                },
                                cx,
                            );
                        }),
                    ),
            )
            .when(chosen.is_some(), |card| {
                card.child(line("Test it", self.about_test(), self.microphone_test(cx)))
            })
    }

    pub fn microphone_picker(
        &self,
        chosen: Option<&Named>,
        cx: &mut Context<Self>,
        choose: Choose,
    ) -> Div {
        let open = self.picking_microphone;
        let label = match chosen {
            Some(device) if self.microphones.contains(device) => self.label_of(device),
            Some(device) => format!("{} (not connected)", device.name),
            None => "Choose a microphone".into(),
        };
        let picker = frame("microphone")
            .w(px(PICKER))
            .justify_between()
            .when(open, |picker| picker.border_color(rgb(ACCENT)))
            .when(chosen.is_none(), |picker| picker.text_color(rgb(MUTED)))
            .child(div().min_w_0().truncate().child(label))
            .child(symbol(DOWN, 15., MUTED))
            .when(!open, |picker| {
                picker.on_click(cx.listener(|home, _, _, cx| {
                    home.list_microphones();
                    home.picking_microphone = true;
                    cx.notify();
                }))
            });
        let menu = open.then(|| {
            let options = self.microphones.iter().enumerate();
            let options = options.map(|(index, device)| {
                let picked = device.clone();
                option(index, self.label_of(device), chosen == Some(device)).on_click(cx.listener(
                    move |home, _, _, cx| {
                        home.picking_microphone = false;
                        choose(home, Some(picked.clone()), cx);
                    },
                ))
            });
            let menu = div()
                .id("microphones")
                .occlude()
                .w(px(PICKER))
                .max_h(px(280.))
                .overflow_y_scroll()
                .p(px(4.))
                .rounded(px(10.))
                .border_1()
                .border_color(rgb(LINE_STRONG))
                .bg(rgb(SURFACE_2))
                .shadow_lg()
                .children(options)
                .on_mouse_down_out(cx.listener(|home, _, _, cx| {
                    home.picking_microphone = false;
                    cx.notify();
                }));
            div()
                .absolute()
                .left_0()
                .top(px(37.))
                .child(deferred(anchored().snap_to_window().child(menu)))
        });
        let none = chosen.is_none();
        div()
            .flex_none()
            .flex()
            .gap(px(8.))
            .child(div().relative().child(picker).children(menu))
            .child(
                button("no-microphone", "No microphone")
                    .when(none, |button| {
                        button.border_color(rgb(ACCENT)).bg(rgb(ACTIVE))
                    })
                    .on_click(cx.listener(move |home, _, _, cx| choose(home, None, cx))),
            )
    }

    pub fn list_microphones(&mut self) {
        self.microphones = microphones();
        self.usual_microphone = usual_microphone();
    }

    fn label_of(&self, device: &Named) -> String {
        match &self.usual_microphone {
            Some(usual) if device.id.is_empty() => format!("{}: {usual}", device.name),
            _ => device.name.clone(),
        }
    }

    fn is_broken(&self) -> bool {
        self.listener.as_ref().is_some_and(Listener::is_broken)
    }

    pub fn about_test(&self) -> &'static str {
        if self.is_broken() { BROKEN } else { TEST }
    }

    pub fn microphone_test(&self, cx: &mut Context<Self>) -> Div {
        let listener = self.listener.as_ref();
        let level = listener.map_or(0., Listener::level);
        let aloud = listener.is_some_and(Listener::is_aloud);
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(
                div()
                    .w(px(METER))
                    .h(px(8.))
                    .rounded(px(4.))
                    .bg(rgb(LINE_STRONG))
                    .child(
                        div()
                            .h_full()
                            .w(relative(level))
                            .rounded(px(4.))
                            .bg(rgb(if level > 0.98 { BAD } else { GOOD })),
                    ),
            )
            .child(
                button(
                    "hear-yourself",
                    if aloud { "Stop" } else { "Hear yourself" },
                )
                .w(px(112.))
                .tooltip(tip(HEAR))
                .when(aloud, |button| {
                    button.border_color(rgb(ACCENT)).bg(rgb(ACTIVE))
                })
                .when(self.is_broken(), |button| button.opacity(0.4))
                .on_click(cx.listener(move |home, _, _, cx| {
                    if let Some(listener) = &home.listener {
                        listener.hear(!aloud);
                    }
                    cx.notify();
                })),
            )
    }
}

fn option(index: usize, label: impl Into<SharedString>, chosen: bool) -> Stateful<Div> {
    div()
        .id(("microphone-option", index))
        .px(px(9.))
        .py(px(7.))
        .rounded(px(7.))
        .text_size(px(13.))
        .text_color(rgb(TEXT))
        .cursor_pointer()
        .hover(|style| style.bg(rgb(SURFACE_3)))
        .when(chosen, |option| {
            option.bg(rgb(ACTIVE)).text_color(rgb(ACCENT))
        })
        .child(label.into())
}
