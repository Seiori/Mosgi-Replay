use crate::{
    NAME,
    app::Home,
    sources::{Named, usual_microphone},
    startup,
    ui::{LINE, card, choices, logo, main_button, note, title},
};
use gpui::{Context, Div, div, prelude::*, px, rgb};

const WIDTH: f32 = 620.;

pub struct Setup {
    pub microphone: Option<Named>,
    startup: bool,
}

impl Setup {
    pub fn new() -> Self {
        Self {
            microphone: usual_microphone().map(|_| Named::usual()),
            startup: true,
        }
    }
}

impl Home {
    pub fn setup_page(&self, setup: &Setup, cx: &mut Context<Self>) -> Div {
        let home = cx.entity();
        let question = |name: &'static str, about: &'static str| {
            div()
                .pt(px(18.))
                .border_t_1()
                .border_color(rgb(LINE))
                .child(title(15.).child(name))
                .child(note(about))
        };
        let done = main_button("set-up", None, "Done")
            .on_click(cx.listener(|home, _, _, cx| home.finish_setup(cx)));
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .items_center()
            .justify_center()
            .child(
                card()
                    .w(px(WIDTH))
                    .p(px(28.))
                    .flex()
                    .flex_col()
                    .gap(px(18.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(14.))
                            .child(logo(44.))
                            .child(
                                div()
                                    .child(title(20.).child(format!("Welcome to {NAME}")))
                                    .child(note("It records every League game you play.")),
                            ),
                    )
                    .child(question(
                        "Which microphone do you use?",
                        if setup.microphone.is_some() {
                            self.about_test()
                        } else {
                            "Your voice won't be recorded."
                        },
                    ))
                    .child(self.microphone_picker(
                        setup.microphone.as_ref(),
                        cx,
                        |home, microphone, cx| {
                            if let Some(setup) = &mut home.setup {
                                setup.microphone = microphone;
                            }
                            cx.notify();
                        },
                    ))
                    .when(setup.microphone.is_some(), |card| {
                        card.child(self.microphone_test(cx))
                    })
                    .child(question(
                        "Start with Windows?",
                        "It waits in the tray, so you never miss a game.",
                    ))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(choices(
                                "setup-startup",
                                &[(true, "Yes"), (false, "No")],
                                setup.startup,
                                move |on, _, cx| {
                                    home.update(cx, |home, cx| {
                                        if let Some(setup) = &mut home.setup {
                                            setup.startup = on;
                                        }
                                        cx.notify();
                                    });
                                },
                            ))
                            .child(done),
                    ),
            )
    }

    fn finish_setup(&mut self, cx: &mut Context<Self>) {
        let Some(Setup {
            microphone,
            startup,
        }) = self.setup.take()
        else {
            return;
        };
        self.change_settings(
            |settings| {
                settings.microphone = microphone;
                settings.microphone_answered = true;
            },
            cx,
        );
        if startup != startup::is_on() {
            self.start_with_windows(startup, cx);
        } else {
            self.change_settings(|settings| settings.startup_answered = true, cx);
        }
    }
}
