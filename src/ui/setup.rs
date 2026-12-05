use super::*;

fn brand_mark() -> Div {
    if let Some(logo) = logo_path() {
        return div()
            .flex_shrink_0()
            .child(img(logo).w(px(32.)).h(px(28.)).flex_shrink_0().object_fit(ObjectFit::Contain));
    }
    div()
        .size(px(28.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.))
        .bg(rgb(BLUE_DIM))
        .text_color(rgb(INK))
        .child(icon(div(), 18.).child("shield"))
}

impl KnoxApp {
    pub(super) fn start_setup_detection(&mut self, cx: &mut Context<Self>) {
        self.setup_started = true;
        self.setup_step = 0;
        self.setup_prev_progress = self.setup_progress;
        self.setup_progress = 0.4;
        self.setup_seq = self.setup_seq.wrapping_add(1);
        let seq = self.setup_seq;
        cx.spawn(async move |this, cx| {
            let start = Instant::now();
            for (at_ms, progress, done) in
                [(550u64, 0.68f32, 1u8), (1050, 0.88, 2), (1250, 1.0, 3), (1550, 1.0, 4)]
            {
                let elapsed = start.elapsed().as_millis() as u64;
                cx.background_executor()
                    .timer(Duration::from_millis(at_ms.saturating_sub(elapsed)))
                    .await;
                let _ = this.update(cx, |this, cx| {
                    if this.setup_seq != seq {
                        return;
                    }
                    this.setup_prev_progress = this.setup_progress;
                    this.setup_progress = progress;
                    if done == 4 {
                        this.setup_step = 1;
                        if this.session.install.is_some()
                            && this.session.active_profile().is_none()
                            && this.session.profiles.is_empty()
                            && let Err(error) = this.session.save_current_profile("Default", true)
                        {
                            this.fail("Could not create the initial profile", &error, cx);
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(super) fn setup_fill(&self) -> gpui_kit::AnyElement {
        let from = self.setup_prev_progress;
        let to = self.setup_progress;
        let fill = div().h_full().relative().overflow_hidden().rounded_full().bg(rgb(BLUE)).child(
            shimmer(("setup-shimmer", (to * 1000.0) as u64), 0.45, 0x47, -0.45, 1.125, 1400),
        );
        if !ANIMATE {
            return fill.w(gpui_kit::relative(to)).into_any_element();
        }
        fill.with_animation(
            ("setup-fill", (to * 1000.0) as usize),
            Animation::new(Duration::from_millis(300)).with_easing(ease_out_quint()),
            move |el, delta| el.w(gpui_kit::relative(from + (to - from) * delta)),
        )
        .into_any_element()
    }

    pub(super) fn render_setup(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if self.profile_dialog.is_some() && self.dialog_focus.is_none() {
            self.dialog_focus = Some(cx.focus_handle());
        }
        self.ensure_profile_input(window, cx);
        if !self.setup_started {
            self.start_setup_detection(cx);
        }

        let install = self.session.install.clone();
        let install_path = install.as_ref().map_or_else(
            || "No Project Zomboid install found".to_owned(),
            |install| install.game_dir.display().to_string(),
        );
        let workshop_count =
            self.session.mods.iter().filter(|item| item.workshop_id.is_some()).count();
        let mod_count = self.session.mods.len();
        let loader = loader_label(self.session.loader);
        let loader_version =
            self.detected_loaders.first().map(|found| found.version.clone()).unwrap_or_default();
        let steamcmd_ready = self.steamcmd_path.is_some();
        let steamcmd_installing = self.steamcmd_installing;
        let active_profile = self.session.active_profile().map(|profile| profile.name.clone());
        let detected = usize::from(install.is_some())
            + usize::from(mod_count > 0)
            + usize::from(self.session.loader != crate::model::LoaderKind::Vanilla);
        let remaining = usize::from(install.is_none()) + usize::from(active_profile.is_none());

        let header = div()
            .h(px(56.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_between()
            .px_6()
            .border_b_1()
            .border_color(rgb(RULE))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(brand_mark())
                    .child(
                        sans(div(), 14.)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(TEXT))
                            .child("Knox Launcher"),
                    )
                    .child(
                        mono(div(), 11.)
                            .text_color(rgb(MUTED))
                            .child(concat!("v", env!("CARGO_PKG_VERSION"))),
                    ),
            )
            .child(
                mono(div(), 11.)
                    .text_color(rgb(MUTED))
                    .child(format!("Step {} of 2", self.setup_step + 1)),
            );

        let mut body = div()
            .id("setup-body")
            .w_full()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .child(
                div()
                    .w_full()
                    .max_w(px(if self.setup_step == 0 { 600. } else { 780. }))
                    .flex()
                    .flex_col()
                    .gap_6()
                    .px_6()
                    .py_8(),
            );

        if self.setup_step == 0 {
            let mut rows =
                div().w_full().flex().flex_col().border_t_1().border_b_1().border_color(rgb(RULE));
            let install_ready = install.is_some();
            let loader_ready = self.setup_progress >= 0.68;
            let steamcmd_checked = self.setup_progress >= 0.88;
            let profile_checked = self.setup_progress >= 1.0;
            let entries = vec![
                (
                    "check",
                    "Project Zomboid install",
                    if install_ready { "Found".to_owned() } else { "Not found".to_owned() },
                ),
                ("check", "Steam Workshop library", format!("{mod_count} mods indexed")),
                (
                    if loader_ready { "check" } else { "progress_activity" },
                    "Mod loader",
                    if loader_ready {
                        format!("{loader} ready")
                    } else {
                        "Verifying loader...".to_owned()
                    },
                ),
                (
                    if steamcmd_checked {
                        if steamcmd_ready { "check" } else { "dot" }
                    } else {
                        "dot"
                    },
                    "SteamCMD runtime",
                    if steamcmd_checked {
                        if steamcmd_ready { "Ready".to_owned() } else { "Not found".to_owned() }
                    } else {
                        "Queued".to_owned()
                    },
                ),
                (
                    "dot",
                    "Active save & profile",
                    if profile_checked {
                        active_profile.clone().unwrap_or_else(|| "Needs setup".to_owned())
                    } else {
                        "Queued".to_owned()
                    },
                ),
            ];
            for (index, (state, label, status)) in entries.into_iter().enumerate() {
                let muted = status == "Queued";
                let color = if state == "check" {
                    SAFE
                } else if state == "progress_activity" {
                    ACCENT
                } else if muted {
                    RULE
                } else {
                    ACCENT
                };
                let marker = if state == "dot" {
                    div().size(px(6.)).rounded_full().bg(rgb(color)).into_any_element()
                } else if state == "check" {
                    check_pop(("setup-check", index), 16., color)
                } else {
                    spinner(("setup-spinner", index), 16., color)
                };
                rows = rows.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_4()
                        .py_3()
                        .when(index != 4, |el| el.border_b_1().border_color(rgb(RULE)))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .when(muted, |el| el.opacity(0.5))
                                .child(marker)
                                .child(sans(div(), 12.).text_color(rgb(TEXT)).child(label)),
                        )
                        .child(mono(div(), 10.).text_color(rgb(MUTED)).child(status)),
                );
            }
            let inner = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                sans(div(), 24.)
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(TEXT))
                                    .child("Detecting your environment"),
                            )
                            .child(
                                sans(div(), 11.)
                                    .id("setup-skip")
                                    .tag(|| "setup-skip".to_string())
                                    .interactive()
                                    .text_color(rgb(ACCENT))
                                    .hover(|el| el.opacity(0.8))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.setup_step = 1;
                                        this.setup_progress = 1.0;
                                        this.setup_started = true;
                                        cx.notify();
                                    }))
                                    .child("Skip to setup"),
                            ),
                    )
                    .child(
                        sans(div(), 12.)
                            .text_color(rgb(MUTED))
                            .child("Scanning local Steam libraries, Project Zomboid install, mod loaders, and tools."),
                    )
                    .child(
                        div()
                            .h(px(4.))
                            .w_full()
                            .rounded_full()
                            .bg(rgb(CARD_2))
                            .overflow_hidden()
                            .child(self.setup_fill()),
                    )
                    .child(rows)
                    .child(
                        mono(div().truncate(), 10.)
                            .text_color(rgb(MUTED))
                            .child(install_path),
                    ),
            );
            body = inner;
        } else {
            let mut rows = div().w_full().flex().flex_col();
            let workshop_path = install.as_ref().map_or_else(String::new, |install| {
                crate::install::steamapps_root(&install.game_dir)
                    .map(|steamapps| {
                        steamapps.join("workshop/content/108600").display().to_string()
                    })
                    .unwrap_or_default()
            });
            for (index, (name, detail, action)) in [
                ("Project Zomboid".to_owned(), install_path.clone(), "Change".to_owned()),
                (
                    "Steam Workshop".to_owned(),
                    format!("{workshop_count} mods indexed · {workshop_path}"),
                    "Change".to_owned(),
                ),
                (
                    loader.to_owned(),
                    if loader_version.is_empty() {
                        "Detected".to_owned()
                    } else {
                        format!("v{loader_version} detected")
                    },
                    String::new(),
                ),
                (
                    "SteamCMD".to_owned(),
                    if steamcmd_installing {
                        "Installing SteamCMD...".to_owned()
                    } else if steamcmd_ready {
                        "Ready".to_owned()
                    } else {
                        "Not found · Optional · Steam installs use the Steam client".to_owned()
                    },
                    if steamcmd_ready {
                        "Manage".to_owned()
                    } else if steamcmd_installing {
                        "Installing...".to_owned()
                    } else {
                        "Install".to_owned()
                    },
                ),
                (
                    "Initial profile".to_owned(),
                    active_profile.clone().unwrap_or_else(|| {
                        "Unset · Import a save modlist or create a profile".to_owned()
                    }),
                    if active_profile.is_some() {
                        "Import".to_owned()
                    } else {
                        "Create".to_owned()
                    },
                ),
            ]
            .into_iter()
            .enumerate()
            {
                let ready = match index {
                    0..=2 => install.is_some(),
                    3 => steamcmd_ready,
                    4 => active_profile.is_some(),
                    _ => true,
                };
                let action_kind = action.clone();
                let action_id = format!("setup-action-{index}");
                rows = rows.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_4()
                        .py_4()
                        .when(index != 4, |el| el.border_b_1().border_color(rgb(RULE)))
                        .child(
                            div()
                                .flex()
                                .items_start()
                                .gap_3()
                                .min_w_0()
                                .child(if ready {
                                    check_pop(("setup-row-check", index), 18., SAFE)
                                } else {
                                    icon(div(), 18.)
                                        .text_color(rgb(MUTED))
                                        .child("radio_button_unchecked")
                                        .into_any_element()
                                })
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap_1()
                                        .min_w_0()
                                        .child(
                                            sans(div(), 13.)
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(rgb(TEXT))
                                                .child(name),
                                        )
                                        .child(
                                            mono(div().truncate(), 10.)
                                                .text_color(rgb(MUTED))
                                                .child(detail),
                                        ),
                                ),
                        )
                        .child(if index == 2 {
                            div()
                        } else if index == 4 && active_profile.is_none() {
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    sans(div(), 11.)
                                        .id("setup-import")
                                        .tag(|| "setup-import".to_string())
                                        .interactive()
                                        .px_3()
                                        .py_1()
                                        .rounded(px(4.))
                                        .text_color(rgb(MUTED))
                                        .hover(hover_surface_text)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.import_profiles(cx);
                                        }))
                                        .child("Import profile"),
                                )
                                .child(
                                    sans(div(), 11.)
                                        .id("setup-create")
                                        .tag(|| "setup-create".to_string())
                                        .interactive()
                                        .px_3()
                                        .py_1()
                                        .rounded(px(4.))
                                        .bg(rgb(BLUE))
                                        .text_color(rgb(INK))
                                        .hover(hover_dim)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.return_focus = window.focused(cx);
                                            this.profile_rename = None;
                                            this.profile_copy = true;
                                            this.profile_dialog =
                                                Some("Initial profile".to_owned());
                                            this.profile_input = None;
                                            this.ensure_profile_input(window, cx);
                                            cx.notify();
                                        }))
                                        .child("Create"),
                                )
                        } else {
                            div().child(
                                sans(div(), 11.)
                                    .tag({
                                        let tag = format!("setup-action:{index}");
                                        move || tag
                                    })
                                    .id(action_id)
                                    .interactive()
                                    .px_3()
                                    .py_1()
                                    .rounded(px(4.))
                                    .border_1()
                                    .border_color(rgb(if ready { RULE } else { BLUE }))
                                    .text_color(rgb(if ready { MUTED } else { ACCENT }))
                                    .hover(hover_surface)
                                    .on_click(cx.listener(move |this, _, _, cx| match index {
                                        0 | 1 => this.change_game_dir(cx),
                                        4 => this.import_profiles(cx),
                                        3 => {
                                            if this.steamcmd_installing {
                                                return;
                                            }
                                            this.steamcmd_installing = true;
                                            this.steamcmd_progress = 0.0;
                                            this.steamcmd_stage =
                                                "Downloading SteamCMD".to_owned();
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
                                                                    this.steamcmd_path =
                                                                        Some(path.clone());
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
                                                                        this.fail(
                                                                            "SteamCMD installed, could not save",
                                                                            &error,
                                                                            cx,
                                                                        );
                                                                    } else {
                                                                        this.message(
                                                                            "SteamCMD installed",
                                                                            cx,
                                                                        );
                                                                    }
                                                                    true
                                                                }
                                                                Some(Err(error)) => {
                                                                    this.fail(
                                                                        "SteamCMD install failed",
                                                                        &error,
                                                                        cx,
                                                                    );
                                                                    false
                                                                }
                                                                None => false,
                                                            };
                                                            this.steamcmd_progress =
                                                                if ok { 1.0 } else { 0.0 };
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
                                        }
                                        _ => {}
                                    }))
                                    .child(action_kind),
                            )
                        }),
                );
            }
            let can_continue = install.is_some() && active_profile.is_some();
            let inner = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_5()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .child(
                                        sans(div(), 28.)
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(rgb(TEXT))
                                            .child("Finish setup"),
                                    )
                                    .child(
                                        sans(div(), 12.)
                                            .text_color(rgb(MUTED))
                                            .child(format!(
                                                "{detected} items detected automatically. Complete the remaining {remaining} item{} below to continue.",
                                                if remaining == 1 { "" } else { "s" }
                                            )),
                                    ),
                            )
                            .child(self.text_button("Re-scan", "setup-rescan", cx, |this, cx| {
                                this.start_setup_detection(cx);
                            })),
                    )
                    .child(rows)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_end()
                            .child(
                                sans(div(), 12.)
                                    .id("setup-continue")
                                    .tag(|| "setup-continue".to_string())
                                    .focusable()
                                    .tab_stop(can_continue)
                                    .when(can_continue, |el| {
                                        el.cursor_pointer()
                                            .bg(rgb(BLUE))
                                            .text_color(rgb(INK))
                                            .hover(hover_dim)
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.session.settings.setup_done = true;
                                                let _ = this.session.settings.save();
                                                this.go(Screen::Browse, cx);
                                            }))
                                    })
                                    .when(!can_continue, |el| {
                                        el.bg(rgb(CARD_2))
                                            .text_color(rgb(MUTED))
                                            .opacity(0.6)
                                    })
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .px_4()
                                    .py_2()
                                    .rounded(px(6.))
                                    .child("Continue to Launcher")
                                    .child(icon(div(), 16.).child("arrow_forward")),
                            ),
                    ),
            );
            body = inner;
        }

        let mut root = div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(rgb(PAGE))
            .text_color(rgb(TEXT))
            .font_family("Commissioner")
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    if this.profile_dialog.is_some() {
                        this.profile_dialog = None;
                        this.profile_input = None;
                        cx.notify();
                    } else if this.profile_share.is_some() {
                        this.close_profile_share(cx);
                    }
                }
            }))
            .child(header)
            .child(body);
        if self.profile_dialog.is_some() {
            root = root.child(self.render_profile_dialog(cx));
        }
        if self.profile_share.is_some() {
            self.ensure_profile_share_input(window, cx);
            root = root.child(self.render_profile_share(cx));
        }
        root
    }
}
