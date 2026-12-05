use super::*;

struct DownloadResult {
    path: PathBuf,
    required: Vec<String>,
    notice: Option<String>,
}

type DownloadOutcome = Result<DownloadResult, String>;
type DownloadSlot = Arc<Mutex<Option<DownloadOutcome>>>;

pub(in crate::ui) fn steam_cancel_path(seq: u64) -> PathBuf {
    std::env::temp_dir().join(format!("knox-steam-cancel-{}-{seq}", std::process::id()))
}

fn download_workshop(
    command: &Path,
    id: &str,
    mods_root: Option<&Path>,
    progress: &Arc<Mutex<(u64, u64)>>,
    cancel: &Arc<AtomicBool>,
    paused: &Arc<AtomicBool>,
    requirements: bool,
) -> Result<(PathBuf, Vec<String>), String> {
    let mods_root = mods_root.ok_or_else(|| "No Project Zomboid cache folder".to_owned())?;
    let state = progress.clone();
    steamcmd::download_item_with(
        command,
        id,
        mods_root,
        |done, total| {
            if let Ok(mut current) = state.lock() {
                *current = (done, total);
            }
        },
        cancel,
        paused,
        true,
    )
    .map(|path| {
        let required = if requirements {
            workshop::required_items(id).unwrap_or_default()
        } else {
            Vec::new()
        };
        (path, required)
    })
    .map_err(|error| error.to_string())
}

impl KnoxApp {
    pub(super) fn start_download(&mut self, id: String, title: String, cx: &mut Context<Self>) {
        self.start_download_with(id, title, DownloadPurpose::Mod, cx);
    }

    pub(super) fn install_loader(&mut self, kind: LoaderKind, cx: &mut Context<Self>) {
        let Some(spec) = crate::loaders::install_spec(kind) else {
            return;
        };
        if self.session.install.is_none() {
            return;
        }
        if self.detected_loaders.iter().any(|found| found.kind == kind) {
            self.message(format!("{} loader is already installed", loader_label(kind)), cx);
            return;
        }
        let title = format!("{} loader", loader_label(kind));
        self.start_download_with(
            spec.workshop_id.to_owned(),
            title,
            DownloadPurpose::Loader(kind),
            cx,
        );
    }

    pub(super) fn install_missing_profile_loader(&mut self, cx: &mut Context<Self>) {
        let Some(loader) = self.session.active_profile().map(|profile| profile.loader) else {
            return;
        };
        if loader == LoaderKind::Vanilla
            || self.detected_loaders.iter().any(|found| found.kind == loader)
        {
            return;
        }
        self.install_loader(loader, cx);
    }

    fn start_download_with(
        &mut self,
        id: String,
        title: String,
        purpose: DownloadPurpose,
        cx: &mut Context<Self>,
    ) {
        if !id.bytes().all(|value| value.is_ascii_digit()) {
            self.show_toast(ToastKind::Error, "Invalid Workshop item id", cx);
            return;
        }
        if crate::store::game_running() {
            self.warn("Close Project Zomboid before installing or updating mods", cx);
            return;
        }
        if self.download.as_ref().is_some_and(|download| {
            download.id == id && download.purpose == purpose && download.error.is_none()
        }) || self
            .download_queue
            .iter()
            .any(|(queued, _, queued_purpose)| queued == &id && *queued_purpose == purpose)
        {
            return;
        }
        self.browse_open = None;
        self.detail = None;
        if let Some(active) = self.download.as_ref()
            && active.error.is_none()
        {
            self.download_queue.push((id, title, purpose));
            self.message(format!("Queued behind {}", active.title), cx);
            return;
        }
        let steam_ready = self.steam_install_ready();
        let use_steam = steam_ready && crate::steam_bridge::running();
        let steamcmd_ready = steamcmd::detect(&self.session.settings).is_some();
        let loader = match purpose {
            DownloadPurpose::Mod => None,
            DownloadPurpose::Loader(kind) => Some(kind),
        };
        let direct_leaf = loader == Some(LoaderKind::Leaf) && !use_steam && !steamcmd_ready;
        if purpose == DownloadPurpose::Mod && steam_ready && !use_steam {
            self.warn("Steam is not running. Launch Steam to download Workshop mods.", cx);
            return;
        }
        if let Some(kind) = loader.filter(|kind| *kind != LoaderKind::Leaf)
            && !use_steam
            && !steamcmd_ready
        {
            self.warn(
                format!(
                    "Steam or SteamCMD is required to install the {} loader.",
                    loader_label(kind)
                ),
                cx,
            );
            return;
        }
        let settings = self.session.settings.clone();
        let install = self.session.install.clone();
        let mods_root = install.as_ref().map(|install| install.cache_dir.join("mods"));
        let steam_lib = install.as_ref().and_then(crate::steam_bridge::native_lib_dir);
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
            purpose,
            stage: None,
            done: 0,
            total: 0,
            speed: 0.0,
            last_done: 0,
            last_at: Instant::now(),
            cancel: cancel.clone(),
            paused: paused.clone(),
            paused_ui: false,
            pausable: !use_steam && !direct_leaf && !cfg!(windows),
            error: None,
        });
        self.downloads_open = true;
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
                        let progress = |done: u64, total: u64| {
                            if let Ok(mut state) = worker_progress.lock() {
                                *state = (done, total);
                            }
                        };
                        let label = |text: &str| {
                            if let Ok(mut state) = worker_stage.lock() {
                                *state = Some(text.to_owned());
                            }
                        };
                        if direct_leaf {
                            let install = install
                                .as_ref()
                                .ok_or_else(|| "No Project Zomboid install".to_owned())?;
                            label("Fetching the Leaf proxy");
                            crate::loader_install::install_leaf_proxy(
                                &install.game_dir,
                                progress,
                                &worker_cancel,
                            )
                            .map_err(|error| error.to_string())?;
                            return Ok(DownloadResult {
                                path: install.game_dir.join(".leaf/lib"),
                                required: Vec::new(),
                                notice: Some(
                                    "Leaf proxy downloaded from GitHub. The Workshop loader mod is missing because Steam and SteamCMD are unavailable."
                                        .to_owned(),
                                ),
                            });
                        }
                        let (path, required) = if use_steam {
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
                                Ok(path) => (
                                    path,
                                    if loader.is_some() {
                                        Vec::new()
                                    } else {
                                        workshop::required_items(&id).unwrap_or_default()
                                    },
                                ),
                                Err(error) if worker_cancel.load(Ordering::SeqCst) => {
                                    return Err(error);
                                }
                                Err(_) => {
                                    let command = steamcmd::detect(&settings)
                                        .ok_or_else(|| "SteamCMD is not available".to_owned())?;
                                    download_workshop(
                                        &command,
                                        &id,
                                        mods_root.as_deref(),
                                        &worker_progress,
                                        &worker_cancel,
                                        &worker_paused,
                                        loader.is_none(),
                                    )?
                                }
                            }
                        } else {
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
                            download_workshop(
                                &command,
                                &id,
                                mods_root.as_deref(),
                                &worker_progress,
                                &worker_cancel,
                                &worker_paused,
                                loader.is_none(),
                            )?
                        };
                        if let Some(kind) = loader {
                            let install = install
                                .as_ref()
                                .ok_or_else(|| "No Project Zomboid install".to_owned())?;
                            if kind != LoaderKind::Leaf {
                                label(&format!("Installing {} loader files", loader_label(kind)));
                                if let Ok(mut state) = worker_progress.lock() {
                                    *state = (0, 0);
                                }
                                crate::loaders::install_downloaded_files(install, kind, &path)
                                    .map_err(|error| {
                                        format!(
                                            "Could not install {} loader files: {error}",
                                            loader_label(kind)
                                        )
                                    })?;
                            }
                            if kind == LoaderKind::Leaf {
                                label("Fetching the Leaf proxy");
                                crate::loader_install::install_leaf_proxy(
                                    &install.game_dir,
                                    progress,
                                    &worker_cancel,
                                )
                                .map_err(|error| error.to_string())?;
                            }
                            if !crate::loaders::detect(install)
                                .iter()
                                .any(|found| found.kind == kind)
                            {
                                return Err(format!(
                                    "The {} loader files were downloaded but not detected.",
                                    loader_label(kind)
                                ));
                            }
                            let notice = (kind == LoaderKind::Leaf).then(|| {
                                "Leaf proxy fetched from GitHub; the Workshop loader mod was downloaded through Steam."
                                    .to_owned()
                            });
                            return Ok(DownloadResult { path, required, notice });
                        }
                        Ok(DownloadResult { path, required, notice: None })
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
            if !self.detected_loaders.iter().any(|found| found.kind == needed) {
                self.install_loader(needed, cx);
            }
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
            self.install_loader(needed, cx);
        }
        true
    }

    fn complete_download(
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
        let purpose =
            self.download.as_ref().map_or(DownloadPurpose::Mod, |download| download.purpose);
        let mut ids = Vec::new();
        let mut dependencies = Vec::new();
        let ok = match outcome {
            Ok(result) => {
                self.session.settings.steamcmd = steamcmd::detect(&self.session.settings);
                let _ = self.session.settings.save();
                match purpose {
                    DownloadPurpose::Mod => {
                        match self.session.reload() {
                            Ok(()) => {
                                ids = this_installed(self, &result.path, &id, cx);
                                self.refresh_session_caches();
                                dependencies = result.required;
                            }
                            Err(error) => self.fail("Refresh failed", &error, cx),
                        }
                        true
                    }
                    DownloadPurpose::Loader(kind) => {
                        self.session.refresh_loaders();
                        if self.session.target.is_some()
                            && let Err(error) = self.session.reload()
                        {
                            self.fail("Refresh failed", &error, cx);
                        }
                        self.refresh_detection();
                        if let Some(notice) = result.notice {
                            self.warn(notice, cx);
                        }
                        if self.detected_loaders.iter().any(|found| found.kind == kind) {
                            self.message(format!("{} loader installed", loader_label(kind)), cx);
                            true
                        } else {
                            self.show_toast(
                                ToastKind::Error,
                                format!(
                                    "{} loader files were downloaded but are still not detected.",
                                    loader_label(kind)
                                ),
                                cx,
                            );
                            false
                        }
                    }
                }
            }
            Err(error) => {
                if cancelled && error.to_ascii_lowercase().contains("cancelled") {
                    self.download = None;
                    self.message("Download cancelled", cx);
                    self.start_queued_download(cx);
                    return;
                }
                self.show_toast(ToastKind::Error, format!("Download failed: {error}"), cx);
                title = format!("{title}: {error}");
                false
            }
        };
        self.download = None;
        self.download_done.push((id.clone(), title, ok));
        if self.download_done.len() > 5 {
            self.download_done.remove(0);
        }
        if ok && purpose == DownloadPurpose::Mod && self.finish_installed(&ids, cx) {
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
                if installed
                    || self.download_queue.iter().any(|(queued, _, _)| queued == &dependency)
                {
                    continue;
                }
                self.download_queue.push((
                    dependency.clone(),
                    format!("Required item {dependency}"),
                    DownloadPurpose::Mod,
                ));
            }
        }
        self.start_queued_download(cx);
    }

    fn start_queued_download(&mut self, cx: &mut Context<Self>) {
        if self.download.as_ref().is_some_and(|download| download.error.is_none()) {
            return;
        }
        if let Some((next_id, next_title, next_purpose)) = self.download_queue.first().cloned() {
            self.download_queue.remove(0);
            self.start_download_with(next_id, next_title, next_purpose, cx);
        }
    }
}
