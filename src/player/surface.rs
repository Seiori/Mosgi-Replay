use gpui::{Bounds, Pixels};
use std::cell::Cell;
use windows::{
    Win32::{
        Foundation::HWND,
        System::SystemServices::SS_BLACKRECT,
        UI::{
            Input::KeyboardAndMouse::EnableWindow,
            WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, SW_HIDE, SWP_NOACTIVATE, SWP_NOZORDER,
                SWP_SHOWWINDOW, SetWindowPos, ShowWindow, WINDOW_STYLE, WS_CHILD, WS_CLIPCHILDREN,
                WS_CLIPSIBLINGS, WS_EX_NOPARENTNOTIFY, WS_VISIBLE,
            },
        },
    },
    core::{Result, w},
};

pub struct Surface {
    window: HWND,
    placed: Cell<Option<[i32; 4]>>,
}

impl Surface {
    pub fn new(parent: isize) -> Result<Self> {
        unsafe {
            let window = CreateWindowExW(
                WS_EX_NOPARENTNOTIFY,
                w!("STATIC"),
                None,
                WS_CHILD
                    | WS_VISIBLE
                    | WS_CLIPCHILDREN
                    | WS_CLIPSIBLINGS
                    | WINDOW_STYLE(SS_BLACKRECT.0),
                0,
                0,
                1,
                1,
                Some(HWND(parent as _)),
                None,
                None,
                None,
            )?;
            let _ = EnableWindow(window, false);
            Ok(Self {
                window,
                placed: Cell::default(),
            })
        }
    }

    pub fn window(&self) -> isize {
        self.window.0 as isize
    }

    pub fn place(&self, bounds: Bounds<Pixels>, scale: f32) {
        let edge = |value: Pixels| (value.as_f32() * scale).round() as i32;
        let (left, top) = (edge(bounds.left()), edge(bounds.top()));
        let area = [
            left,
            top,
            edge(bounds.right()) - left,
            edge(bounds.bottom()) - top,
        ];
        if self.placed.replace(Some(area)) != Some(area) {
            let [x, y, width, height] = area;
            let flags = SWP_NOACTIVATE | SWP_NOZORDER | SWP_SHOWWINDOW;
            let _ = unsafe { SetWindowPos(self.window, None, x, y, width, height, flags) };
        }
    }

    pub fn hide(&self) {
        if self.placed.take().is_some() {
            let _ = unsafe { ShowWindow(self.window, SW_HIDE) };
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.window) };
    }
}
