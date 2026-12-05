use super::super::*;

impl KnoxApp {
    #[allow(clippy::too_many_arguments)]
    pub(in crate::ui) fn confirm_uninstall(
        &mut self,
        id: String,
        name: &str,
        local: Option<PathBuf>,
        success: &'static str,
        failure: &'static str,
        close_detail: bool,
        cx: &mut Context<Self>,
    ) {
        let mod_id = self.session.installed_id_for(&id).unwrap_or_else(|| id.clone());
        let shared = self.session.other_profile_uses(&mod_id);
        let (kind, body) = match local {
            Some(dir) => (
                ConfirmKind::Local { id, dir },
                "This deletes the mod folder from disk and cannot be undone.",
            ),
            None => (
                ConfirmKind::Workshop { id },
                "This removes the Workshop item from your library and cannot be undone.",
            ),
        };
        let (verb, body, success) = if shared {
            (
                "Remove from profile",
                "This removes the mod from the active profile but keeps it for other profiles.",
                "Removed from profile",
            )
        } else {
            ("Uninstall", body, success)
        };
        self.open_confirm(kind, name, verb, body, success, failure, close_detail, cx);
    }

    pub(in crate::ui) fn confirm_uninstall_selected(&mut self, cx: &mut Context<Self>) {
        let items: Vec<(String, Option<PathBuf>)> = self
            .mod_selected
            .iter()
            .filter_map(|id| {
                let item = self.session.mods.iter().find(|item| &item.id == id)?;
                Some(item.workshop_id.map_or_else(
                    || (item.id.clone(), Some(item.dir.clone())),
                    |workshop| (workshop.to_string(), None),
                ))
            })
            .collect();
        if items.is_empty() {
            return;
        }
        let count = items.len();
        let shared = items.iter().any(|(id, _)| {
            let mod_id = self.session.installed_id_for(id).unwrap_or_else(|| id.clone());
            self.session.other_profile_uses(&mod_id)
        });
        let (body, success) = if shared {
            (
                "Shared mods are removed from the active profile and kept for other profiles. The rest are uninstalled.",
                "Removed selected mods",
            )
        } else {
            ("This deletes the selected mods and cannot be undone.", "Uninstalled selected mods")
        };
        self.open_confirm(
            ConfirmKind::Bulk { items },
            &format!("{count} selected mods"),
            "Uninstall",
            body,
            success,
            "Could not uninstall selected mods",
            false,
            cx,
        );
    }

    pub(in crate::ui) fn confirm_delete_profile(
        &mut self,
        id: String,
        name: &str,
        cx: &mut Context<Self>,
    ) {
        self.open_confirm(
            ConfirmKind::Profile { id },
            name,
            "Delete",
            "This deletes the profile and its saved load order and cannot be undone.",
            "Profile deleted",
            "Could not delete profile",
            false,
            cx,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn open_confirm(
        &mut self,
        kind: ConfirmKind,
        name: &str,
        verb: &str,
        body: &str,
        success: &'static str,
        failure: &'static str,
        close_detail: bool,
        cx: &mut Context<Self>,
    ) {
        self.dismiss_menus(cx);
        self.confirm = Some(Confirm {
            title: format!("{verb} \"{name}\"?"),
            body: body.to_owned(),
            kind,
            success,
            failure,
            close_detail,
        });
        self.menu_guard = Some(Instant::now());
        cx.notify();
    }

    pub(in crate::ui) fn accept_confirm(&mut self, cx: &mut Context<Self>) {
        let Some(confirm) = self.confirm.take() else {
            return;
        };
        let outcome = match confirm.kind {
            ConfirmKind::Workshop { id } => self.uninstall_workshop(&id, None),
            ConfirmKind::Local { id, dir } => self.uninstall_workshop(&id, Some(dir)),
            ConfirmKind::Bulk { items } => {
                let mut errors = Vec::new();
                for (id, local) in items {
                    if let Err(error) = self.uninstall_workshop(&id, local) {
                        errors.push(error);
                    }
                }
                if errors.is_empty() {
                    self.mod_selected.clear();
                    self.refresh_mod_caches();
                    Ok(())
                } else {
                    Err(errors.join("; "))
                }
            }
            ConfirmKind::Profile { id } => {
                self.session.delete_profile(&id).map_err(|error| error.to_string())
            }
        };
        match outcome {
            Ok(()) => {
                if confirm.close_detail {
                    self.detail = None;
                }
                self.message(confirm.success, cx);
            }
            Err(error) => self.fail(confirm.failure, &error, cx),
        }
    }

    pub(in crate::ui) fn render_confirm(&mut self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        let confirm = self.confirm.as_ref().expect("confirm dialog");
        let title = confirm.title.clone();
        let body = confirm.body.clone();
        let focus = self.dialog_focus.clone().expect("dialog focus");

        modal(
            "confirm",
            460.,
            None,
            &focus,
            cx.listener(|this, _, _, cx| {
                this.confirm = None;
                cx.notify();
            }),
            move |dialog| {
                dialog
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_4()
                            .pl_6()
                            .pr_4()
                            .py_4()
                            .border_b_1()
                            .border_color(rgb(RULE))
                            .child(
                                sans(div(), 18.)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(TEXT))
                                    .child(title),
                            )
                            .child(close_button(
                                "confirm-close",
                                cx.listener(|this, _, _, cx| {
                                    this.confirm = None;
                                    cx.notify();
                                }),
                            )),
                    )
                    .child(div().p_6().child(sans(div(), 12.).text_color(rgb(MUTED)).child(body)))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap_2()
                            .px_6()
                            .py_3()
                            .bg(rgb(SIDEBAR))
                            .border_t_1()
                            .border_color(rgb(RULE))
                            .child(
                                sans(div(), 11.)
                                    .id("confirm-cancel")
                                    .tag(|| "confirm-cancel".to_string())
                                    .interactive()
                                    .px_4()
                                    .py_1()
                                    .rounded(px(4.))
                                    .border_1()
                                    .border_color(rgb(RULE))
                                    .text_color(rgb(TEXT))
                                    .hover(|el| el.bg(rgb(CARD_2)))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.confirm = None;
                                        cx.notify();
                                    }))
                                    .child("Cancel"),
                            )
                            .child(
                                sans(div(), 11.)
                                    .id("confirm-accept")
                                    .tag(|| "confirm-accept".to_string())
                                    .interactive()
                                    .px_4()
                                    .py_1()
                                    .rounded(px(4.))
                                    .bg(rgb(RUST_DIM))
                                    .text_color(rgb(0xffdad7))
                                    .hover(hover_dim)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.accept_confirm(cx);
                                    }))
                                    .child("Confirm"),
                            ),
                    )
            },
        )
    }
}
