use crate::NAME;
use windows_registry::{CURRENT_USER, Result};

pub const HIDDEN: &str = "--hidden";
const PROGRAMS: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const TASK_MANAGER: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

pub fn is_on() -> bool {
    command_in_windows().is_ok() && !off_in_task_manager()
}

pub fn turn_on() -> Result<()> {
    write_command()?;
    forget_task_manager();
    Ok(())
}

pub fn turn_off() -> Result<()> {
    if command_in_windows().is_ok() {
        CURRENT_USER.create(PROGRAMS)?.remove_value(NAME)?;
    }
    forget_task_manager();
    Ok(())
}

pub fn follow_program() {
    if command_in_windows().is_ok_and(|known| command().is_ok_and(|command| command != known)) {
        let _ = write_command();
    }
}

fn command() -> Result<String> {
    Ok(format!(
        "\"{}\" {HIDDEN}",
        std::env::current_exe()?.display()
    ))
}

fn command_in_windows() -> Result<String> {
    CURRENT_USER.open(PROGRAMS)?.get_string(NAME)
}

fn write_command() -> Result<()> {
    CURRENT_USER.create(PROGRAMS)?.set_string(NAME, command()?)
}

fn off_in_task_manager() -> bool {
    CURRENT_USER
        .open(TASK_MANAGER)
        .and_then(|key| key.get_value(NAME))
        .is_ok_and(|state| state.first().is_some_and(|state| state & 1 == 1))
}

fn forget_task_manager() {
    if let Ok(key) = CURRENT_USER.create(TASK_MANAGER) {
        let _ = key.remove_value(NAME);
    }
}
