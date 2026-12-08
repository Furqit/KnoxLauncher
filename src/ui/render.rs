use super::*;

use gpui_kit::component::IndexPath;
use gpui_kit::component::searchable_list::SearchableVec;
use gpui_kit::component::select::{SelectEvent, SelectState};

impl KnoxApp {
    fn ensure_config_resolution_select(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.shell.screen != Screen::Config || self.config.config_resolution_select.is_some() {
            return;
        }
        let current = self.config_resolution_label();
        let labels: Vec<String> = crate::ui::config_screen::RESOLUTIONS
            .iter()
            .map(|(label, _)| (*label).to_owned())
            .collect();
        let initial =
            labels.iter().position(|label| label.as_str() == current.as_str()).map(IndexPath::new);
        let state = cx.new(|cx| SelectState::new(SearchableVec::new(labels), initial, window, cx));
        self.config.config_resolution_sub = Some(cx.subscribe_in(
            &state,
            window,
            |this, _state, event: &SelectEvent<SearchableVec<String>>, _, cx| {
                if let SelectEvent::Confirm(Some(selected)) = event
                    && let Some((_, value)) = crate::ui::config_screen::RESOLUTIONS
                        .iter()
                        .find(|(label, _)| *label == selected.as_str())
                {
                    this.apply_game_control(GameControl::Resolution, value, cx);
                }
            },
        ));
        self.config.config_resolution_select = Some(state);
    }

    fn current_detail(&self) -> Option<String> {
        self.mods
            .detail
            .clone()
            .filter(|id| self.shell.session.mods.iter().any(|item| &item.id == id))
    }

    fn sync_ui_state(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_session_derived();
        self.sync_browse_focus(cx);

        if self
            .browse
            .browse_open
            .as_ref()
            .is_some_and(|id| !self.browse.browse_items.iter().any(|item| &item.id == id))
        {
            self.browse.browse_open = None;
        }
        let detail_id = self.current_detail();
        let overlay_key = if self.shell.confirm.is_some() {
            Some("confirm".to_owned())
        } else if let Some(id) = &detail_id {
            Some(format!("detail:{id}"))
        } else if self.mods.blocked_dialog {
            Some("blocked".to_owned())
        } else if let Some(id) = &self.browse.browse_open {
            Some(format!("browse:{id}"))
        } else if self.shell.quickfix_open {
            Some("quickfix".to_owned())
        } else if self.profiles.profile_share.is_some() {
            Some("profile-share".to_owned())
        } else if self.profiles.profile_dialog.is_some() {
            Some("profile".to_owned())
        } else if self.config.config_edit.is_some() {
            Some("config".to_owned())
        } else {
            None
        };
        if overlay_key != self.shell.dialog_key {
            let was_open = self.shell.dialog_key.is_some();
            self.shell.dialog_key = overlay_key.clone();
            if overlay_key.is_some() {
                if !was_open && self.shell.return_focus.is_none() {
                    self.shell.return_focus = window.focused(cx);
                }
                if self.shell.dialog_focus.is_none() {
                    self.shell.dialog_focus = Some(cx.focus_handle());
                }
                if let Some(handle) = self.shell.dialog_focus.clone() {
                    window.focus(&handle, cx);
                }
            } else if let Some(handle) = self.shell.return_focus.take() {
                window.focus(&handle, cx);
            }
        }
        if self.mods.blocked_dialog && self.shell.session.report.can_launch() {
            self.mods.blocked_dialog = false;
        }
    }
}

impl Render for KnoxApp {
    #[allow(refining_impl_trait)]
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        if !self.profiles.profile_download_resumed {
            self.profiles.profile_download_resumed = true;
            if self.profiles.profile_download.is_some() {
                self.resume_profile_download(cx);
            }
        }
        self.sync_ui_state(window, cx);
        if !self.shell.discovery_started {
            self.shell.discovery_started = true;
            self.rediscover(
                |this, cx| {
                    this.shell.status = if this.shell.session.detection.install.is_none() {
                        "No install found".to_owned()
                    } else if this.shell.session.report.issues.is_empty() {
                        "Ready".to_owned()
                    } else {
                        let issues = this.shell.session.report.issues.len();
                        format!("{} attention", counted(issues, "issue needs", "issues need"))
                    };
                    if let Some(loader) = this.shell.session.active_profile().map(|profile| profile.loader)
                        && loader != LoaderKind::Vanilla
                        && !this.shell.session.loaders.iter().any(|found| found.kind == loader)
                    {
                        this.warn(
                            format!(
                                "This profile needs the {} loader. Install it from Loader files or the issue panel.",
                                loader_label(loader)
                            ),
                            cx,
                        );
                    }
                    this.start_mod_matching(cx);
                    cx.notify();
                },
                cx,
            );
        }
        if self.shell.screen == Screen::Setup {
            let mut root = div().relative().size_full().child(self.render_setup(window, cx));
            if let Some(toast) = self.render_toast_layer(cx) {
                root = root.child(toast);
            }
            return root.into_any_element();
        }
        if !self.shell.game_watch_started {
            self.shell.game_watch_started = true;
            cx.spawn(async move |this, cx| {
                let mut delay = 5;
                loop {
                    cx.background_executor().timer(Duration::from_secs(delay)).await;
                    let pid = cx
                        .background_executor()
                        .spawn(async move { crate::platform::game_pid() })
                        .await;
                    let running = pid.is_some();
                    if this
                        .update(cx, |this, cx| {
                            if this.shell.game_running != running || this.shell.game_pid != pid {
                                let stopped = this.shell.game_running && !running;
                                this.shell.game_running = running;
                                this.shell.game_pid = pid;
                                this.shell.session.game_running = running;
                                if stopped {
                                    this.check_loader_updates(false, false, cx);
                                }
                                cx.notify();
                            }
                        })
                        .is_err()
                    {
                        break;
                    }
                    delay = if running { 15 } else { 5 };
                }
            })
            .detach();
        }
        if !self.updates.update_started {
            self.updates.update_started = true;
            self.start_update_watch(cx);
        }
        if self.browse.browse_input.is_none() {
            let input = cx.new(|cx| {
                InputState::new(window, cx).placeholder(
                    "Search Steam Workshop by title, creator ID, tag, or Workshop ID...",
                )
            });
            self.browse.browse_sub =
                Some(cx.subscribe_in(&input, window, |this, state, event: &InputEvent, _, cx| {
                    let value = state.read(cx).value().to_string();
                    this.browse.browse_query = value;
                    if matches!(event, InputEvent::PressEnter { .. }) {
                        this.browse.browse_search_seq =
                            this.browse.browse_search_seq.wrapping_add(1);
                        this.browse.browse_page = 1;
                        this.fetch_browse(cx);
                    } else if matches!(event, InputEvent::Change) {
                        this.schedule_browse_search(cx);
                    }
                    cx.notify();
                }));
            self.browse.browse_input = Some(input);
        }
        if self.shell.screen == Screen::Config && self.config.config_input.is_none() {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder("Filter configs..."));
            self.config.config_sub =
                Some(cx.subscribe_in(&input, window, |this, state, _event: &InputEvent, _, cx| {
                    this.config.config_query = state.read(cx).value().to_string();
                    cx.notify();
                }));
            self.config.config_input = Some(input);
        }
        if self.shell.screen == Screen::Config {
            self.ensure_config_resolution_select(window, cx);
        }
        if self.mods.mod_input.is_none() {
            let input = cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("Filter installed mods by name, mod ID, author, or description...")
            });
            self.mods.mod_sub =
                Some(cx.subscribe_in(&input, window, |this, state, event: &InputEvent, _, cx| {
                    if matches!(event, InputEvent::Change | InputEvent::PressEnter { .. }) {
                        this.mods.mod_query = state.read(cx).value().trim().to_lowercase();
                        cx.notify();
                    }
                }));
            self.mods.mod_input = Some(input);
        }
        let content = match self.shell.screen {
            Screen::Setup => div(),
            Screen::Browse => self.render_browse(window, cx),
            Screen::Profiles => self.render_profiles(cx),
            Screen::Mods => self.render_mods(window, cx),
            Screen::Config => self.render_config(window, cx),
            Screen::Settings => self.render_settings(window, cx),
        };

        let update_banner = self.render_update_banner(cx);
        let mut root = div()
            .relative()
            .size_full()
            .flex()
            .bg(rgb(PAGE))
            .font_family("Commissioner")
            .text_size(px(13.))
            .text_color(rgb(TEXT))
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| this.dismiss_menus(cx)))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    this.escape(cx);
                    return;
                }
                if event.keystroke.key == "tab"
                    && this.modal_open()
                    && let Some(handle) = this.shell.dialog_focus.clone()
                {
                    if event.keystroke.modifiers.shift {
                        window.focus_prev(cx);
                    } else {
                        window.focus_next(cx);
                    }
                    if !handle.contains_focused(window, cx) {
                        window.focus(&handle, cx);
                    }
                    cx.stop_propagation();
                }
            }))
            .child(self.render_sidebar(window, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(self.render_topbar(window, cx))
                    .children(update_banner)
                    .child(
                        div()
                            .id("page")
                            .flex_1()
                            .min_h_0()
                            .overflow_scroll()
                            .when(self.shell.screen == Screen::Mods, |el| {
                                el.on_drop::<gpui_kit::ExternalPaths>(cx.listener(
                                    |this, paths: &gpui_kit::ExternalPaths, _, cx| {
                                        this.install_manual_paths(paths.paths().to_vec(), cx);
                                    },
                                ))
                            })
                            .child(div().w_full().flex().justify_center().child({
                                let page_max = px(PAGE_GRID_WIDTH);
                                let page = div()
                                    .w_full()
                                    .max_w(page_max)
                                    .px_6()
                                    .py_6()
                                    .flex()
                                    .flex_col()
                                    .child(content);
                                if ANIMATE {
                                    page.with_animation(
                                        format!("page-{}", self.shell.screen.label()),
                                        Animation::new(Duration::from_millis(180))
                                            .with_easing(ease_out_quint()),
                                        |el, delta| el.opacity(delta),
                                    )
                                    .into_any_element()
                                } else {
                                    page.into_any_element()
                                }
                            })),
                    )
                    .child(self.render_status(cx)),
            );
        if self.menu_open() {
            root = root.child(
                deferred(
                    div()
                        .id("menu-backdrop")
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.dismiss_menus(cx);
                                cx.stop_propagation();
                            }),
                        )
                        .on_click(|_, _, cx| cx.stop_propagation()),
                )
                .with_priority(0),
            );
        }
        let downloads_open = self.downloads.downloads_open;
        if let Some(popover) = self.overlay_surface(
            "menu-downloads",
            downloads_open,
            (6., 160),
            window,
            cx,
            |this, cx| this.render_downloads_popover(cx),
        ) {
            let bottom = if self.shell.toast.is_some() { 132. } else { 36. };
            root = root.child(
                deferred(
                    div().absolute().right(px(16.)).bottom(px(bottom)).w(px(380.)).child(popover),
                )
                .with_priority(1),
            );
        }
        let quickfix_open = self.shell.quickfix_open;
        if let Some(popover) = self.overlay_surface(
            "menu-quickfix",
            quickfix_open,
            (-6., 160),
            window,
            cx,
            |this, cx| this.render_quickfix(cx),
        ) {
            root = root.child(
                deferred(div().absolute().top(px(58.)).right(px(24.)).w(px(400.)).child(popover))
                    .with_priority(1),
            );
        }

        self.ensure_profile_input(window, cx);
        self.ensure_profile_share_input(window, cx);
        let detail_id = self.current_detail();
        if let Some(id) = detail_id.as_ref()
            && let Some(index) = self.shell.session.mods.iter().position(|item| &item.id == id)
        {
            let item = &self.shell.session.mods[index];
            root = root.child(self.render_detail(item, cx));
        }
        if self.mods.blocked_dialog {
            root = root.child(self.render_blocked_dialog(cx));
        }
        if self.config.config_edit.is_some() {
            root = root.child(self.render_config_edit(cx));
        }
        if self.profiles.profile_dialog.is_some() {
            root = root.child(self.render_profile_dialog(cx));
        }
        if self.profiles.profile_share.is_some() {
            root = root.child(self.render_profile_share(cx));
        }
        if let Some(id) = self.browse.browse_open.clone()
            && let Some(index) = self.browse.browse_items.iter().position(|item| item.id == id)
        {
            let item = &self.browse.browse_items[index];
            root = root.child(self.render_workshop_detail(item, cx));
        }
        if self.shell.confirm.is_some() {
            root = root.child(self.render_confirm(cx));
        }
        if let Some(toast) = self.render_toast_layer(cx) {
            root = root.child(toast);
        }
        root.into_any_element()
    }
}
