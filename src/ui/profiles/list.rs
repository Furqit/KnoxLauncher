use super::super::*;

impl KnoxApp {
    pub(in crate::ui) fn render_profiles(&self, cx: &mut Context<Self>) -> Div {
        let active = self.shell.session.profile.active_profile.clone();
        let header =
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_4()
                .flex_wrap()
                .child(sans(div(), 12.).text_color(rgb(MUTED)).child(
                    "Switch mod loadouts, loader targets, and saved profile configurations.",
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(self.text_button("Import", "profiles-import", cx, |this, cx| {
                            this.import_profiles(cx);
                        }))
                        .child(
                            sans(div(), 12.)
                                .id("profile-save")
                                .tag(|| "profile-save".to_string())
                                .role(gpui_kit::Role::Button)
                                .aria_label("New profile")
                                .interactive()
                                .flex()
                                .items_center()
                                .gap_1()
                                .px_4()
                                .py_2()
                                .rounded(px(6.))
                                .bg(rgb(BLUE))
                                .text_color(rgb(INK))
                                .hover(hover_dim)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.shell.return_focus = window.focused(cx);
                                    this.profiles.profile_rename = None;
                                    this.profiles.profile_copy = false;
                                    this.profiles.profile_dialog = Some(String::new());
                                    this.profiles.profile_input = None;
                                    this.ensure_profile_input(window, cx);
                                    cx.notify();
                                }))
                                .child(icon(div(), 16.).child("add"))
                                .child("New profile"),
                        ),
                );

        let mut page = div()
            .w_full()
            .max_w(px(PAGE_FORM_WIDTH))
            .mx_auto()
            .flex()
            .flex_col()
            .gap_5()
            .child(header);

        if self.shell.session.profile.profiles.is_empty() {
            return page
                .child(empty_config("No profiles yet. Save the current mods as a profile."));
        }

        let total = self.shell.session.profile.profiles.len();
        let mut list = div()
            .w_full()
            .flex()
            .flex_col()
            .rounded(px(8.))
            .border_1()
            .border_color(rgb(RULE))
            .bg(rgb(CARD))
            .overflow_hidden();
        for (index, profile) in self.shell.session.profile.profiles.iter().enumerate() {
            let is_active = active.as_deref() == Some(profile.id.as_str());
            let row = self.render_profile_row(profile, is_active, cx);
            list = list.child(if index + 1 != total {
                row.border_b_1().border_color(rgb(RULE))
            } else {
                row
            });
        }
        page = page.child(list);
        page
    }

    pub(in crate::ui) fn render_profile_row(
        &self,
        profile: &crate::profiles::ModProfile,
        is_active: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let id = profile.id.clone();
        let activate_id = id.clone();
        let rename_id = id.clone();
        let copy_id = id.clone();
        let menu_id = id.clone();
        let jars = self.profile_jars(profile);
        let description = self.profile_description(profile);
        let used = relative_time(profile.last_used);
        let used = match used.as_str() {
            "just used" => "Just now".to_owned(),
            "never used" => "Never used".to_owned(),
            other => other.strip_prefix("used ").unwrap_or(other).to_owned(),
        };
        let stats = format!(
            "{} mods \u{00b7} {jars} JAR \u{00b7} {} {used}",
            profile.mods.len(),
            if is_active { "Activated" } else { "Used" }
        );

        div()
            .id(("profile-row".into(), id.clone()))
            .flex()
            .items_start()
            .justify_between()
            .gap_4()
            .px_5()
            .py_4()
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap_3()
                    .min_w_0()
                    .child(
                        div()
                            .w(px(20.))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .pt_1()
                            .when(is_active, |el| {
                                el.child(div().size(px(8.)).rounded_full().bg(rgb(SAFE)))
                            })
                            .when(!is_active, |el| {
                                el.child(icon(div(), 16.).text_color(rgb(MUTED)).child("layers"))
                            }),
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
                                        sans(div().truncate(), 14.)
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(TEXT))
                                            .child(profile.name.clone()),
                                    )
                                    .when(is_active, |el| {
                                        el.child(
                                            mono(div(), 9.)
                                                .px_2()
                                                .py_0p5()
                                                .rounded(px(4.))
                                                .bg(rgba(0x78162466))
                                                .text_color(rgb(ACCENT))
                                                .child("Active"),
                                        )
                                    })
                                    .child(
                                        mono(div().flex_shrink_0(), 9.)
                                            .px_2()
                                            .py_0p5()
                                            .rounded(px(4.))
                                            .border_1()
                                            .border_color(rgb(RULE))
                                            .text_color(rgb(MUTED))
                                            .child(loader_label(profile.loader)),
                                    ),
                            )
                            .child(
                                sans(div().truncate(), 11.)
                                    .text_color(rgb(MUTED))
                                    .child(description),
                            )
                            .child(mono(div().truncate(), 10.).text_color(rgb(MUTED)).child(stats)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .flex_shrink_0()
                    .child(card_icon_button("edit", ("profile-rename", id.clone()), {
                        cx.listener(move |this, _, window, cx| {
                            this.shell.return_focus = window.focused(cx);
                            let name = this
                                .shell
                                .session
                                .profile
                                .profiles
                                .iter()
                                .find(|profile| profile.id == rename_id)
                                .map(|profile| profile.name.clone())
                                .unwrap_or_default();
                            this.profiles.profile_rename = Some(rename_id.clone());
                            this.profiles.profile_dialog = Some(name);
                            this.profiles.profile_input = None;
                            this.ensure_profile_input(window, cx);
                            cx.notify();
                        })
                    }))
                    .child(card_icon_button("content_copy", ("profile-copy", id.clone()), {
                        cx.listener(move |this, _, _, cx| {
                            match this.shell.session.duplicate_profile(&copy_id) {
                                Ok(()) => this.message("Profile duplicated", cx),
                                Err(error) => this.fail("Could not duplicate profile", &error, cx),
                            }
                        })
                    }))
                    .when(!is_active, |el| {
                        el.child(
                            sans(div(), 10.)
                                .id(("profile-activate".into(), id.clone()))
                                .role(gpui_kit::Role::Button)
                                .aria_label(format!("Activate {}", profile.name))
                                .interactive()
                                .px_3()
                                .py_1()
                                .rounded(px(4.))
                                .border_1()
                                .border_color(rgb(RULE))
                                .text_color(rgb(TEXT))
                                .hover(hover_surface)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    match this.shell.session.activate_profile(&activate_id) {
                                        Ok(()) => {
                                            this.install_missing_profile_loader(cx);
                                            this.message("Profile activated", cx);
                                        }
                                        Err(error) => {
                                            this.fail("Could not activate profile", &error, cx)
                                        }
                                    }
                                }))
                                .child("Activate"),
                        )
                    })
                    .child(
                        div()
                            .relative()
                            .child(card_icon_button(
                                "more_horiz",
                                ("profile-more", id.clone()),
                                cx.listener({
                                    let menu_id = menu_id.clone();
                                    move |this, _, _, cx| {
                                        if !this.menu_toggle_allowed() {
                                            return;
                                        }
                                        let open = this.profiles.profile_actions.as_deref()
                                            == Some(menu_id.as_str());
                                        this.dismiss_menus(cx);
                                        this.profiles.profile_actions =
                                            if open { None } else { Some(menu_id.clone()) };
                                        cx.notify();
                                    }
                                }),
                            ))
                            .when(
                                self.profiles.profile_actions.as_deref() == Some(id.as_str()),
                                |el| {
                                    el.child(
                                        deferred(
                                            div()
                                                .absolute()
                                                .top(px(30.))
                                                .right(px(0.))
                                                .w(px(170.))
                                                .child(surface_in(
                                                    format!("menu-profile-actions-{id}"),
                                                    170,
                                                    -6.,
                                                    self.render_profile_actions(
                                                        profile, is_active, cx,
                                                    ),
                                                )),
                                        )
                                        .with_priority(1),
                                    )
                                },
                            ),
                    ),
            )
    }

    pub(in crate::ui) fn render_profile_actions(
        &self,
        profile: &crate::profiles::ModProfile,
        is_active: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let id = profile.id.clone();
        let activate_id = id.clone();
        let rename_id = id.clone();
        let copy_id = id.clone();
        let export_id = id.clone();
        let delete_id = id.clone();
        let delete_name = profile.name.clone();
        let mut menu = div()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .flex()
            .flex_col()
            .gap_1()
            .p_1()
            .rounded(px(6.))
            .border_1()
            .border_color(rgb(RULE))
            .bg(rgb(CARD))
            .shadow_md()
            .overflow_hidden();

        if !is_active {
            menu = menu.child(menu_item(
                "menu",
                "check_circle",
                "Activate profile",
                false,
                cx.listener(move |this, _, _, cx| {
                    match this.shell.session.activate_profile(&activate_id) {
                        Ok(()) => {
                            this.profiles.profile_actions = None;
                            this.install_missing_profile_loader(cx);
                            this.message("Profile activated", cx);
                        }
                        Err(error) => this.fail("Could not activate profile", &error, cx),
                    }
                }),
            ));
        }
        menu = menu
            .child(menu_item(
                "menu",
                "edit",
                "Rename",
                false,
                cx.listener(move |this, _, window, cx| {
                    this.shell.return_focus = window.focused(cx);
                    let name = this
                        .shell
                        .session
                        .profile
                        .profiles
                        .iter()
                        .find(|profile| profile.id == rename_id)
                        .map(|profile| profile.name.clone())
                        .unwrap_or_default();
                    this.profiles.profile_rename = Some(rename_id.clone());
                    this.profiles.profile_dialog = Some(name);
                    this.profiles.profile_actions = None;
                    this.profiles.profile_input = None;
                    this.ensure_profile_input(window, cx);
                    cx.notify();
                }),
            ))
            .child(menu_item(
                "menu",
                "content_copy",
                "Duplicate",
                false,
                cx.listener(move |this, _, _, cx| {
                    match this.shell.session.duplicate_profile(&copy_id) {
                        Ok(()) => {
                            this.profiles.profile_actions = None;
                            this.message("Profile duplicated", cx);
                        }
                        Err(error) => this.fail("Could not duplicate profile", &error, cx),
                    }
                }),
            ))
            .child(menu_item(
                "menu",
                "upload_file",
                "Share profile",
                false,
                cx.listener(move |this, _, _, cx| {
                    this.export_profile(&export_id, cx);
                }),
            ))
            .child(menu_divider());
        for loader in LoaderKind::ALL {
            let loader_id = id.clone();
            let glyph = if profile.loader == loader {
                "radio_button_checked"
            } else {
                "radio_button_unchecked"
            };
            let label = match loader {
                LoaderKind::Vanilla => "Use Vanilla",
                LoaderKind::ZombieBuddy => "Use ZombieBuddy",
                LoaderKind::Avrix => "Use Avrix",
                LoaderKind::Leaf => "Use Leaf",
            };
            menu = menu.child(menu_item(
                "menu",
                glyph,
                label,
                false,
                cx.listener(move |this, _, _, cx| {
                    this.change_profile_loader(&loader_id, loader, cx);
                }),
            ));
        }
        menu = menu.child(menu_divider()).child(menu_item(
            "menu",
            "delete",
            "Delete profile",
            true,
            cx.listener(move |this, _, _, cx| {
                this.confirm_delete_profile(delete_id.clone(), &delete_name, cx);
            }),
        ));
        menu
    }

    pub(in crate::ui) fn change_profile_loader(
        &mut self,
        id: &str,
        loader: LoaderKind,
        cx: &mut Context<Self>,
    ) {
        if let Err(error) = self.shell.session.set_profile_loader(id, loader) {
            self.fail("Could not change loader", &error, cx);
            return;
        }
        self.profiles.profile_actions = None;
        self.refresh_detection();
        if loader == LoaderKind::Vanilla {
            self.message("Profile loader set to Vanilla", cx);
        } else if self.shell.detected_loaders.iter().any(|found| found.kind == loader) {
            self.message(format!("Profile loader set to {}", loader_label(loader)), cx);
        } else {
            self.install_loader(loader, cx);
        }
        cx.notify();
    }

    pub(in crate::ui) fn profile_description(
        &self,
        profile: &crate::profiles::ModProfile,
    ) -> String {
        if let Some(text) = profile.description.as_ref().filter(|text| !text.is_empty()) {
            return text.clone();
        }
        let names: Vec<&str> = profile
            .mods
            .iter()
            .filter_map(|id| self.shell.session.mods.iter().find(|item| &item.id == id))
            .map(|item| item.name.as_str())
            .take(3)
            .collect();
        if names.is_empty() { "Empty mod set".to_owned() } else { names.join(", ") }
    }

    pub(in crate::ui) fn profile_jars(&self, profile: &crate::profiles::ModProfile) -> usize {
        self.mods.profile_jars.get(&profile.id).copied().unwrap_or_else(|| {
            profile
                .mods
                .iter()
                .filter_map(|id| self.shell.session.mods.iter().find(|item| &item.id == id))
                .map(|item| item.jars.len())
                .sum()
        })
    }
}
