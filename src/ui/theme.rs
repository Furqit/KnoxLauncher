use super::*;
use std::borrow::Cow;

pub(super) const PAGE: u32 = 0x090a0c;
pub(super) const SIDEBAR: u32 = 0x0e1013;
pub(super) const CARD: u32 = 0x14161a;
pub(super) const CARD_2: u32 = 0x1c1f24;
pub(super) const HOVER: u32 = 0x24282f;
pub(super) const RULE: u32 = 0x23262d;
pub(super) const TEXT: u32 = 0xe4e6eb;
pub(super) const MUTED: u32 = 0x9ca3af;
pub(super) const BLUE: u32 = 0x781624;
pub(super) const BLUE_DIM: u32 = 0x4d0c16;
pub(super) const INK: u32 = 0xffedec;
pub(super) const ACCENT: u32 = 0xc98a91;
pub(super) const ORANGE: u32 = 0xffb95f;
pub(super) const RUST: u32 = 0xffb3ad;
pub(super) const RUST_DIM: u32 = 0x930013;
pub(super) const SAFE: u32 = 0x4ae176;
pub(super) const BADGE_JAR_BG: u32 = 0x653e00;
pub(super) const BADGE_JAR_FG: u32 = 0xffddb8;
pub(super) const BADGE_LOADER_BG: u32 = 0x380b12;
pub(super) const BADGE_LOADER_FG: u32 = 0xf5c6c9;
pub(super) const BADGE_UPDATE_BG: u32 = 0x653e00;
pub(super) const BADGE_UPDATE_FG: u32 = 0xffddb8;
pub(super) const BADGE_INSTALLED_BG: u32 = 0x0d2a1a;
pub(super) const BADGE_INSTALLED_FG: u32 = 0x6bff8f;
pub(super) const ANIMATE: bool = true;
pub(super) const CATEGORY_FILTERS: [(&str, &str); 10] = [
    ("Map", "Map"),
    ("Vehicle", "Vehicles"),
    ("Weapon", "Weapons"),
    ("Building", "building"),
    ("Framework", "Framework"),
    ("Quality of Life", "QOL"),
    ("UI", "Interface"),
    ("Traits and Jobs", "Traits"),
    ("Clothing", "Clothing/Armor"),
    ("Food", "Food"),
];

pub(super) trait DebugTag: InteractiveElement + Sized {
    fn tag(self, key: impl FnOnce() -> String) -> Self {
        let _ = key;
        self
    }
}

impl<T: InteractiveElement> DebugTag for T {}

pub(super) trait Interactive: Sized {
    fn interactive(self) -> Self;
}

pub(super) fn focus_ring() -> gpui_kit::BoxShadow {
    gpui_kit::BoxShadow::new(px(0.), px(0.), rgba(0xc98a91cc).into())
        .blur_radius(px(1.))
        .spread_radius(px(1.5))
        .inset()
}

impl Interactive for Stateful<Div> {
    fn interactive(self) -> Self {
        self.focusable()
            .tab_stop(true)
            .cursor_pointer()
            .active(|style| style.opacity(0.85))
            .focus_visible(|style| style.shadow(vec![focus_ring()]))
    }
}

pub fn init_kit(cx: &mut gpui_kit::App) {
    gpui_kit::init(cx);
    load_fonts(cx);
    use gpui_kit::component::Theme;
    Theme::change(gpui_kit::component::ThemeMode::Dark, None, cx);
    Theme::update(cx, |theme| {
        theme.colors.background = rgb(PAGE).into();
        theme.colors.foreground = rgb(TEXT).into();
        theme.colors.popover = rgb(CARD).into();
        theme.colors.popover_foreground = rgb(TEXT).into();
        theme.colors.primary = rgb(BLUE).into();
        theme.colors.primary_foreground = rgb(INK).into();
        theme.colors.primary_hover = rgb(BLUE_DIM).into();
        theme.colors.secondary = rgb(CARD_2).into();
        theme.colors.secondary_foreground = rgb(TEXT).into();
        theme.colors.muted = rgb(CARD_2).into();
        theme.colors.muted_foreground = rgb(MUTED).into();
        theme.colors.accent = rgb(HOVER).into();
        theme.colors.accent_foreground = rgb(TEXT).into();
        theme.colors.danger = rgb(RUST_DIM).into();
        theme.colors.danger_foreground = rgb(RUST).into();
        theme.colors.border = rgb(RULE).into();
        theme.colors.input = rgb(CARD).into();
        theme.colors.ring = rgb(ACCENT).into();
        theme.colors.selection = rgba(0x78162466).into();
        theme.colors.button = rgb(CARD_2).into();
        theme.colors.button_hover = rgb(HOVER).into();
        theme.colors.button_active = rgb(HOVER).into();
        theme.colors.button_foreground = rgb(TEXT).into();
        theme.radius = px(6.);
        theme.radius_lg = px(8.);
        theme.font_family = "Commissioner".into();
        theme.mono_font_family = "Source Code Pro".into();
    });
}

fn load_fonts(cx: &gpui_kit::App) {
    let fonts = [
        Cow::Borrowed(include_bytes!("../../assets/fonts/Commissioner-Regular.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../../assets/fonts/Commissioner-SemiBold.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../../assets/fonts/Commissioner-Bold.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../../assets/fonts/AlbertSans-Regular.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../../assets/fonts/AlbertSans-SemiBold.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../../assets/fonts/AlbertSans-Bold.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../../assets/fonts/SourceCodePro-Regular.otf").as_slice()),
        Cow::Borrowed(include_bytes!("../../assets/fonts/SourceCodePro-Medium.otf").as_slice()),
        Cow::Borrowed(include_bytes!("../../assets/fonts/MaterialSymbolsOutlined.ttf").as_slice()),
    ];
    if let Err(error) = cx.text_system().add_fonts(fonts.into()) {
        eprintln!("cannot load embedded fonts: {error}");
    }
}

pub(super) fn grid_columns(window: &Window) -> u16 {
    let available = (window.viewport_size().width.as_f32() - 268.).clamp(0., 1360.);
    if available >= 1240. {
        5
    } else if available >= 760. {
        3
    } else if available >= 520. {
        2
    } else {
        1
    }
}

pub(super) fn hover_factor(
    id: &str,
    hovered: bool,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) -> f32 {
    use gpui_kit::base::motion::{Transition, transition};
    transition(
        format!("hover-{id}"),
        if hovered { 1.0 } else { 0.0 },
        Transition::new(Duration::from_millis(90)).ease(cubic_bezier(0.2, 0.0, 0.0, 1.0)),
        window,
        cx,
    )
}

pub(super) fn hover_color(
    id: &str,
    hovered: bool,
    base: u32,
    target: u32,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) -> gpui_kit::Hsla {
    use gpui_kit::base::animation::Lerp as _;
    let factor = hover_factor(id, hovered, window, cx);
    gpui_kit::Hsla::from(rgb(base)).lerp(&gpui_kit::Hsla::from(rgb(target)), factor)
}

pub(super) fn sans<T: Styled>(el: T, size: f32) -> T {
    el.font_family("Commissioner").text_size(px(size))
}

pub(super) fn condensed<T: Styled>(el: T, size: f32) -> T {
    el.font_family("Albert Sans").font_weight(FontWeight::BOLD).text_size(px(size))
}

pub(super) fn mono<T: Styled>(el: T, size: f32) -> T {
    el.font_family("Source Code Pro").font_weight(FontWeight::MEDIUM).text_size(px(size))
}

pub(super) fn icon<T: Styled>(el: T, size: f32) -> T {
    el.font_family("Material Symbols Outlined").font_weight(FontWeight::NORMAL).text_size(px(size))
}

pub(super) fn hover_surface<T: Styled>(el: T) -> T {
    el.bg(rgb(HOVER))
}

pub(super) fn hover_surface_text<T: Styled>(el: T) -> T {
    el.bg(rgb(HOVER)).text_color(rgb(TEXT))
}

pub(super) fn hover_icon<T: Styled>(el: T) -> T {
    el.bg(rgb(CARD_2)).text_color(rgb(TEXT))
}

pub(super) fn hover_text<T: Styled>(el: T) -> T {
    el.text_color(rgb(TEXT))
}

pub(super) fn hover_dim<T: Styled>(el: T) -> T {
    el.opacity(0.9)
}
