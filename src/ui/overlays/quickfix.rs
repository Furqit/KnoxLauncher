use super::super::*;

impl KnoxApp {
    pub(in crate::ui) fn render_quickfix(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let blocks = self
            .session
            .report
            .issues
            .iter()
            .filter(|issue| issue.severity == Severity::Block)
            .count();
        let warns = self.session.report.issues.len().saturating_sub(blocks)
            + self.session.load_notices.len();
        let mut rows = div().flex().flex_col();
        for notice in &self.session.load_notices {
            rows = rows.child(
                div()
                    .flex()
                    .items_start()
                    .gap_2()
                    .px_4()
                    .py_3()
                    .border_b_1()
                    .border_color(rgb(RULE))
                    .child(div().mt_1().size(px(6.)).rounded_full().bg(rgb(MUTED)))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .min_w_0()
                            .child(
                                sans(div().truncate(), 12.)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(TEXT))
                                    .child("Launcher data"),
                            )
                            .child(
                                sans(div().truncate(), 10.)
                                    .text_color(rgb(MUTED))
                                    .child(notice.clone()),
                            ),
                    ),
            );
        }
        for (index, issue) in self
            .session
            .report
            .issues
            .iter()
            .filter(|issue| issue.severity == Severity::Block)
            .chain(
                self.session.report.issues.iter().filter(|issue| issue.severity == Severity::Warn),
            )
            .enumerate()
        {
            let (title, detail, actions) = self.blocked_row(issue, cx);
            let block = issue.severity == Severity::Block;
            rows = rows.child(
                div()
                    .flex()
                    .items_start()
                    .justify_between()
                    .gap_4()
                    .px_4()
                    .py_3()
                    .when(index != 0, |el| el.border_t_1().border_color(rgb(RULE)))
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .gap_2()
                            .min_w_0()
                            .child(
                                div()
                                    .mt_1()
                                    .size(px(if block { 8. } else { 6. }))
                                    .rounded_full()
                                    .bg(rgb(if block { BLUE } else { MUTED })),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                sans(div().truncate(), 12.)
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(rgb(TEXT))
                                                    .child(title),
                                            )
                                            .child(
                                                mono(div().flex_shrink_0(), 9.)
                                                    .text_color(rgb(if block {
                                                        ACCENT
                                                    } else {
                                                        MUTED
                                                    }))
                                                    .child(if block {
                                                        "Block".to_owned()
                                                    } else {
                                                        "Warn".to_owned()
                                                    }),
                                            ),
                                    )
                                    .child(
                                        sans(div().truncate(), 10.)
                                            .text_color(rgb(MUTED))
                                            .child(detail),
                                    ),
                            ),
                    )
                    .child(div().flex().items_center().gap_1().flex_shrink_0().children(actions)),
            );
        }
        div()
            .id("quickfix-popover")
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .relative()
            .flex()
            .flex_col()
            .rounded(px(8.))
            .bg(rgb(CARD))
            .border_1()
            .border_color(rgb(RULE))
            .shadow_lg()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_4()
                    .py_3()
                    .border_b_1()
                    .border_color(rgb(RULE))
                    .child(
                        sans(div(), 13.)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(TEXT))
                            .child(format!("{} pre-launch checks", blocks + warns)),
                    )
                    .child(
                        mono(div(), 9.)
                            .text_color(rgb(ACCENT))
                            .child(format!("{blocks} Block \u{00b7} {warns} Warn")),
                    ),
            )
            .child(rows)
            .child(
                sans(div(), 11.)
                    .id("diag-open-logs")
                    .tag(|| "config-menu:Open logs folder".to_string())
                    .interactive()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .mx_2()
                    .my_2()
                    .px_3()
                    .py_2()
                    .rounded(px(4.))
                    .bg(rgb(SIDEBAR))
                    .text_color(rgb(TEXT))
                    .hover(hover_surface)
                    .on_click(cx.listener(|this, _, _, cx| this.open_logs_folder(cx)))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(icon(div(), 15.).child("folder_open"))
                            .child("Open logs folder"),
                    )
                    .child(icon(div(), 15.).text_color(rgb(MUTED)).child("chevron_right")),
            )
    }

    pub(in crate::ui) fn open_logs_folder(&mut self, cx: &mut Context<Self>) {
        self.quickfix_open = false;
        self.blocked_dialog = false;
        let logs = self.session.install.as_ref().map(|install| install.cache_dir.join("Logs"));
        match logs {
            Some(logs) if logs.is_dir() => {
                open_with_desktop(&logs);
                self.message("Opened logs folder", cx);
            }
            Some(logs) => {
                self.message(format!("Logs folder not found: {}", logs.display()), cx);
            }
            None => self.message("No logs folder for this install", cx),
        }
    }
}
