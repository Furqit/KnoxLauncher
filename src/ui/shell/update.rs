use super::super::*;

impl KnoxApp {
    pub(in crate::ui) fn start_update_watch(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(8)).await;
            let mut startup = true;
            loop {
                let force_loaders = !startup;
                startup = false;
                if this
                    .update(cx, |this, cx| {
                        this.check_update(false, cx);
                        this.check_loader_updates(force_loaders, false, cx);
                    })
                    .is_err()
                {
                    break;
                }
                cx.background_executor()
                    .timer(Duration::from_secs(crate::loader_update::CHECK_INTERVAL_SECS))
                    .await;
            }
        })
        .detach();
    }

    pub(in crate::ui) fn check_updates(&mut self, cx: &mut Context<Self>) {
        self.check_update(true, cx);
        self.check_loader_updates(true, true, cx);
    }

    fn check_update(&mut self, manual: bool, cx: &mut Context<Self>) {
        if matches!(self.updates.update, UpdateUi::Checking) {
            if manual {
                self.message("An update check is already running", cx);
            }
            return;
        }
        if matches!(
            self.updates.update,
            UpdateUi::Downloading { .. } | UpdateUi::Ready { .. } | UpdateUi::Restarting
        ) {
            if manual {
                if matches!(self.updates.update, UpdateUi::Ready { .. }) {
                    self.message("An update is ready; restart to install it", cx);
                } else {
                    self.message("An update is already in progress", cx);
                }
            }
            return;
        }
        let seq = self.updates.update_seq.wrapping_add(1);
        self.updates.update_seq = seq;
        self.updates.update = UpdateUi::Checking;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { update::check_latest(env!("CARGO_PKG_VERSION")) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.updates.update_seq != seq {
                    return;
                }
                this.updates.update_checked_at = crate::loader_update::now_secs();
                match result {
                    Ok(Some(found)) => {
                        let version = found.manifest.version.clone();
                        this.updates.update = UpdateUi::Downloading { version };
                        this.download_update(found, seq, cx);
                    }
                    Ok(None) => {
                        this.updates.update = UpdateUi::Idle;
                        if manual {
                            this.message("Knox Launcher is up to date", cx);
                        }
                        cx.notify();
                    }
                    Err(error) => {
                        eprintln!("update check failed: {error}");
                        this.updates.update = UpdateUi::Idle;
                        if manual {
                            this.warn(format!("Could not check for updates: {error}"), cx);
                        }
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    fn download_update(
        &mut self,
        found: update::AvailableUpdate,
        seq: u64,
        cx: &mut Context<Self>,
    ) {
        let ready = found.clone();
        cx.spawn(async move |this, cx| {
            let result =
                cx.background_executor().spawn(async move { update::download(&found) }).await;
            let _ = this.update(cx, |this, cx| {
                if this.updates.update_seq != seq {
                    if let Ok(path) = &result {
                        let _ = std::fs::remove_file(path);
                    }
                    return;
                }
                this.updates.update = match result {
                    Ok(path) => UpdateUi::Ready { path, update: ready },
                    Err(error) => UpdateUi::Failed { message: error.to_string() },
                };
                cx.notify();
            });
        })
        .detach();
    }

    fn install_update(&mut self, cx: &mut Context<Self>) {
        let result = match &self.updates.update {
            UpdateUi::Ready { path, update } => update::restart_and_install(path, update),
            _ => return,
        };
        match result {
            Ok(()) => {
                self.updates.update = UpdateUi::Restarting;
                cx.notify();
                cx.quit();
            }
            Err(error) => {
                self.updates.update = UpdateUi::Failed { message: error.to_string() };
                cx.notify();
            }
        }
    }

    pub(in crate::ui) fn update_status(&self) -> String {
        match &self.updates.update {
            UpdateUi::Idle => "Up to date".to_owned(),
            UpdateUi::Checking => "Checking...".to_owned(),
            UpdateUi::Downloading { version } => format!("Downloading v{version}"),
            UpdateUi::Ready { update, .. } => {
                format!("v{} ready; restart to install", update.manifest.version)
            }
            UpdateUi::Failed { message } => format!("Failed: {message}"),
            UpdateUi::Restarting => "Restarting...".to_owned(),
        }
    }

    pub(in crate::ui) fn update_last_checked(&self) -> String {
        checked_ago(self.updates.update_checked_at)
    }

    pub(in crate::ui) fn render_update_banner(&self, cx: &mut Context<Self>) -> Option<Div> {
        match &self.updates.update {
            UpdateUi::Downloading { version } => {
                let banner = div()
                    .h(px(42.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_4()
                    .bg(rgb(0x101a13))
                    .border_b_1()
                    .border_color(rgb(0x1e3a27))
                    .child(icon(div(), 15.).text_color(rgb(SAFE)).child("downloading"))
                    .child(
                        sans(div(), 12.)
                            .text_color(rgb(TEXT))
                            .child(format!("Downloading update v{version} in the background")),
                    )
                    .child(div().flex_1())
                    .child(
                        mono(div(), 11.)
                            .text_color(rgb(MUTED))
                            .child("You can keep using the launcher"),
                    )
                    .child(self.text_button("Dismiss", "update-dismiss", cx, |this, cx| {
                        this.updates.update_seq = this.updates.update_seq.wrapping_add(1);
                        this.updates.update = UpdateUi::Idle;
                        cx.notify();
                    }));
                Some(div().child(if ANIMATE {
                    banner
                        .with_animation(
                            format!("update-banner-{version}"),
                            Animation::new(Duration::from_millis(180))
                                .with_easing(ease_out_quint()),
                            |el, delta| el.opacity(delta),
                        )
                        .into_any_element()
                } else {
                    banner.into_any_element()
                }))
            }
            UpdateUi::Ready { update, .. } => Some(
                div()
                    .h(px(42.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_4()
                    .bg(rgb(0x101a13))
                    .border_b_1()
                    .border_color(rgb(0x1e3a27))
                    .child(icon(div(), 16.).text_color(rgb(SAFE)).child("system_update"))
                    .child(
                        sans(div(), 12.)
                            .text_color(rgb(TEXT))
                            .child(format!("Update v{} is ready", update.manifest.version)),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .id("update-restart")
                            .tag(|| "top:update-restart".to_string())
                            .role(gpui_kit::Role::Button)
                            .aria_label("Restart to update")
                            .interactive()
                            .flex()
                            .items_center()
                            .gap_1()
                            .px_4()
                            .py_1()
                            .rounded(px(4.))
                            .bg(rgb(BLUE))
                            .text_color(rgb(INK))
                            .hover(hover_dim)
                            .on_click(cx.listener(|this, _, _, cx| this.install_update(cx)))
                            .child(icon(div(), 15.).child("restart_alt"))
                            .child(sans(div(), 12.).child("Restart to update")),
                    ),
            ),
            UpdateUi::Failed { message } => Some(
                div()
                    .h(px(42.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_4()
                    .bg(rgb(0x1d1113))
                    .border_b_1()
                    .border_color(rgb(0x4a1d22))
                    .child(icon(div(), 16.).text_color(rgb(RUST)).child("error"))
                    .child(
                        sans(div().truncate(), 12.)
                            .text_color(rgb(RUST))
                            .child(format!("Update failed: {message}")),
                    )
                    .child(div().flex_1())
                    .child(self.text_button("Retry", "update-retry", cx, |this, cx| {
                        this.updates.update = UpdateUi::Idle;
                        this.check_update(true, cx);
                    }))
                    .child(self.text_button("Dismiss", "update-dismiss", cx, |this, cx| {
                        this.updates.update = UpdateUi::Idle;
                        cx.notify();
                    })),
            ),
            UpdateUi::Restarting => Some(
                div()
                    .h(px(42.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_4()
                    .bg(rgb(0x101a13))
                    .border_b_1()
                    .border_color(rgb(0x1e3a27))
                    .child(spinner("update-restart-spinner", 16., SAFE))
                    .child(
                        sans(div(), 12.)
                            .text_color(rgb(TEXT))
                            .child("Restarting to install the update"),
                    ),
            ),
            UpdateUi::Idle | UpdateUi::Checking => None,
        }
    }
}
