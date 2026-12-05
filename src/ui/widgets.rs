use super::*;

pub(super) fn sort_button(
    id: &'static str,
    tag: &'static str,
    label: &str,
    open: bool,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut gpui_kit::App) + 'static,
) -> Stateful<Div> {
    let label = label.to_owned();
    let tag = tag.to_owned();
    div()
        .id(id)
        .tag(move || tag.clone())
        .role(gpui_kit::Role::Button)
        .aria_label(label.clone())
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .interactive()
        .flex()
        .items_center()
        .justify_between()
        .h(px(38.))
        .gap_2()
        .flex_shrink_0()
        .px_3()
        .py_1()
        .rounded(px(4.))
        .border_1()
        .border_color(rgb(if open { BLUE } else { RULE }))
        .bg(rgb(CARD))
        .text_color(rgb(TEXT))
        .hover(hover_surface)
        .on_click(on_click)
        .child(sans(div().truncate(), 11.).text_color(rgb(TEXT)).child(label))
        .child(icon(div(), 14.).text_color(rgb(MUTED)).child(if open {
            "expand_less"
        } else {
            "expand_more"
        }))
}

pub(super) fn search_field(
    input: Option<&gpui_kit::Entity<InputState>>,
    min_width: Option<f32>,
) -> Div {
    div()
        .flex_1()
        .when_some(min_width, |el, width| el.min_w(px(width)))
        .when(min_width.is_none(), |el| el.min_w_0())
        .flex()
        .items_center()
        .h(px(38.))
        .gap_2()
        .px_3()
        .py_1()
        .rounded(px(6.))
        .bg(rgb(CARD))
        .border_1()
        .border_color(rgb(RULE))
        .child(icon(div(), 16.).text_color(rgb(MUTED)).child("search"))
        .child(div().flex_1().when_some(input, |el, input| {
            el.child(Input::new(input).appearance(false).cleanable(true))
        }))
}

pub(super) fn menu_divider() -> Div {
    div().h(px(1.)).my_1().bg(rgb(RULE))
}

pub(super) fn menu_surface(id: &'static str, width: f32) -> Stateful<Div> {
    div()
        .id(id)
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .absolute()
        .w(px(width))
        .flex()
        .flex_col()
        .gap_1()
        .p_1()
        .rounded(px(6.))
        .bg(rgb(CARD))
        .border_1()
        .border_color(rgb(RULE))
        .shadow_md()
}

pub(super) fn surface_in(
    id: impl Into<gpui_kit::ElementId>,
    duration_ms: u64,
    from_y: f32,
    el: impl IntoElement + Styled + 'static,
) -> gpui_kit::AnyElement {
    if ANIMATE {
        el.with_animation(
            id,
            Animation::new(Duration::from_millis(duration_ms))
                .with_easing(cubic_bezier(0.16, 1.0, 0.3, 1.0)),
            move |el, delta| el.opacity(delta).mt(px(from_y * (1.0 - delta))),
        )
        .into_any_element()
    } else {
        el.into_any_element()
    }
}

pub(super) fn modal(
    id: &'static str,
    width: f32,
    height: Option<f32>,
    focus: &FocusHandle,
    on_dismiss: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut gpui_kit::App) + 'static,
    body: impl FnOnce(Stateful<Div>) -> Stateful<Div>,
) -> gpui_kit::AnyElement {
    let mut dialog = div()
        .id(format!("{id}-dialog"))
        .track_focus(focus)
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(|_, _, cx| cx.stop_propagation())
        .w(px(width))
        .max_w(gpui_kit::relative(0.92))
        .max_h(gpui_kit::relative(0.92))
        .flex()
        .flex_col()
        .rounded(px(6.))
        .overflow_hidden()
        .bg(rgb(CARD))
        .border_1()
        .border_color(rgb(RULE));
    if let Some(height) = height {
        dialog = dialog.h(px(height));
    }
    let dialog = body(dialog);
    let backdrop = div()
        .id(format!("{id}-backdrop"))
        .on_scroll(|_, _, cx| cx.stop_propagation())
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgba(0x05080fdc))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |event, window, cx| {
            cx.stop_propagation();
            on_dismiss(event, window, cx);
        })
        .child(dialog);
    surface_in(format!("modal-{id}"), 200, 8., backdrop)
}

pub(super) fn shimmer(
    id: impl Into<gpui_kit::ElementId>,
    width: f32,
    alpha: u32,
    from: f32,
    to: f32,
    period_ms: u64,
) -> gpui_kit::AnyElement {
    let peak = rgba(0xffffff00 | alpha);
    let clear = rgba(0xffffff00);
    let band = div()
        .absolute()
        .top_0()
        .bottom_0()
        .w(gpui_kit::relative(width))
        .flex()
        .child(div().w(gpui_kit::relative(0.5)).h_full().bg(linear_gradient(
            90.0,
            linear_color_stop(clear, 0.0),
            linear_color_stop(peak, 1.0),
        )))
        .child(div().w(gpui_kit::relative(0.5)).h_full().bg(linear_gradient(
            90.0,
            linear_color_stop(peak, 0.0),
            linear_color_stop(clear, 1.0),
        )));
    if !ANIMATE {
        return band.left(gpui_kit::relative(from)).into_any_element();
    }
    band.with_animation(
        id,
        Animation::new(Duration::from_millis(period_ms)).with_easing(ease_in_out),
        move |el, delta| el.left(gpui_kit::relative(from + (to - from) * delta)),
    )
    .into_any_element()
}

const SPINNER_SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round"><path d="M21 12a9 9 0 1 1-6.2-8.6"/></svg>"#;

pub(super) fn spinner(
    _id: impl Into<gpui_kit::ElementId>,
    size: f32,
    color: u32,
) -> gpui_kit::AnyElement {
    let glyph = gpui_kit::svg().data(SPINNER_SVG).size(px(size)).text_color(rgb(color));
    if !ANIMATE {
        return glyph.into_any_element();
    }
    glyph
        .with_timed_transformation(gpui_kit::TimedTransformation::rotation(
            Duration::from_millis(900),
            gpui_kit::Transformation::default(),
        ))
        .into_any_element()
}

pub(super) fn check_pop(
    id: impl Into<gpui_kit::ElementId>,
    size: f32,
    color: u32,
) -> gpui_kit::AnyElement {
    let frame = div().size(px(size)).flex().items_center().justify_center();
    let glyph = icon(div(), size * 0.75).text_color(rgb(color)).child("check");
    if !ANIMATE {
        return frame.child(glyph).into_any_element();
    }
    frame
        .child(
            glyph.with_animation(
                id,
                Animation::new(Duration::from_millis(200))
                    .with_easing(cubic_bezier(0.16, 1.0, 0.3, 1.0)),
                move |el, delta| el.opacity(delta).text_size(px(size * (0.75 + 0.25 * delta))),
            ),
        )
        .into_any_element()
}
