use crate::ui::*;

use super::parse::{Block, Rich};
use gpui_kit::{
    FontStyle, HighlightStyle, Hsla, InteractiveText, StrikethroughStyle, StyledText,
    UnderlineStyle,
};

const MAX_DESCRIPTION_IMAGE_WIDTH: f32 = 568.;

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
                    if this.mods.workshop_link_hover != next {
                        this.mods.workshop_link_hover = next;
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
                                .mods
                                .workshop_link_hover
                                .as_ref()
                                .is_some_and(|(block, _)| *block == id)
                            {
                                this.mods.workshop_link_hover = None;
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

pub(in crate::ui) fn view(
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
