use super::super::*;

#[derive(serde::Serialize, serde::Deserialize)]
struct PendingDownload {
    profile_id: String,
    code: String,
}

fn pending_path() -> Option<std::path::PathBuf> {
    crate::settings::config_dir().map(|dir| dir.join("cache/pending-profile.json"))
}

pub(in crate::ui) fn load_pending_download() -> Option<(String, String)> {
    let path = pending_path()?;
    let text = std::fs::read_to_string(&path).ok()?;
    let pending: PendingDownload = serde_json::from_str(&text).ok()?;
    Some((pending.profile_id, pending.code))
}

fn save_pending_download(profile_id: &str, code: &str) {
    let Some(path) = pending_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let pending = PendingDownload { profile_id: profile_id.to_owned(), code: code.to_owned() };
    if let Ok(text) = serde_json::to_vec(&pending) {
        let _ = crate::store::atomic_write(&path, &text);
    }
}

fn clear_pending_download() {
    if let Some(path) = pending_path() {
        let _ = std::fs::remove_file(path);
    }
}

impl KnoxApp {
    pub(in crate::ui) fn export_profile(&mut self, id: &str, cx: &mut Context<Self>) {
        self.profile_actions = None;
        let Some(profile) = self.session.profiles.iter().find(|profile| profile.id == id).cloned()
        else {
            self.message("Profile not found", cx);
            return;
        };
        if self.profile_download.as_ref().is_some_and(|download| download.profile_id == id) {
            self.message("Wait for the profile download to finish before sharing it", cx);
            return;
        }
        match crate::profiles::encode_share(&profile, &self.session.mods) {
            Ok(code) => {
                self.profile_share_input = None;
                self.profile_share = Some(ProfileShare {
                    mode: ProfileShareMode::Export,
                    title: profile.name.clone(),
                    text: code,
                    error: None,
                });
                cx.notify();
            }
            Err(error) => self.fail("Could not build the share code", &error, cx),
        }
    }

    pub(in crate::ui) fn import_profiles(&mut self, cx: &mut Context<Self>) {
        self.profile_share_input = None;
        self.profile_share = Some(ProfileShare {
            mode: ProfileShareMode::Import,
            title: String::new(),
            text: String::new(),
            error: None,
        });
        cx.notify();
    }

    pub(in crate::ui) fn ensure_profile_share_input(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let importing =
            self.profile_share.as_ref().is_some_and(|share| share.mode == ProfileShareMode::Import);
        if importing && self.profile_share_input.is_none() {
            let text =
                self.profile_share.as_ref().map(|share| share.text.clone()).unwrap_or_default();
            let input = cx.new(|cx| {
                TextareaState::new(window, cx)
                    .default_value(text)
                    .placeholder("Paste a Knox share code or one profile JSON")
            });
            let handle = input.read(cx).focus_handle(cx).clone();
            window.focus(&handle, cx);
            self.profile_share_input = Some(input);
        }
    }

    pub(in crate::ui) fn commit_profile_import(&mut self, cx: &mut Context<Self>) {
        let Some(share) = self.profile_share.as_ref() else {
            return;
        };
        if share.mode != ProfileShareMode::Import {
            return;
        }
        let text = self
            .profile_share_input
            .as_ref()
            .map(|input| input.read(cx).value().to_string())
            .unwrap_or_else(|| share.text.clone());
        let shared = match crate::profiles::decode_share(&text) {
            Ok(shared) => shared,
            Err(error) => {
                if let Some(share) = self.profile_share.as_mut() {
                    share.error = Some(format!("Could not read that profile: {error}"));
                }
                cx.notify();
                return;
            }
        };
        if shared.name.trim().is_empty() {
            if let Some(share) = self.profile_share.as_mut() {
                share.error = Some("That profile has no name".to_owned());
            }
            cx.notify();
            return;
        }
        let name = shared.name.clone();
        let workshop_ids = shared.workshop_ids.clone();
        let deferred = shared.deferred();
        match self.session.import_shared_profile(shared.to_profile()) {
            Ok(id) => {
                self.profile_share = None;
                self.profile_share_input = None;
                let queued = self.queue_profile_downloads(&workshop_ids, cx);
                if deferred {
                    save_pending_download(&id, &text);
                    self.profile_download =
                        Some(ProfileDownload { profile_id: id, name: name.clone(), share: shared });
                    self.install_missing_profile_loader(cx);
                    if queued == 0 || (self.download.is_none() && self.download_queue.is_empty()) {
                        self.resolve_profile_download(cx);
                    } else {
                        self.message(format!("Imported {name}; downloading {queued} mod(s)"), cx);
                    }
                } else if let Err(error) = self.session.activate_profile(&id) {
                    self.fail("Could not activate the imported profile", &error, cx);
                } else if queued > 0 {
                    self.install_missing_profile_loader(cx);
                    self.message(format!("Imported {name}; downloading {queued} mod(s)"), cx);
                } else {
                    self.install_missing_profile_loader(cx);
                    self.message(format!("Imported {name}"), cx);
                }
            }
            Err(error) => {
                if let Some(share) = self.profile_share.as_mut() {
                    share.error = Some(format!("Could not import that profile: {error}"));
                }
                cx.notify();
            }
        }
    }

    fn clear_profile_download(&mut self) {
        self.profile_download = None;
        clear_pending_download();
    }

    pub(in crate::ui) fn resume_profile_download(&mut self, cx: &mut Context<Self>) {
        let Some(download) = self.profile_download.clone() else {
            return;
        };
        if !self.session.profiles.iter().any(|profile| profile.id == download.profile_id) {
            self.clear_profile_download();
            return;
        }
        let queued = self.queue_profile_downloads(&download.share.workshop_ids, cx);
        if queued == 0 || (self.download.is_none() && self.download_queue.is_empty()) {
            self.resolve_profile_download(cx);
        }
    }

    pub(in crate::ui) fn resolve_profile_download(&mut self, cx: &mut Context<Self>) {
        let Some(download) = self.profile_download.clone() else {
            return;
        };
        let workshop_ids = download.share.workshop_ids.clone();
        if self.download.as_ref().is_some_and(|active| workshop_ids.contains(&active.id))
            || self.download_queue.iter().any(|(id, _, _)| workshop_ids.contains(id))
        {
            return;
        }
        let mut missing = Vec::new();
        for id in &workshop_ids {
            let installed = self.session.mods.iter().any(|item| item.workshop_matches(id));
            if !installed {
                missing.push(id.clone());
            }
        }
        if !missing.is_empty() {
            self.clear_profile_download();
            self.fail(
                "Could not finish the profile import",
                &format!("missing Workshop items: {}", missing.join(", ")),
                cx,
            );
            return;
        }
        match crate::profiles::resolve_share(&download.share, &self.session.mods) {
            Ok(mods) => {
                if let Err(error) =
                    self.session.apply_shared_profile(&download.profile_id, mods, workshop_ids)
                {
                    self.clear_profile_download();
                    self.fail("Could not finish the profile import", &error, cx);
                    return;
                }
                self.clear_profile_download();
                if let Err(error) = self.session.activate_profile(&download.profile_id) {
                    self.fail("Could not activate the imported profile", &error, cx);
                } else {
                    self.message(format!("Imported {}", download.name), cx);
                }
            }
            Err(error) => {
                self.clear_profile_download();
                self.fail("Could not finish the profile import", &error, cx);
            }
        }
    }

    fn queue_profile_downloads(
        &mut self,
        workshop_ids: &[String],
        cx: &mut Context<Self>,
    ) -> usize {
        let mut candidates: Vec<String> = workshop_ids.to_vec();
        candidates.sort();
        candidates.dedup();
        let mut queued = 0;
        for id in candidates {
            let installed = self.session.mods.iter().any(|entry| entry.workshop_matches(&id));
            if installed {
                continue;
            }
            self.start_workshop_download(id, cx);
            queued += 1;
        }
        queued
    }

    pub(in crate::ui) fn close_profile_share(&mut self, cx: &mut Context<Self>) {
        self.profile_share = None;
        self.profile_share_input = None;
        cx.notify();
    }

    pub(in crate::ui) fn render_profile_share(
        &self,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let Some(share) = self.profile_share.as_ref() else {
            return div().id("profile-share-empty").into_any_element();
        };
        let importing = share.mode == ProfileShareMode::Import;
        let title =
            if importing { "Import profile".to_owned() } else { format!("Share {}", share.title) };
        let hint = if importing {
            "Paste a Knox share code or one profile's JSON. Every Workshop mod in the profile downloads automatically."
        } else {
            "Send this code to another player. It contains the profile name, loader, Workshop items, and load order, compressed to stay small."
        };
        let body = {
            let mut body = div().flex().flex_col().gap_2();
            if importing {
                if let Some(input) = self.profile_share_input.as_ref() {
                    body = body.child(
                        div()
                            .h(px(220.))
                            .rounded(px(6.))
                            .border_1()
                            .border_color(rgb(RULE))
                            .bg(rgb(PAGE))
                            .p_2()
                            .child(Textarea::new(input).appearance(false).h(px(200.))),
                    );
                }
            } else {
                body = body.child(
                    div()
                        .id("profile-share-code")
                        .h(px(220.))
                        .rounded(px(6.))
                        .border_1()
                        .border_color(rgb(RULE))
                        .bg(rgb(PAGE))
                        .p_3()
                        .overflow_y_scroll()
                        .child(
                            mono(div(), 12.)
                                .text_color(rgb(TEXT))
                                .line_height(px(18.))
                                .child(share.text.clone()),
                        ),
                );
            }
            if let Some(error) = share.error.as_ref() {
                body = body.child(error_note(error));
            }
            body
        };

        let mut footer = div()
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
                    .id("profile-share-cancel")
                    .tag(|| "profile-share-cancel".to_string())
                    .interactive()
                    .px_4()
                    .py_1()
                    .rounded(px(4.))
                    .text_color(rgb(MUTED))
                    .hover(hover_surface)
                    .on_click(cx.listener(|this, _, _, cx| this.close_profile_share(cx)))
                    .child("Cancel"),
            );
        if importing {
            footer = footer.child(
                sans(div(), 11.)
                    .id("profile-share-import")
                    .tag(|| "profile-share-import".to_string())
                    .interactive()
                    .px_4()
                    .py_1()
                    .rounded(px(4.))
                    .bg(rgb(BLUE))
                    .text_color(rgb(INK))
                    .hover(hover_dim)
                    .on_click(cx.listener(|this, _, _, cx| this.commit_profile_import(cx)))
                    .child("Import and download"),
            );
        } else {
            let code = share.text.clone();
            footer = footer.child(
                sans(div(), 11.)
                    .id("profile-share-copy")
                    .tag(|| "profile-share-copy".to_string())
                    .interactive()
                    .px_4()
                    .py_1()
                    .rounded(px(4.))
                    .bg(rgb(BLUE))
                    .text_color(rgb(INK))
                    .hover(hover_dim)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(code.clone()));
                        this.message("Share code copied", cx);
                    }))
                    .child("Copy code"),
            );
        }

        let focus = self.dialog_focus.clone().unwrap_or_else(|| cx.focus_handle());
        modal(
            "profile-share",
            620.,
            None,
            &focus,
            cx.listener(|this, _, _, cx| this.close_profile_share(cx)),
            move |dialog| {
                dialog
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .pl_6()
                            .pr_4()
                            .py_4()
                            .border_b_1()
                            .border_color(rgb(RULE))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_3()
                                    .child(
                                        sans(div(), 18.)
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(TEXT))
                                            .child(title),
                                    )
                                    .child(close_button(
                                        "profile-share-close",
                                        cx.listener(|this, _, _, cx| {
                                            this.close_profile_share(cx);
                                        }),
                                    )),
                            )
                            .child(sans(div(), 11.).text_color(rgb(MUTED)).child(hint)),
                    )
                    .child(div().p_6().child(body))
                    .child(footer)
            },
        )
    }
}
