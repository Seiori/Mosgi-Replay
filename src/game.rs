use crate::record::Target;
use windows::{
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM},
        System::Threading::{
            OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            QueryFullProcessImageNameW,
        },
        UI::WindowsAndMessaging::{
            EnumWindows, GetClientRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
        },
    },
    core::{BOOL, PWSTR},
};

pub const GAME: &str = "League of Legends.exe";

struct Search<'a> {
    program: &'a str,
    found: Option<Target>,
}

pub fn find_window(program: &str) -> Option<Target> {
    let mut search = Search {
        program,
        found: None,
    };
    unsafe {
        let _ = EnumWindows(Some(check), LPARAM((&raw mut search) as isize));
    }
    search.found
}

unsafe extern "system" fn check(window: HWND, search: LPARAM) -> BOOL {
    unsafe {
        let search = &mut *(search.0 as *mut Search);
        if !IsWindowVisible(window).as_bool() || IsIconic(window).as_bool() {
            return true.into();
        }
        let mut area = Default::default();
        if GetClientRect(window, &mut area).is_err() || area.right < 320 || area.bottom < 240 {
            return true.into();
        }
        let mut process = 0;
        GetWindowThreadProcessId(window, Some(&mut process));
        if program_name(process).is_some_and(|name| name.eq_ignore_ascii_case(search.program)) {
            search.found = Some(Target {
                window: window.0 as isize,
                process,
            });
            return false.into();
        }
        true.into()
    }
}

fn program_name(process: u32) -> Option<String> {
    let path = program_path(process)?;
    path.rsplit('\\').next().map(str::to_owned)
}

pub fn program_path(process: u32) -> Option<String> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).ok()?;
        let mut path = [0; 1024];
        let mut length = path.len() as u32;
        let result = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut length,
        );
        let _ = CloseHandle(handle);
        result.ok()?;
        Some(String::from_utf16_lossy(&path[..length as usize]))
    }
}
