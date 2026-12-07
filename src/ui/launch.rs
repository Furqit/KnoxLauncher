use super::*;

impl KnoxApp {
    pub(super) fn launch_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.shell.session.report.can_launch() {
            self.mods.blocked_dialog = true;
            cx.notify();
            return;
        }
        self.do_launch(window, cx);
    }

    pub(super) fn stop_game(&mut self, cx: &mut Context<Self>) {
        let pid =
            self.shell.launched_pid.or(self.shell.game_pid).or_else(crate::platform::game_pid);
        let Some(pid) = pid else {
            self.shell.game_running = false;
            self.shell.game_pid = None;
            self.shell.launched_pid = None;
            self.shell.session.game_running = false;
            self.message("Game is not running", cx);
            return;
        };
        match crate::platform::stop_game(pid) {
            Ok(()) => {
                self.shell.game_running = false;
                self.shell.game_pid = None;
                self.shell.launched_pid = None;
                self.shell.session.game_running = false;
                self.message("Game stopped", cx);
            }
            Err(error) => self.fail("Could not stop the game", &error, cx),
        }
    }

    pub(super) fn do_launch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(store) = self.shell.session.detection.install.as_ref().map(runtime_dir) else {
            self.message("No install found", cx);
            return;
        };
        match self.shell.session.start_launch(&store) {
            Ok(mut child) => {
                self.shell.game_running = true;
                self.shell.game_pid = Some(child.id());
                self.shell.launched_pid = Some(child.id());
                self.shell.session.game_running = true;
                self.message("Game launched", cx);
                if self.shell.session.profile.settings.minimize_on_launch {
                    window.minimize_window();
                }
                cx.spawn(async move |this, cx| {
                    let status = cx.background_executor().spawn(async move { child.wait() }).await;
                    let _ = this.update(cx, |this, cx| match status {
                        Ok(status) => {
                            this.shell.game_running = false;
                            this.shell.game_pid = None;
                            this.shell.launched_pid = None;
                            this.shell.session.game_running = false;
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
        let dir =
            self.shell.session.mods.iter().find(|item| item.id == id).map(|item| item.dir.clone());
        self.mods.detail_disk = Some((id.clone(), None));
        self.mods.detail = Some(id.clone());
        self.mods.mod_images.clear();
        let workshop_id = self
            .shell
            .session
            .mods
            .iter()
            .find(|item| item.id == id)
            .and_then(|item| self.mod_workshop_id(item));
        if let Some(workshop_id) = workshop_id {
            let urls = self
                .mods
                .mod_workshop_details
                .get(&workshop_id.to_string())
                .map(|detail| workshop_body::image_urls(&detail.description))
                .unwrap_or_default();
            for url in &urls {
                if let Some(path) = workshop::description_image_path(url)
                    && workshop::preview_ready(&path)
                {
                    self.mods.mod_images.insert(url.clone(), path);
                }
            }
            if !urls.is_empty() {
                let detail_id = id.clone();
                cx.spawn(async move |this, cx| {
                    for chunk in urls.chunks(8) {
                        let batch = chunk.to_vec();
                        let work = batch.clone();
                        cx.background_executor()
                            .spawn(async move { workshop::download_description_images(&work) })
                            .await;
                        let _ = this.update(cx, |this, cx| {
                            if this.mods.detail.as_deref() != Some(detail_id.as_str()) {
                                return;
                            }
                            for url in &batch {
                                if let Some(path) = workshop::description_image_path(url)
                                    && workshop::preview_ready(&path)
                                {
                                    this.mods.mod_images.insert(url.clone(), path);
                                }
                            }
                            cx.notify();
                        });
                    }
                })
                .detach();
            }
        }
        cx.notify();
        if let Some(dir) = dir {
            cx.spawn(async move |this, cx| {
                let size = cx.background_executor().spawn(async move { dir_size(&dir) }).await;
                let _ = this.update(cx, |this, cx| {
                    let current =
                        this.mods.detail_disk.as_ref().is_some_and(|(current, _)| current == &id);
                    if current {
                        this.mods.detail_disk = Some((id, Some(size)));
                        cx.notify();
                    }
                });
            })
            .detach();
        }
    }

    pub(super) fn render_detail(
        &self,
        item: &InstalledMod,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let enabled = is_enabled(self.shell.session.list.as_ref(), &item.id);
        let toggle_id = item.id.clone();
        let title = if item.name.is_empty() { item.id.clone() } else { item.name.clone() };
        let order = self
            .shell
            .session
            .list
            .as_ref()
            .and_then(|list| list.mods.iter().position(|id| id == &item.id));
        let workshop = self.mod_workshop_id(item);
        let author = workshop
            .and_then(|id| self.mods.mod_creators.get(&id.to_string()).cloned())
            .or_else(|| item.author.clone())
            .unwrap_or_else(|| "unknown".to_owned());
        let folder = item.dir.display().to_string();
        let open_folder = item.dir.clone();
        let workshop_link = workshop;
        let remove_dir = item.dir.clone();
        let remove_key = workshop_link.map_or_else(|| item.id.clone(), |id| id.to_string());
        let remove_name = if item.name.is_empty() { item.id.clone() } else { item.name.clone() };
        let preview = self.mods.mod_covers.get(&item.id).cloned();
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
        let disk = self
            .mods
            .detail_disk
            .as_ref()
            .filter(|(id, _)| id == &item.id)
            .and_then(|(_, size)| *size);

        let mut tags = div().flex().items_center().gap_2().child(badge(
            order.map_or_else(|| "#---".to_owned(), |index| format!("#{:03}", index + 1)),
            MUTED,
            CARD_2,
        ));
        tags = tags.child(badge(loader_label(item.loader), BADGE_LOADER_FG, BADGE_LOADER_BG));
        if !item.jars.is_empty() {
            tags = tags.child(badge("JAR", BADGE_JAR_FG, BADGE_JAR_BG));
        }
        if let Some(version) = &item.version {
            tags = tags.child(mono(div(), 9.).text_color(rgb(MUTED)).child(format!("v{version}")));
        }
        if self.shell.workshop_index.source_for(&item.id) == Some(crate::mods::MatchSource::Title) {
            tags = tags.child(badge("Matched by title", MUTED, CARD_2));
            let unlink_id = item.id.clone();
            tags = tags.child(
                sans(div(), 10.)
                    .id("detail-unlink-match")
                    .tag(|| "detail-unlink-match".to_string())
                    .role(gpui_kit::Role::Button)
                    .aria_label("Unlink Workshop match")
                    .interactive()
                    .text_color(rgb(ACCENT))
                    .hover(|el| el.text_color(rgb(TEXT)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.unlink_workshop_match(&unlink_id, cx);
                    }))
                    .child("Unlink"),
            );
        }

        let mut rows =
            div().w_full().rounded_sm().border_1().border_color(rgb(RULE)).overflow_hidden().child(
                dependency_row(
                    &format!("{} loader", loader_label(item.loader)),
                    if item.loader == self.shell.session.loader {
                        "Active".to_owned()
                    } else {
                        "Available".to_owned()
                    },
                    item.loader == self.shell.session.loader,
                ),
            );
        for requirement in
            item.requires.iter().filter(|id| !crate::loaders::is_loader_requirement(id))
        {
            let found =
                self.shell.session.mods.iter().find(|entry| &entry.id == requirement).or_else(
                    || {
                        self.shell.session.mods.iter().find(|entry| {
                            entry
                                .workshop_id
                                .is_some_and(|workshop| workshop.to_string() == *requirement)
                        })
                    },
                );
            let (label, status, ready) = found.map_or_else(
                || (requirement.clone(), "Missing".to_owned(), false),
                |mod_item| {
                    let ready = is_enabled(self.shell.session.list.as_ref(), &mod_item.id);
                    let status = if ready {
                        order_of(self.shell.session.list.as_ref(), &mod_item.id).map_or_else(
                            || "Enabled".to_owned(),
                            |index| format!("Loaded #{:03}", index + 1),
                        )
                    } else {
                        "Disabled".to_owned()
                    };
                    (format!("{} ({})", mod_item.name, mod_item.id), status, ready)
                },
            );
            let target = found.map(|mod_item| mod_item.id.clone());
            let row = dependency_row(&label, status, ready);
            rows = rows.child(if let Some(target) = target {
                div()
                    .id(("dependency".into(), target.clone()))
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
            ("Disk size", disk.map_or_else(|| "Calculating...".to_owned(), size_text)),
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
        if item.requires.iter().any(|id| !crate::loaders::is_loader_requirement(id))
            || !item.incompatible.is_empty()
        {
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
        let description_view = workshop
            .and_then(|id| self.mods.mod_workshop_details.get(&id.to_string()))
            .filter(|detail| !detail.description.trim().is_empty())
            .map_or_else(
                || {
                    div()
                        .child(sans(div(), 13.).text_color(rgb(MUTED)).child(description))
                        .into_any_element()
                },
                |detail| {
                    let blocks = workshop_body::blocks(&detail.description);
                    let entity = cx.entity();
                    workshop_body::view(
                        &blocks,
                        &self.mods.mod_images,
                        self.mods.workshop_link_hover.as_ref(),
                        &entity,
                    )
                    .into_any_element()
                },
            );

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
                                    .child("Description"),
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
                            this.mods.detail = None;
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
                    .child(description_view),
            );

        let focus = self.shell.dialog_focus.clone().expect("dialog focus");
        modal(
            "detail",
            960.,
            Some(680.),
            &focus,
            cx.listener(|this, _, _, cx| {
                this.mods.detail = None;
                cx.notify();
            }),
            move |dialog| {
                dialog.child(div().flex().flex_1().min_h_0().child(left).child(right)).child(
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
                                .id("detail-toggle")
                                .tag(|| "detail-toggle".to_string())
                                .role(gpui_kit::Role::Button)
                                .aria_label(if enabled { "Disable mod" } else { "Enable mod" })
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
                                        is_enabled(this.shell.session.list.as_ref(), &toggle_id);
                                    match this.shell.session.toggle(&toggle_id, !current) {
                                        Ok(()) => this.message("Updated the active profile", cx),
                                        Err(error) => this.fail("Toggle failed", &error, cx),
                                    }
                                }))
                                .child(if enabled { "Disable" } else { "Enable" }),
                        )
                        .child(
                            sans(div(), 11.)
                                .id("detail-uninstall")
                                .tag(|| "detail-uninstall".to_string())
                                .role(gpui_kit::Role::Button)
                                .aria_label("Uninstall mod")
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
                        .child(primary_button(
                            "detail-done",
                            "Done",
                            cx.listener(|this, _, _, cx| {
                                this.mods.detail = None;
                                cx.notify();
                            }),
                        )),
                )
            },
        )
    }
}
