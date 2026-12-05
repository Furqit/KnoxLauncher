use super::super::*;

impl KnoxApp {
    pub(in crate::ui) fn export_profile(&mut self, id: &str, cx: &mut Context<Self>) {
        self.profile_actions = None;
        let Some(profile) = self.session.profiles.iter().find(|profile| profile.id == id).cloned()
        else {
            self.message("Profile not found", cx);
            return;
        };
        match crate::profiles::encode_share(&profile) {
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
        let profile = match crate::profiles::decode_share(&text) {
            Ok(profile) => profile,
            Err(error) => {
                if let Some(share) = self.profile_share.as_mut() {
                    share.error = Some(format!("Could not read that profile: {error}"));
                }
                cx.notify();
                return;
            }
        };
        if profile.name.trim().is_empty() {
            if let Some(share) = self.profile_share.as_mut() {
                share.error = Some("That profile has no name".to_owned());
            }
            cx.notify();
            return;
        }
        let name = profile.name.clone();
        let mods = profile.mods.clone();
        match self.session.import_shared_profile(profile) {
            Ok(()) => {
                self.profile_share = None;
                self.profile_share_input = None;
                let queued = self.queue_profile_downloads(&mods, cx);
                if queued > 0 {
                    self.message(format!("Imported {name}; downloading {queued} mod(s)"), cx);
                } else {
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

    fn queue_profile_downloads(&mut self, mods: &[String], cx: &mut Context<Self>) -> usize {
        let mut queued = 0;
        for id in mods {
            if !id.bytes().all(|value| value.is_ascii_digit()) {
                continue;
            }
            let installed = self.session.mods.iter().any(|entry| {
                entry.id == *id
                    || entry.workshop_id.is_some_and(|workshop| workshop.to_string() == *id)
            });
            if installed {
                continue;
            }
            self.start_download(id.clone(), format!("Workshop {id}"), cx);
            queued += 1;
        }
        queued
    }

    pub(in crate::ui) fn close_profile_share(&mut self, cx: &mut Context<Self>) {
        self.profile_share = None;
        self.profile_share_input = None;
        cx.notify();
    }

    pub(in crate::ui) fn render_profile_share(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let Some(share) = self.profile_share.as_ref() else {
            return div().id("profile-share-empty");
        };
        let importing = share.mode == ProfileShareMode::Import;
        let title =
            if importing { "Import profile".to_owned() } else { format!("Share {}", share.title) };
        let hint = if importing {
            "Paste a Knox share code or one profile's JSON. Every Workshop mod in the profile downloads automatically."
        } else {
            "Send this code to another player. It contains only the profile name, loader, and mod IDs, compressed to stay small."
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
        div()
            .id("profile-share-backdrop")
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x05080fdc))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.close_profile_share(cx)),
            )
            .child(
                div()
                    .id("profile-share")
                    .track_focus(&focus)
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .w(px(620.))
                    .flex()
                    .flex_col()
                    .rounded(px(6.))
                    .overflow_hidden()
                    .bg(rgb(CARD))
                    .border_1()
                    .border_color(rgb(RULE))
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
                    .child(footer),
            )
    }
}
