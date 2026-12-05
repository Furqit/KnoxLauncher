use super::*;

impl Render for KnoxApp {
    #[allow(refining_impl_trait)]
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        if !self.discovery_started {
            self.discovery_started = true;
            self.rediscover(
                |this, cx| {
                    this.status = if this.session.install.is_none() {
                        "No install found".to_owned()
                    } else if this.session.report.issues.is_empty() {
                        "Ready".to_owned()
                    } else {
                        let blocks = this
                            .session
                            .report
                            .issues
                            .iter()
                            .filter(|issue| issue.severity == Severity::Block)
                            .count();
                        format!("{blocks} checks need attention")
                    };
                    cx.notify();
                },
                cx,
            );
        }
        if self.screen == Screen::Setup {
            let mut root = div().relative().size_full().child(self.render_setup(window, cx));
            if let Some(toast) = self.render_toast_layer(cx) {
                root = root.child(toast);
            }
            return root.into_any_element();
        }
        if !self.game_watch_started {
            self.game_watch_started = true;
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_secs(2)).await;
                    let pid = cx
                        .background_executor()
                        .spawn(async move { crate::platform::game_pid() })
                        .await;
                    let running = pid.is_some();
                    if this
                        .update(cx, |this, cx| {
                            if this.game_running != running || this.game_pid != pid {
                                this.game_running = running;
                                this.game_pid = pid;
                                cx.notify();
                            }
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            })
            .detach();
        }
        if !self.update_started {
            self.update_started = true;
            self.start_update_watch(cx);
        }
        if self.browse_input.is_none() {
            let input = cx.new(|cx| {
                InputState::new(window, cx).placeholder(
                    "Search Steam Workshop by title, creator ID, tag, or Workshop ID...",
                )
            });
            self.browse_sub =
                Some(cx.subscribe_in(&input, window, |this, state, event: &InputEvent, _, cx| {
                    let value = state.read(cx).value().to_string();
                    this.browse_query = value;
                    if matches!(event, InputEvent::PressEnter { .. }) {
                        this.browse_search_seq = this.browse_search_seq.wrapping_add(1);
                        this.browse_page = 1;
                        this.fetch_browse(cx);
                    } else if matches!(event, InputEvent::Change) {
                        this.schedule_browse_search(cx);
                    }
                    cx.notify();
                }));
            self.browse_input = Some(input);
        }
        if self.screen == Screen::Config && self.config_input.is_none() {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder("Filter configs..."));
            self.config_sub =
                Some(cx.subscribe_in(&input, window, |this, state, _event: &InputEvent, _, cx| {
                    this.config_query = state.read(cx).value().to_string();
                    cx.notify();
                }));
            self.config_input = Some(input);
        }
        if self.mod_input.is_none() {
            let input = cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("Filter installed mods by name, mod ID, author, or description...")
            });
            self.mod_sub =
                Some(cx.subscribe_in(&input, window, |_, _, event: &InputEvent, _, cx| {
                    if matches!(event, InputEvent::Change | InputEvent::PressEnter { .. }) {
                        cx.notify();
                    }
                }));
            self.mod_input = Some(input);
        }
        let content = match self.screen {
            Screen::Setup => div(),
            Screen::Browse => self.render_browse(window, cx),
            Screen::Profiles => self.render_profiles(cx),
            Screen::Mods => self.render_mods(window, cx),
            Screen::Config => self.render_config(window, cx),
            Screen::Settings => self.render_settings(window, cx),
        };

        let detail = self
            .detail
            .as_ref()
            .and_then(|id| self.session.mods.iter().find(|item| &item.id == id))
            .cloned();

        if self
            .browse_open
            .as_ref()
            .is_some_and(|id| !self.browse_items.iter().any(|item| &item.id == id))
        {
            self.browse_open = None;
        }
        let focus_key = if self.confirm.is_some() {
            Some("confirm")
        } else if detail.is_some() {
            Some("detail")
        } else if self.blocked_dialog {
            Some("blocked")
        } else if self.download.is_some() && self.download_open {
            Some("download")
        } else if self.browse_open.is_some() {
            Some("browse")
        } else if self.quickfix_open {
            Some("quickfix")
        } else if self.profile_share.is_some() {
            Some("profile-share")
        } else if self.profile_dialog.is_some() {
            Some("profile")
        } else if self.config_edit.is_some() {
            Some("config")
        } else {
            None
        };
        if focus_key != self.focus_key {
            let was_open = self.focus_key.is_some();
            self.focus_key = focus_key;
            if focus_key.is_some() && !was_open && self.return_focus.is_none() {
                self.return_focus = window.focused(cx);
            } else if focus_key.is_none()
                && was_open
                && let Some(handle) = self.return_focus.take()
            {
                window.focus(&handle, cx);
            }
        }
        let overlay_key = if self.confirm.is_some() {
            Some("confirm".to_owned())
        } else if let Some(item) = &detail {
            Some(format!("detail:{}", item.id))
        } else if self.blocked_dialog {
            Some("blocked".to_owned())
        } else if self.download.is_some() && self.download_open {
            Some("download".to_owned())
        } else if self.profile_share.is_some() {
            Some("profile-share".to_owned())
        } else if self.profile_dialog.is_some() {
            Some("profile".to_owned())
        } else if self.config_edit.is_some() {
            Some("config".to_owned())
        } else {
            self.browse_open.as_ref().map(|id| format!("browse:{id}"))
        };
        if overlay_key != self.dialog_key {
            self.dialog_key = overlay_key.clone();
            if overlay_key.is_some() {
                if self.dialog_focus.is_none() {
                    self.dialog_focus = Some(cx.focus_handle());
                }
                if let Some(handle) = self.dialog_focus.clone() {
                    window.focus(&handle, cx);
                }
            }
        }

        if self.blocked_dialog && self.session.report.can_launch() {
            self.blocked_dialog = false;
        }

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
                    && let Some(handle) = this.dialog_focus.clone()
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
                        div().id("page").flex_1().min_h_0().overflow_scroll().child(
                            div()
                                .w_full()
                                .flex()
                                .when(self.screen == Screen::Config, |el| el.justify_start())
                                .when(self.screen != Screen::Config, |el| el.justify_center())
                                .child({
                                    let page_max =
                                        if matches!(self.screen, Screen::Browse | Screen::Mods) {
                                            px(1680.)
                                        } else {
                                            px(1360.)
                                        };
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
                                            format!("page-{}", self.screen.label()),
                                            Animation::new(Duration::from_millis(180))
                                                .with_easing(ease_out_quint()),
                                            |el, delta| el.opacity(delta),
                                        )
                                        .into_any_element()
                                    } else {
                                        page.into_any_element()
                                    }
                                }),
                        ),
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
        let downloads_open = self.downloads_open;
        if let Some(popover) = self.overlay_surface(
            "menu-downloads",
            downloads_open,
            (6., 160),
            window,
            cx,
            |this, cx| this.render_downloads_popover(cx),
        ) {
            root = root.child(
                deferred(
                    div().absolute().right(px(16.)).bottom(px(36.)).w(px(380.)).child(popover),
                )
                .with_priority(1),
            );
        }
        let quickfix_open = self.quickfix_open;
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
        if let Some(item) = detail {
            root = root.child(surface_in("modal-detail", 200, 8., self.render_detail(&item, cx)));
        }
        let blocked_open = self.blocked_dialog;
        if let Some(dialog) = self.overlay_surface(
            "modal-blocked",
            blocked_open,
            (8., 160),
            window,
            cx,
            |this, cx| this.render_blocked_dialog(cx),
        ) {
            root = root.child(dialog);
        }
        if self.download.is_some() && self.download_open {
            root =
                root.child(surface_in("modal-download", 200, 8., self.render_download_dialog(cx)));
        }
        if self.config_edit.is_some() {
            root =
                root.child(surface_in("modal-config-edit", 200, 8., self.render_config_edit(cx)));
        }
        if self.profile_dialog.is_some() {
            root = root.child(surface_in("modal-profile", 200, 8., self.render_profile_dialog(cx)));
        }
        if self.profile_share.is_some() {
            root = root.child(surface_in(
                "modal-profile-share",
                200,
                8.,
                self.render_profile_share(cx),
            ));
        }
        if let Some(id) = self.browse_open.clone()
            && let Some(item) = self.browse_items.iter().find(|item| item.id == id).cloned()
        {
            root = root.child(surface_in(
                "modal-workshop",
                200,
                8.,
                self.render_workshop_detail(&item, cx),
            ));
        }
        if self.confirm.is_some() {
            root = root.child(surface_in("modal-confirm", 160, 8., self.render_confirm(cx)));
        }
        if let Some(toast) = self.render_toast_layer(cx) {
            root = root.child(toast);
        }
        root.into_any_element()
    }
}
