use crate::{NAME, tray::Wish};
use futures::channel::mpsc::UnboundedSender;
use std::{fs, path::Path};
use windows::{
    Data::Xml::Dom::XmlDocument,
    Foundation::TypedEventHandler,
    UI::Notifications::{ToastNotification, ToastNotificationManager, ToastTemplateType},
    core::{HSTRING, Result},
};
use windows_registry::CURRENT_USER;

const PROGRAMS: &str = r"Software\Classes\AppUserModelId";
static PICTURE: &[u8] = include_bytes!("../assets/favicon.ico");

pub fn show(
    title: &str,
    text: &str,
    picture: &Path,
    clicked: UnboundedSender<Wish>,
) -> Result<ToastNotification> {
    let _ = introduce(picture);
    let page: XmlDocument =
        ToastNotificationManager::GetTemplateContent(ToastTemplateType::ToastText02)?;
    let lines = page.GetElementsByTagName(&HSTRING::from("text"))?;
    for (index, line) in [title, text].into_iter().enumerate() {
        let line = page.CreateTextNode(&HSTRING::from(line))?;
        lines.Item(index as u32)?.AppendChild(&line)?;
    }
    let toast = ToastNotification::CreateToastNotification(&page)?;
    toast.Activated(&TypedEventHandler::new(move |_, _| {
        let _ = clicked.unbounded_send(Wish::Highlights);
        Ok(())
    }))?;
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(NAME))?.Show(&toast)?;
    Ok(toast)
}

fn introduce(picture: &Path) -> windows_registry::Result<()> {
    if !picture.exists() {
        let _ = fs::write(picture, PICTURE);
    }
    let program = CURRENT_USER.create(format!(r"{PROGRAMS}\{NAME}"))?;
    program.set_string("DisplayName", NAME)?;
    program.set_string("IconUri", picture.to_string_lossy())
}
