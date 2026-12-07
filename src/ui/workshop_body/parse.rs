#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct InlineStyle {
    pub(super) bold: bool,
    pub(super) italic: bool,
    pub(super) underline: bool,
    pub(super) strike: bool,
    pub(super) link: bool,
}

#[derive(Default)]
pub(in crate::ui) struct Rich {
    pub(super) text: String,
    pub(super) marks: Vec<(usize, usize, InlineStyle)>,
    pub(super) links: Vec<(usize, usize, String)>,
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

pub(in crate::ui) enum Block {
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
