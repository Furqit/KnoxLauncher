use super::*;

const BROWSE_PAGE: usize = workshop::PAGE_SIZE;

const BROWSE_SORTS: [(workshop::Sort, &str); 3] = [
    (workshop::Sort::Trending, "Trending"),
    (workshop::Sort::Popular, "Top rated"),
    (workshop::Sort::Recent, "Recently updated"),
];
mod data;
mod filters;
mod skeleton;

impl KnoxApp {
    fn browse_pager(&self, top: bool, enabled: bool, cx: &mut Context<Self>) -> Div {
        let total_pages = if self.browse.browse_total > 0 {
            self.browse.browse_total.div_ceil(BROWSE_PAGE as u64)
        } else {
            0
        };
        let can_next = (total_pages > 0 && u64::from(self.browse.browse_page) < total_pages)
            || (total_pages == 0 && self.browse.browse_items.len() == BROWSE_PAGE);
        let page_text = if total_pages > 0 {
            format!("Page {} of {}", self.browse.browse_page, total_pages)
        } else {
            format!("Page {}", self.browse.browse_page)
        };
        let (previous, next) = if top {
            ("browse-prev-top", "browse-next-top")
        } else {
            ("browse-prev", "browse-next")
        };
        div()
            .flex()
            .items_center()
            .gap_3()
            .child(self.page_button(
                "Previous",
                previous,
                enabled && self.browse.browse_page > 1,
                cx,
            ))
            .child(sans(div(), 11.).text_color(rgb(MUTED)).child(page_text))
            .child(self.page_button("Next", next, enabled && can_next, cx))
    }

    pub(in crate::ui) fn sync_browse_focus(&mut self, cx: &mut Context<Self>) {
        let visible: Vec<String> = self
            .browse
            .browse_items
            .iter()
            .filter(|item| self.browse_keeps(item))
            .map(|item| item.id.clone())
            .collect();
        self.browse.browse_visible.clone_from(&visible);
        if self
            .browse
            .browse_focus
            .as_deref()
            .is_none_or(|id| !visible.iter().any(|entry| entry == id))
        {
            self.browse.browse_focus = visible.first().cloned();
        }
        for id in &visible {
            if !self.browse.browse_handles.contains_key(id) {
                self.browse.browse_handles.insert(id.clone(), cx.focus_handle());
            }
        }
    }

    pub(in crate::ui) fn render_browse(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let field = search_field(self.browse.browse_input.as_ref(), None);

        let filters_on = self.browse.browse_filters.active_count();
        let total_pages = if self.browse.browse_total > 0 {
            self.browse.browse_total.div_ceil(BROWSE_PAGE as u64)
        } else {
            0
        };
        let paging = self.browse.browse_total > 0
            || self.browse.browse_page > 1
            || !self.browse.browse_items.is_empty();
        let page_text = if total_pages > 0 {
            format!("Page {} of {}", self.browse.browse_page, total_pages)
        } else {
            format!("Page {}", self.browse.browse_page)
        };
        let toolbar = div()
            .flex()
            .items_center()
            .gap_2()
            .child(field)
            .child(sort_button(
                "browse-sort",
                "browse-control:browse-sort:sort",
                BROWSE_SORTS
                    .iter()
                    .find(|(sort, _)| *sort == self.browse.browse_sort)
                    .map_or("Top rated", |(_, label)| *label),
                self.browse.browse_sort_open,
                cx.listener(|this, _, _, cx| {
                    if !this.menu_toggle_allowed() {
                        return;
                    }
                    this.browse.browse_sort_open = !this.browse.browse_sort_open;
                    this.browse.browse_filters_open = false;
                    cx.notify();
                }),
            ))
            .child(self.filters_button(
                "browse-filters-toggle",
                self.browse.browse_filters_open,
                filters_on,
                cx,
                |this, cx| {
                    if !this.menu_toggle_allowed() {
                        return;
                    }
                    let open = this.browse.browse_filters_open;
                    this.dismiss_menus(cx);
                    if !open {
                        this.browse.browse_pending = Some(this.browse.browse_filters.clone());
                    }
                    this.browse.browse_filters_open = !open;
                    cx.notify();
                },
            ));

        let loading = self.browse.browse_loading;
        let mut page = div().relative().w_full().flex().flex_col().gap_5().child(toolbar);
        page = page.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .flex_wrap()
                .gap_3()
                .child(div().flex().items_center().gap_3().child(
                    sans(div(), 11.).text_color(rgb(MUTED)).child(format!(
                            "{}, {}",
                            BROWSE_SORTS
                                .iter()
                                .find(|(sort, _)| *sort == self.browse.browse_sort)
                                .map_or("Top rated", |(_, label)| *label),
                            counted(
                                if self.browse.browse_total > 0 {
                                    self.browse.browse_total as usize
                                } else {
                                    self.browse.browse_items.len()
                                },
                                "result",
                                "results"
                            )
                        )),
                ))
                .child(if paging {
                    self.browse_pager(true, !loading, cx).into_any_element()
                } else {
                    sans(div(), 11.)
                        .text_color(rgb(MUTED))
                        .child(page_text.clone())
                        .into_any_element()
                }),
        );
        if loading {
            page = page.child(Self::browse_skeleton(window));
            if paging {
                page = page.child(self.browse_pager(false, false, cx));
            }
            return page;
        }

        let items: Vec<&workshop::WorkshopItem> =
            self.browse.browse_items.iter().filter(|item| self.browse_keeps(item)).collect();

        if items.is_empty() {
            let filtered = self.browse.browse_filters.active_count() > 0;
            let mut empty = empty_state(
                if filtered {
                    "No mods match these filters."
                } else {
                    "No results yet. Search for a mod."
                },
                if filtered {
                    "Reset the filters or change the search."
                } else {
                    "Results are cached, so the last search opens instantly next time."
                },
            );
            if filtered {
                empty = empty.child(
                    sans(div(), 11.)
                        .id("browse-empty-reset")
                        .tag(|| "browse-empty-reset".to_string())
                        .interactive()
                        .text_color(rgb(ACCENT))
                        .hover(|el| el.opacity(0.8))
                        .on_click(cx.listener(|this, _, _, cx| this.reset_browse_filters(cx)))
                        .child("Reset filters"),
                );
            }
            page = page.child(empty);
        } else {
            let mut grid = div().grid().grid_cols(grid_columns(window)).gap_4();
            for &item in &items {
                let installed = self.workshop_installed(&item.id);
                let has_update = installed && self.browse.browse_updates.contains(&item.id);
                let downloading = self
                    .downloads
                    .download
                    .as_ref()
                    .filter(|download| download.id == item.id)
                    .map(|download| percent(download.done, download.total));
                let id = item.id.clone();
                let tabbable = self.browse.browse_focus.as_deref() == Some(item.id.as_str());
                let focus =
                    self.browse.browse_handles.get(&item.id).cloned().expect("browse card focus");
                let preview = self.browse.browse_previews.get(&item.id).cloned();
                let display_title = workshop::display_title(item);
                let display_creator = workshop::display_creator(item);
                let mut cover = card_cover(preview, &display_title, 34., 0x78162488);
                let queued =
                    self.downloads.download_queue.iter().any(|(queued, _, _)| queued == &item.id);
                let status = if let Some(pct) = downloading {
                    Some((format!("Downloading {pct:.0}%"), 0x420e16, 0xffdada))
                } else if queued {
                    Some(("Queued".to_owned(), 0x1a2430, 0x9cc4ff))
                } else if has_update {
                    Some(("Update available".to_owned(), BADGE_UPDATE_BG, BADGE_UPDATE_FG))
                } else if installed {
                    Some(("Installed".to_owned(), BADGE_INSTALLED_BG, BADGE_INSTALLED_FG))
                } else {
                    None
                };
                if let Some((label, bg, fg)) = status {
                    cover =
                        cover.child(div().absolute().top_2().right_2().child(badge(label, fg, bg)));
                }
                if item.subscriptions > 0 {
                    cover = cover.child(
                        div()
                            .absolute()
                            .bottom_2()
                            .right_2()
                            .px_2()
                            .py_1()
                            .rounded(px(4.))
                            .bg(rgba(0x060709e6))
                            .child(mono(div(), 9.).text_color(rgb(TEXT)).child(format!(
                                "{} subscriber{}",
                                compact(item.subscriptions),
                                plural(item.subscriptions)
                            ))),
                    );
                }

                let install_id = item.id.clone();
                let install_title = display_title.clone();
                let remove_id = item.id.clone();
                let remove_title = display_title.clone();
                let downloading_id = item.id.clone();
                grid = grid.child(
                    div()
                        .id(("browse-item".into(), id.clone()))
                        .tag({
                            let key = format!("browse-card:{id}");
                            move || key
                        })
                        .role(gpui_kit::Role::Button)
                        .aria_label(display_title.clone())
                        .aria_description(if installed { "Installed" } else { "Not installed" })
                        .track_focus(&focus)
                        .interactive()
                        .tab_stop(tabbable)
                        .on_key_down(cx.listener({
                            let key_id = item.id.clone();
                            move |this, event: &KeyDownEvent, window, cx| {
                                let key = event.keystroke.key.as_str();
                                if !matches!(key, "left" | "right" | "up" | "down") {
                                    return;
                                }
                                let Some(current) = this
                                    .browse
                                    .browse_visible
                                    .iter()
                                    .position(|entry| entry == &key_id)
                                else {
                                    return;
                                };
                                let len = this.browse.browse_visible.len();
                                let step = grid_columns(window) as usize;
                                let next = match key {
                                    "left" => current.checked_sub(1),
                                    "right" => (current + 1 < len).then_some(current + 1),
                                    "up" => current.checked_sub(step),
                                    "down" => (current + step < len).then_some(current + step),
                                    _ => None,
                                };
                                let Some(next) = next else {
                                    return;
                                };
                                let target = this.browse.browse_visible[next].clone();
                                this.browse.browse_focus = Some(target.clone());
                                if let Some(handle) = this.browse.browse_handles.get(&target) {
                                    window.focus(handle, cx);
                                }
                                cx.stop_propagation();
                                cx.notify();
                            }
                        }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.browse.browse_focus = Some(id.clone());
                            this.open_workshop_item(id.clone(), cx);
                        }))
                        .flex()
                        .flex_col()
                        .w_full()
                        .rounded(px(8.))
                        .overflow_hidden()
                        .bg(rgb(CARD))
                        .border_1()
                        .border_color(if installed { rgba(0x78162488) } else { rgb(RULE) })
                        .hover(|el| el.border_color(rgb(BLUE)))
                        .child(cover)
                        .child(
                            div()
                                .flex()
                                .flex_1()
                                .flex_col()
                                .gap_2()
                                .p_4()
                                .child(
                                    sans(div().line_clamp(2), 14.)
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(TEXT))
                                        .child(one_line(&display_title)),
                                )
                                .child(
                                    sans(div().truncate(), 10.)
                                        .text_color(rgb(MUTED))
                                        .child(format!("by {display_creator}")),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .px_4()
                                .py_2()
                                .border_t_1()
                                .border_color(rgb(RULE))
                                .child(
                                    mono(div(), 9.)
                                        .text_color(rgb(MUTED))
                                        .child(size_text(item.file_size)),
                                )
                                .child(match (downloading, installed, has_update) {
                                    (None, true, true) => sans(div(), 9.)
                                        .id(("browse-update".into(), remove_id.clone()))
                                        .tag({
                                            let key = format!("browse-update:{remove_id}");
                                            move || key
                                        })
                                        .role(gpui_kit::Role::Button)
                                        .aria_label("Update mod")
                                        .interactive()
                                        .px_3()
                                        .py_1()
                                        .rounded(px(4.))
                                        .border_1()
                                        .border_color(rgb(BLUE))
                                        .text_color(rgb(ACCENT))
                                        .hover(hover_surface)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.start_download(
                                                install_id.clone(),
                                                install_title.clone(),
                                                cx,
                                            );
                                        }))
                                        .child("Update")
                                        .into_any_element(),
                                    (Some(pct), _, _) => sans(div(), 9.)
                                        .px_2()
                                        .py_1()
                                        .rounded(px(4.))
                                        .bg(rgba(0x78162444))
                                        .text_color(rgb(ACCENT))
                                        .child(format!("Downloading {pct:.0}%"))
                                        .into_any_element(),
                                    (None, true, _) => sans(div(), 9.)
                                        .id(("browse-remove".into(), remove_id.clone()))
                                        .tag({
                                            let key = format!("browse-remove:{remove_id}");
                                            move || key
                                        })
                                        .role(gpui_kit::Role::Button)
                                        .aria_label("Uninstall mod")
                                        .interactive()
                                        .px_2()
                                        .py_1()
                                        .rounded(px(4.))
                                        .border_1()
                                        .border_color(rgb(RULE))
                                        .text_color(rgb(RUST))
                                        .hover(hover_surface)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.confirm_uninstall(
                                                remove_id.clone(),
                                                &remove_title,
                                                None,
                                                "Uninstalled",
                                                "Remove failed",
                                                false,
                                                cx,
                                            );
                                        }))
                                        .child("Uninstall")
                                        .into_any_element(),
                                    (None, false, _) => sans(div(), 9.)
                                        .id(("browse-install".into(), downloading_id.clone()))
                                        .tag({
                                            let key = format!("browse-install:{downloading_id}");
                                            move || key
                                        })
                                        .role(gpui_kit::Role::Button)
                                        .aria_label("Install mod")
                                        .interactive()
                                        .px_3()
                                        .py_1()
                                        .rounded(px(4.))
                                        .bg(rgb(BLUE))
                                        .text_color(rgb(INK))
                                        .hover(hover_dim)
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.start_download(
                                                install_id.clone(),
                                                install_title.clone(),
                                                cx,
                                            );
                                        }))
                                        .child("Install")
                                        .into_any_element(),
                                }),
                        ),
                );
            }
            page = page.child(surface_in(
                format!("grid-browse-{}", self.mods.grid_generation),
                180,
                6.,
                grid,
            ));
        }
        if paging {
            page = page.child(self.browse_pager(false, true, cx));
        }
        if self.browse.browse_filters_open {
            page = page.child(
                deferred(surface_in(
                    "menu-browse-filters",
                    170,
                    -6.,
                    div()
                        .absolute()
                        .top(px(48.))
                        .right(px(0.))
                        .w(px(360.))
                        .child(self.render_browse_filters(cx)),
                ))
                .with_priority(1),
            );
        } else if self.browse.browse_sort_open {
            page = page.child(
                deferred(surface_in(
                    "menu-browse-sort",
                    170,
                    -6.,
                    self.render_browse_sort_menu(cx),
                ))
                .with_priority(1),
            );
        }
        page
    }
}
