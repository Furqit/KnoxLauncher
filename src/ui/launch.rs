use super::*;

impl KnoxApp {
    pub(super) fn launch_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.session.report.can_launch() {
            self.blocked_dialog = true;
            cx.notify();
            return;
        }
        self.do_launch(window, cx);
    }

    pub(super) fn stop_game(&mut self, cx: &mut Context<Self>) {
        let pid = self.game_pid.or_else(crate::platform::game_pid);
        let Some(pid) = pid else {
            self.game_running = false;
            self.message("Game is not running", cx);
            return;
        };
        match crate::platform::stop_game(pid) {
            Ok(()) => {
                self.game_running = false;
                self.game_pid = None;
                self.message("Game stopped", cx);
            }
            Err(error) => self.fail("Could not stop the game", &error, cx),
        }
    }

    pub(super) fn do_launch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(store) = self.session.install.as_ref().map(store_dir) else {
            self.message("No install found", cx);
            return;
        };
        match self.session.start_launch(&store) {
            Ok(mut child) => {
                self.game_running = true;
                self.game_pid = Some(child.id());
                self.message("Game launched", cx);
                if self.session.settings.minimize_on_launch {
                    window.minimize_window();
                }
                cx.spawn(async move |this, cx| {
                    let status = cx.background_executor().spawn(async move { child.wait() }).await;
                    let _ = this.update(cx, |this, cx| match status {
                        Ok(status) => {
                            this.message(format!("Launch exited with {}", exit_text(status)), cx);
                        }
                        Err(error) => this.fail("Launch wait failed", &error, cx),
                    });
                })
                .detach();
            }
            Err(error) => self.fail("Launch failed", &error, cx),
        }
    }

    pub(super) fn open_mod_detail(&mut self, id: String, cx: &mut Context<Self>) {
        let size = self
            .session
            .mods
            .iter()
            .find(|item| item.id == id)
            .map_or(0, |item| dir_size(&item.dir));
        self.detail_disk = Some((id.clone(), size));
        self.detail = Some(id);
        cx.notify();
    }

    pub(super) fn render_detail(
        &self,
        item: &InstalledMod,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let enabled = is_enabled(self.session.list.as_ref(), &item.id);
        let toggle_id = item.id.clone();
        let title = if item.name.is_empty() { item.id.clone() } else { item.name.clone() };
        let order = self
            .session
            .list
            .as_ref()
            .and_then(|list| list.mods.iter().position(|id| id == &item.id));
        let author = item.author.clone().unwrap_or_else(|| "unknown".to_owned());
        let folder = item.dir.display().to_string();
        let open_folder = item.dir.clone();
        let workshop_link = item.workshop_id;
        let remove_dir = item.dir.clone();
        let remove_key = workshop_link.map_or_else(|| item.id.clone(), |id| id.to_string());
        let remove_name = if item.name.is_empty() { item.id.clone() } else { item.name.clone() };
        let preview = item
            .workshop_id
            .and_then(|workshop| workshop::preview_path(&workshop.to_string()))
            .filter(|path| path.is_file())
            .or_else(|| poster_of(item));
        let cover = preview.map_or_else(
            || {
                div()
                    .w_full()
                    .h(px(220.))
                    .bg(rgb(CARD_2))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(div(), 28.).text_color(rgb(RULE)).child("image"))
                    .into_any_element()
            },
            |path| img(path).w_full().h(px(220.)).object_fit(ObjectFit::Cover).into_any_element(),
        );
        let disk =
            self.detail_disk.as_ref().filter(|(id, _)| id == &item.id).map_or(0, |(_, size)| *size);

        let mut tags = div().flex().items_center().gap_2().child(
            mono(div(), 9.)
                .px_2()
                .py_1()
                .rounded(px(4.))
                .bg(rgb(CARD_2))
                .text_color(rgb(MUTED))
                .child(
                    order.map_or_else(|| "#---".to_owned(), |index| format!("#{:03}", index + 1)),
                ),
        );
        tags = tags.child(
            mono(div(), 9.)
                .px_2()
                .py_1()
                .rounded(px(4.))
                .bg(rgb(BADGE_LOADER_BG))
                .text_color(rgb(BADGE_LOADER_FG))
                .child(loader_label(item.loader)),
        );
        if !item.jars.is_empty() {
            tags = tags.child(
                mono(div(), 9.)
                    .px_2()
                    .py_1()
                    .rounded(px(4.))
                    .bg(rgb(BADGE_JAR_BG))
                    .text_color(rgb(BADGE_JAR_FG))
                    .child("JAR"),
            );
        }
        if let Some(version) = &item.version {
            tags = tags.child(mono(div(), 9.).text_color(rgb(MUTED)).child(format!("v{version}")));
        }

        let mut rows =
            div().w_full().rounded_sm().border_1().border_color(rgb(RULE)).overflow_hidden().child(
                dependency_row(
                    &format!("{} loader", loader_label(item.loader)),
                    if item.loader == self.session.loader {
                        "Active".to_owned()
                    } else {
                        "Available".to_owned()
                    },
                    item.loader == self.session.loader,
                ),
            );
        for id in &item.requires {
            let (label, status, ready) =
                self.session.mods.iter().find(|mod_item| &mod_item.id == id).map_or_else(
                    || (id.clone(), "Missing".to_owned(), false),
                    |mod_item| {
                        let ready = is_enabled(self.session.list.as_ref(), &mod_item.id);
                        let status = if ready {
                            order_of(self.session.list.as_ref(), &mod_item.id).map_or_else(
                                || "Enabled".to_owned(),
                                |index| format!("Loaded #{:03}", index + 1),
                            )
                        } else {
                            "Disabled".to_owned()
                        };
                        (format!("{} ({id})", mod_item.name), status, ready)
                    },
                );
            let target = id.clone();
            let known = self.session.mods.iter().any(|entry| &entry.id == id);
            let row = dependency_row(&label, status, ready);
            rows = rows.child(if known {
                div()
                    .id(("dependency".into(), id.clone()))
                    .interactive()
                    .hover(hover_surface)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_mod_detail(target.clone(), cx);
                    }))
                    .child(row)
                    .into_any_element()
            } else {
                row.into_any_element()
            });
        }
        for id in &item.incompatible {
            rows = rows.child(dependency_row(
                &format!("Conflicts with {id}"),
                "Blocked".to_owned(),
                false,
            ));
        }

        let mut info = div().flex().flex_col().gap_1();
        for (label, value) in [
            ("Author", author.clone()),
            ("Mod ID", item.id.clone()),
            ("Disk size", size_text(disk)),
            (
                "Source",
                match workshop_link {
                    Some(id) => format!("Workshop #{id}"),
                    None => "Local folder".to_owned(),
                },
            ),
            ("Folder", folder.clone()),
        ] {
            info = info.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .py_1()
                    .border_b_1()
                    .border_color(rgba(0x1c1e23))
                    .child(mono(div(), 9.).text_color(rgb(MUTED)).child(label))
                    .child(sans(div().truncate(), 10.).text_color(rgb(TEXT)).child(value)),
            );
        }

        let mut links = div().flex().items_center().gap_2().child(
            sans(div(), 11.)
                .id("detail-open")
                .tag(|| "detail-open".to_string())
                .interactive()
                .flex()
                .items_center()
                .gap_1()
                .px_3()
                .py_1()
                .rounded(px(4.))
                .border_1()
                .border_color(rgb(RULE))
                .text_color(rgb(BLUE))
                .hover(hover_surface)
                .on_click(move |_, _, _| {
                    open_with_desktop(&open_folder);
                })
                .child(icon(div(), 14.).child("folder_open"))
                .child("Open folder"),
        );
        if workshop_link.is_some() {
            links = links.child(
                sans(div(), 11.)
                    .id("detail-workshop")
                    .tag(|| "detail-workshop".to_string())
                    .interactive()
                    .flex()
                    .items_center()
                    .gap_1()
                    .px_3()
                    .py_1()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(rgb(RULE))
                    .text_color(rgb(MUTED))
                    .hover(hover_surface_text)
                    .on_click(move |_, _, _| {
                        if let Some(id) = workshop_link {
                            crate::workshop::open_external(&workshop::page_url(&id.to_string()));
                        }
                    })
                    .child(icon(div(), 14.).child("open_in_new"))
                    .child("View on Workshop"),
            );
        }

        let mut deps = None;
        if item.requires.len() + item.incompatible.len() > 0 {
            deps = Some(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        sans(div(), 12.)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(TEXT))
                            .child("Dependencies"),
                    )
                    .child(rows),
            );
        }

        let description = item
            .description
            .clone()
            .filter(|text| !text.trim().is_empty())
            .unwrap_or_else(|| "No description provided.".to_owned());

        let left = div()
            .id("mod-detail-left")
            .w(px(340.))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap_4()
            .px_5()
            .py_5()
            .border_r_1()
            .border_color(rgb(RULE))
            .overflow_y_scroll()
            .child(div().w_full().h(px(220.)).rounded(px(6.)).overflow_hidden().child(cover))
            .child(
                sans(div().line_clamp(3), 20.)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(TEXT))
                    .child(title),
            )
            .child(tags)
            .child(info)
            .when_some(deps, |el, deps| el.child(deps))
            .child(links);

        let right = div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .pl_6()
                    .pr_4()
                    .py_4()
                    .border_b_1()
                    .border_color(rgb(RULE))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(icon(div(), 16.).text_color(rgb(MUTED)).child("notes"))
                            .child(
                                sans(div(), 13.)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(TEXT))
                                    .child("Descriptions"),
                            )
                            .child(
                                sans(div(), 10.)
                                    .px_2()
                                    .py_1()
                                    .rounded(px(4.))
                                    .bg(rgb(CARD_2))
                                    .text_color(rgb(if enabled { SAFE } else { MUTED }))
                                    .child(if enabled { "Enabled" } else { "Disabled" }),
                            ),
                    )
                    .child(close_button(
                        "detail-close",
                        cx.listener(|this, _, _, cx| {
                            this.detail = None;
                            cx.notify();
                        }),
                    )),
            )
            .child(
                div()
                    .id("detail-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px_6()
                    .py_5()
                    .child(sans(div(), 13.).text_color(rgb(MUTED)).child(description)),
            );

        div()
            .id("detail-backdrop")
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
                    this.detail = None;
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .child(
                div()
                    .id("mod-detail")
                    .track_focus(self.dialog_focus.as_ref().expect("dialog focus"))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .w(px(960.))
                    .max_w(gpui_kit::relative(0.92))
                    .h(px(680.))
                    .max_h(gpui_kit::relative(0.92))
                    .flex()
                    .flex_col()
                    .rounded(px(6.))
                    .overflow_hidden()
                    .bg(rgb(CARD))
                    .border_1()
                    .border_color(rgb(RULE))
                    .child(div().flex().flex_1().min_h_0().child(left).child(right))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap_2()
                            .px_6()
                            .py_3()
                            .bg(rgb(SIDEBAR))
                            .border_t_1()
                            .border_color(rgb(RULE))
                            .child(
                                sans(div(), 11.)
                                    .id("detail-uninstall")
                                    .tag(|| "detail-uninstall".to_string())
                                    .interactive()
                                    .px_4()
                                    .py_1()
                                    .rounded(px(4.))
                                    .border_1()
                                    .border_color(rgb(RUST))
                                    .text_color(rgb(RUST))
                                    .hover(hover_surface)
                                    .on_click(cx.listener({
                                        let remove_dir = remove_dir.clone();
                                        let remove_key = remove_key.clone();
                                        let remove_name = remove_name.clone();
                                        move |this, _, _, cx| {
                                            let local = if workshop_link.is_some() {
                                                None
                                            } else {
                                                Some(remove_dir.clone())
                                            };
                                            this.confirm_uninstall(
                                                remove_key.clone(),
                                                &remove_name,
                                                local,
                                                "Mod removed",
                                                "Uninstall failed",
                                                true,
                                                cx,
                                            );
                                        }
                                    }))
                                    .child("Uninstall"),
                            )
                            .child(
                                sans(div(), 11.)
                                    .id("detail-toggle")
                                    .tag(|| "detail-toggle".to_string())
                                    .interactive()
                                    .px_4()
                                    .py_1()
                                    .rounded(px(4.))
                                    .border_1()
                                    .border_color(rgb(RULE))
                                    .text_color(rgb(TEXT))
                                    .hover(|el| el.bg(rgb(CARD_2)))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        let current =
                                            is_enabled(this.session.list.as_ref(), &toggle_id);
                                        match this.session.toggle(&toggle_id, !current) {
                                            Ok(()) => this.message("Updated the active set", cx),
                                            Err(error) => this.fail("Toggle failed", &error, cx),
                                        }
                                    }))
                                    .child(if enabled { "Disable" } else { "Enable" }),
                            )
                            .child(
                                sans(div(), 11.)
                                    .id("detail-done")
                                    .tag(|| "detail-done".to_string())
                                    .interactive()
                                    .px_4()
                                    .py_1()
                                    .rounded(px(4.))
                                    .bg(rgb(BLUE))
                                    .text_color(rgb(INK))
                                    .hover(hover_dim)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.detail = None;
                                        cx.notify();
                                    }))
                                    .child("Done"),
                            ),
                    ),
            )
    }
}
