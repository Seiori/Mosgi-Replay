macro_rules! symbol {
    ($body:literal) => {
        concat!(
            "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='#000' ",
            "stroke-width='2' stroke-linecap='round' stroke-linejoin='round'>",
            $body,
            "</svg>"
        )
    };
}

pub type Symbol = &'static str;

pub const PLAY: Symbol = symbol!("<path fill='#000' d='M7.5 5v14l11-7z'/>");
pub const PAUSE: Symbol = symbol!("<path stroke-width='4' d='M8 6v12M16 6v12'/>");
pub const PREVIOUS: Symbol =
    symbol!("<path fill='#000' d='M18.500 6v12L9 12z'/><path d='M5.500 6v12'/>");
pub const NEXT: Symbol =
    symbol!("<path fill='#000' d='M5.500 6v12L15 12z'/><path d='M18.500 6v12'/>");
pub const STOP: Symbol = symbol!("<path fill='#000' d='M7 7h10v10H7z'/>");
pub const BACK: Symbol = symbol!("<path d='M19 12H5M11 6l-6 6 6 6'/>");
pub const DOWN: Symbol = symbol!("<path d='M6 9.500l6 6 6-6'/>");
pub const UP: Symbol = symbol!("<path d='M6 14.500l6-6 6 6'/>");
pub const LEFT: Symbol = symbol!("<path fill='#000' d='M15.500 6v12L7 12z'/>");
pub const RIGHT: Symbol = symbol!("<path fill='#000' d='M8.500 6v12L17 12z'/>");
pub const EXPAND: Symbol = symbol!("<path d='M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5'/>");
pub const ABOUT: Symbol = symbol!(
    "<circle cx='12' cy='12' r='9'/><path d='M9.300 9.500a2.700 2.700 0 1 1 3.800 2.500c-.8.4-1.100.9-1.100 1.700M12 17v.1'/>"
);
pub const PLUS: Symbol = symbol!("<path d='M12 6v12M6 12h12'/>");
pub const MINUS: Symbol = symbol!("<path d='M6 12h12'/>");
pub const ZOOM_IN: Symbol = symbol!(
    "<circle cx='10.500' cy='10.500' r='6.500'/><path d='M15.500 15.500L20 20M10.500 7.800v5.400M7.800 10.500h5.400'/>"
);
pub const ZOOM_OUT: Symbol = symbol!(
    "<circle cx='10.500' cy='10.500' r='6.500'/><path d='M15.500 15.500L20 20M7.800 10.500h5.400'/>"
);
pub const SOUND: Symbol = symbol!(
    "<path fill='#000' d='M4 9.500v5h3.500L12 18.500v-13L7.500 9.500z'/><path d='M15.500 9.200a4 4 0 0 1 0 5.600M18 6.500a7.800 7.800 0 0 1 0 11'/>"
);
pub const SILENT: Symbol = symbol!(
    "<path fill='#000' d='M4 9.500v5h3.500L12 18.500v-13L7.500 9.500z'/><path d='M16 9.500l5 5M21 9.500l-5 5'/>"
);
pub const FOLDER: Symbol = symbol!(
    "<path d='M3 7a2 2 0 0 1 2-2h4l2 2.500h8a2 2 0 0 1 2 2V17a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z'/>"
);
pub const KEEP: Symbol = symbol!("<path d='M6 4h12v16l-6-4.500L6 20z'/>");
pub const KEPT: Symbol = symbol!("<path fill='#000' d='M6 4h12v16l-6-4.500L6 20z'/>");
pub const DELETE: Symbol =
    symbol!("<path d='M4 7h16M9 7V4h6v3M6.500 7l1 13h9l1-13M10 11v5M14 11v5'/>");
pub const SHARE: Symbol = symbol!(
    "<path d='M12 15V4M7.500 8L12 3.500 16.500 8M5 12.500V18a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2v-5.500'/>"
);
pub const CLIP: Symbol = symbol!(
    "<circle cx='6' cy='6.500' r='2.600'/><circle cx='6' cy='17.500' r='2.600'/><path d='M8.300 8L20 17M8.300 16L20 7'/>"
);
pub const SWORDS: Symbol = symbol!(
    "<path d='M5 4l11 11M19 4L8 15M13 18.500l5.500-5.500M5.500 13l5.500 5.500M16.500 16.500L20 20M7.500 16.500L4 20'/>"
);
pub const SKULL: Symbol = symbol!(
    "<path d='M12 3a8 8 0 0 0-5 14.200V20.500h10v-3.300A8 8 0 0 0 12 3z'/><path stroke-width='3.200' d='M9 11.500v.1M15 11.500v.1'/><path d='M12 20v-2.500'/>"
);
pub const HELP: Symbol = symbol!(
    "<circle cx='9' cy='8' r='3.300'/><path d='M3 19.500c.4-3.900 2.700-5.900 6-5.900s5.600 2 6 5.900M15.800 4.900a3.300 3.300 0 0 1 0 6.200M17.500 14c2.100.8 3.200 2.600 3.500 5.500'/>"
);
pub const STAR: Symbol = symbol!(
    "<path d='M12 3.500l2.600 5.400 5.900.8-4.300 4.100 1 5.900L12 16.900l-5.200 2.800 1-5.900L3.500 9.700l5.900-.8z'/>"
);
pub const TOWER: Symbol = symbol!(
    "<path d='M6 20.500h12M8.500 20.500l.8-9M15.500 20.500l-.8-9M7 4v4.500l2 3h6l2-3V4M12 4v3M7 7.500h10'/>"
);
pub const FLAG: Symbol = symbol!("<path d='M6 21V4M6 5h12l-3 4 3 4H6'/>");
pub const CROWN: Symbol =
    symbol!("<path d='M5 19h14M5 15.500L3.500 7l5 3.500L12 5l3.500 5.500 5-3.500L19 15.500z'/>");
pub const LEVELS: Symbol = symbol!(
    "<path d='M6 4v6M6 15v5M12 4v2M12 11v9M18 4v9M18 18v2'/><circle cx='6' cy='12.500' r='2.200'/><circle cx='12' cy='8.500' r='2.200'/><circle cx='18' cy='15.500' r='2.200'/>"
);
pub const MICROPHONE: Symbol = symbol!(
    "<rect fill='#000' x='9' y='3.500' width='6' height='10.500' rx='3'/><path d='M5.500 11.500a6.500 6.500 0 0 0 13 0M12 18v3M9 21h6'/>"
);
