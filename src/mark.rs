use crate::library::FIRST_F_KEY;
use windows::{
    Win32::{
        Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT},
        UI::{
            Input::KeyboardAndMouse::{
                GetAsyncKeyState, GetKeyNameTextW, MAPVK_VK_TO_VSC_EX, MOD_NOREPEAT,
                MapVirtualKeyW, RegisterHotKey, UnregisterHotKey, VIRTUAL_KEY, VK_BACK, VK_CONTROL,
                VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_NUMLOCK, VK_OEM_CLEAR,
                VK_PAUSE, VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT,
            },
            WindowsAndMessaging::{MSG, PM_REMOVE, PeekMessageW, WM_HOTKEY},
        },
    },
    core::{PCWSTR, Result},
};

const ID: i32 = 1;
const HELD_WITH_OTHERS: [u16; 11] = [
    VK_SHIFT.0,
    VK_CONTROL.0,
    VK_MENU.0,
    VK_LSHIFT.0,
    VK_RSHIFT.0,
    VK_LCONTROL.0,
    VK_RCONTROL.0,
    VK_LMENU.0,
    VK_RMENU.0,
    VK_LWIN.0,
    VK_RWIN.0,
];
static HEARD: &[u8] = include_bytes!("../assets/mark.wav");

pub struct MarkKey;

impl MarkKey {
    pub fn listen(key: u32) -> Result<Self> {
        unsafe { RegisterHotKey(None, ID, MOD_NOREPEAT, key)? };
        Ok(Self)
    }

    pub fn pressed(&self) -> bool {
        let mut message = MSG::default();
        unsafe { PeekMessageW(&mut message, None, WM_HOTKEY, WM_HOTKEY, PM_REMOVE) }.as_bool()
    }
}

impl Drop for MarkKey {
    fn drop(&mut self) {
        let _ = unsafe { UnregisterHotKey(None, ID) };
    }
}

pub fn held_key() -> Option<u32> {
    (VK_BACK.0..VK_OEM_CLEAR.0)
        .filter(|key| !HELD_WITH_OTHERS.contains(key))
        .find(|key| unsafe { GetAsyncKeyState(i32::from(*key)) } < 0)
        .map(u32::from)
}

pub fn name(key: u32) -> String {
    let code = match VIRTUAL_KEY(key as u16) {
        VK_PAUSE => 0x45,
        VK_NUMLOCK => 0xe045,
        _ => unsafe { MapVirtualKeyW(key, MAPVK_VK_TO_VSC_EX) },
    };
    let further = u32::from(code > 0xff) << 24;
    let mut name = [0; 64];
    let length = unsafe { GetKeyNameTextW((((code & 0xff) << 16) | further) as i32, &mut name) };
    match length {
        1.. => String::from_utf16_lossy(&name[..length as usize]),
        _ if (FIRST_F_KEY + 1..=FIRST_F_KEY + 24).contains(&key) => {
            format!("F{}", key - FIRST_F_KEY)
        }
        _ => format!("Key {key}"),
    }
}

pub fn confirm() {
    let sound = PCWSTR(HEARD.as_ptr().cast());
    let _ = unsafe { PlaySoundW(sound, None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT) };
}
