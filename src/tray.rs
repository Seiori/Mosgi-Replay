use crate::NAME;
use futures::channel::mpsc::UnboundedSender;
use std::{sync::Arc, thread};
use tray_icon::{
    Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuItem},
};
use windows::Win32::{
    Foundation::{HANDLE, WAIT_OBJECT_0},
    System::Threading::{INFINITE, WaitForSingleObject},
};

const OPEN: &str = "open";
const QUIT: &str = "quit";
const PROGRAM_ICON: u16 = 1;

#[derive(Clone, Copy)]
pub enum Wish {
    Open,
    Highlights,
    Quit,
}

pub fn add(wishes: UnboundedSender<Wish>) -> Option<TrayIcon> {
    let clicks = wishes.clone();
    TrayIconEvent::set_event_handler(Some(move |event| {
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = event
        {
            let _ = clicks.unbounded_send(Wish::Open);
        }
    }));
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
        let _ = wishes.unbounded_send(match event.id.as_ref() {
            QUIT => Wish::Quit,
            _ => Wish::Open,
        });
    })));
    let menu = Menu::with_items(&[
        &MenuItem::with_id(OPEN, format!("Open {NAME}"), true, None),
        &MenuItem::with_id(QUIT, "Quit", true, None),
    ])
    .ok()?;
    TrayIconBuilder::new()
        .with_icon(Icon::from_resource(PROGRAM_ICON, None).ok()?)
        .with_tooltip(NAME)
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .build()
        .ok()
}

pub fn listen(signal: HANDLE, wish: Wish, wishes: UnboundedSender<Wish>) {
    let signal = signal.0 as isize;
    thread::spawn(move || {
        let signal = HANDLE(signal as _);
        while unsafe { WaitForSingleObject(signal, INFINITE) } == WAIT_OBJECT_0
            && wishes.unbounded_send(wish).is_ok()
        {}
    });
}
