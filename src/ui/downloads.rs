use super::*;

type DownloadOutcome = Result<(PathBuf, Vec<String>), String>;
type DownloadSlot = Arc<Mutex<Option<DownloadOutcome>>>;

pub(in crate::ui) fn steam_cancel_path(seq: u64) -> PathBuf {
    std::env::temp_dir().join(format!("knox-steam-cancel-{}-{seq}", std::process::id()))
}

impl KnoxApp {
    pub(super) fn start_download(&mut self, id: String, title: String, cx: &mut Context<Self>) {
        if !id.bytes().all(|value| value.is_ascii_digit()) {
            self.message("Invalid Workshop item id", cx);
            return;
        }
        if crate::store::game_running() {
            self.message("Close Project Zomboid before installing or updating mods", cx);
            return;
        }
        if self
            .download
            .as_ref()
            .is_some_and(|download| download.id == id && download.error.is_none())
            || self.download_queue.iter().any(|(queued, _)| queued == &id)
        {
            return;
        }
        self.browse_open = None;
        self.detail = None;
        if let Some(active) = self.download.as_ref()
            && active.error.is_none()
        {
            self.download_queue.push((id, title));
            self.message(format!("Queued behind {}", active.title), cx);
            return;
        }
        let steam_ready = self.steam_install_ready();
        if steam_ready && !crate::steam_bridge::running() {
            self.message("Steam is not running. Launch Steam to download Workshop mods.", cx);
            return;
        }
        let settings = self.session.settings.clone();
        let mods_root = self.session.install.as_ref().map(|install| install.cache_dir.join("mods"));
        let steam_lib = self.session.install.as_ref().and_then(crate::steam_bridge::steam_lib_dir);
        let progress = Arc::new(Mutex::new((0u64, 0u64)));
        let stage = Arc::new(Mutex::new(None::<String>));
        let finished = Arc::new(AtomicBool::new(false));
        let cancel = Arc::new(AtomicBool::new(false));
        let paused = Arc::new(AtomicBool::new(false));
        let slot: DownloadSlot = Arc::new(Mutex::new(None));
        self.download_seq = self.download_seq.wrapping_add(1);
        let seq = self.download_seq;
        let cancel_path = steam_cancel_path(seq);
        let _ = std::fs::remove_file(&cancel_path);
        self.download = Some(DownloadUi {
            seq,
            id: id.clone(),
            title,
            stage: None,
            done: 0,
            total: 0,
            speed: 0.0,
            last_done: 0,
            last_at: Instant::now(),
            cancel: cancel.clone(),
            paused: paused.clone(),
            paused_ui: false,
            pausable: !steam_ready && !cfg!(windows),
            error: None,
        });
        self.download_open = false;
        self.downloads_open = true;
        self.busy = None;
        cx.notify();

        let worker_progress = progress.clone();
        let worker_stage = stage.clone();
        let worker_finished = finished.clone();
        let worker_cancel = cancel.clone();
        let worker_paused = paused.clone();
        let worker_slot = slot.clone();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .spawn(async move {
                    let outcome = (|| {
                        if steam_ready {
                            let steam_progress = worker_progress.clone();
                            match crate::steam_bridge::install(
                                &id,
                                steam_lib.as_deref(),
                                Some(cancel_path.as_path()),
                                &worker_cancel,
                                |done, total| {
                                    if let Ok(mut state) = steam_progress.lock() {
                                        *state = (done, total);
                                    }
                                },
                            ) {
                                Ok(path) => {
                                    return Ok((
                                        path,
                                        workshop::required_items(&id).unwrap_or_default(),
                                    ));
                                }
                                Err(error) if worker_cancel.load(Ordering::SeqCst) => {
                                    return Err(error);
                                }
                                Err(_) => {}
                            }
                        }
                        let command = steamcmd::detect(&settings)
                            .or_else(|| {
                                let install_progress = worker_progress.clone();
                                let install_stage = worker_stage.clone();
                                let mut report = |state: steamcmd::InstallProgress| {
                                    if let Ok(mut current) = install_progress.lock() {
                                        *current = (state.done, state.total);
                                    }
                                    if let Ok(mut current) = install_stage.lock() {
                                        *current = Some(state.label().to_owned());
                                    }
                                };
                                steamcmd::install_with_progress(&mut report).ok()
                            })
                            .ok_or_else(|| "SteamCMD is not available".to_owned())?;
                        if let Ok(mut current) = worker_stage.lock() {
                            *current = None;
                        }
                        if let Ok(mut current) = worker_progress.lock() {
                            *current = (0, 0);
                        }
                        let mods_root = mods_root
                            .ok_or_else(|| "No Project Zomboid cache folder".to_owned())?;
                        steamcmd::download_item_with(
                            &command,
                            &id,
                            &mods_root,
                            |done, total| {
                                if let Ok(mut state) = worker_progress.lock() {
                                    *state = (done, total);
                                }
                            },
                            &worker_cancel,
                            &worker_paused,
                            true,
                        )
                        .map(|path| (path, workshop::required_items(&id).unwrap_or_default()))
                        .map_err(|error| error.to_string())
                    })();
                    let _ = std::fs::remove_file(&cancel_path);
                    if let Ok(mut slot) = worker_slot.lock() {
                        *slot = Some(outcome);
                    }
                    worker_finished.store(true, Ordering::SeqCst);
                })
                .detach();

            loop {
                let (done, total) = progress.lock().map(|state| *state).unwrap_or((0, 0));
                let stage = stage.lock().ok().and_then(|state| state.clone());
                let is_finished = finished.load(Ordering::SeqCst);
                let _ = this.update(cx, |this, cx| {
                    let before = this.download.as_ref().map(|download| {
                        (
                            download.done,
                            download.total,
                            download.stage.clone(),
                            download.error.clone(),
                        )
                    });
                    this.tick_download(seq, done, total, stage);
                    if is_finished {
                        let outcome = slot.lock().ok().and_then(|mut slot| slot.take());
                        this.complete_download(seq, outcome, cx);
                    }
                    let after = this.download.as_ref().map(|download| {
                        (
                            download.done,
                            download.total,
                            download.stage.clone(),
                            download.error.clone(),
                        )
                    });
                    if before != after || is_finished {
                        cx.notify();
                    }
                });
                if is_finished {
                    break;
                }
                cx.background_executor().timer(Duration::from_millis(150)).await;
            }
        })
        .detach();
    }

    pub(super) fn tick_download(&mut self, seq: u64, done: u64, total: u64, stage: Option<String>) {
        let Some(download) = self.download.as_mut() else {
            return;
        };
        if download.seq != seq {
            return;
        }
        download.stage = stage;
        let now = Instant::now();
        let elapsed = now.duration_since(download.last_at).as_secs_f64();
        if elapsed > 0.05 && done > download.last_done {
            download.speed = (done - download.last_done) as f64 / elapsed;
        }
        download.last_done = done;
        download.last_at = now;
        download.done = done;
        download.total = total;
        if !self.download_open {
            self.status = format!("Downloading {:.0}%", percent(done, total));
        }
    }

    fn finish_installed(&mut self, ids: &[String], cx: &mut Context<Self>) -> bool {
        let mut needed = None;
        for id in ids {
            let Some(item) = self.session.mods.iter().find(|item| &item.id == id) else {
                continue;
            };
            if item.loader == LoaderKind::Vanilla {
                continue;
            }
            if let Some(existing) = needed {
                if existing != item.loader {
                    self.message("Blocked: the new mods need different loaders.", cx);
                    return false;
                }
            } else {
                needed = Some(item.loader);
            }
        }
        let Some(needed) = needed else {
            if let Err(error) = self.session.enable_compatible(ids) {
                self.fail("Could not enable the mods", &error, cx);
                return false;
            }
            return true;
        };
        if needed == self.session.loader {
            if let Err(error) = self.session.enable_compatible(ids) {
                self.fail("Could not enable the mods", &error, cx);
                return false;
            }
            return true;
        }
        let mut enabled_loaders: Vec<LoaderKind> = Vec::new();
        let mut enabled_non_vanilla = 0usize;
        if let Some(list) = self.session.list.as_ref() {
            for id in &list.mods {
                let Some(item) = self.session.mods.iter().find(|item| &item.id == id) else {
                    continue;
                };
                if item.loader == LoaderKind::Vanilla {
                    continue;
                }
                enabled_non_vanilla += 1;
                if !enabled_loaders.contains(&item.loader) {
                    enabled_loaders.push(item.loader);
                }
            }
        }
        let switchable = enabled_loaders.is_empty()
            || (enabled_loaders.len() == 1 && enabled_loaders[0] == needed);
        if !switchable {
            self.message(
                format!(
                    "Blocked: this mod needs the {} loader, but {enabled_non_vanilla} enabled mod(s) need {}.",
                    loader_label(needed),
                    loader_label(self.session.loader)
                ),
                cx,
            );
            return false;
        }
        let Some(profile_id) = self.session.active_profile.clone() else {
            self.session.loader = needed;
            if let Err(error) = self.session.enable_compatible(ids) {
                self.fail("Could not enable the mods", &error, cx);
                return false;
            }
            self.refresh_detection();
            return true;
        };
        if let Err(error) = self.session.set_profile_loader(&profile_id, needed) {
            self.fail("Could not switch loader", &error, cx);
            return false;
        }
        if let Err(error) = self.session.enable_compatible(ids) {
            self.fail("Could not enable the mods", &error, cx);
            return false;
        }
        self.refresh_detection();
        let detected = needed == LoaderKind::Vanilla
            || self.detected_loaders.iter().any(|found| found.kind == needed);
        if detected {
            self.message(format!("Profile switched to the {} loader", loader_label(needed)), cx);
        } else {
            self.quickfix_open = true;
            self.message(
                format!(
                    "Profile switched to {}. Install the loader from Checks or let its required items install it.",
                    loader_label(needed)
                ),
                cx,
            );
        }
        true
    }

    pub(super) fn complete_download(
        &mut self,
        seq: u64,
        outcome: Option<DownloadOutcome>,
        cx: &mut Context<Self>,
    ) {
        let Some(outcome) = outcome else {
            return;
        };
        if self.download.as_ref().map(|download| download.seq) != Some(seq) {
            return;
        }
        let cancelled =
            self.download.as_ref().is_some_and(|download| download.cancel.load(Ordering::SeqCst));
        let mut title =
            self.download.as_ref().map_or_else(String::new, |download| download.title.clone());
        let id = self.download.as_ref().map_or_else(String::new, |download| download.id.clone());
        let mut ids = Vec::new();
        let mut dependencies = Vec::new();
        let ok = match outcome {
            Ok((path, required)) => {
                self.session.settings.steamcmd = steamcmd::detect(&self.session.settings);
                let _ = self.session.settings.save();
                match self.session.reload() {
                    Ok(()) => {
                        ids = this_installed(self, &path, &id, cx);
                        self.refresh_session_caches();
                        dependencies = required;
                    }
                    Err(error) => self.fail("Refresh failed", &error, cx),
                }
                true
            }
            Err(error) => {
                if cancelled && error.to_ascii_lowercase().contains("cancelled") {
                    self.download = None;
                    self.message("Download cancelled", cx);
                    self.start_queued_download(cx);
                    return;
                }
                self.message(format!("Download failed: {error}"), cx);
                title = format!("{title}: {error}");
                false
            }
        };
        self.download = None;
        self.download_done.push((id.clone(), title, ok));
        if self.download_done.len() > 5 {
            self.download_done.remove(0);
        }
        if ok && self.finish_installed(&ids, cx) {
            if let Err(error) = self.session.enable_requirements() {
                self.fail("Could not enable requirements", &error, cx);
            }
            for dependency in dependencies {
                if dependency == id {
                    continue;
                }
                let installed = self.session.mods.iter().any(|item| {
                    item.workshop_id.is_some_and(|workshop| workshop.to_string() == dependency)
                });
                if installed || self.download_queue.iter().any(|(queued, _)| queued == &dependency)
                {
                    continue;
                }
                self.download_queue
                    .push((dependency.clone(), format!("Required item {dependency}")));
            }
        }
        self.start_queued_download(cx);
    }

    fn start_queued_download(&mut self, cx: &mut Context<Self>) {
        if let Some((next_id, next_title)) = self.download_queue.first().cloned() {
            self.download_queue.remove(0);
            self.start_download(next_id, next_title, cx);
        } else {
            self.download_open = false;
        }
    }

    pub(super) fn render_download_dialog(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let download = self.download.as_ref().expect("download");
        let pct = percent(download.done, download.total);
        let found = self.browse_items.iter().find(|item| item.id == download.id).cloned();
        let preview = if self.browse_previews.contains(&download.id) {
            workshop::preview_path(&download.id)
        } else {
            None
        };
        let error = download.error.clone();
        let stage = download.stage.clone();
        let cancel_flag = download.cancel.clone();
        let cancel_path = steam_cancel_path(download.seq);
        let paused_ui = download.paused_ui;
        let remaining = if download.speed > 1.0 && download.total > download.done {
            let seconds = ((download.total - download.done) as f64 / download.speed) as u64;
            if seconds < 60 {
                format!("~{seconds}s remaining")
            } else {
                format!("~{}m remaining", seconds / 60)
            }
        } else {
            String::new()
        };

        let mut cover = div().relative().w_full().h(px(176.)).overflow_hidden().bg(rgb(CARD_2));
        if let Some(preview) = preview {
            cover = cover.child(
                img(preview).absolute().top_0().left_0().size_full().object_fit(ObjectFit::Cover),
            );
        } else {
            let initials: String = download
                .title
                .chars()
                .filter(|c| c.is_alphanumeric())
                .take(2)
                .collect::<String>()
                .to_uppercase();
            cover = cover.child(
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(condensed(div(), 64.).text_color(rgba(0x78162466)).child(initials)),
            );
        }
        cover = cover
            .child(div().absolute().bottom_0().left_0().right_0().h(px(80.)).bg(rgba(0x14161ae6)))
            .child(
                div()
                    .absolute()
                    .left_4()
                    .right_4()
                    .bottom_3()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                mono(div(), 9.)
                                    .px_2()
                                    .py_1()
                                    .rounded(px(4.))
                                    .bg(rgb(BADGE_LOADER_BG))
                                    .text_color(rgb(BADGE_LOADER_FG))
                                    .child(loader_label(self.session.loader)),
                            )
                            .child(
                                mono(div(), 9.)
                                    .px_2()
                                    .py_1()
                                    .rounded(px(4.))
                                    .bg(rgba(0x060709e6))
                                    .text_color(rgb(TEXT))
                                    .child(format!("ID {}", download.id)),
                            ),
                    )
                    .when(found.is_some(), |el| {
                        el.child(
                            mono(div(), 9.)
                                .px_2()
                                .py_1()
                                .rounded(px(4.))
                                .bg(rgba(0x060709e6))
                                .text_color(rgb(TEXT))
                                .child(format!(
                                    "{} subscribers",
                                    compact(found.as_ref().map_or(0, |item| item.subscriptions))
                                )),
                        )
                    }),
            )
            .child(div().absolute().top_4().right_4().child(close_button(
                "download-close",
                cx.listener(|this, _, _, cx| {
                    this.download_open = false;
                    cx.notify();
                }),
            )));

        let byline = found.as_ref().map(|item| {
            let build = item
                .tags
                .iter()
                .filter(|tag| tag.starts_with("Build"))
                .cloned()
                .collect::<Vec<_>>()
                .join(" / ");
            let days = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_secs())
                .saturating_sub(item.time_updated)
                / 86_400;
            let updated = if days == 0 {
                "today".to_owned()
            } else if days == 1 {
                "yesterday".to_owned()
            } else {
                format!("{days} days ago")
            };
            format!(
                "Creator ID {} \u{00b7} Updated {updated}{}",
                item.creator,
                if build.is_empty() { String::new() } else { format!(" \u{00b7} {build}") }
            )
        });

        let required = found.as_ref().and_then(|item| {
            self.session
                .mods
                .iter()
                .find(|entry| entry.workshop_id.is_some_and(|id| id.to_string() == item.id))
                .map(|entry| entry.requires.clone())
        });

        let mut body = div()
            .id("download-body")
            .flex()
            .flex_1()
            .min_h_0()
            .flex_col()
            .gap_4()
            .overflow_y_scroll()
            .px_6()
            .py_5()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        sans(div().truncate(), 22.)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(TEXT))
                            .child(download.title.clone()),
                    )
                    .when(byline.is_some(), |el| {
                        el.child(
                            mono(div(), 10.)
                                .text_color(rgb(MUTED))
                                .child(byline.clone().unwrap_or_default()),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_3()
                    .rounded(px(4.))
                    .bg(rgb(SIDEBAR))
                    .border_1()
                    .border_color(rgba(0x781624aa))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(icon(div(), 16.).text_color(rgb(ACCENT)).child(
                                        if error.is_some() { "error" } else { "downloading" },
                                    ))
                                    .child(
                                        sans(div(), 13.)
                                            .text_color(rgb(if error.is_some() {
                                                RUST
                                            } else {
                                                TEXT
                                            }))
                                            .child(error.clone().or(stage).unwrap_or_else(|| {
                                                if paused_ui {
                                                    "Paused".to_owned()
                                                } else {
                                                    "Downloading mod files...".to_owned()
                                                }
                                            })),
                                    ),
                            )
                            .child(
                                mono(div(), 12.)
                                    .text_color(rgb(ACCENT))
                                    .child(format!("{pct:.0}%")),
                            ),
                    )
                    .child(
                        div()
                            .h(px(8.))
                            .w_full()
                            .rounded_full()
                            .bg(rgb(HOVER))
                            .overflow_hidden()
                            .child(
                                div()
                                    .h_full()
                                    .w(gpui_kit::relative(pct as f32 / 100.0))
                                    .relative()
                                    .overflow_hidden()
                                    .rounded_full()
                                    .bg(rgb(if error.is_some() {
                                        RUST
                                    } else if paused_ui {
                                        ACCENT
                                    } else {
                                        BLUE
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .child(mono(div(), 10.).text_color(rgb(MUTED)).child(format!(
                                "{} / {}",
                                size_text(download.done),
                                if download.total > 0 {
                                    size_text(download.total)
                                } else {
                                    "--".to_owned()
                                }
                            )))
                            .child(mono(div(), 10.).text_color(rgb(MUTED)).child(
                                if download.speed > 1.0 {
                                    format!("{}/s {}", size_text(download.speed as u64), remaining)
                                } else {
                                    "starting".to_owned()
                                },
                            )),
                    ),
            )
            .when(found.is_some(), |el| {
                el.child(
                    sans(div(), 12.).text_color(rgb(MUTED)).child(
                        found.as_ref().map(|item| item.description.clone()).unwrap_or_default(),
                    ),
                )
            });

        if let Some(requires) = required.filter(|list| !list.is_empty()) {
            let mut list = div()
                .w_full()
                .rounded(px(4.))
                .border_1()
                .border_color(rgb(RULE))
                .bg(rgb(SIDEBAR))
                .overflow_hidden();
            let total = requires.len();
            for (index, id) in requires.iter().enumerate() {
                let name = self.mod_name(id);
                let installed = self.session.mods.iter().any(|entry| &entry.id == id);
                list = list.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .px_3()
                        .py_2()
                        .when(index + 1 != total, |el| el.border_b_1().border_color(rgb(RULE)))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(div().size(px(6.)).rounded_full().bg(rgb(if installed {
                                    SAFE
                                } else {
                                    ORANGE
                                })))
                                .child(sans(div(), 11.).text_color(rgb(TEXT)).child(name)),
                        )
                        .child(
                            mono(div(), 9.)
                                .text_color(rgb(if installed { SAFE } else { ORANGE }))
                                .child(if installed { "Installed" } else { "Missing" }),
                        ),
                );
            }
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        sans(div(), 13.)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(TEXT))
                            .child("Required Workshop items"),
                    )
                    .child(list),
            );
        }

        div()
            .id("download-backdrop")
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
                    this.download_open = false;
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .child(
                div()
                    .id("download-dialog")
                    .track_focus(self.dialog_focus.as_ref().expect("dialog focus"))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .w(px(720.))
                    .max_h(px(760.))
                    .flex()
                    .flex_col()
                    .rounded(px(6.))
                    .overflow_hidden()
                    .bg(rgb(CARD))
                    .border_1()
                    .border_color(rgb(RULE))
                    .child(cover)
                    .child(body)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .px_6()
                            .py_3()
                            .bg(rgb(SIDEBAR))
                            .border_t_1()
                            .border_color(rgb(RULE))
                            .child(
                                sans(div(), 11.)
                                    .id("download-cancel")
                                    .tag(|| "download-cancel".to_string())
                                    .interactive()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .px_4()
                                    .py_1()
                                    .rounded(px(4.))
                                    .bg(rgb(RUST_DIM))
                                    .text_color(rgb(0xffdad7))
                                    .hover(hover_dim)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if cancel_flag.load(Ordering::SeqCst) {
                                            return;
                                        }
                                        cancel_flag.store(true, Ordering::SeqCst);
                                        let _ = std::fs::write(&cancel_path, b"cancel");
                                        if let Some(download) = this.download.as_mut() {
                                            download.stage = Some("Cancelling...".to_owned());
                                        }
                                        this.message("Cancelling download", cx);
                                        cx.notify();
                                    }))
                                    .child(icon(div(), 14.).child("close"))
                                    .child("Cancel download"),
                            )
                            .child(
                                sans(div(), 11.)
                                    .id("download-background")
                                    .tag(|| "download-background".to_string())
                                    .interactive()
                                    .px_4()
                                    .py_1()
                                    .rounded(px(4.))
                                    .border_1()
                                    .border_color(rgb(RULE))
                                    .text_color(rgb(TEXT))
                                    .hover(|el| el.bg(rgb(CARD_2)))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.download_open = false;
                                        cx.notify();
                                    }))
                                    .child("Run in background"),
                            ),
                    ),
            )
    }
}
