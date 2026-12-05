use super::*;

pub(super) fn empty_config(text: &str) -> Div {
    div()
        .p_6()
        .rounded(px(8.))
        .border_1()
        .border_color(rgb(RULE))
        .child(sans(div(), 13.).text_color(rgb(MUTED)).child(text.to_owned()))
}

pub(super) fn error_note(text: &str) -> Div {
    div()
        .px_3()
        .py_2()
        .rounded(px(4.))
        .border_1()
        .border_color(rgb(RUST))
        .bg(rgb(CARD_2))
        .child(sans(div(), 11.).text_color(rgb(RUST)).child(text.to_owned()))
}

pub(super) fn step_number(value: &str, delta: f64) -> String {
    let current = value.parse::<f64>().unwrap_or(0.0);
    let decimal = value.contains('.');
    let next = current + if decimal { delta * 0.1 } else { delta };
    if decimal {
        let text = format!("{next:.2}");
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        format!("{next:.0}")
    }
}

pub(super) fn config_step_button(
    glyph: &'static str,
    key: String,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut gpui_kit::App) + 'static,
) -> Stateful<Div> {
    div()
        .id(("config-step".into(), key))
        .interactive()
        .w(px(24.))
        .h(px(24.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.))
        .border_1()
        .border_color(rgb(RULE))
        .text_color(rgb(MUTED))
        .hover(hover_surface_text)
        .on_click(on_click)
        .child(icon(div(), 14.).child(glyph))
}

pub(super) fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(super) fn percent(done: u64, total: u64) -> f64 {
    if total == 0 { 0.0 } else { (done as f64 / total as f64) * 100.0 }
}

pub(super) fn dir_size(path: &std::path::Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };
    entries
        .flatten()
        .map(|entry| {
            let path = entry.path();
            let Ok(file_type) = entry.file_type() else {
                return 0;
            };
            if file_type.is_symlink() {
                return 0;
            }
            entry.metadata().map_or(0, |metadata| {
                if metadata.is_dir() { dir_size(&path) } else { metadata.len() }
            })
        })
        .sum()
}

pub(super) fn order_of(list: Option<&ActiveList>, id: &str) -> Option<usize> {
    list.and_then(|list| list.mods.iter().position(|entry| entry == id))
}

pub(super) fn dependency_row(label: &str, status: String, ok: bool) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .px_4()
        .py_3()
        .border_b_1()
        .border_color(rgb(RULE))
        .child(sans(div().min_w_0().truncate(), 12.).text_color(rgb(TEXT)).child(label.to_owned()))
        .child(
            mono(div().flex_shrink_0(), 10.)
                .text_color(rgb(if ok { SAFE } else { MUTED }))
                .child(status),
        )
}

pub(super) fn settings_heading(title: &'static str, badge: Option<(String, bool)>) -> Div {
    let mut head = div().flex().items_center().justify_between().w_full().child(
        sans(div(), 16.).font_weight(FontWeight::SEMIBOLD).text_color(rgb(TEXT)).child(title),
    );
    if let Some((label, show_check)) = badge {
        head = head.child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .when(show_check, |el| {
                    el.child(icon(div(), 16.).text_color(rgb(MUTED)).child("check"))
                })
                .child(mono(div(), 11.).text_color(rgb(MUTED)).child(label)),
        );
    }
    head
}

pub(super) fn close_button(
    id: &'static str,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut gpui_kit::App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .tag(move || id.to_owned())
        .role(gpui_kit::Role::Button)
        .aria_label("Close")
        .interactive()
        .w(px(28.))
        .h(px(28.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.))
        .bg(rgb(CARD_2))
        .text_color(rgb(TEXT))
        .hover(|el| el.bg(rgb(HOVER)))
        .on_click(on_click)
        .child(icon(div(), 16.).child("close"))
}

pub(super) fn card_icon_button(
    glyph: &'static str,
    id: (&'static str, String),
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut gpui_kit::App) + 'static,
) -> Stateful<Div> {
    let key = format!("icon:{}:{}", id.0, id.1);
    div()
        .id((id.0.into(), id.1))
        .tag(move || key)
        .role(gpui_kit::Role::Button)
        .aria_label(glyph)
        .interactive()
        .w(px(28.))
        .h(px(28.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.))
        .text_color(rgb(MUTED))
        .hover(hover_icon)
        .on_click(move |event, window, cx| {
            cx.stop_propagation();
            on_click(event, window, cx);
        })
        .child(icon(div(), 15.).child(glyph))
}

pub(super) fn compact_arrow(
    glyph: &'static str,
    key: String,
    enabled: bool,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut gpui_kit::App) + 'static,
) -> Stateful<Div> {
    let tag = format!("arrow:{key}");
    div()
        .id(("arrow".into(), key))
        .tag(move || tag)
        .focusable()
        .tab_stop(enabled)
        .when(enabled, move |el| {
            el.cursor_pointer().hover(|el| el.bg(rgb(HOVER)).text_color(rgb(TEXT))).on_click(
                move |event, window, cx| {
                    cx.stop_propagation();
                    on_click(event, window, cx);
                },
            )
        })
        .w(px(28.))
        .h(px(28.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.))
        .bg(rgb(CARD_2))
        .border_1()
        .border_color(rgb(RULE))
        .text_color(rgb(if enabled { TEXT } else { 0x5b626d }))
        .child(icon(div(), 16.).child(glyph))
}

pub(super) fn sort_option(
    prefix: &'static str,
    label: &str,
    active: bool,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut gpui_kit::App) + 'static,
) -> Stateful<Div> {
    let tag = format!("{prefix}:{label}");
    div()
        .id((prefix.into(), label.to_owned()))
        .tag(move || tag)
        .interactive()
        .flex()
        .items_center()
        .justify_between()
        .px_3()
        .py_2()
        .rounded(px(4.))
        .when(active, |el| el.bg(rgb(CARD_2)))
        .hover(hover_surface)
        .on_click(on_click)
        .child(
            sans(div(), 11.)
                .text_color(rgb(if active { TEXT } else { MUTED }))
                .child(label.to_owned()),
        )
        .when(active, |el| el.child(icon(div(), 13.).text_color(rgb(ACCENT)).child("check")))
}

pub(super) fn menu_item(
    prefix: &'static str,
    glyph: &'static str,
    label: &'static str,
    danger: bool,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut gpui_kit::App) + 'static,
) -> Stateful<Div> {
    menu_item_sized(prefix, glyph, label, danger, 12., on_click)
}

pub(super) fn menu_item_sized(
    prefix: &'static str,
    glyph: &'static str,
    label: &'static str,
    danger: bool,
    size: f32,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut gpui_kit::App) + 'static,
) -> Stateful<Div> {
    let key = format!("{prefix}:{label}");
    div()
        .id((prefix.into(), label))
        .tag(move || key)
        .role(gpui_kit::Role::MenuItem)
        .aria_label(label)
        .interactive()
        .flex()
        .items_center()
        .gap_2()
        .px_2()
        .py_1()
        .rounded(px(4.))
        .text_color(rgb(if danger { RUST } else { MUTED }))
        .when(!danger, |el| el.hover(hover_surface_text))
        .when(danger, |el| el.hover(|el| el.bg(rgb(RUST_DIM)).text_color(rgb(0xffdad7))))
        .on_click(on_click)
        .child(icon(div(), 15.).child(glyph))
        .child(sans(div(), size).child(label))
}

pub(super) fn action_button(
    id: String,
    label: &str,
    icon_name: &'static str,
    primary: bool,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut gpui_kit::App) + 'static,
) -> Stateful<Div> {
    let key = format!("action:{label}");
    div()
        .id(("action".into(), id))
        .tag(move || key)
        .interactive()
        .flex()
        .items_center()
        .gap_1()
        .px_3()
        .py_2()
        .rounded(px(6.))
        .when(primary, |el| el.bg(rgb(BLUE)).text_color(rgb(INK)))
        .when(!primary, |el| el.bg(rgb(CARD_2)).text_color(rgb(TEXT)))
        .hover(hover_dim)
        .on_click(on_click)
        .child(icon(div(), 16.).child(icon_name))
        .child(sans(div(), 13.).font_weight(FontWeight::SEMIBOLD).child(label.to_owned()))
}

pub(super) fn initials(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).take(2).collect::<String>().to_uppercase()
}

pub(super) fn card_cover(path: Option<PathBuf>, title: &str, initials_size: f32, tint: u32) -> Div {
    let mut cover = div().relative().w_full().h(px(176.)).overflow_hidden().bg(rgb(CARD_2));
    if let Some(path) = path {
        cover = cover
            .child(img(path).absolute().top_0().left_0().size_full().object_fit(ObjectFit::Cover));
    } else {
        cover =
            cover.child(div().size_full().flex().items_center().justify_center().child(
                condensed(div(), initials_size).text_color(rgba(tint)).child(initials(title)),
            ));
    }
    cover
}

pub(super) fn poster_of(item: &InstalledMod) -> Option<PathBuf> {
    ["poster.png", "42/poster.png", "common/poster.png"]
        .into_iter()
        .map(|relative| item.dir.join(relative))
        .find(|path| path.is_file())
}

pub(super) fn loader_label(loader: LoaderKind) -> &'static str {
    match loader {
        LoaderKind::Vanilla => "Vanilla",
        LoaderKind::ZombieBuddy => "ZombieBuddy",
        LoaderKind::Avrix => "Avrix",
        LoaderKind::Leaf => "Leaf",
    }
}

pub(super) fn is_enabled(list: Option<&ActiveList>, id: &str) -> bool {
    list.is_some_and(|list| list.mods.iter().any(|entry| entry == id))
}

impl BrowseFilters {
    pub(super) fn from_applied(app: &KnoxApp) -> Self {
        Self {
            build: app.browse_build,
            categories: app.browse_categories.clone(),
            days: app.browse_days,
            bytecode: app.browse_bytecode,
            compatible: app.browse_compatible,
            deps: app.browse_deps,
            hide_installed: app.browse_hide_installed,
        }
    }

    pub(super) fn active_count(&self) -> usize {
        usize::from(self.build.is_some())
            + usize::from(!self.categories.is_empty())
            + usize::from(self.days.is_some())
            + usize::from(self.bytecode.is_some())
            + usize::from(self.compatible)
            + usize::from(self.deps)
            + usize::from(self.hide_installed)
    }
}

impl ModFilters {
    pub(super) fn from_applied(app: &KnoxApp) -> Self {
        Self {
            status: app.mod_status,
            source: app.source,
            loader: app.mod_type,
            categories: app.mod_categories.clone(),
            updates_only: app.mod_updates_only,
            jar: app.mod_jar,
            config: app.mod_config,
            show_disabled: app.mod_show_disabled,
        }
    }

    pub(super) fn active_count(&self) -> usize {
        usize::from(self.status != ModStatus::All)
            + usize::from(self.source != ModSource::All)
            + usize::from(self.loader != ModType::Any)
            + usize::from(!self.categories.is_empty())
            + usize::from(self.updates_only)
            + usize::from(self.jar.is_some())
            + usize::from(self.config.is_some())
            + usize::from(!self.show_disabled)
    }
}

pub(super) fn enabled_count(list: Option<&ActiveList>, mods: &[InstalledMod]) -> usize {
    list.map_or(0, |list| {
        list.mods.iter().filter(|id| mods.iter().any(|item| &item.id == *id)).count()
    })
}

pub(super) fn exit_text(status: ExitStatus) -> String {
    status.code().map_or_else(|| "signal".to_owned(), |code| code.to_string())
}

pub(super) fn store_dir(install: &Install) -> PathBuf {
    install.cache_dir.join("knox-launcher")
}
