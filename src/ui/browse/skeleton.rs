use super::super::*;

impl KnoxApp {
    pub(in crate::ui) fn browse_skeleton(window: &Window) -> Div {
        let columns = grid_columns(window);
        let mut grid = div().grid().grid_cols(columns).gap_4();
        for index in 0..(usize::from(columns) * 2) {
            let card = div()
                .h(px(310.))
                .rounded(px(8.))
                .bg(rgb(CARD))
                .border_1()
                .border_color(rgb(RULE))
                .overflow_hidden()
                .flex()
                .flex_col()
                .child(div().h(px(176.)).w_full().bg(rgb(CARD_2)))
                .child(
                    div()
                        .p_4()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(div().h(px(14.)).w(px(160.)).rounded(px(3.)).bg(rgb(CARD_2)))
                        .child(div().h(px(10.)).w(px(110.)).rounded(px(3.)).bg(rgb(CARD_2)))
                        .child(div().h(px(10.)).w_full().rounded(px(3.)).bg(rgb(CARD_2))),
                );
            let card = if ANIMATE {
                card.with_animation(
                    format!("browse-skeleton-{index}"),
                    Animation::new(Duration::from_millis(1000))
                        .repeat_synced()
                        .with_easing(pulsating_between(0.55, 1.0)),
                    |el, delta| el.opacity(delta),
                )
                .into_any_element()
            } else {
                card.into_any_element()
            };
            grid = grid.child(card);
        }
        grid
    }
}
