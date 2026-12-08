use super::*;

impl KnoxApp {
    pub(in crate::ui) fn filters_button(
        &self,
        id: &'static str,
        open: bool,
        count: usize,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let tag = id.to_owned();
        let mut button = div()
            .id(id)
            .tag(move || tag.clone())
            .role(gpui_kit::Role::Button)
            .aria_label("Filters")
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .interactive()
            .flex()
            .items_center()
            .h(px(38.))
            .gap_2()
            .flex_shrink_0()
            .px_3()
            .py_2()
            .rounded(px(4.))
            .border_1()
            .border_color(rgb(if open { BLUE } else { RULE }))
            .bg(rgb(CARD))
            .text_color(rgb(if count > 0 { TEXT } else { MUTED }))
            .hover(hover_surface)
            .on_click(cx.listener(move |this, _, _, cx| action(this, cx)))
            .child(icon(div(), 16.).child("tune"))
            .child(sans(div(), 11.).child("Filters"));
        if count > 0 {
            button = button.child(
                mono(div(), 10.)
                    .px_1()
                    .rounded(px(3.))
                    .bg(rgb(BLUE))
                    .text_color(rgb(INK))
                    .child(count.to_string()),
            );
        }
        button
    }

    pub(in crate::ui) fn text_button(
        &self,
        label: &'static str,
        id: &'static str,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let tag = format!("text:{id}:{label}");
        cancel_button(id, label, tag, cx.listener(move |this, _, _, cx| action(this, cx)))
    }

    pub(in crate::ui) fn filter_footer(
        &self,
        reset_id: &'static str,
        apply_id: &'static str,
        cx: &mut Context<Self>,
        reset: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        apply: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> Div {
        let tag = reset_id.to_owned();
        div()
            .flex()
            .items_center()
            .justify_between()
            .px_4()
            .py_2()
            .border_t_1()
            .border_color(rgb(RULE))
            .child(
                sans(div(), 10.)
                    .id(reset_id)
                    .tag(move || tag.clone())
                    .role(gpui_kit::Role::Button)
                    .aria_label("Reset filters")
                    .interactive()
                    .text_color(rgb(ACCENT))
                    .hover(hover_text)
                    .on_click(cx.listener(move |this, _, window, cx| reset(this, window, cx)))
                    .child("Reset filters"),
            )
            .child(primary_button(
                apply_id,
                "Apply",
                cx.listener(move |this, _, _, cx| apply(this, cx)),
            ))
    }

    pub(in crate::ui) fn render_status(&self, cx: &mut Context<Self>) -> Div {
        let color = if self.shell.session.detection.install.is_none() {
            MUTED
        } else if self.shell.session.report.can_launch() {
            SAFE
        } else {
            ORANGE
        };
        let enabled = self.mods.enabled_count;
        let installed = self.shell.session.mods.len();
        let left = if self.mods.scanning {
            format!("{} \u{00b7} Scanning mods...", loader_label(self.shell.session.loader))
        } else if self.shell.screen == Screen::Browse && self.downloads.download.is_some() {
            "Workshop connected".to_owned()
        } else if self.shell.screen == Screen::Profiles {
            format!(
                "{} saved",
                counted(self.shell.session.profile.profiles.len(), "profile", "profiles")
            )
        } else {
            let editing = self.shell.session.target.as_ref().map(|_| "Editing: New game default");
            match editing {
                Some(editing) => format!(
                    "{editing} \u{00b7} {} \u{00b7} {} / {} enabled",
                    loader_label(self.shell.session.loader),
                    enabled,
                    installed
                ),
                None => format!(
                    "{} \u{00b7} {} / {} enabled",
                    loader_label(self.shell.session.loader),
                    enabled,
                    installed
                ),
            }
        };
        let right = if self.mods.scanning {
            "Reading mod.info files...".to_owned()
        } else if self.browse.browse_loading && self.shell.screen == Screen::Browse {
            "Loading Workshop items...".to_owned()
        } else if let Some(download) = self.downloads.download.as_ref() {
            format!(
                "{} 1 item ({:.0}%)",
                if download.paused_ui { "Paused" } else { "Downloading" },
                percent(download.done, download.total)
            )
        } else if self.downloads.steamcmd_installing {
            self.downloads.steamcmd_stage.clone()
        } else if !self.downloads.download_queue.is_empty() {
            format!("{} queued", self.downloads.download_queue.len())
        } else if !self.downloads.download_done.is_empty() {
            "Downloads".to_owned()
        } else {
            self.shell.status.clone()
        };
        div()
            .h(px(28.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .px_4()
            .border_t_1()
            .border_color(rgb(RULE))
            .bg(rgb(SIDEBAR))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .min_w_0()
                    .flex_shrink_1()
                    .child(div().size(px(8.)).flex_shrink_0().rounded_full().bg(rgb(color)))
                    .child(mono(div().truncate(), 11.).text_color(rgb(MUTED)).child(left)),
            )
            .child(div().flex_1().min_w_0().flex().justify_end().child(
                if self.downloads.download.is_some()
                    || self.downloads.steamcmd_installing
                    || !self.downloads.download_queue.is_empty()
                    || !self.downloads.download_done.is_empty()
                {
                    div()
                        .id("downloads-trigger")
                        .tag(|| "top:downloads".to_string())
                        .role(gpui_kit::Role::Button)
                        .aria_label("Downloads")
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .interactive()
                        .flex()
                        .items_center()
                        .gap_1()
                        .min_w_0()
                        .text_color(rgb(ACCENT))
                        .hover(|el| el.opacity(0.8))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if !this.menu_toggle_allowed() {
                                return;
                            }
                            let open = this.downloads.downloads_open;
                            this.dismiss_menus(cx);
                            this.downloads.downloads_open = !open;
                            cx.notify();
                        }))
                        .child(icon(div(), 13.).flex_shrink_0().child("downloading"))
                        .child(mono(div().truncate(), 11.).child(right))
                        .into_any_element()
                } else {
                    mono(div().truncate(), 11.)
                        .text_color(rgb(MUTED))
                        .child(right)
                        .into_any_element()
                },
            ))
    }

    pub(in crate::ui) fn render_toast(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let toast = self.shell.toast.as_ref()?;
        let (glyph, color) = match toast.kind {
            ToastKind::Info => ("info", ACCENT),
            ToastKind::Warning => ("warning", ORANGE),
            ToastKind::Error => ("error", RUST),
        };
        Some(
            div()
                .id("toast")
                .role(match toast.kind {
                    ToastKind::Info => gpui_kit::Role::Status,
                    ToastKind::Warning | ToastKind::Error => gpui_kit::Role::Alert,
                })
                .flex()
                .items_start()
                .gap_3()
                .w_full()
                .p_4()
                .rounded(px(6.))
                .bg(rgb(CARD))
                .border_1()
                .border_color(rgb(RULE))
                .child(icon(div(), 18.).text_color(rgb(color)).child(glyph))
                .child(
                    sans(div().flex_1().min_w_0(), 12.)
                        .text_color(rgb(TEXT))
                        .child(toast.message.clone()),
                )
                .child(close_button(
                    "toast-close",
                    cx.listener(|this, _, _, cx| {
                        this.shell.toast = None;
                        cx.notify();
                    }),
                ))
                .into_any_element(),
        )
    }

    pub(in crate::ui) fn render_toast_layer(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        let toast = self.render_toast(cx)?;
        Some(
            deferred(div().absolute().right(px(16.)).bottom(px(36.)).w(px(380.)).child(toast))
                .with_priority(300)
                .into_any_element(),
        )
    }
}

impl Default for KnoxApp {
    fn default() -> Self {
        Self::new()
    }
}

impl KnoxApp {
    pub(in crate::ui) fn overlay_surface<E>(
        &mut self,
        id: &'static str,
        present: bool,
        motion: (f32, u64),
        window: &mut Window,
        cx: &mut Context<Self>,
        build: impl FnOnce(&mut Self, &mut Context<Self>) -> E,
    ) -> Option<gpui_kit::AnyElement>
    where
        E: IntoElement + Styled + 'static,
    {
        if !ANIMATE {
            return present.then(|| build(self, cx).into_any_element());
        }
        let (from_y, duration_ms) = motion;
        let sample = Presence::new(id, present)
            .transition(
                Transition::new(Duration::from_millis(duration_ms))
                    .ease(cubic_bezier(0.16, 1.0, 0.3, 1.0)),
            )
            .sample(window, cx);
        if !sample.should_render() {
            return None;
        }
        Some(
            build(self, cx)
                .opacity(sample.progress)
                .mt(px(from_y * (1.0 - sample.progress)))
                .into_any_element(),
        )
    }

    pub(in crate::ui) fn menu_toggle_allowed(&self) -> bool {
        self.shell.menu_guard.is_none_or(|at| at.elapsed() > Duration::from_millis(180))
    }

    pub(in crate::ui) fn menu_open(&self) -> bool {
        if self.mods.blocked_dialog
            || self.shell.confirm.is_some()
            || self.mods.detail.is_some()
            || self.config.config_edit.is_some()
            || self.profiles.profile_dialog.is_some()
            || self.browse.browse_open.is_some()
            || self.profiles.profile_share.is_some()
        {
            return false;
        }
        self.profiles.profile_menu
            || self.profiles.profile_actions.is_some()
            || self.mods.mod_row_menu.is_some()
            || self.browse.browse_sort_open
            || self.browse.browse_filters_open
            || self.mods.mod_sort_menu
            || self.mods.filters_open
            || self.mods.install_menu
            || self.downloads.downloads_open
            || self.shell.quickfix_open
    }

    pub(in crate::ui) fn uninstall_workshop(
        &mut self,
        id: &str,
        local: Option<PathBuf>,
    ) -> Result<(), String> {
        if local.is_none() && !crate::model::is_workshop_id(id) {
            return Err("invalid Workshop item id".to_owned());
        }
        if self.shell.session.game_running {
            return Err("close Project Zomboid before uninstalling mods".to_owned());
        }
        let mod_id = self
            .mod_for_workshop(id)
            .map(|item| item.id.clone())
            .or_else(|| self.shell.session.installed_id_for(id))
            .unwrap_or_else(|| id.to_owned());
        if self.shell.session.other_profile_uses(&mod_id) {
            self.shell.session.forget_mod(&mod_id).map_err(|error| error.to_string())?;
            self.refresh_session_caches();
            return Ok(());
        }
        let mut reload = if local.is_none() && self.steam_install_ready() {
            let lib_dir = self
                .shell
                .session
                .detection
                .install
                .as_ref()
                .and_then(crate::steam_bridge::native_lib_dir);
            let cancel = std::sync::atomic::AtomicBool::new(false);
            crate::steam_bridge::uninstall(id, lib_dir.as_deref(), &cancel)?;
            if let Some(library) = self.shell.session.workshop_library() {
                let path = crate::steam::workshop_item(&library.join("steamapps"), id);
                let _ = std::fs::remove_dir_all(path);
            }
            self.shell.session.forget_mod_everywhere(&mod_id).map_err(|error| error.to_string())?;
            true
        } else if let Some(dir) = local {
            std::fs::remove_dir_all(dir).map_err(|error| error.to_string())?;
            self.shell.session.forget_mod_everywhere(&mod_id).map_err(|error| error.to_string())?;
            true
        } else {
            self.shell.session.remove_workshop_item(id).map_err(|error| error.to_string())?;
            false
        };
        if let Some(install) = self.shell.session.detection.install.clone()
            && crate::installer::remove_cache_copies(&install, &mod_id)
                .map_err(|error| error.to_string())?
                > 0
        {
            reload = true;
        }
        if reload {
            self.shell.session.reload().map_err(|error| error.to_string())?;
        }
        self.refresh_session_caches();
        Ok(())
    }

    pub(in crate::ui) fn steam_install_ready(&self) -> bool {
        matches!(
            self.shell.session.detection.install.as_ref().map(|install| &install.source),
            Some(InstallSource::Steam { .. })
        ) && crate::steam_bridge::available()
    }

    pub(in crate::ui) fn dismiss_menus(&mut self, cx: &mut Context<Self>) {
        let changed = self.profiles.profile_menu
            || self.profiles.profile_actions.is_some()
            || self.mods.mod_row_menu.is_some()
            || self.browse.browse_sort_open
            || self.browse.browse_filters_open
            || self.downloads.downloads_open
            || self.shell.quickfix_open
            || self.mods.filters_open
            || self.mods.mod_sort_menu
            || self.mods.install_menu;
        self.profiles.profile_menu = false;
        self.profiles.profile_actions = None;
        self.mods.mod_row_menu = None;
        self.browse.browse_sort_open = false;
        self.browse.browse_filters_open = false;
        self.downloads.downloads_open = false;
        self.shell.quickfix_open = false;
        self.mods.filters_open = false;
        self.mods.mod_sort_menu = false;
        self.mods.install_menu = false;
        self.mods.mod_pending = None;
        self.browse.browse_pending = None;
        if changed {
            self.shell.menu_guard = Some(Instant::now());
            cx.notify();
        }
    }

    pub(in crate::ui) fn modal_open(&self) -> bool {
        self.mods.detail.is_some()
            || self.browse.browse_open.is_some()
            || self.mods.blocked_dialog
            || self.shell.confirm.is_some()
            || self.profiles.profile_dialog.is_some()
            || self.profiles.profile_share.is_some()
            || self.config.config_edit.is_some()
    }

    pub(in crate::ui) fn rediscover(
        &mut self,
        done: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.mods.scanning {
            return;
        }
        self.mods.scanning = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let session = cx.background_executor().spawn(async move { Session::discover() }).await;
            let _ = this.update(cx, |this, cx| {
                this.shell.session = session;
                this.refresh_session_caches();
                this.mods.mod_updates_checked = false;
                this.mods.mod_updates_failed = false;
                this.mods.grid_generation += 1;
                this.mods.scanning = false;
                done(this, cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::ui) fn escape(&mut self, cx: &mut Context<Self>) {
        if self.shell.confirm.is_some() {
            self.shell.confirm = None;
            cx.notify();
            return;
        }
        if self.profiles.profile_share.is_some() {
            self.profiles.profile_share = None;
            self.profiles.profile_share_input = None;
            cx.notify();
            return;
        }
        if self.config.config_edit.is_some() {
            self.config.config_edit = None;
            self.config.config_value_input = None;
            cx.notify();
            return;
        }
        if self.profiles.profile_menu
            || self.profiles.profile_actions.is_some()
            || self.mods.mod_row_menu.is_some()
            || self.browse.browse_sort_open
            || self.browse.browse_filters_open
            || self.downloads.downloads_open
            || self.shell.quickfix_open
            || self.mods.filters_open
            || self.mods.mod_sort_menu
            || self.mods.install_menu
        {
            self.dismiss_menus(cx);
            return;
        }
        if self.profiles.profile_dialog.is_some() {
            self.profiles.profile_dialog = None;
            self.profiles.profile_rename = None;
            self.profiles.profile_input = None;
            cx.notify();
            return;
        }
        if self.mods.blocked_dialog {
            self.mods.blocked_dialog = false;
            cx.notify();
            return;
        }
        if self.mods.detail.is_some() {
            self.mods.detail = None;
            cx.notify();
            return;
        }
        if self.browse.browse_open.is_some() {
            self.browse.browse_open = None;
            cx.notify();
            return;
        }
        if !self.mods.mod_selected.is_empty() {
            self.clear_mod_selection(cx);
        }
    }
}
