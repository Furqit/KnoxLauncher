use super::*;

const MAX_DESCRIPTION_IMAGE_WIDTH: f32 = 568.;
use gpui_kit::{
    FontStyle, HighlightStyle, Hsla, InteractiveText, StrikethroughStyle, StyledText,
    UnderlineStyle,
};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct InlineStyle {
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
    link: bool,
}

#[derive(Default)]
pub(super) struct Rich {
    text: String,
    marks: Vec<(usize, usize, InlineStyle)>,
    links: Vec<(usize, usize, String)>,
}

impl Rich {
    fn push(&mut self, text: &str, style: InlineStyle) {
        if text.is_empty() {
            return;
        }
        let start = self.text.len();
        self.text.push_str(text);
        let end = self.text.len();
        if style == InlineStyle::default() {
            return;
        }
        if let Some((_, last_end, last_style)) = self.marks.last_mut()
            && *last_end == start
            && *last_style == style
        {
            *last_end = end;
            return;
        }
        self.marks.push((start, end, style));
    }

    fn is_empty(&self) -> bool {
        self.text.chars().all(|ch| ch.is_whitespace() || matches!(ch, '\u{200b}' | '\u{feff}'))
    }
}

pub(super) enum Block {
    Heading(u8, Rich),
    Paragraph { rich: Rich, quote: bool },
    List { ordered: bool, items: Vec<Rich> },
    Table { header: bool, rows: Vec<Vec<Rich>> },
    Code(String),
    Image(String),
    Rule,
}

struct TableState {
    header: bool,
    rows: Vec<Vec<Rich>>,
    row: Vec<Rich>,
}

struct Parser {
    blocks: Vec<Block>,
    rich: Rich,
    heading: Option<u8>,
    list: Option<bool>,
    items: Vec<Rich>,
    item: Rich,
    quote: u32,
    table: Option<TableState>,
    cell: Option<Rich>,
    code: Option<String>,
    image: Option<String>,
    noparse: bool,
    bold: u32,
    italic: u32,
    underline: u32,
    strike: u32,
    link: u32,
    link_start: Option<usize>,
    link_url: Option<String>,
    pending_newlines: u32,
}

impl Parser {
    fn new() -> Self {
        Self {
            blocks: Vec::new(),
            rich: Rich::default(),
            heading: None,
            list: None,
            items: Vec::new(),
            item: Rich::default(),
            quote: 0,
            table: None,
            cell: None,
            code: None,
            image: None,
            noparse: false,
            bold: 0,
            italic: 0,
            underline: 0,
            strike: 0,
            link: 0,
            link_start: None,
            link_url: None,
            pending_newlines: 0,
        }
    }

    fn style(&self) -> InlineStyle {
        InlineStyle {
            bold: self.bold > 0,
            italic: self.italic > 0,
            underline: self.underline > 0,
            strike: self.strike > 0,
            link: self.link > 0,
        }
    }

    fn target(&mut self) -> &mut Rich {
        if let Some(cell) = self.cell.as_mut() {
            return cell;
        }
        if self.list.is_some() { &mut self.item } else { &mut self.rich }
    }

    fn push(&mut self, text: &str) {
        let style = self.style();
        self.target().push(text, style);
    }

    fn space(&mut self) {
        if self.table.is_some() {
            if self.cell.is_some() && self.pending_newlines > 0 {
                self.push(" ");
            }
            self.pending_newlines = 0;
            return;
        }
        if self.pending_newlines >= 2 {
            self.flush();
        } else if self.pending_newlines == 1 && !self.target().is_empty() {
            self.push(" ");
        }
        self.pending_newlines = 0;
    }

    fn text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        if let Some(code) = self.code.as_mut() {
            code.push_str(text);
            return;
        }
        if let Some(image) = self.image.as_mut() {
            image.push_str(&decode_entities(text));
            return;
        }
        self.space();
        self.push(&decode_entities(text));
    }

    fn newline(&mut self) {
        if let Some(code) = self.code.as_mut() {
            code.push('\n');
            return;
        }
        if self.image.is_some() {
            return;
        }
        if self.table.is_some() {
            if self.cell.is_some() {
                self.push(" ");
            }
            return;
        }
        if self.heading.is_some() {
            self.push(" ");
            return;
        }
        if self.list.is_some() {
            self.pending_newlines = 1;
            return;
        }
        self.pending_newlines += 1;
    }

    fn flush(&mut self) {
        self.pending_newlines = 0;
        if self.table.is_some() {
            return;
        }
        if self.list.is_some() {
            self.flush_item();
            return;
        }
        let rich = std::mem::take(&mut self.rich);
        if let Some(level) = self.heading.take() {
            if !rich.is_empty() {
                self.blocks.push(Block::Heading(level, rich));
            }
        } else if !rich.is_empty() {
            self.blocks.push(Block::Paragraph { rich, quote: self.quote > 0 });
        }
    }

    fn flush_item(&mut self) {
        self.pending_newlines = 0;
        let item = std::mem::take(&mut self.item);
        if !item.is_empty() {
            self.items.push(item);
        }
    }

    fn flush_cell(&mut self) {
        let Some(cell) = self.cell.take() else {
            return;
        };
        if let Some(table) = self.table.as_mut() {
            table.row.push(cell);
        }
    }

    fn flush_row(&mut self) {
        self.flush_cell();
        if let Some(table) = self.table.as_mut()
            && !table.row.is_empty()
        {
            table.rows.push(std::mem::take(&mut table.row));
        }
    }

    fn flush_table(&mut self) {
        self.flush_row();
        if let Some(table) = self.table.take()
            && !table.rows.is_empty()
        {
            self.blocks.push(Block::Table { header: table.header, rows: table.rows });
        }
    }

    fn close_list(&mut self) {
        self.flush_item();
        if let Some(ordered) = self.list.take()
            && !self.items.is_empty()
        {
            self.blocks.push(Block::List { ordered, items: std::mem::take(&mut self.items) });
        }
    }

    fn begin_link(&mut self, inner: &str) {
        let explicit = inner
            .split_once('=')
            .map(|(_, value)| value.trim().trim_matches('"').trim_matches('\''))
            .filter(|url| web_url(url));
        self.link_start = Some(self.target().text.len());
        self.link_url = explicit.map(str::to_owned);
        self.link += 1;
    }

    fn end_link(&mut self) {
        self.link = self.link.saturating_sub(1);
        let Some(start) = self.link_start.take() else {
            return;
        };
        let end = self.target().text.len();
        let text = self.target().text.get(start..end).unwrap_or_default().trim().to_owned();
        let url = self.link_url.take().or_else(|| web_url(&text).then_some(text));
        if let Some(url) = url {
            self.target().links.push((start, end, url));
        }
    }

    fn tag(&mut self, inner: &str) {
        let lower = inner.trim().to_ascii_lowercase();
        let name = lower.split('=').next().unwrap_or("").trim();
        let closing = name.starts_with('/');
        let key = name.trim_start_matches('/');

        if key == "noparse" {
            self.noparse = !closing;
            return;
        }
        if self.noparse {
            self.push(&format!("[{inner}]"));
            return;
        }

        if self.code.is_some() {
            if key == "code" && closing {
                let code = self.code.take().unwrap_or_default();
                if !code.trim().is_empty() {
                    self.blocks.push(Block::Code(code.trim_end().to_owned()));
                }
            } else if let Some(code) = self.code.as_mut() {
                code.push_str(&format!("[{inner}]"));
            }
            return;
        }

        if self.image.is_some() {
            if key == "img" && closing {
                let url = self.image.take().unwrap_or_default();
                let url = url.trim().trim_end_matches(']').trim().to_owned();
                if !url.is_empty() {
                    self.blocks.push(Block::Image(url));
                }
            } else if let Some(image) = self.image.as_mut() {
                image.push_str(&format!("[{inner}]"));
            }
            return;
        }

        if self.table.is_some() {
            match (closing, key) {
                (false, "tr") | (true, "tr") => self.flush_row(),
                (false, "th" | "td") => {
                    self.flush_cell();
                    if key == "th"
                        && let Some(table) = self.table.as_mut()
                    {
                        table.header = true;
                    }
                    self.cell = Some(Rich::default());
                }
                (true, "th" | "td") => self.flush_cell(),
                (true, "table") => self.flush_table(),
                _ => {}
            }
            return;
        }
        if !closing && key == "table" {
            self.flush();
            self.table = Some(TableState { header: false, rows: Vec::new(), row: Vec::new() });
            return;
        }

        match (closing, key) {
            (true, "b") => self.bold = self.bold.saturating_sub(1),
            (false, "b") => self.bold += 1,
            (true, "i") => self.italic = self.italic.saturating_sub(1),
            (false, "i") => self.italic += 1,
            (true, "u") => self.underline = self.underline.saturating_sub(1),
            (false, "u") => self.underline += 1,
            (true, "s" | "strike") => self.strike = self.strike.saturating_sub(1),
            (false, "s" | "strike") => self.strike += 1,
            (true, "url") => self.end_link(),
            (false, "url") => self.begin_link(inner),
            (false, "h1" | "h2" | "h3" | "h4" | "h5" | "h6") => {
                self.flush();
                self.heading = key[1..].parse::<u8>().ok();
            }
            (true, "h1" | "h2" | "h3" | "h4" | "h5" | "h6") => self.flush(),
            (false, "hr") => {
                self.flush();
                self.blocks.push(Block::Rule);
            }
            (false, "br") => self.newline(),
            (false, "list") => {
                self.flush();
                self.list = Some(false);
            }
            (false, "olist") => {
                self.flush();
                self.list = Some(true);
            }
            (true, "list" | "olist") => self.close_list(),
            (false, "*") => {
                if self.list.is_some() {
                    self.flush_item();
                } else {
                    self.push("*");
                }
            }
            (false, "img") => {
                self.flush();
                self.image = Some(String::new());
            }
            (false, "code") => {
                self.flush();
                self.code = Some(String::new());
            }
            (false, "quote") => {
                self.flush();
                self.quote += 1;
            }
            (true, "quote") => {
                self.flush();
                self.quote = self.quote.saturating_sub(1);
            }
            _ => {}
        }
    }

    fn finish(mut self) -> Vec<Block> {
        if self.table.is_some() {
            self.flush_table();
        } else if self.list.is_some() {
            self.close_list();
        } else {
            self.flush();
        }
        self.blocks
    }
}

fn web_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://")
}

fn decode_entities(text: &str) -> std::borrow::Cow<'_, str> {
    if !text.contains('&') {
        return std::borrow::Cow::Borrowed(text);
    }
    std::borrow::Cow::Owned(
        text.replace("&amp;", "&")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&#39;", "'")
            .replace("&apos;", "'")
            .replace("&nbsp;", " "),
    )
}

fn known_tag(name: &str) -> bool {
    matches!(
        name,
        "b" | "i"
            | "u"
            | "s"
            | "strike"
            | "spoiler"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "hr"
            | "br"
            | "list"
            | "olist"
            | "*"
            | "url"
            | "img"
            | "code"
            | "quote"
            | "noparse"
            | "color"
            | "size"
            | "font"
            | "center"
            | "left"
            | "right"
            | "table"
            | "tr"
            | "td"
            | "th"
            | "previewyoutube"
            | "video"
            | "audio"
            | "oembed"
            | "plain"
    )
}

fn tag_at(input: &str, start: usize) -> Option<(String, usize)> {
    let rest = &input[start + 1..];
    let close = rest.find(']')?;
    if close > 120 {
        return None;
    }
    let inner = &rest[..close];
    if inner.contains('\n') || inner.contains('[') || inner.contains(']') {
        return None;
    }
    let name =
        inner.trim().split('=').next().unwrap_or("").trim_start_matches('/').to_ascii_lowercase();
    if name.is_empty() || !name.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '*') {
        return None;
    }
    if !known_tag(&name) {
        return None;
    }
    Some((inner.to_owned(), start + 1 + close + 1))
}

pub(super) fn parse(input: &str) -> Vec<Block> {
    let mut parser = Parser::new();
    let mut index = 0;
    while index < input.len() {
        let ch = input[index..].chars().next().unwrap_or(' ');
        if ch == '[' {
            if let Some((inner, end)) = tag_at(input, index) {
                parser.tag(&inner);
                index = end;
                continue;
            }
            parser.text("[");
            index += 1;
            continue;
        }
        if ch == '\n' {
            parser.newline();
            index += 1;
            continue;
        }
        let start = index;
        let mut end = index;
        while end < input.len() {
            let current = input[end..].chars().next().unwrap_or(' ');
            if current == '[' || current == '\n' {
                break;
            }
            end += current.len_utf8();
        }
        parser.text(&input[start..end]);
        index = end;
    }
    parser.finish()
}

fn highlights(
    rich: &Rich,
    hovered: Option<&std::ops::Range<usize>>,
) -> Vec<(std::ops::Range<usize>, HighlightStyle)> {
    rich.marks
        .iter()
        .map(|(start, end, style)| {
            let mut highlight = HighlightStyle::default();
            if style.bold {
                highlight.font_weight = Some(FontWeight::SEMIBOLD);
            }
            if style.italic {
                highlight.font_style = Some(FontStyle::Italic);
            }
            let link_hovered =
                hovered.is_some_and(|range| *start < range.end && range.start < *end);
            if style.underline || (style.link && link_hovered) {
                highlight.underline =
                    Some(UnderlineStyle { thickness: px(1.), color: None, wavy: false });
            }
            if style.strike {
                highlight.strikethrough =
                    Some(StrikethroughStyle { thickness: px(1.), color: None });
            }
            if style.link {
                highlight.color = Some(Hsla::from(rgb(ACCENT)));
            }
            (*start..*end, highlight)
        })
        .collect()
}

fn rich_text(
    rich: &Rich,
    id: usize,
    hover: Option<&(usize, std::ops::Range<usize>)>,
    entity: &gpui_kit::Entity<KnoxApp>,
) -> gpui_kit::AnyElement {
    let hovered = hover.filter(|(hover_id, _)| *hover_id == id).map(|(_, range)| range);
    let text = StyledText::new(rich.text.clone()).with_highlights(highlights(rich, hovered));
    let wrapper = div().relative().w_full();
    if rich.links.is_empty() {
        return wrapper.child(text).into_any_element();
    }
    let ranges: Vec<std::ops::Range<usize>> =
        rich.links.iter().map(|(start, end, _)| *start..*end).collect();
    let urls: Vec<String> = rich.links.iter().map(|(_, _, url)| url.clone()).collect();
    let links = rich.links.clone();
    let interactive = InteractiveText::new(("workshop-link", id), text)
        .on_click(ranges, move |index, _, _| {
            if let Some(url) = urls.get(index) {
                open_link(url);
            }
        })
        .on_hover({
            let entity = entity.clone();
            move |index: Option<usize>, _, _, app| {
                let next = index.and_then(|index| {
                    links
                        .iter()
                        .find(|(start, end, _)| (*start..*end).contains(&index))
                        .map(|(start, end, _)| (id, *start..*end))
                });
                entity.update(app, |this, cx| {
                    if this.workshop_link_hover != next {
                        this.workshop_link_hover = next;
                        cx.notify();
                    }
                });
            }
        });
    let cursor = if hovered.is_some() {
        gpui_kit::CursorStyle::PointingHand
    } else {
        gpui_kit::CursorStyle::Arrow
    };
    wrapper
        .child(interactive)
        .child(
            div().id(("workshop-link-overlay", id)).absolute().inset_0().cursor(cursor).on_hover({
                let entity = entity.clone();
                move |hovered: &bool, _, app| {
                    if !*hovered {
                        entity.update(app, |this, cx| {
                            if this
                                .workshop_link_hover
                                .as_ref()
                                .is_some_and(|(block, _)| *block == id)
                            {
                                this.workshop_link_hover = None;
                                cx.notify();
                            }
                        });
                    }
                }
            }),
        )
        .into_any_element()
}

fn paragraph(
    rich: &Rich,
    quote: bool,
    id: usize,
    hover: Option<&(usize, std::ops::Range<usize>)>,
    entity: &gpui_kit::Entity<KnoxApp>,
) -> Div {
    let mut el = sans(div(), 13.)
        .line_height(px(20.))
        .text_color(rgb(if quote { TEXT } else { MUTED }))
        .child(rich_text(rich, id, hover, entity));
    if quote {
        el = el.border_l_2().border_color(rgb(ACCENT)).pl_3();
    }
    el
}

fn list(
    ordered: bool,
    items: &[Rich],
    ids: &mut usize,
    hover: Option<&(usize, std::ops::Range<usize>)>,
    entity: &gpui_kit::Entity<KnoxApp>,
) -> Div {
    let mut rows = div().flex().flex_col().gap_2();
    for (index, item) in items.iter().enumerate() {
        let id = *ids;
        *ids += 1;
        let marker = if ordered { format!("{}.", index + 1) } else { "\u{2022}".to_owned() };
        rows = rows.child(
            div()
                .flex()
                .items_start()
                .gap_2()
                .child(
                    sans(div(), 13.)
                        .w(px(20.))
                        .flex_shrink_0()
                        .text_color(rgb(MUTED))
                        .child(marker),
                )
                .child(
                    sans(div(), 13.)
                        .flex_1()
                        .min_w_0()
                        .line_height(px(20.))
                        .text_color(rgb(MUTED))
                        .child(rich_text(item, id, hover, entity)),
                ),
        );
    }
    rows
}

fn render_block(
    block: &Block,
    images: &std::collections::HashMap<String, PathBuf>,
    ids: &mut usize,
    hover: Option<&(usize, std::ops::Range<usize>)>,
    entity: &gpui_kit::Entity<KnoxApp>,
) -> Div {
    match block {
        Block::Heading(level, rich) => {
            let level = *level;
            let size = match level {
                1 => 20.,
                2 => 16.,
                3 => 14.,
                _ => 13.,
            };
            let weight = if level <= 2 { FontWeight::BOLD } else { FontWeight::SEMIBOLD };
            let id = *ids;
            *ids += 1;
            let mut el = sans(div(), size)
                .font_weight(weight)
                .line_height(px(size + 6.))
                .text_color(rgb(TEXT))
                .child(rich_text(rich, id, hover, entity));
            if level == 1 {
                el = el.mt_1();
            }
            el
        }
        Block::Paragraph { rich, quote } => {
            let id = *ids;
            *ids += 1;
            paragraph(rich, *quote, id, hover, entity)
        }
        Block::List { ordered, items } => list(*ordered, items, ids, hover, entity),
        Block::Table { header, rows } => {
            let mut table = div()
                .w_full()
                .flex()
                .flex_col()
                .rounded(px(6.))
                .overflow_hidden()
                .border_1()
                .border_color(rgb(RULE));
            for (row_index, row) in rows.iter().enumerate() {
                let is_header = *header && row_index == 0;
                let mut row_el = div()
                    .flex()
                    .items_start()
                    .gap_3()
                    .px_3()
                    .py_2()
                    .when(row_index + 1 < rows.len(), |el| el.border_b_1().border_color(rgb(RULE)))
                    .when(is_header, |el| el.bg(rgb(CARD_2)));
                for (cell_index, cell) in row.iter().enumerate() {
                    let id = *ids;
                    *ids += 1;
                    row_el = row_el.child(
                        div()
                            .min_w_0()
                            .when(cell_index == 0, |el| el.w(px(210.)).flex_shrink_0())
                            .when(cell_index > 0, |el| el.flex_1())
                            .child(
                                sans(div(), 12.)
                                    .line_height(px(18.))
                                    .font_weight(if is_header {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .text_color(rgb(if is_header { TEXT } else { MUTED }))
                                    .child(rich_text(cell, id, hover, entity)),
                            ),
                    );
                }
                table = table.child(row_el);
            }
            table
        }
        Block::Code(text) => mono(div(), 12.)
            .w_full()
            .rounded(px(6.))
            .bg(rgb(CARD_2))
            .p_3()
            .text_color(rgb(TEXT))
            .line_height(px(18.))
            .child(StyledText::new(text.clone())),
        Block::Image(url) => {
            let Some(path) = images.get(url) else {
                return div()
                    .w_full()
                    .max_w(px(MAX_DESCRIPTION_IMAGE_WIDTH))
                    .h(px(140.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .rounded(px(6.))
                    .bg(rgb(CARD_2))
                    .text_color(rgb(MUTED))
                    .child(icon(div(), 16.).child("image"))
                    .child(sans(div(), 11.).child("Image not available"));
            };
            if url.contains("shields.io") {
                return div().w_full().flex().justify_center().child(
                    img(path.clone())
                        .h(px(24.))
                        .max_w(gpui_kit::relative(1.0))
                        .object_fit(ObjectFit::Contain),
                );
            }
            div()
                .w_full()
                .max_w(px(MAX_DESCRIPTION_IMAGE_WIDTH))
                .rounded(px(6.))
                .overflow_hidden()
                .child(
                    img(path.clone())
                        .w_full()
                        .max_w(px(MAX_DESCRIPTION_IMAGE_WIDTH))
                        .object_fit(ObjectFit::Contain),
                )
        }
        Block::Rule => div().w_full().h(px(1.)).bg(rgb(RULE)).my_1(),
    }
}

pub(super) fn blocks(description: &str) -> Vec<Block> {
    if description.trim().is_empty() {
        parse("No description provided on the Workshop page.")
    } else {
        parse(description)
    }
}

pub(crate) fn image_urls(description: &str) -> Vec<String> {
    let mut urls = Vec::new();
    for block in parse(description) {
        if let Block::Image(url) = block
            && !urls.contains(&url)
        {
            urls.push(url);
        }
    }
    urls
}

pub(super) fn view(
    blocks: &[Block],
    images: &std::collections::HashMap<String, PathBuf>,
    hover: Option<&(usize, std::ops::Range<usize>)>,
    entity: &gpui_kit::Entity<KnoxApp>,
) -> Div {
    let mut body = div().flex().flex_col().gap_2().w_full().min_w_0();
    let mut ids = 0usize;
    for block in blocks {
        body = body.child(render_block(block, images, &mut ids, hover, entity));
    }
    body
}
