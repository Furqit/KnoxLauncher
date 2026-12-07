use super::super::*;
use super::issue_groups::{IssueGroup, group_header};

fn issue_row(
    title: String,
    detail: String,
    actions: Vec<gpui_kit::AnyElement>,
    block: bool,
) -> Div {
    div()
        .flex()
        .items_start()
        .justify_between()
        .gap_4()
        .px_4()
        .py_3()
        .border_b_1()
        .border_color(rgb(RULE))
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
                                        .text_color(rgb(if block { ACCENT } else { MUTED }))
                                        .child(if block {
                                            "Block".to_owned()
                                        } else {
                                            "Warn".to_owned()
                                        }),
                                ),
                        )
                        .child(sans(div().truncate(), 10.).text_color(rgb(MUTED)).child(detail)),
                ),
        )
        .child(div().flex().items_center().gap_1().flex_shrink_0().children(actions))
}

fn notice_row(notice: &str) -> Div {
    div()
        .flex()
        .items_start()
        .gap_2()
        .px_4()
        .py_3()
        .border_b_1()
        .border_color(rgb(RULE))
        .child(div().mt_1().size(px(6.)).rounded_full().bg(rgb(MUTED)))
        .child(sans(div(), 10.).text_color(rgb(MUTED)).child(notice.to_owned()))
}

impl KnoxApp {
    pub(in crate::ui) fn render_quickfix(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let blocks = self.shell.session.report.blocks();
        let warns =
            self.shell.session.report.warns() + self.shell.session.profile.load_notices.len();
        let mut rows =
            div().id("quickfix-rows").flex().flex_col().max_h(px(520.)).overflow_y_scroll();
        for group in IssueGroup::ORDER {
            if group == IssueGroup::LauncherData {
                if self.shell.session.profile.load_notices.is_empty() {
                    continue;
                }
                let expanded = self.mods.issues_expanded.contains(group.key());
                rows = rows.child(group_header(
                    group,
                    self.shell.session.profile.load_notices.len(),
                    expanded,
                    cx,
                ));
                if expanded {
                    for notice in &self.shell.session.profile.load_notices {
                        rows = rows.child(notice_row(notice));
                    }
                }
                continue;
            }
            let issues: Vec<_> = self
                .shell
                .session
                .report
                .issues
                .iter()
                .filter(|issue| IssueGroup::from_kind(&issue.kind) == group)
                .collect();
            if issues.is_empty() {
                continue;
            }
            let expanded = self.mods.issues_expanded.contains(group.key());
            rows = rows.child(group_header(group, issues.len(), expanded, cx));
            if expanded {
                for issue in issues {
                    let block = issue.severity == Severity::Block;
                    let (title, detail, actions) = self.blocked_row(issue, cx);
                    rows = rows.child(issue_row(title, detail, actions, block));
                }
            }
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
                            .child(format!("{} pre-launch issues", blocks + warns)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                mono(div(), 9.)
                                    .text_color(rgb(ACCENT))
                                    .child(format!("{blocks} Block \u{00b7} {warns} Warn")),
                            )
                            .when(blocks + warns > 0, |el| {
                                el.child(
                                    div()
                                        .id("resolve-all-issues")
                                        .tag(|| "issues:resolve-all".to_string())
                                        .role(gpui_kit::Role::Button)
                                        .aria_label("Resolve all issues")
                                        .interactive()
                                        .px_2()
                                        .py_1()
                                        .rounded(px(4.))
                                        .bg(rgb(BLUE))
                                        .text_color(rgb(INK))
                                        .hover(hover_dim)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.resolve_all_issues(cx);
                                        }))
                                        .child(
                                            sans(div(), 10.)
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .child("Resolve all"),
                                        ),
                                )
                            }),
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
        self.shell.quickfix_open = false;
        self.mods.blocked_dialog = false;
        let logs = self
            .shell
            .session
            .detection
            .install
            .as_ref()
            .map(|install| install.cache_dir.join("Logs"));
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
