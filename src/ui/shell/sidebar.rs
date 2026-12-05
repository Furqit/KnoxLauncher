use super::super::*;

impl KnoxApp {
    pub(in crate::ui) fn render_sidebar(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let installed = self.session.mods.len();
        let active = self.session.active_profile().map(|profile| profile.name.clone());
        let loader = loader_label(self.session.loader);

        let mut sidebar = div()
            .w(px(270.))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .bg(rgb(SIDEBAR))
            .border_r_1()
            .border_color(rgb(RULE));

        let mut brand = div().flex().items_center().gap_2().px_3().pt_3().pb_4();
        if let Some(logo) = logo_path() {
            brand = brand.child(
                img(logo).w(px(32.)).h(px(28.)).flex_shrink_0().object_fit(ObjectFit::Contain),
            );
        } else {
            brand = brand.child(
                div()
                    .size(px(28.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(4.))
                    .bg(rgb(BLUE_DIM))
                    .text_color(rgb(INK))
                    .child(icon(div(), 18.).child("shield")),
            );
        }
        sidebar = sidebar.child(
            brand
                .child(
                    sans(div(), 14.)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(TEXT))
                        .child("Knox Launcher"),
                )
                .child(div().flex_1())
                .child(
                    mono(div(), 11.)
                        .text_color(rgb(MUTED))
                        .child(concat!("v", env!("CARGO_PKG_VERSION"))),
                ),
        );

        let mut card = div()
            .mx_3()
            .mb_4()
            .p_3()
            .rounded(px(8.))
            .bg(rgb(CARD))
            .border_1()
            .border_color(rgb(RULE))
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(sans(div(), 11.).text_color(rgb(MUTED)).child("Active profile"))
                    .child(
                        sans(div(), 10.)
                            .px_1()
                            .py_0p5()
                            .rounded(px(4.))
                            .bg(rgb(BADGE_LOADER_BG))
                            .text_color(rgb(BADGE_LOADER_FG))
                            .child(loader.to_owned()),
                    ),
            )
            .child(
                div()
                    .id("profile-menu")
                    .tag(|| "nav:profile".to_string())
                    .role(gpui_kit::Role::Button)
                    .aria_label("Switch profile")
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .interactive()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .hover(|el| el.text_color(rgb(ACCENT)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if !this.menu_toggle_allowed() {
                            return;
                        }
                        let open = this.profile_menu;
                        this.dismiss_menus(cx);
                        this.profile_menu = !open;
                        cx.notify();
                    }))
                    .child(
                        sans(div().truncate(), 14.)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(TEXT))
                            .child(active.unwrap_or_else(|| "Current set".to_owned())),
                    )
                    .child(icon(div(), 16.).text_color(rgb(MUTED)).child(if self.profile_menu {
                        "unfold_less"
                    } else {
                        "unfold_more"
                    })),
            );

        if self.profile_menu {
            let mut list = div()
                .id("profile-switcher-list")
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .w_full()
                .flex()
                .flex_col()
                .max_h(px(440.))
                .overflow_y_scroll()
                .rounded(px(8.))
                .bg(rgb(CARD))
                .border_1()
                .border_color(rgb(RULE))
                .shadow_md();
            let count = self.session.profiles.len();
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .py_2()
                    .bg(rgb(SIDEBAR))
                    .border_b_1()
                    .border_color(rgb(RULE))
                    .child(
                        sans(div(), 13.)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(TEXT))
                            .child("Switch profile"),
                    )
                    .child(mono(div(), 9.).text_color(rgb(MUTED)).child(format!("{count} saved"))),
            );
            let mut rows = div().flex().flex_col().gap_1().p_2();
            for profile in &self.session.profiles {
                let id = profile.id.clone();
                let is_active = self.session.active_profile.as_deref() == Some(profile.id.as_str());
                let jars = self.profile_jars(profile);
                rows = rows.child(
                    div()
                        .id(("profile-pick".into(), id.clone()))
                        .tag({
                            let tag = format!("profile-pick:{id}");
                            move || tag
                        })
                        .role(gpui_kit::Role::Button)
                        .aria_label(format!("Load profile {}", profile.name))
                        .aria_selected(is_active)
                        .interactive()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .px_2()
                        .py_1()
                        .rounded(px(4.))
                        .when(is_active, |el| el.bg(rgba(0x78162444)))
                        .hover(hover_surface)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            match this.session.activate_profile(&id) {
                                Ok(()) => {
                                    this.dismiss_menus(cx);
                                    this.install_missing_profile_loader(cx);
                                    this.message("Profile loaded", cx);
                                }
                                Err(error) => this.fail("Could not load profile", &error, cx),
                            }
                        }))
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
                                        .gap_1()
                                        .when(is_active, |el| {
                                            el.child(
                                                div().size(px(6.)).rounded_full().bg(rgb(SAFE)),
                                            )
                                        })
                                        .child(
                                            sans(div().truncate(), 12.)
                                                .text_color(rgb(TEXT))
                                                .child(profile.name.clone()),
                                        ),
                                )
                                .child(
                                    mono(div().truncate(), 9.)
                                        .text_color(rgb(MUTED))
                                        .when(is_active, |el| el.ml(px(10.)))
                                        .child(format!(
                                            "{} \u{00b7} {} mods \u{00b7} {} JAR",
                                            loader_label(profile.loader),
                                            profile.mods.len(),
                                            jars
                                        )),
                                ),
                        )
                        .when(is_active, |el| {
                            el.child(icon(div(), 14.).text_color(rgb(ACCENT)).child("check"))
                        }),
                );
            }
            if self.session.profiles.is_empty() {
                rows = rows.child(sans(div(), 11.).text_color(rgb(MUTED)).child("No profiles yet"));
            }
            list = list.child(rows);
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_1()
                    .p_2()
                    .border_t_1()
                    .border_color(rgb(RULE))
                    .bg(rgb(SIDEBAR))
                    .child(
                        sans(div(), 11.)
                            .id("profile-menu-new")
                            .tag(|| "profile-menu-new".to_string())
                            .role(gpui_kit::Role::Button)
                            .aria_label("New profile")
                            .interactive()
                            .flex_1()
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap_1()
                            .px_2()
                            .py_1()
                            .rounded(px(4.))
                            .text_color(rgb(ACCENT))
                            .hover(hover_surface)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.return_focus = window.focused(cx);
                                let suggested =
                                    format!("Profile {}", this.session.profiles.len() + 1);
                                this.profile_rename = None;
                                this.profile_copy = false;
                                this.profile_input = None;
                                this.profile_dialog = Some(suggested);
                                this.profile_menu = false;
                                this.ensure_profile_input(window, cx);
                                cx.notify();
                            }))
                            .child(icon(div(), 14.).child("add"))
                            .child("New profile"),
                    )
                    .child(
                        sans(div(), 11.)
                            .id("profile-menu-manage")
                            .tag(|| "profile-menu-manage".to_string())
                            .role(gpui_kit::Role::Button)
                            .aria_label("Manage profiles")
                            .interactive()
                            .flex_1()
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap_1()
                            .px_2()
                            .py_1()
                            .rounded(px(4.))
                            .text_color(rgb(MUTED))
                            .hover(hover_surface_text)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.profile_menu = false;
                                this.go(Screen::Profiles, cx);
                            }))
                            .child(icon(div(), 14.).child("layers"))
                            .child("Manage"),
                    ),
            );
            card = card.relative().child(
                deferred(
                    div().absolute().top(px(84.)).left(px(0.)).right(px(0.)).child(surface_in(
                        "menu-profile",
                        170,
                        -6.,
                        list,
                    )),
                )
                .with_priority(1),
            );
        }
        sidebar = sidebar.child(card);

        let mut nav = div().flex().flex_col().gap_1().px_2();
        for screen in Screen::ALL {
            let is_active = self.screen == screen;
            let key = format!("nav-{}", screen.label());
            let is_hovered = self.hovered.contains(&key);
            let bg = hover_color(
                &key,
                is_hovered,
                if is_active { BLUE_DIM } else { SIDEBAR },
                HOVER,
                window,
                cx,
            );
            let text = hover_color(
                &key,
                is_hovered,
                if is_active { INK } else { MUTED },
                TEXT,
                window,
                cx,
            );
            let hover_key = key.clone();
            let mut item = div()
                .id(screen.label())
                .tag(|| format!("nav:{}", screen.label()))
                .role(gpui_kit::Role::Button)
                .aria_label(screen.label())
                .aria_selected(is_active)
                .interactive()
                .flex()
                .items_center()
                .gap_2()
                .px_3()
                .py_2()
                .rounded(px(6.))
                .bg(bg)
                .text_color(text)
                .on_hover(cx.listener(move |this, hovered, _, cx| {
                    if *hovered {
                        this.hovered.insert(hover_key.clone());
                    } else {
                        this.hovered.remove(&hover_key);
                    }
                    cx.notify();
                }))
                .on_click(cx.listener(move |this, _, _, cx| this.go(screen, cx)))
                .child(icon(div(), 18.).child(screen.icon()))
                .child(sans(div(), 13.).child(screen.label()));

            if screen == Screen::Mods {
                item = item.child(div().flex_1()).child(
                    mono(div(), 11.).text_color(rgb(MUTED)).child(if self.scanning {
                        "...".to_owned()
                    } else {
                        format!("{installed} mods")
                    }),
                );
            }
            nav = nav.child(item);
        }
        sidebar = sidebar.child(nav);

        sidebar.child(div().flex_1()).child(
            div()
                .border_t_1()
                .border_color(rgb(RULE))
                .p_2()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .id("nav-play")
                        .tag(|| "nav-play".to_string())
                        .role(gpui_kit::Role::Button)
                        .aria_label(if self.game_running { "Stop game" } else { "Play game" })
                        .interactive()
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap_2()
                        .px_3()
                        .py_2()
                        .rounded(px(6.))
                        .bg(rgb(if self.game_running { RUST_DIM } else { BLUE }))
                        .text_color(rgb(INK))
                        .opacity(
                            1.0 - 0.08
                                * hover_factor(
                                    "nav-play",
                                    self.hovered.contains("nav-play"),
                                    window,
                                    cx,
                                ),
                        )
                        .on_hover(cx.listener(|this, hovered, _, cx| {
                            if *hovered {
                                this.hovered.insert("nav-play".to_owned());
                            } else {
                                this.hovered.remove("nav-play");
                            }
                            cx.notify();
                        }))
                        .on_click(cx.listener(|this, _, window, cx| {
                            if this.game_running {
                                this.stop_game(cx);
                            } else {
                                this.launch_now(window, cx);
                            }
                        }))
                        .child(icon(div(), 18.).child(if self.game_running {
                            "stop"
                        } else {
                            "play_arrow"
                        }))
                        .child(
                            sans(div(), 13.)
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(if self.game_running { "Stop" } else { "Play" }),
                        ),
                )
                .child(
                    div()
                        .id("nav-settings")
                        .tag(|| "nav-settings".to_string())
                        .role(gpui_kit::Role::Button)
                        .aria_label("Settings")
                        .interactive()
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap_2()
                        .px_3()
                        .py_2()
                        .rounded(px(6.))
                        .border_1()
                        .border_color(rgb(if self.screen == Screen::Settings {
                            BLUE
                        } else {
                            RULE
                        }))
                        .bg(hover_color(
                            "nav-settings",
                            self.hovered.contains("nav-settings"),
                            if self.screen == Screen::Settings { BLUE_DIM } else { SIDEBAR },
                            HOVER,
                            window,
                            cx,
                        ))
                        .text_color(hover_color(
                            "nav-settings",
                            self.hovered.contains("nav-settings"),
                            if self.screen == Screen::Settings { INK } else { MUTED },
                            TEXT,
                            window,
                            cx,
                        ))
                        .on_hover(cx.listener(|this, hovered, _, cx| {
                            if *hovered {
                                this.hovered.insert("nav-settings".to_owned());
                            } else {
                                this.hovered.remove("nav-settings");
                            }
                            cx.notify();
                        }))
                        .on_click(cx.listener(|this, _, _, cx| this.go(Screen::Settings, cx)))
                        .child(icon(div(), 18.).child("settings"))
                        .child(sans(div(), 13.).child("Settings")),
                ),
        )
    }
}
