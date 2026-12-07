use super::*;

impl KnoxApp {
    pub(in crate::ui) fn check_loader_updates(
        &mut self,
        force: bool,
        manual: bool,
        cx: &mut Context<Self>,
    ) {
        if self.updates.loader_updates_loading {
            if manual {
                self.message("Loader update check is already running", cx);
            }
            return;
        }
        if self.shell.session.game_running {
            if manual {
                self.warn("Close Project Zomboid before checking loader updates", cx);
            }
            return;
        }
        if !manual && !self.shell.session.profile.settings.keep_loaders_updated {
            return;
        }
        if self.shell.session.loaders.is_empty() {
            self.updates.loader_updates.clear();
            self.updates.loader_updates_checked_at = crate::loader_update::now_secs();
            if manual {
                self.message("No loaders are installed", cx);
            }
            return;
        }
        if !force
            && !manual
            && let Some(cache) = crate::loader_update::load_cache()
        {
            let age = crate::loader_update::now_secs().saturating_sub(cache.checked_at);
            if age < crate::loader_update::CHECK_INTERVAL_SECS {
                self.updates.loader_updates = cache.updates;
                self.updates.loader_updates_checked_at = cache.checked_at;
                self.apply_loader_updates(false, cx);
                cx.notify();
                return;
            }
        }
        let detected = self.shell.session.loaders.clone();
        let leaf_workshop = self.leaf_workshop_dir();
        self.updates.loader_update_seq = self.updates.loader_update_seq.wrapping_add(1);
        let seq = self.updates.loader_update_seq;
        self.updates.loader_updates_loading = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let check = cx
                .background_executor()
                .spawn(
                    async move { crate::loader_update::check(&detected, leaf_workshop.as_deref()) },
                )
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.updates.loader_update_seq != seq {
                    return;
                }
                this.updates.loader_updates_loading = false;
                this.updates.loader_updates = check.updates.clone();
                this.updates.loader_updates_checked_at = crate::loader_update::now_secs();
                let complete = check.complete
                    && check.updates.iter().all(|update| {
                        update.installed == "Not installed" || !update.latest.contains("Unknown")
                    });
                if complete {
                    crate::loader_update::save_cache(&crate::loader_update::LoaderUpdateCache {
                        checked_at: this.updates.loader_updates_checked_at,
                        updates: check.updates,
                    });
                }
                if manual {
                    let count = this
                        .updates
                        .loader_updates
                        .iter()
                        .filter(|update| update.available)
                        .count();
                    if count == 0 {
                        this.message("Loader files are up to date", cx);
                    } else {
                        this.message(
                            format!(
                                "{} available",
                                counted(count, "loader update", "loader updates")
                            ),
                            cx,
                        );
                    }
                }
                this.apply_loader_updates(manual, cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::ui) fn apply_loader_updates(&mut self, manual: bool, cx: &mut Context<Self>) {
        if (!self.shell.session.profile.settings.keep_loaders_updated && !manual)
            || self.shell.session.game_running
        {
            return;
        }
        let kinds: Vec<LoaderKind> =
            self.installed_loader_updates().map(|update| update.kind).collect();
        for kind in kinds {
            self.update_loader(kind, !manual, cx);
        }
    }

    fn installed_loader_updates(
        &self,
    ) -> impl Iterator<Item = &crate::loader_update::LoaderUpdate> {
        self.updates.loader_updates.iter().filter(|update| {
            update.available
                && self.shell.session.loaders.iter().any(|loader| loader.kind == update.kind)
        })
    }

    pub(in crate::ui) fn loader_update_count(&self) -> usize {
        self.installed_loader_updates().count()
    }

    pub(in crate::ui) fn loader_update_status(&self) -> String {
        if self.updates.loader_updates_loading {
            return "Checking loader versions...".to_owned();
        }
        if self.shell.session.loaders.is_empty() {
            return "No loaders installed".to_owned();
        }
        let available: Vec<LoaderKind> =
            self.installed_loader_updates().map(|update| update.kind).collect();
        if available.len() == 1 {
            return format!("{} update available", loader_label(available[0]));
        }
        if available.len() > 1 {
            return format!("{} loader updates available", available.len());
        }
        if self.updates.loader_updates.is_empty() {
            return "Not checked yet".to_owned();
        }
        if self
            .updates
            .loader_updates
            .iter()
            .any(|update| update.installed != "Not installed" && update.latest.contains("Unknown"))
        {
            return "Could not check some loaders".to_owned();
        }
        let ready: Vec<&str> =
            self.shell.session.loaders.iter().map(|loader| loader_label(loader.kind)).collect();
        if ready.is_empty() {
            "Up to date".to_owned()
        } else {
            format!("{} up to date", ready.join(", "))
        }
    }

    pub(in crate::ui) fn loader_file_status(&self, kind: LoaderKind, installed: bool) -> String {
        if !installed {
            return "Not found".to_owned();
        }
        let Some(update) = self.updates.loader_updates.iter().find(|update| update.kind == kind)
        else {
            return "Ready".to_owned();
        };
        if update.available { update.latest.clone() } else { update.installed.clone() }
    }

    pub(in crate::ui) fn loader_updates_last_checked(&self) -> String {
        checked_ago(self.updates.loader_updates_checked_at)
    }

    fn leaf_workshop_dir(&self) -> Option<PathBuf> {
        let install = self.shell.session.detection.install.as_ref()?;
        let steamapps = crate::install::steamapps_root(&install.game_dir)?;
        let dir = crate::steam::workshop_item(&steamapps, crate::loaders::LEAF_WORKSHOP_ID);
        dir.is_dir().then_some(dir)
    }
}
