use super::super::*;

impl KnoxApp {
    pub(in crate::ui) fn render_profile_dialog(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let renaming = self.profile_rename.is_some();
        let title = if renaming { "Rename profile" } else { "New profile" };
        let primary = "Save profile";
        let enabled = self.session.list.as_ref().map_or(0, |list| list.mods.len());
        let active_name = self
            .session
            .active_profile()
            .map_or_else(|| "the current set".to_owned(), |profile| profile.name.clone());
        let copy = self.profile_copy;

        let input_state = self.profile_input.as_ref().expect("profile name input");
        let input = div()
            .id("profile-name")
            .flex()
            .items_center()
            .px_3()
            .py_1()
            .rounded(px(6.))
            .bg(rgb(PAGE))
            .border_1()
            .border_color(rgb(BLUE))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                match event.keystroke.key.as_str() {
                    "enter" => this.commit_profile(cx),
                    "escape" => {
                        this.profile_dialog = None;
                        this.profile_rename = None;
                        this.profile_input = None;
                        cx.notify();
                    }
                    _ => {}
                }
            }))
            .child(div().flex_1().child(Input::new(input_state).appearance(false)));

        let copy_row = div()
            .id("profile-copy-toggle")
            .tag(|| "profile-copy-toggle".to_string())
            .interactive()
            .flex()
            .items_start()
            .gap_2()
            .on_click(cx.listener(|this, _, _, cx| {
                this.profile_copy = !this.profile_copy;
                cx.notify();
            }))
            .child(
                icon(div(), 18.)
                    .text_color(rgb(if copy { ACCENT } else { MUTED }))
                    .child(if copy { "check_box" } else { "check_box_outline_blank" }),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(sans(div(), 12.).text_color(rgb(TEXT)).child("Copy current mods"))
                    .child(sans(div(), 11.).text_color(rgb(MUTED)).child(if copy {
                        format!(
                            "Clone enabled mods & load order from {active_name} ({enabled} mods)"
                        )
                    } else {
                        "Starts with an empty mod set".to_owned()
                    })),
            );

        let mut body = div().flex().flex_col().gap_5().p_6().child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(sans(div(), 12.).text_color(rgb(TEXT)).child("Profile name"))
                .child(input)
                .child(
                    mono(div(), 10.)
                        .text_color(rgb(MUTED))
                        .child("Saved in ~/.config/knox-launcher/profiles.json"),
                ),
        );
        if !renaming {
            body = body.child(copy_row);
        }

        div()
            .id("profile-backdrop")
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
                cx.listener(|this, _, _, cx| {
                    this.profile_dialog = None;
                    this.profile_rename = None;
                    this.profile_input = None;
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .child(
                div()
                    .id("profile-dialog")
                    .track_focus(self.dialog_focus.as_ref().expect("dialog focus"))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .w(px(440.))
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
                                "profile-close",
                                cx.listener(|this, _, _, cx| {
                                    this.profile_dialog = None;
                                    this.profile_rename = None;
                                    this.profile_input = None;
                                    cx.notify();
                                }),
                            )),
                    )
                    .child(body)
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
                            .child(self.text_button("Cancel", "profile-cancel", cx, |this, cx| {
                                this.profile_dialog = None;
                                this.profile_rename = None;
                                this.profile_input = None;
                                cx.notify();
                            }))
                            .child(
                                sans(div(), 11.)
                                    .id("profile-commit")
                                    .tag(|| "profile-commit".to_string())
                                    .interactive()
                                    .px_4()
                                    .py_1()
                                    .rounded(px(4.))
                                    .bg(rgb(BLUE))
                                    .text_color(rgb(INK))
                                    .hover(hover_dim)
                                    .on_click(cx.listener(|this, _, _, cx| this.commit_profile(cx)))
                                    .child(primary),
                            ),
                    ),
            )
    }

    pub(in crate::ui) fn ensure_profile_input(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.profile_dialog.is_some() && self.profile_input.is_none() {
            let name = self.profile_dialog.clone().unwrap_or_default();
            let input = cx.new(|cx| {
                InputState::new(window, cx).default_value(name).placeholder("e.g. Build 42 Co-op")
            });
            let handle = input.read(cx).focus_handle(cx).clone();
            window.focus(&handle, cx);
            self.profile_input = Some(input);
        }
    }

    pub(in crate::ui) fn commit_profile(&mut self, cx: &mut Context<Self>) {
        let name = self
            .profile_input
            .as_ref()
            .map(|input| input.read(cx).value().to_string())
            .or_else(|| self.profile_dialog.clone());
        let Some(name) = name else {
            return;
        };
        let name = name.trim().to_owned();
        if name.is_empty() {
            self.message("Give the profile a name", cx);
            return;
        }
        if let Some(id) = self.profile_rename.clone() {
            match self.session.rename_profile(&id, &name) {
                Ok(()) => {
                    self.profile_dialog = None;
                    self.profile_rename = None;
                    self.message(format!("Renamed profile to {name}"), cx);
                }
                Err(error) => self.fail("Could not rename profile", &error, cx),
            }
            return;
        }
        let copy = self.profile_copy;
        match self.session.save_current_profile(&name, copy) {
            Ok(()) => {
                self.profile_dialog = None;
                self.message(format!("Saved profile {name}"), cx);
            }
            Err(error) => self.fail("Could not save profile", &error, cx),
        }
    }
}
