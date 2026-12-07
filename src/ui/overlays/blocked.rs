use super::super::*;
use super::issue_groups::IssueGroup;

impl KnoxApp {
    pub(in crate::ui) fn render_blocked_dialog(
        &mut self,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let mut current = Vec::new();
        for group in IssueGroup::ORDER.into_iter().filter(|group| group.block()) {
            let issues: Vec<_> = self
                .shell
                .session
                .report
                .issues
                .iter()
                .filter(|issue| {
                    issue.severity == Severity::Block && IssueGroup::from_kind(&issue.kind) == group
                })
                .collect();
            if issues.is_empty() {
                continue;
            }
            let key = group.key();
            let expanded = self.mods.issues_expanded.contains(key);
            let toggle = action_button(
                format!("group-{key}"),
                if expanded { "Hide" } else { "Show" },
                if expanded { "expand_more" } else { "chevron_right" },
                false,
                cx.listener(move |this, _, _, cx| {
                    if !this.mods.issues_expanded.remove(key) {
                        this.mods.issues_expanded.insert(key.to_owned());
                    }
                    cx.notify();
                }),
            )
            .into_any_element();
            let resolve = action_button(
                format!("resolve-{key}"),
                "Resolve",
                "build",
                true,
                cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.resolve_issue_group(group, cx);
                }),
            )
            .into_any_element();
            let mut actions = Vec::new();
            if group.resolvable() {
                actions.push(resolve);
            }
            actions.push(toggle);
            current.push((group.title().to_owned(), format!("{} Block", issues.len()), actions));
            if expanded {
                for issue in issues {
                    let (title, detail, actions) = self.blocked_row(issue, cx);
                    current.push((title, detail, actions));
                }
            }
        }
        let token = self.mods.blocked_fade_seq.wrapping_add(1);
        let mut used = false;
        let mut matches = vec![false; current.len()];
        let mut next: Vec<BlockedRow> = Vec::new();
        for row in self.mods.blocked_rows.drain(..) {
            if let Some(index) =
                current.iter().enumerate().position(|(index, (title, detail, _))| {
                    !matches[index] && *title == row.title && *detail == row.detail
                })
            {
                matches[index] = true;
                next.push(BlockedRow { resolved: None, ..row });
            } else if row.resolved.is_some() {
                next.push(row);
            } else {
                used = true;
                next.push(BlockedRow { resolved: Some(token), ..row });
            }
        }
        for (index, (title, detail, _)) in current.iter().enumerate() {
            if !matches[index] {
                next.push(BlockedRow {
                    title: title.clone(),
                    detail: detail.clone(),
                    resolved: None,
                });
            }
        }
        self.mods.blocked_rows = next;
        if used {
            self.mods.blocked_fade_seq = token;
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_millis(220)).await;
                let _ = this.update(cx, |this, cx| {
                    this.mods.blocked_rows.retain(|row| row.resolved != Some(token));
                    cx.notify();
                });
            })
            .detach();
        }

        let active_name = self
            .shell
            .session
            .active_profile()
            .map_or_else(|| "No profile".to_owned(), |profile| profile.name.clone());
        let live = self.shell.session.report.blocks();
        let mut rows = div()
            .w_full()
            .flex()
            .flex_col()
            .rounded_sm()
            .border_1()
            .border_color(rgb(RULE))
            .overflow_hidden();
        let total = self.mods.blocked_rows.len();
        for (index, row) in self.mods.blocked_rows.iter().enumerate() {
            let last = index + 1 == total;
            if row.resolved.is_some() {
                let faded = div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .px_4()
                    .py_3()
                    .when(!last, |el| el.border_b_1().border_color(rgb(RULE)))
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .gap_3()
                            .min_w_0()
                            .child(icon(div(), 18.).text_color(rgb(MUTED)).child("check"))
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
                                                sans(div().truncate(), 13.)
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(rgb(MUTED))
                                                    .child(row.title.clone()),
                                            )
                                            .child(
                                                mono(div(), 10.)
                                                    .text_color(rgb(MUTED))
                                                    .child("Resolved"),
                                            ),
                                    )
                                    .child(
                                        sans(div().truncate(), 11.)
                                            .text_color(rgb(MUTED))
                                            .child(row.detail.clone()),
                                    ),
                            ),
                    )
                    .child(sans(div(), 11.).text_color(rgb(MUTED)).child("Done"));
                let faded = if ANIMATE {
                    faded
                        .with_animation(
                            format!("blocked-faded-{}", row.title),
                            Animation::new(Duration::from_millis(200))
                                .with_easing(ease_out_quint()),
                            |el, delta| el.opacity(1.0 - 0.3 * delta),
                        )
                        .into_any_element()
                } else {
                    faded.opacity(0.7).into_any_element()
                };
                rows = rows.child(faded);
                continue;
            }
            let Some(position) = current
                .iter()
                .position(|(title, detail, _)| *title == row.title && *detail == row.detail)
            else {
                continue;
            };
            let (title, detail, actions) = current.remove(position);
            rows = rows.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .px_4()
                    .py_3()
                    .when(!last, |el| el.border_b_1().border_color(rgb(RULE)))
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .gap_3()
                            .min_w_0()
                            .child(
                                sans(div().flex_shrink_0(), 9.)
                                    .px_2()
                                    .py_1()
                                    .rounded(px(4.))
                                    .bg(rgb(RUST_DIM))
                                    .text_color(rgb(0xffdad7))
                                    .child("Block"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .min_w_0()
                                    .child(
                                        sans(div().truncate(), 13.)
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(TEXT))
                                            .child(title),
                                    )
                                    .child(
                                        sans(div().truncate(), 11.)
                                            .text_color(rgb(MUTED))
                                            .child(detail),
                                    ),
                            ),
                    )
                    .child(div().flex().items_center().gap_2().flex_shrink_0().children(actions)),
            );
        }

        let focus = self.shell.dialog_focus.clone().expect("dialog focus");
        modal(
            "blocked",
            640.,
            None,
            &focus,
            cx.listener(|this, _, _, cx| {
                this.mods.blocked_dialog = false;
                cx.notify();
            }),
            move |dialog| {
                dialog
                    .max_h(px(620.))
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .justify_between()
                            .gap_4()
                            .pl_6()
                            .pr_4()
                            .py_4()
                            .border_b_1()
                            .border_color(rgb(RULE))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_3()
                                    .child(icon(div(), 22.).text_color(rgb(RUST)).child("error"))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap_1()
                                            .child(
                                                sans(div(), 20.)
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(rgb(TEXT))
                                                    .child(format!(
                                                        "Launch blocked: {} attention",
                                                        counted(
                                                            live,
                                                            "issue needs",
                                                            "issues need"
                                                        )
                                                    )),
                                            )
                                            .child(
                                                sans(div(), 11.)
                                                    .text_color(rgb(MUTED))
                                                    .child(format!(
                                                        "{active_name} \u{00b7} {}",
                                                        loader_label(self.shell.session.loader)
                                                    )),
                                            ),
                                    ),
                            )
                            .child(
                                close_button("blocked-close", cx.listener(|this, _, _, cx| {
                                    this.mods.blocked_dialog = false;
                                    cx.notify();
                                })),
                            ),
                    )
                    .child(
                        div()
                            .id("blocked-body")
                            .flex()
                            .flex_col()
                            .gap_4()
                            .p_6()
                            .overflow_y_scroll()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(icon(div(), 16.).text_color(rgb(ORANGE)).child("warning"))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_1()
                                            .child(
                                                sans(div(), 12.)
                                                    .text_color(rgb(MUTED))
                                                    .child("Resolve these"),
                                            )
                                            .child(
                                                sans(div(), 12.)
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(rgb(RUST))
                                                    .child("Block"),
                                            )
                                            .child(
                                                sans(div(), 12.)
                                                    .text_color(rgb(MUTED))
                                                    .child("issues before launching, or fix individual items below."),
                                            ),
                                    ),
                            )
                            .child(rows),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .px_6()
                            .py_3()
                            .bg(rgb(SIDEBAR))
                            .border_t_1()
                            .border_color(rgb(RULE))
                            .child(
                                sans(div(), 11.)
                                    .id("blocked-diagnostics")
                                    .tag(|| "blocked-diagnostics".to_string())
                                    .interactive()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .text_color(rgb(MUTED))
                                    .hover(hover_text)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.mods.blocked_dialog = false;
                                        this.dismiss_menus(cx);
                                        this.open_logs_folder(cx);
                                    }))
                                    .child(icon(div(), 16.).child("folder_open"))
                                    .child("Open logs folder"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        sans(div(), 11.)
                                            .id("blocked-cancel")
                                            .tag(|| "blocked-cancel".to_string())
                                            .interactive()
                                            .px_4()
                                            .py_1()
                                            .rounded(px(4.))
                                            .text_color(rgb(MUTED))
                                            .hover(hover_surface)
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.mods.blocked_dialog = false;
                                                cx.notify();
                                            }))
                                            .child("Cancel"),
                                    )
                                    .child(
                                        sans(div(), 11.)
                                            .id("blocked-anyway")
                                            .tag(|| "blocked-anyway".to_string())
                                            .interactive()
                                            .px_4()
                                            .py_1()
                                            .rounded(px(4.))
                                            .border_1()
                                            .border_color(rgb(BLUE_DIM))
                                            .text_color(rgb(ACCENT))
                                            .hover(hover_surface)
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.mods.blocked_dialog = false;
                                                this.do_launch(window, cx);
                                            }))
                                            .child("Launch anyway"),
                                    ),
                            ),
                    )
            },
        )
    }

    pub(in crate::ui) fn blocked_row(
        &self,
        issue: &crate::validate::Issue,
        cx: &mut Context<Self>,
    ) -> (String, String, Vec<gpui_kit::AnyElement>) {
        let name_of = |id: &str| {
            self.shell
                .session
                .mods
                .iter()
                .find(|item| item.id == id)
                .map_or_else(|| id.to_owned(), |item| item.name.clone())
        };
        match &issue.kind {
            IssueKind::MissingMod { id } => {
                let remove_id = id.clone();
                let install_id = id.clone();
                (
                    name_of(id),
                    format!("Missing locally \u{00b7} ID {id}"),
                    vec![
                        action_button(
                            format!("remove-{id}"),
                            "Remove",
                            "block",
                            false,
                            cx.listener(move |this, _, _, cx| {
                                match this
                                    .shell
                                    .session
                                    .disable_mods(std::slice::from_ref(&remove_id))
                                {
                                    Ok(_) => this.message("Removed from the set", cx),
                                    Err(error) => this.fail("Could not update set", &error, cx),
                                }
                            }),
                        )
                        .into_any_element(),
                        action_button(
                            format!("install-{id}"),
                            "Install",
                            "download",
                            true,
                            cx.listener(move |this, _, window, cx| {
                                this.set_browse_query(&install_id, window, cx);
                                this.browse.browse_page = 1;
                                this.mods.blocked_dialog = false;
                                this.go(Screen::Browse, cx);
                                this.fetch_browse(cx);
                            }),
                        )
                        .into_any_element(),
                    ],
                )
            }
            IssueKind::MissingRequirement { mod_id, requirement, installed } => {
                let requirement_id = requirement.clone();
                let install_id = requirement.clone();
                let action = if *installed {
                    action_button(
                        format!("enable-{requirement}"),
                        "Enable",
                        "check",
                        true,
                        cx.listener(move |this, _, _, cx| {
                            match this.shell.session.toggle(&requirement_id, true) {
                                Ok(()) => this.message("Requirement enabled", cx),
                                Err(error) => this.fail("Could not enable", &error, cx),
                            }
                        }),
                    )
                } else {
                    action_button(
                        format!("install-{requirement}"),
                        "Install",
                        "download",
                        true,
                        cx.listener(move |this, _, window, cx| {
                            this.set_browse_query(&install_id, window, cx);
                            this.browse.browse_page = 1;
                            this.mods.blocked_dialog = false;
                            this.go(Screen::Browse, cx);
                            this.fetch_browse(cx);
                        }),
                    )
                };
                (
                    name_of(requirement),
                    format!(
                        "Required by {} \u{00b7} {}",
                        name_of(mod_id),
                        if *installed { "Currently disabled" } else { "Not installed" }
                    ),
                    vec![action.into_any_element()],
                )
            }
            IssueKind::Incompatible { first, second } => {
                let disable_id = first.clone();
                (
                    name_of(first),
                    format!(
                        "Incompatible with {} \u{00b7} {} cannot share",
                        name_of(second),
                        loader_label(self.shell.session.loader)
                    ),
                    vec![
                        action_button(
                            format!("disable-{first}"),
                            "Disable",
                            "block",
                            false,
                            cx.listener(move |this, _, _, cx| {
                                match this.shell.session.toggle(&disable_id, false) {
                                    Ok(()) => this.message("Disabled", cx),
                                    Err(error) => this.fail("Could not disable", &error, cx),
                                }
                            }),
                        )
                        .into_any_element(),
                    ],
                )
            }
            IssueKind::LoaderMismatch { mod_id, needed } => {
                let disable_id = mod_id.clone();
                let needed = *needed;
                (
                    name_of(mod_id),
                    format!(
                        "Needs {} loader \u{00b7} Currently {}",
                        loader_label(needed),
                        loader_label(self.shell.session.loader)
                    ),
                    vec![
                        action_button(
                            format!("disable-{mod_id}"),
                            "Disable",
                            "block",
                            false,
                            cx.listener(move |this, _, _, cx| {
                                match this.shell.session.toggle(&disable_id, false) {
                                    Ok(()) => this.message("Disabled", cx),
                                    Err(error) => this.fail("Could not disable", &error, cx),
                                }
                            }),
                        )
                        .into_any_element(),
                        action_button(
                            format!("switch-loader-{mod_id}"),
                            "Switch loader",
                            "swap_horiz",
                            false,
                            cx.listener(move |this, _, _, cx| {
                                let Some(profile_id) =
                                    this.shell.session.profile.active_profile.clone()
                                else {
                                    this.message("No active profile to update", cx);
                                    return;
                                };
                                this.change_profile_loader(&profile_id, needed, cx);
                                if this
                                    .shell
                                    .detected_loaders
                                    .iter()
                                    .any(|found| found.kind == needed)
                                {
                                    this.shell.quickfix_open = false;
                                }
                            }),
                        )
                        .into_any_element(),
                    ],
                )
            }
            IssueKind::MissingLoader { needed } => {
                let needed = *needed;
                let query = loader_label(needed).to_owned();
                (
                    format!("{} loader", loader_label(needed)),
                    "Selected but not installed \u{00b7} Blocks launch".to_owned(),
                    vec![
                        action_button(
                            format!("fix-loader-{needed:?}"),
                            "Fix",
                            "build",
                            true,
                            cx.listener(move |this, _, _, cx| {
                                match this.shell.session.fix_missing_loader(needed) {
                                    Ok(removed) => {
                                        this.mods.blocked_dialog = false;
                                        this.message(
                                            format!(
                                                "Switched to Vanilla and disabled {}",
                                                counted(removed, "mod", "mods")
                                            ),
                                            cx,
                                        );
                                    }
                                    Err(error) => this.fail("Could not fix loader", &error, cx),
                                }
                            }),
                        )
                        .into_any_element(),
                        action_button(
                            format!("get-loader-{needed:?}"),
                            "Get loader",
                            "download",
                            false,
                            cx.listener(move |this, _, window, cx| {
                                this.set_browse_query(&query, window, cx);
                                this.browse.browse_page = 1;
                                this.mods.blocked_dialog = false;
                                this.go(Screen::Browse, cx);
                                this.fetch_browse(cx);
                            }),
                        )
                        .into_any_element(),
                    ],
                )
            }
            IssueKind::DuplicateId { id, paths } => {
                (id.clone(), format!("Appears in {} folders", paths.len()), Vec::new())
            }
            IssueKind::LoadOrder { .. } => (issue.message.clone(), String::new(), Vec::new()),
        }
    }
}
