use crate::{
    client::installed_folder,
    game::GAME,
    sources::{GAME_SOUND, MICROPHONE, programs},
    symbols,
    ui::{ICON, TEXT_2, symbol, tile},
};
use gpui::{Div, Image, ImageFormat, div, img, prelude::*, px, rgb};
use std::{collections::HashMap, fs, path::PathBuf, sync::Arc};
use windows::{
    Win32::{
        Foundation::{E_OUTOFMEMORY, SIZE},
        Graphics::{
            Gdi::{DeleteObject, HPALETTE},
            Imaging::{
                CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA,
                IWICImagingFactory, WICBitmapEncoderNoCache, WICBitmapUsePremultipliedAlpha,
            },
        },
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, STATFLAG_NONAME, STREAM_SEEK_SET},
        UI::Shell::{
            IShellItemImageFactory, SHCreateItemFromParsingName, SHCreateMemStream, SIIGBF_ICONONLY,
        },
    },
    core::{HSTRING, Result},
};

const SIDE: i32 = 96;

pub struct Icons {
    folder: PathBuf,
    known: HashMap<String, Arc<Image>>,
}

impl Icons {
    pub fn new(folder: PathBuf) -> Self {
        Self {
            folder,
            known: HashMap::new(),
        }
    }

    pub fn get(&self, source: &str) -> Option<Arc<Image>> {
        self.known.get(source).cloned()
    }

    pub fn load<'a>(&mut self, sources: impl Iterator<Item = &'a str>) {
        let mut open = None;
        for source in sources {
            if source == MICROPHONE || self.known.contains_key(source) {
                continue;
            }
            let file = self.file(source);
            let bytes = fs::read(&file).ok().or_else(|| {
                let path = if source == GAME_SOUND {
                    installed_folder()?.join("Game").join(GAME)
                } else {
                    open.get_or_insert_with(programs)
                        .iter()
                        .find(|program| program.name == source)
                        .map(|program| program.path.as_str().into())?
                };
                let bytes = draw(&path.to_string_lossy()).ok()?;
                let _ = fs::create_dir_all(&self.folder);
                let _ = fs::write(&file, &bytes);
                Some(bytes)
            });
            if let Some(bytes) = bytes {
                self.known.insert(source.into(), image(bytes));
            }
        }
    }

    fn file(&self, source: &str) -> PathBuf {
        let name: String = source
            .chars()
            .filter(|letter| letter.is_alphanumeric() || *letter == ' ')
            .collect();
        self.folder.join(format!("{name}.png"))
    }
}

pub fn source_icon(source: &str, picture: Option<Arc<Image>>, size: f32) -> Div {
    match picture {
        Some(picture) => div()
            .flex_none()
            .size(px(size))
            .child(img(picture).size_full()),
        None if source == MICROPHONE => div()
            .flex_none()
            .size(px(size))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(size * 0.22))
            .bg(rgb(ICON))
            .child(symbol(symbols::MICROPHONE, size * 0.6, TEXT_2)),
        None => tile(source, None, size),
    }
}

fn image(bytes: Vec<u8>) -> Arc<Image> {
    Arc::new(Image::from_bytes(ImageFormat::Png, bytes))
}

fn draw(program: &str) -> Result<Vec<u8>> {
    unsafe {
        let item: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(program.replace('/', "\\")), None)?;
        let size = SIZE { cx: SIDE, cy: SIDE };
        let drawn = item.GetImage(size, SIIGBF_ICONONLY)?;
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let bitmap = factory.CreateBitmapFromHBITMAP(
            drawn,
            HPALETTE::default(),
            WICBitmapUsePremultipliedAlpha,
        );
        let _ = DeleteObject(drawn.into());
        let stream = SHCreateMemStream(None).ok_or(E_OUTOFMEMORY)?;
        let encoder = factory.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or(E_OUTOFMEMORY)?;
        frame.Initialize(None)?;
        frame.SetPixelFormat(&mut GUID_WICPixelFormat32bppBGRA.clone())?;
        frame.WriteSource(&bitmap?, std::ptr::null())?;
        frame.Commit()?;
        encoder.Commit()?;
        let mut about = Default::default();
        stream.Stat(&mut about, STATFLAG_NONAME)?;
        let mut bytes = vec![0; about.cbSize as usize];
        stream.Seek(0, STREAM_SEEK_SET, None)?;
        stream
            .Read(bytes.as_mut_ptr().cast(), bytes.len() as u32, None)
            .ok()?;
        Ok(bytes)
    }
}
