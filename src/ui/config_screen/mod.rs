use super::*;

pub(in crate::ui) const RESOLUTIONS: &[(&'static str, &'static str)] = &[
    ("1280 x 720", "1280x720"),
    ("1920 x 1080", "1920x1080"),
    ("1920 x 1200", "1920x1200"),
    ("2560 x 1080", "2560x1080"),
    ("2560 x 1440", "2560x1440"),
    ("3440 x 1440", "3440x1440"),
    ("3840 x 2160", "3840x2160"),
];

fn config_category(label: &str, hint: &str) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .px_3()
        .pt_3()
        .pb_1()
        .child(
            sans(div(), 9.)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(MUTED))
                .child(label.to_uppercase()),
        )
        .when(!hint.is_empty(), |el| {
            el.child(mono(div(), 8.).text_color(rgb(MUTED)).child(hint.to_owned()))
        })
}
mod game;
mod mod_tab;
mod settings;

impl KnoxApp {
    pub(in crate::ui) fn load_config(&mut self, cx: &mut Context<Self>) {
        self.load_config_silent();
        cx.notify();
    }

    pub(in crate::ui) fn load_config_silent(&mut self) {
        let Some(cache) =
            self.shell.session.detection.install.as_ref().map(|install| install.cache_dir.clone())
        else {
            self.config.config_error = Some("No install found".to_owned());
            self.config.config_game = None;
            self.config.config_mods = None;
            return;
        };
        let game_path = crate::config::game_path(&cache);
        let existed = game_path.exists();
        self.config.config_error =
            if existed { None } else { Some("options.ini not found; showing defaults".to_owned()) };
        match crate::config::GameSettings::load(&game_path) {
            Ok(settings) => self.config.config_game = Some(settings),
            Err(error) => {
                self.config.config_game = None;
                if existed {
                    self.config.config_error = Some(format!("Could not read options.ini: {error}"));
                }
            }
        }
        self.config.config_mods =
            crate::config::ModSettings::load(&crate::config::mods_path(&cache)).ok();
        self.mods.mod_generation = self.mods.mod_generation.wrapping_add(1);
    }

    pub(in crate::ui) fn set_config_value(
        &mut self,
        target: ConfigTarget,
        value: &str,
        cx: &mut Context<Self>,
    ) {
        let (kind, identity) = match target {
            ConfigTarget::LaunchArgs => (Some(crate::config::ValueKind::Text), None),
            ConfigTarget::Mod(index) => {
                let option = self
                    .config
                    .config_mods
                    .as_ref()
                    .and_then(|settings| settings.options.get(index));
                (
                    option.map(crate::config::ModOption::value_kind),
                    option.map(|option| (option.mod_id.clone(), option.key.clone())),
                )
            }
        };
        let Some(kind) = kind else {
            self.message("That setting is no longer available", cx);
            return;
        };
        if kind == crate::config::ValueKind::Number
            && !value.parse::<f64>().is_ok_and(f64::is_finite)
        {
            self.message("Enter a number", cx);
            return;
        }
        let result = match target {
            ConfigTarget::Mod(_) => {
                let Some((mod_id, key)) = identity else {
                    self.message("That setting is no longer available", cx);
                    return;
                };
                let Some(settings) = self.config.config_mods.as_mut() else {
                    self.message("ModOptions.ini is not loaded", cx);
                    return;
                };
                let Some(index) = settings
                    .options
                    .iter()
                    .position(|option| option.mod_id == mod_id && option.key == key)
                else {
                    self.message("That setting is no longer available", cx);
                    return;
                };
                settings.set(index, value)
            }
            ConfigTarget::LaunchArgs => {
                self.shell.session.profile.settings.launch_args =
                    if value.trim().is_empty() { None } else { Some(value.to_owned()) };
                Ok(())
            }
        };
        match result {
            Ok(()) => {
                self.config.config_edit = None;
                self.message("Setting updated; save changes to write it", cx);
            }
            Err(error) => self.fail("Could not update the setting", &error, cx),
        }
    }

    pub(in crate::ui) fn open_config_edit(
        &mut self,
        target: ConfigTarget,
        title: String,
        value: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.config.config_focus.is_none() {
            self.config.config_focus = Some(cx.focus_handle());
        }
        self.shell.return_focus = window.focused(cx);
        let input = cx.new(|cx| InputState::new(window, cx).default_value(value));
        let handle = input.read(cx).focus_handle(cx).clone();
        window.focus(&handle, cx);
        self.config.config_value_input = Some(input);
        self.config.config_edit = Some(ConfigEdit { target, title });
        cx.notify();
    }

    pub(in crate::ui) fn render_config(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let query = self.config.config_query.trim().to_lowercase();
        let height = (window.viewport_size().height.as_f32() - 150.).max(420.);
        let mod_ids: Vec<String> = self
            .config
            .config_mods
            .as_ref()
            .map(|settings| settings.mods().into_iter().map(str::to_owned).collect())
            .unwrap_or_default();

        let narrow = window.viewport_size().width.as_f32() < 1400.;
        let mut rail = div()
            .max_h(px(if narrow { 280. } else { height }))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap_2()
            .when(narrow, |el| el.w_full().pb_3().border_b_1())
            .when(!narrow, |el| el.w(px(260.)).pr_4().border_r_1())
            .border_color(rgb(RULE));
        rail = rail.child(
            div()
                .flex()
                .items_center()
                .h(px(38.))
                .gap_2()
                .px_3()
                .py_1()
                .rounded(px(6.))
                .bg(rgb(CARD))
                .border_1()
                .border_color(rgb(RULE))
                .child(icon(div(), 16.).text_color(rgb(MUTED)).child("search"))
                .child(div().flex_1().when_some(self.config.config_input.as_ref(), |el, input| {
                    el.child(Input::new(input).appearance(false).cleanable(true))
                })),
        );

        let game_match = query.is_empty() || "game project zomboid".contains(&query);
        let matching_mods: Vec<&String> = mod_ids
            .iter()
            .filter(|id| {
                query.is_empty()
                    || self.mod_name(id).to_lowercase().contains(&query)
                    || id.to_lowercase().contains(&query)
            })
            .collect();
        let mut rail_list = div().id("config-rail-list").flex().flex_col().gap_1().px_1();
        if game_match {
            rail_list = rail_list
                .child(config_category("Game", "options.ini & launch"))
                .child(self.config_tab_button("Project Zomboid", ConfigTab::Game, cx));
        }
        if !matching_mods.is_empty() {
            rail_list = rail_list.child(config_category("Mod Options", ""));
            for id in matching_mods {
                rail_list = rail_list.child(self.config_tab_button(
                    &self.mod_name(id),
                    ConfigTab::Mod(id.clone()),
                    cx,
                ));
            }
        }
        rail = rail.child(rail_list.flex_1().min_h_0().overflow_y_scroll());

        let mut panel = div().flex_1().min_w_0().h(px(height)).flex().flex_col().gap_4().child(
            div()
                .flex()
                .items_start()
                .justify_between()
                .gap_4()
                .child(sans(div(), 20.).font_weight(FontWeight::BOLD).text_color(rgb(TEXT)).child(
                    match &self.config.config_tab {
                        ConfigTab::Game => "Project Zomboid".to_owned(),
                        ConfigTab::Mod(id) => self.mod_name(id),
                    },
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            sans(div(), 11.)
                                .id("config-defaults")
                                .tag(|| "config-defaults".to_string())
                                .interactive()
                                .px_3()
                                .py_1()
                                .rounded(px(4.))
                                .text_color(rgb(MUTED))
                                .hover(hover_surface_text)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.reset_launch_defaults(cx);
                                }))
                                .child("Reset launch defaults"),
                        )
                        .child(
                            sans(div(), 11.)
                                .id("config-save-all")
                                .tag(|| "config-save-all".to_string())
                                .interactive()
                                .px_3()
                                .py_1()
                                .rounded(px(4.))
                                .bg(rgb(BLUE))
                                .text_color(rgb(INK))
                                .hover(hover_dim)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let game_running = this.shell.session.game_running;
                                    if let Err(error) = this.shell.session.profile.settings.save() {
                                        this.fail("Could not save settings", &error, cx);
                                        return;
                                    }
                                    if let Some(game) = this.config.config_game.as_ref()
                                        && let Err(error) =
                                            game.save_with_game_running(game_running)
                                    {
                                        this.fail("Could not save options.ini", &error, cx);
                                        return;
                                    }
                                    if let Some(mods) = this.config.config_mods.as_ref()
                                        && let Err(error) =
                                            mods.save_with_game_running(game_running)
                                    {
                                        this.fail("Could not save ModOptions.ini", &error, cx);
                                        return;
                                    }
                                    this.message("Config saved", cx);
                                }))
                                .child("Save changes"),
                        ),
                ),
        );

        if let Some(error) = &self.config.config_error {
            panel = panel.child(error_note(error));
        }

        let body = match &self.config.config_tab {
            ConfigTab::Game => self.render_config_game(cx),
            ConfigTab::Mod(id) => self.render_config_mod(id, cx),
        };
        panel =
            panel.child(div().id("config-body").flex_1().min_h_0().overflow_y_scroll().child(body));

        if narrow {
            div()
                .w_full()
                .max_w(px(PAGE_FORM_WIDTH))
                .mx_auto()
                .flex()
                .flex_col()
                .gap_4()
                .child(rail)
                .child(panel)
        } else {
            div()
                .w_full()
                .max_w(px(PAGE_FORM_WIDTH))
                .mx_auto()
                .flex()
                .items_start()
                .gap_6()
                .child(rail)
                .child(panel)
        }
    }

    pub(in crate::ui) fn config_tab_button(
        &self,
        title: &str,
        tab: ConfigTab,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let active = self.config.config_tab == tab;
        let id = match &tab {
            ConfigTab::Game => "config-tab-game".to_owned(),
            ConfigTab::Mod(id) => format!("config-tab-{id}"),
        };
        let next = tab.clone();
        div()
            .tag({
                let tag = format!("config-tab:{id}");
                move || tag
            })
            .id(("config-tab".into(), id))
            .interactive()
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .py_2()
            .rounded(px(6.))
            .when(active, |el| el.bg(rgb(CARD_2)))
            .hover(hover_surface)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.config.config_tab = next.clone();
                cx.notify();
            }))
            .child(
                sans(div().truncate(), 12.)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(if active { TEXT } else { MUTED }))
                    .child(title.to_owned()),
            )
    }
}
