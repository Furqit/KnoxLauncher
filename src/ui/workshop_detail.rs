use super::*;

impl KnoxApp {
    pub(super) fn render_workshop_detail(
        &self,
        item: &workshop::WorkshopItem,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let installed = self.browse_installed.contains(&item.id);
        let has_update = installed && self.browse_updates.contains(&item.id);
        let display_title = workshop::display_title(item);
        let display_creator = workshop::display_creator(item);
        let loader = self
            .session
            .mods
            .iter()
            .find(|entry| entry.workshop_id.is_some_and(|id| id.to_string() == item.id))
            .map(|entry| entry.loader);
        let steam = workshop::steam_url(&item.id);
        let page = workshop::page_url(&item.id);
        let preview = if self.browse_previews.contains(&item.id) {
            workshop::display_thumbnail(&item.id)
        } else {
            None
        };
        let updated = if item.time_updated == 0 {
            "Unknown".to_owned()
        } else {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_secs());
            let days = now.saturating_sub(item.time_updated) / 86_400;
            if days == 0 {
                "today".to_owned()
            } else if days == 1 {
                "yesterday".to_owned()
            } else {
                format!("{days} days ago")
            }
        };
        let build = item
            .tags
            .iter()
            .filter(|tag| tag.starts_with("Build"))
            .cloned()
            .collect::<Vec<_>>()
            .join(" / ");
        let mut tags = div().flex().items_center().gap_2().flex_wrap();
        for tag in &item.tags {
            tags = tags.child(
                mono(div(), 9.)
                    .px_2()
                    .py_1()
                    .rounded_sm()
                    .bg(rgb(CARD_2))
                    .text_color(rgb(MUTED))
                    .child(tag.clone()),
            );
        }
        if installed {
            tags = tags.child(
                mono(div(), 9.)
                    .px_2()
                    .py_1()
                    .rounded_sm()
                    .bg(rgb(BADGE_INSTALLED_BG))
                    .text_color(rgb(BADGE_INSTALLED_FG))
                    .child("Installed"),
            );
        }

        let mut cover =
            div().relative().w_full().h(px(220.)).rounded(px(6.)).overflow_hidden().bg(rgb(CARD_2));
        if let Some(preview) = preview {
            cover = cover.child(
                img(preview).absolute().top_0().left_0().size_full().object_fit(ObjectFit::Cover),
            );
        } else {
            let initials: String = item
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
                    .child(condensed(div(), 58.).text_color(rgba(0x78162466)).child(initials)),
            );
        }

        let mut info = div().flex().flex_col().gap_1();
        for (label, value) in [
            ("Creator", display_creator.clone()),
            ("Updated", updated),
            ("Build", if build.is_empty() { "Any".to_owned() } else { build }),
            ("Size", size_text(item.file_size)),
            ("Subscribers", compact(item.subscriptions).to_string()),
            ("Workshop ID", item.id.clone()),
            (
                "Loader",
                loader.map_or_else(|| "Workshop".to_owned(), |kind| loader_label(kind).to_owned()),
            ),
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

        let close = close_button(
            "workshop-close",
            cx.listener(|this, _, _, cx| {
                this.browse_open = None;
                cx.notify();
            }),
        );

        let left = div()
            .id("workshop-detail-left")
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
            .child(cover)
            .child(
                sans(div().line_clamp(3), 20.)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(TEXT))
                    .child(display_title.clone()),
            )
            .child(tags)
            .child(info)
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
                            .child(match loader {
                                Some(loader) => loader_label(loader),
                                None => "Workshop",
                            }),
                    )
                    .when(item.subscriptions > 0, |el| {
                        el.child(
                            mono(div(), 9.)
                                .px_2()
                                .py_1()
                                .rounded(px(4.))
                                .bg(rgba(0x060709e6))
                                .text_color(rgb(MUTED))
                                .child(format!(
                                    "{} subscriber{}",
                                    compact(item.subscriptions),
                                    if item.subscriptions == 1 { "" } else { "s" }
                                )),
                        )
                    }),
            );

        let description = if item.description.trim().is_empty() {
            "No description provided on the Workshop page.".to_owned()
        } else {
            item.description.clone()
        };
        let loading = self.browse_detail_loading.as_deref() == Some(item.id.as_str());
        let body = if loading {
            div()
                .flex()
                .items_center()
                .gap_3()
                .py_6()
                .child(spinner(("workshop-detail-loading", 0usize), 16., ACCENT))
                .child(sans(div(), 12.).text_color(rgb(MUTED)).child("Loading description..."))
                .into_any_element()
        } else {
            workshop_body::view(&description, &self.browse_images).into_any_element()
        };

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
                            ),
                    )
                    .child(close),
            )
            .child(
                div()
                    .id("workshop-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px_6()
                    .py_5()
                    .child(body),
            );

        div()
            .id("workshop-backdrop")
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
                    this.browse_open = None;
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .child(
                div()
                    .id("workshop-detail")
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
                            .py_4()
                            .border_t_1()
                            .border_color(rgb(RULE))
                            .when_some(self.busy.clone(), |el, busy| {
                                el.child(sans(div(), 10.).text_color(rgb(ACCENT)).child(busy))
                            })
                            .when(installed, |el| {
                                el.child(
                                    sans(div(), 11.)
                                        .id("workshop-refresh")
                                        .tag(|| "workshop-refresh".to_string())
                                        .interactive()
                                        .px_3()
                                        .py_1()
                                        .rounded(px(4.))
                                        .border_1()
                                        .border_color(rgb(RULE))
                                        .text_color(rgb(MUTED))
                                        .hover(hover_surface)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            match this.session.reload() {
                                                Ok(()) => {
                                                    this.refresh_session_caches();
                                                    this.message("Mods refreshed", cx)
                                                }
                                                Err(error) => {
                                                    this.fail("Refresh failed", &error, cx)
                                                }
                                            }
                                        }))
                                        .child("Refresh mods"),
                                )
                            })
                            .child(
                                sans(div(), 11.)
                                    .id("workshop-page")
                                    .tag(|| "workshop-page".to_string())
                                    .interactive()
                                    .px_3()
                                    .py_1()
                                    .rounded(px(4.))
                                    .border_1()
                                    .border_color(rgb(RULE))
                                    .text_color(rgb(MUTED))
                                    .hover(hover_surface)
                                    .on_click(move |_, _, _| workshop::open_external(&page))
                                    .child("Workshop page"),
                            )
                            .when(!installed, |el| {
                                let install_id = item.id.clone();
                                let install_title = display_title.clone();
                                el.child(
                                    sans(div(), 11.)
                                        .id("workshop-install")
                                        .tag(|| "workshop-install".to_string())
                                        .interactive()
                                        .px_4()
                                        .py_1()
                                        .rounded(px(4.))
                                        .bg(rgb(BLUE))
                                        .text_color(rgb(INK))
                                        .hover(hover_dim)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.start_download(
                                                install_id.clone(),
                                                install_title.clone(),
                                                cx,
                                            );
                                        }))
                                        .child(if self.steam_install_ready() {
                                            "Install via Steam"
                                        } else {
                                            "Install with SteamCMD"
                                        }),
                                )
                            })
                            .when(has_update, |el| {
                                let update_id = item.id.clone();
                                let update_title = display_title.clone();
                                el.child(
                                    sans(div(), 11.)
                                        .id("workshop-update")
                                        .tag(|| "workshop-update".to_string())
                                        .interactive()
                                        .px_4()
                                        .py_1()
                                        .rounded(px(4.))
                                        .bg(rgb(BLUE))
                                        .text_color(rgb(INK))
                                        .hover(hover_dim)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.start_download(
                                                update_id.clone(),
                                                update_title.clone(),
                                                cx,
                                            );
                                        }))
                                        .child("Update"),
                                )
                            })
                            .when(installed, |el| {
                                let remove_id = item.id.clone();
                                let remove_title = display_title.clone();
                                el.child(
                                    sans(div(), 11.)
                                        .id("workshop-uninstall")
                                        .tag(|| "workshop-uninstall".to_string())
                                        .interactive()
                                        .px_4()
                                        .py_1()
                                        .rounded(px(4.))
                                        .border_1()
                                        .border_color(rgb(RUST))
                                        .text_color(rgb(RUST))
                                        .hover(hover_surface)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.confirm_uninstall(
                                                remove_id.clone(),
                                                &remove_title,
                                                None,
                                                "Mod removed",
                                                "Uninstall failed",
                                                false,
                                                cx,
                                            );
                                        }))
                                        .child("Uninstall"),
                                )
                            })
                            .child(
                                sans(div(), 11.)
                                    .id("workshop-steam")
                                    .tag(|| "workshop-steam".to_string())
                                    .interactive()
                                    .px_3()
                                    .py_1()
                                    .rounded(px(4.))
                                    .border_1()
                                    .border_color(rgb(RULE))
                                    .text_color(rgb(MUTED))
                                    .hover(hover_surface)
                                    .on_click(move |_, _, _| workshop::open_external(&steam))
                                    .child("Open in Steam"),
                            ),
                    ),
            )
    }
}
