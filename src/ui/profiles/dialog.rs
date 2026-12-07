use super::super::*;

impl KnoxApp {
    pub(in crate::ui) fn render_profile_dialog(
        &self,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let renaming = self.profiles.profile_rename.is_some();
        let title = if renaming { "Rename profile" } else { "New profile" };
        let primary = "Save profile";
        let enabled = self.shell.session.list.as_ref().map_or(0, |list| list.mods.len());
        let active_name = self
            .shell
            .session
            .active_profile()
            .map_or_else(|| "the current profile".to_owned(), |profile| profile.name.clone());
        let copy = self.profiles.profile_copy;

        let saved_path = crate::profiles::path().map_or_else(
            || "the launcher config folder".to_owned(),
            |path| path.display().to_string(),
        );
        let input_state = self.profiles.profile_input.as_ref().expect("profile name input");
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
                        this.profiles.profile_dialog = None;
                        this.profiles.profile_rename = None;
                        this.profiles.profile_input = None;
                        cx.notify();
                    }
                    _ => {}
                }
            }))
            .child(div().flex_1().child(Input::new(input_state).appearance(false)));

        let copy_row = div()
            .id("profile-copy-toggle")
            .tag(|| "profile-copy-toggle".to_string())
            .role(gpui_kit::Role::CheckBox)
            .aria_label("Copy current mods")
            .interactive()
            .flex()
            .items_start()
            .gap_2()
            .on_click(cx.listener(|this, _, _, cx| {
                this.profiles.profile_copy = !this.profiles.profile_copy;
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
                    mono(div(), 10.).text_color(rgb(MUTED)).child(format!("Saved in {saved_path}")),
                ),
        );
        if !renaming {
            body = body.child(copy_row);
        }

        let focus = self.shell.dialog_focus.clone().expect("dialog focus");
        modal(
            "profile",
            440.,
            None,
            &focus,
            cx.listener(|this, _, _, cx| {
                this.profiles.profile_dialog = None;
                this.profiles.profile_rename = None;
                this.profiles.profile_input = None;
                cx.notify();
            }),
            move |dialog| {
                dialog
                    .child(dialog_header(
                        title,
                        None,
                        "profile-close",
                        cx.listener(|this, _, _, cx| {
                            this.profiles.profile_dialog = None;
                            this.profiles.profile_rename = None;
                            this.profiles.profile_input = None;
                            cx.notify();
                        }),
                    ))
                    .child(body)
                    .child(
                        dialog_footer()
                            .child(self.text_button("Cancel", "profile-cancel", cx, |this, cx| {
                                this.profiles.profile_dialog = None;
                                this.profiles.profile_rename = None;
                                this.profiles.profile_input = None;
                                cx.notify();
                            }))
                            .child(primary_button(
                                "profile-commit",
                                primary,
                                cx.listener(|this, _, _, cx| this.commit_profile(cx)),
                            )),
                    )
            },
        )
    }

    pub(in crate::ui) fn ensure_profile_input(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.profiles.profile_dialog.is_some() && self.profiles.profile_input.is_none() {
            let name = self.profiles.profile_dialog.clone().unwrap_or_default();
            let input = cx.new(|cx| {
                InputState::new(window, cx).default_value(name).placeholder("e.g. Build 42 Co-op")
            });
            let handle = input.read(cx).focus_handle(cx).clone();
            window.focus(&handle, cx);
            self.profiles.profile_input = Some(input);
        }
    }

    pub(in crate::ui) fn commit_profile(&mut self, cx: &mut Context<Self>) {
        let name = self
            .profiles
            .profile_input
            .as_ref()
            .map(|input| input.read(cx).value().to_string())
            .or_else(|| self.profiles.profile_dialog.clone());
        let Some(name) = name else {
            return;
        };
        let name = name.trim().to_owned();
        if name.is_empty() {
            self.message("Give the profile a name", cx);
            return;
        }
        if let Some(id) = self.profiles.profile_rename.clone() {
            match self.shell.session.rename_profile(&id, &name) {
                Ok(()) => {
                    self.profiles.profile_dialog = None;
                    self.profiles.profile_rename = None;
                    self.message(format!("Renamed profile to {name}"), cx);
                }
                Err(error) => self.fail("Could not rename profile", &error, cx),
            }
            return;
        }
        let copy = self.profiles.profile_copy;
        match self.shell.session.save_current_profile(&name, copy) {
            Ok(()) => {
                self.profiles.profile_dialog = None;
                self.message(format!("Saved profile {name}"), cx);
            }
            Err(error) => self.fail("Could not save profile", &error, cx),
        }
    }
}
