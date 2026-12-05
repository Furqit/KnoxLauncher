use super::*;

impl KnoxApp {
    pub(super) fn render_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let game_value = self
            .session
            .install
            .as_ref()
            .map_or_else(String::new, |install| install.game_dir.display().to_string());
        let cache_value = self
            .session
            .install
            .as_ref()
            .map_or_else(String::new, |install| install.cache_dir.display().to_string());
        if self.settings_game_input.is_none() {
            self.settings_game_input =
                Some(cx.new(|cx| InputState::new(window, cx).default_value(game_value)));
        }
        if self.settings_cache_input.is_none() {
            self.settings_cache_input =
                Some(cx.new(|cx| InputState::new(window, cx).default_value(cache_value)));
        }
        let install = self.session.install.as_ref();
        let cache =
            install.map_or_else(String::new, |install| install.cache_dir.display().to_string());
        let game_dir = install.map_or_else(
            || "Not installed".to_owned(),
            |install| install.game_dir.display().to_string(),
        );
        let steamcmd_path = self.steamcmd_path.clone();
        let steamcmd_ready = steamcmd_path.is_some();

        let folders = div()
            .flex()
            .flex_col()
            .gap_3()
            .child(settings_heading(
                "Game & cache folders",
                Some(("Paths verified".to_owned(), install.is_some())),
            ))
            .child(self.render_folder_rows(&game_dir, &cache, cx));

        let launcher_section = div()
            .flex()
            .flex_col()
            .gap_3()
            .child(settings_heading("Launcher", None))
            .child(
                div()
                    .w_full()
                    .border_t_1()
                    .border_b_1()
                    .border_color(rgb(RULE))
                    .py_2()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_6()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .min_w_0()
                            .child(
                                sans(div(), 14.)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(TEXT))
                                    .child("Minimize launcher when the game starts"),
                            )
                            .child(
                                sans(div(), 12.).text_color(rgb(MUTED)).child(
                                    "Leave this off to keep the launcher open beside the game. Turn it on to clear the screen once the game is running.",
                                ),
                            ),
                    )
                    .child(
                        Switch::new(("settings-switch".into(), "minimize".to_owned()))
                            .checked(self.session.settings.minimize_on_launch)
                            .label("Minimize launcher when the game starts")
                            .color(rgb(BLUE))
                            .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                this.session.settings.minimize_on_launch = *checked;
                                if let Err(error) = this.session.settings.save() {
                                    this.fail("Could not save settings", &error, cx);
                                    return;
                                }
                                this.flash(
                                    if *checked {
                                        "Launcher will minimize when the game starts"
                                    } else {
                                        "Launcher will stay open when the game starts"
                                    },
                                    cx,
                                );
                            })),
                    ),
            );

        let steamcmd_section = div()
            .flex()
            .flex_col()
            .gap_3()
            .child(settings_heading(
                "SteamCMD",
                Some((
                    if steamcmd_ready { "Ready" } else { "Not installed" }.to_owned(),
                    steamcmd_ready,
                )),
            ))
            .child(
                div()
                    .w_full()
                    .border_t_1()
                    .border_b_1()
                    .border_color(rgb(RULE))
                    .py_2()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        sans(div(), 13.)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(TEXT))
                            .child("SteamCMD executable"),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .px_3()
                                    .py_1()
                                    .rounded(px(6.))
                                    .bg(rgb(CARD))
                                    .border_1()
                                    .border_color(rgb(RULE))
                                    .child(
                                        mono(div().truncate(), 13.)
                                            .text_color(rgb(TEXT))
                                            .child(steamcmd_path.as_ref().map_or_else(
                                                || "Not installed".to_owned(),
                                                |path| path.display().to_string(),
                                            )),
                                    ),
                            )
                            .when(steamcmd_ready, |el| {
                                el.child(
                                    sans(div(), 11.)
                                        .id("steamcmd-verify")
                                        .tag(|| "steamcmd-verify".to_string())
                                        .role(gpui_kit::Role::Button)
                                        .aria_label("Verify SteamCMD")
                                        .interactive()
                                        .flex_shrink_0()
                                        .px_3()
                                        .py_1()
                                        .rounded(px(4.))
                                        .text_color(rgb(MUTED))
                                        .hover(|el| el.bg(rgb(CARD)).text_color(rgb(TEXT)))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            if this.steamcmd_path.is_some() {
                                                this.flash("SteamCMD executable verified", cx);
                                            } else {
                                                this.warn("SteamCMD executable not found", cx);
                                            }
                                        }))
                                        .child("Verify"),
                                )
                            })
                            .when(!steamcmd_ready, |el| {
                                el.child(
                                    sans(div(), 11.)
                                        .id("steamcmd-install")
                                        .tag(|| "steamcmd-install".to_string())
                                        .role(gpui_kit::Role::Button)
                                        .aria_label("Install SteamCMD")
                                        .interactive()
                                        .flex_shrink_0()
                                        .px_3()
                                        .py_1()
                                        .rounded(px(4.))
                                        .bg(rgb(BLUE))
                                        .text_color(rgb(INK))
                                        .hover(hover_dim)
                                        .when(self.steamcmd_installing, |el| el.opacity(0.6))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            if this.steamcmd_installing {
                                                return;
                                            }
                                            this.steamcmd_installing = true;
                                            this.steamcmd_progress = 0.0;
                                            this.steamcmd_stage =
                                                "Downloading SteamCMD".to_owned();
                                            this.downloads_open = true;
                                            this.download_open = false;
                                            cx.notify();

                                            let progress = Arc::new(Mutex::new(
                                                steamcmd::InstallProgress {
                                                    stage: steamcmd::InstallStage::Download,
                                                    done: 0,
                                                    total: 0,
                                                },
                                            ));
                                            let finished = Arc::new(AtomicBool::new(false));
                                            let slot: Arc<
                                                Mutex<Option<Result<PathBuf, String>>>,
                                            > = Arc::new(Mutex::new(None));
                                            let worker_progress = progress.clone();
                                            let worker_finished = finished.clone();
                                            let worker_slot = slot.clone();
                                            cx.spawn(async move |this, cx| {
                                                cx.background_executor()
                                                    .spawn(async move {
                                                        let mut report = |state| {
                                                            if let Ok(mut current) =
                                                                worker_progress.lock()
                                                            {
                                                                *current = state;
                                                            }
                                                        };
                                                        let result =
                                                            steamcmd::install_with_progress(
                                                                &mut report,
                                                            )
                                                            .map_err(|error| {
                                                                error.to_string()
                                                            });
                                                        if let Ok(mut slot) = worker_slot.lock()
                                                        {
                                                            *slot = Some(result);
                                                        }
                                                        worker_finished
                                                            .store(true, Ordering::SeqCst);
                                                    })
                                                    .detach();

                                                loop {
                                                    let Ok(state) =
                                                        progress.lock().map(|state| *state)
                                                    else {
                                                        continue;
                                                    };
                                                    let is_finished =
                                                        finished.load(Ordering::SeqCst);
                                                    let _ = this.update(cx, |this, cx| {
                                                        let before = (
                                                            this.steamcmd_progress,
                                                            this.steamcmd_stage.clone(),
                                                            this.steamcmd_installing,
                                                        );
                                                        this.steamcmd_progress =
                                                            state.fraction();
                                                        this.steamcmd_stage =
                                                            state.label().to_owned();
                                                        if is_finished {
                                                            this.steamcmd_installing = false;
                                                            let outcome = slot
                                                                .lock()
                                                                .ok()
                                                                .and_then(|mut slot| {
                                                                    slot.take()
                                                                });
                                                            let ok = match outcome {
                                                                Some(Ok(path)) => {
                                                                    this.session
                                                                        .settings
                                                                        .steamcmd =
                                                                        Some(path);
                                                                    this.refresh_detection();
                                                                    if let Err(error) = this
                                                                        .session
                                                                        .settings
                                                                        .save()
                                                                    {
                                                                        this.show_toast(
                                                                            ToastKind::Error,
                                                                            format!(
                                                                                "SteamCMD installed, could not save: {error}"
                                                                            ),
                                                                            cx,
                                                                        );
                                                                    } else {
                                                                        this.flash(
                                                                            "SteamCMD installed",
                                                                            cx,
                                                                        );
                                                                    }
                                                                    true
                                                                }
                                                                Some(Err(error)) => {
                                                                    this.show_toast(
                                                                        ToastKind::Error,
                                                                        format!(
                                                                            "SteamCMD install failed: {error}"
                                                                        ),
                                                                        cx,
                                                                    );
                                                                    false
                                                                }
                                                                None => false,
                                                            };
                                                            this.steamcmd_progress =
                                                                if ok { 1.0 } else { 0.0 };
                                                            this.download_done.push((
                                                                "steamcmd".to_owned(),
                                                                "SteamCMD".to_owned(),
                                                                ok,
                                                            ));
                                                            if this.download_done.len() > 5 {
                                                                this.download_done.remove(0);
                                                            }
                                                        }
                                                        let after = (
                                                            this.steamcmd_progress,
                                                            this.steamcmd_stage.clone(),
                                                            this.steamcmd_installing,
                                                        );
                                                        if before != after || is_finished {
                                                            cx.notify();
                                                        }
                                                    });
                                                    if is_finished {
                                                        break;
                                                    }
                                                    cx.background_executor()
                                                        .timer(Duration::from_millis(100))
                                                        .await;
                                                }
                                            })
                                            .detach();
                                        }))
                                        .child(if self.steamcmd_installing {
                                            "Installing..."
                                        } else {
                                            "Install"
                                        }),
                                )
                            }),
                    )
                    .child(
                        sans(div(), 12.)
                            .text_color(rgb(MUTED))
                            .child("Used to sideload Workshop mods locally without Steam subscriptions."),
                    ),
            );

        let detected = &self.detected_loaders;
        let has = |kind: LoaderKind| detected.iter().any(|found| found.kind == kind);
        let zombiebuddy = has(LoaderKind::ZombieBuddy);
        let leaf = has(LoaderKind::Leaf);
        let loaders =
            [("ZombieBuddy", zombiebuddy), ("Leaf", leaf), ("Avrix", has(LoaderKind::Avrix))];
        let mut loader_list = div().w_full().border_t_1().border_b_1().border_color(rgb(RULE));
        for (index, (name, ok)) in loaders.into_iter().enumerate() {
            loader_list = loader_list.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .py_2()
                    .when(index > 0, |el| el.border_t_1().border_color(rgb(RULE)))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                icon(div(), 18.)
                                    .text_color(rgb(if ok { TEXT } else { MUTED }))
                                    .child(if ok { "check" } else { "remove" }),
                            )
                            .child(
                                sans(div(), 14.)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(TEXT))
                                    .child(name),
                            ),
                    )
                    .child(mono(div(), 11.).text_color(rgb(MUTED)).child(if ok {
                        "Ready"
                    } else {
                        "Not found"
                    })),
            );
        }

        loader_list = loader_list.child(
            div()
                .flex()
                .items_center()
                .justify_end()
                .gap_2()
                .py_2()
                .border_t_1()
                .border_color(rgb(RULE))
                .child(
                    sans(div(), 11.)
                        .id("rescan-all")
                        .tag(|| "rescan-all".to_string())
                        .role(gpui_kit::Role::Button)
                        .aria_label("Rescan all")
                        .interactive()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap_1()
                        .px_3()
                        .py_1()
                        .rounded(px(4.))
                        .bg(rgb(BLUE))
                        .text_color(rgb(INK))
                        .hover(hover_dim)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.rediscover(
                                |this, cx| {
                                    let count = this.detected_loaders();
                                    this.flash(
                                        format!(
                                            "Scan complete ({count} loader{} ready)",
                                            if count == 1 { "" } else { "s" }
                                        ),
                                        cx,
                                    );
                                },
                                cx,
                            );
                        }))
                        .child(icon(div(), 14.).child("refresh"))
                        .child("Rescan all mods"),
                ),
        );

        let loader_section = div()
            .flex()
            .flex_col()
            .gap_3()
            .child(settings_heading("Loader files", Some((self.loader_summary(), false))))
            .child(loader_list);

        div().w_full().flex().justify_center().child(
            div()
                .w_full()
                .max_w(px(780.))
                .flex()
                .flex_col()
                .gap_8()
                .child(folders)
                .child(launcher_section)
                .child(steamcmd_section)
                .child(loader_section),
        )
    }

    pub(super) fn detected_loaders(&self) -> usize {
        [LoaderKind::ZombieBuddy, LoaderKind::Leaf, LoaderKind::Avrix]
            .into_iter()
            .filter(|kind| self.detected_loaders.iter().any(|found| found.kind == *kind))
            .count()
    }

    pub(super) fn refresh_detection(&mut self) {
        self.steamcmd_path = crate::steamcmd::detect(&self.session.settings);
        self.session.refresh_loaders();
        self.detected_loaders = self.session.loaders.clone();
    }

    pub(super) fn refresh_session_caches(&mut self) {
        self.refresh_detection();
        self.refresh_mod_caches();
        self.refresh_browse_caches();
    }

    pub(super) fn loader_summary(&self) -> String {
        let count = self.detected_loaders();
        format!("{count} loader{} detected", if count == 1 { "" } else { "s" })
    }

    pub(super) fn folder_row(
        &self,
        label: &'static str,
        input: &gpui_kit::Entity<InputState>,
        open_path: Option<PathBuf>,
        is_cache: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let has_open = open_path.is_some();
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap_1()
            .py_2()
            .child(
                sans(div(), 13.)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(TEXT))
                    .child(label),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .w_full()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .px_3()
                            .py_1()
                            .rounded(px(6.))
                            .bg(rgb(CARD))
                            .border_1()
                            .border_color(rgb(RULE))
                            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                                if event.keystroke.key == "enter" {
                                    this.commit_folder_path(is_cache, cx);
                                }
                            }))
                            .child(Input::new(input).appearance(false)),
                    )
                    .child(
                        sans(div(), 11.)
                            .id(("folder-browse".into(), label))
                            .role(gpui_kit::Role::Button)
                            .aria_label(format!("Browse {label}"))
                            .interactive()
                            .flex_shrink_0()
                            .px_3()
                            .py_1()
                            .rounded(px(4.))
                            .text_color(rgb(MUTED))
                            .hover(|el| el.bg(rgb(CARD)).text_color(rgb(TEXT)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if is_cache {
                                    this.change_cache_dir(cx);
                                } else {
                                    this.change_game_dir(cx);
                                }
                            }))
                            .child("Browse"),
                    )
                    .when(has_open, |el| {
                        el.child(
                            sans(div(), 11.)
                                .id(("folder-open".into(), label))
                                .role(gpui_kit::Role::Button)
                                .aria_label(format!("Open {label}"))
                                .interactive()
                                .flex_shrink_0()
                                .px_3()
                                .py_1()
                                .rounded(px(4.))
                                .text_color(rgb(MUTED))
                                .hover(|el| el.bg(rgb(CARD)).text_color(rgb(TEXT)))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(path) = open_path.clone() {
                                        open_with_desktop(&path);
                                        this.flash("Opened folder in file manager", cx);
                                    }
                                }))
                                .child("Open"),
                        )
                    }),
            )
    }

    pub(super) fn render_folder_rows(
        &self,
        game_dir: &str,
        cache: &str,
        cx: &mut Context<Self>,
    ) -> Div {
        let overrides = self.session.settings.has_path_overrides();
        let game_input = self.settings_game_input.as_ref().expect("settings game input");
        let cache_input = self.settings_cache_input.as_ref().expect("settings cache input");
        let mut rows = div().w_full().border_t_1().border_b_1().border_color(rgb(RULE));
        rows = rows.child(self.folder_row(
            "Project Zomboid folder",
            game_input,
            Some(PathBuf::from(game_dir)),
            false,
            cx,
        ));
        rows = rows.child(
            self.folder_row(
                "Workshop & sideload cache folder",
                cache_input,
                Some(PathBuf::from(cache)),
                true,
                cx,
            )
            .border_t_1()
            .border_color(rgb(RULE)),
        );
        if overrides {
            rows = rows.child(
                div().py_1().flex().justify_end().child(
                    sans(div(), 11.)
                        .id("reset-paths")
                        .tag(|| "reset-paths".to_string())
                        .role(gpui_kit::Role::Button)
                        .aria_label("Reset paths")
                        .interactive()
                        .text_color(rgb(ACCENT))
                        .hover(hover_text)
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut settings = this.session.settings.clone();
                            settings.game_dir = None;
                            settings.cache_dir = None;
                            this.apply_settings(settings, cx);
                            this.flash("Paths reset to detected folders", cx);
                        }))
                        .child("Reset to detected folders"),
                ),
            );
        }
        rows
    }

    pub(super) fn change_game_dir(&mut self, cx: &mut Context<Self>) {
        if !has_folder_picker() {
            self.warn("No folder picker available", cx);
            return;
        }
        let start = self
            .session
            .install
            .as_ref()
            .map_or_else(|| self.session.env.home.clone(), |install| install.game_dir.clone());
        let Some(picked) = pick_directory(&start) else {
            self.flash("Folder picker closed", cx);
            return;
        };
        let Some(game_dir) = crate::install::find_game_dir(&picked) else {
            self.warn("No Project Zomboid install in that folder", cx);
            return;
        };
        let mut settings = self.session.settings.clone();
        settings.game_dir = Some(std::path::absolute(&game_dir).unwrap_or(game_dir));
        self.apply_settings(settings, cx);
    }

    pub(super) fn change_cache_dir(&mut self, cx: &mut Context<Self>) {
        if !has_folder_picker() {
            self.warn("No folder picker available", cx);
            return;
        }
        let start = self
            .session
            .install
            .as_ref()
            .map_or_else(|| self.session.env.home.clone(), |install| install.cache_dir.clone());
        let Some(picked) = pick_directory(&start) else {
            self.flash("Folder picker closed", cx);
            return;
        };
        if !picked.is_dir() {
            self.warn("That path is not a folder", cx);
            return;
        }
        let mut settings = self.session.settings.clone();
        settings.cache_dir = Some(crate::settings::resolve_dir(&picked));
        self.apply_settings(settings, cx);
    }

    pub(super) fn commit_folder_path(&mut self, is_cache: bool, cx: &mut Context<Self>) {
        let input = if is_cache {
            self.settings_cache_input.as_ref()
        } else {
            self.settings_game_input.as_ref()
        };
        let Some(input) = input else {
            return;
        };
        let value = input.read(cx).value().trim().to_owned();
        if value.is_empty() {
            self.warn("Path cannot be empty", cx);
            return;
        }
        let path = PathBuf::from(value);
        let mut settings = self.session.settings.clone();
        if is_cache {
            if !path.is_dir() {
                self.warn("That path is not a folder", cx);
                return;
            }
            settings.cache_dir = Some(crate::settings::resolve_dir(&path));
        } else {
            let Some(game_dir) = crate::install::find_game_dir(&path) else {
                self.warn("No Project Zomboid install in that folder", cx);
                return;
            };
            settings.game_dir = Some(std::path::absolute(&game_dir).unwrap_or(game_dir));
        }
        self.apply_settings(settings, cx);
    }

    pub(super) fn apply_settings(
        &mut self,
        settings: crate::settings::Settings,
        cx: &mut Context<Self>,
    ) {
        self.settings_game_input = None;
        self.settings_cache_input = None;
        if let Err(error) = settings.save() {
            self.fail("Could not save settings", &error, cx);
            return;
        }
        let mut env = self.session.env.clone();
        env.manual = settings.game_dir.iter().cloned().collect();
        env.cache_dir = settings.cache_dir.clone();
        self.session = Session::with_env_and_settings(env, settings);
        self.refresh_detection();
        if self.session.install.is_some() {
            self.flash(format!("Found {} install(s)", self.session.installs.len()), cx);
        } else {
            self.warn("No install found in those folders", cx);
        }
    }
}
