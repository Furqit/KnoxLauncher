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
    pub(in crate::ui) fn render_browse(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let field = search_field(self.browse_input.as_ref(), None);

        let filters_on = usize::from(self.browse_category.is_some())
            + usize::from(self.browse_build.is_some())
            + usize::from(self.browse_days.is_some())
            + usize::from(self.browse_bytecode.is_some())
            + usize::from(self.browse_compatible)
            + usize::from(self.browse_deps)
            + usize::from(self.browse_hide_installed);
        let total_pages =
            if self.browse_total > 0 { self.browse_total.div_ceil(BROWSE_PAGE as u64) } else { 0 };
        let page_text = if total_pages > 0 {
            format!("Page {} of {}", self.browse_page, total_pages)
        } else {
            format!("Page {}", self.browse_page)
        };
        let toolbar = div()
            .flex()
            .items_center()
            .gap_2()
            .child(field)
            .when(self.browse_query.trim().is_empty(), |el| {
                el.child(sort_button(
                    "browse-sort",
                    "browse-control:browse-sort:sort",
                    BROWSE_SORTS
                        .iter()
                        .find(|(sort, _)| *sort == self.browse_sort)
                        .map_or("Trending", |(_, label)| *label),
                    self.browse_sort_open,
                    cx.listener(|this, _, _, cx| {
                        if !this.menu_toggle_allowed() {
                            return;
                        }
                        this.browse_sort_open = !this.browse_sort_open;
                        this.browse_filters_open = false;
                        cx.notify();
                    }),
                ))
            })
            .child(self.filters_button(
                "browse-filters-toggle",
                self.browse_filters_open,
                filters_on,
                cx,
                |this, cx| {
                    if !this.menu_toggle_allowed() {
                        return;
                    }
                    let open = this.browse_filters_open;
                    if !open {
                        this.browse_pending = BrowseFilters::from_applied(this);
                    }
                    this.dismiss_menus(cx);
                    this.browse_filters_open = !open;
                    cx.notify();
                },
            ));

        let mut page = div().relative().w_full().flex().flex_col().gap_5().child(toolbar);
        if let Some(busy) = &self.busy {
            page = page.child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_4()
                    .py_3()
                    .rounded_sm()
                    .bg(rgb(CARD))
                    .border_1()
                    .border_color(rgb(BLUE_DIM))
                    .child(
                        div().size(px(6.)).rounded_full().bg(rgb(BLUE)).with_animation(
                            "busy-pulse",
                            Animation::new(Duration::from_millis(1100))
                                .repeat_synced()
                                .with_easing(pulsating_between(0.3, 1.0)),
                            |el, delta| el.opacity(delta),
                        ),
                    )
                    .child(sans(div(), 12.).text_color(rgb(TEXT)).child(busy.clone())),
            );
        } else if self.browse_loading {
            page = page.child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_4()
                    .py_3()
                    .rounded_sm()
                    .bg(rgb(CARD))
                    .border_1()
                    .border_color(rgb(RULE))
                    .child(
                        div().size(px(6.)).rounded_full().bg(rgb(BLUE)).with_animation(
                            "loading-pulse",
                            Animation::new(Duration::from_millis(900))
                                .repeat_synced()
                                .with_easing(pulsating_between(0.3, 1.0)),
                            |el, delta| el.opacity(delta),
                        ),
                    )
                    .child(
                        sans(div(), 12.)
                            .text_color(rgb(MUTED))
                            .child("Fetching Workshop results and resolving creator profiles..."),
                    ),
            );
            if self.browse_items.is_empty() {
                page = page.child(Self::browse_skeleton(window));
                return page;
            }
        }

        page = page.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(sans(div(), 11.).text_color(rgb(MUTED)).child(format!(
                    "{}, {} results",
                    BROWSE_SORTS
                        .iter()
                        .find(|(sort, _)| *sort == self.browse_sort)
                        .map_or("Trending", |(_, label)| *label),
                    if self.browse_total > 0 {
                        self.browse_total.to_string()
                    } else {
                        self.browse_items.len().to_string()
                    }
                )))
                .child(sans(div(), 11.).text_color(rgb(MUTED)).child(page_text.clone())),
        );

        let items: Vec<&workshop::WorkshopItem> =
            self.browse_items.iter().filter(|item| self.browse_keeps(item)).collect();

        if items.is_empty() {
            let filtered = self.browse_category.is_some()
                || self.browse_build.is_some()
                || self.browse_days.is_some()
                || self.browse_bytecode.is_some()
                || self.browse_compatible
                || self.browse_deps
                || self.browse_hide_installed;
            let mut empty =
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_6()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(rgb(RULE))
                    .child(sans(div(), 13.).text_color(rgb(TEXT)).child(if filtered {
                        "No mods match these filters."
                    } else {
                        "No results yet. Search for a mod."
                    }))
                    .child(sans(div(), 11.).text_color(rgb(MUTED)).child(
                        "Results are cached, so the last search opens instantly next time.",
                    ));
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
                let installed = self.browse_installed.contains(&item.id);
                let has_update = installed && self.browse_updates.contains(&item.id);
                let downloading = self
                    .download
                    .as_ref()
                    .filter(|download| download.id == item.id)
                    .map(|download| percent(download.done, download.total));
                let id = item.id.clone();
                let preview = if self.browse_previews.contains(&item.id) {
                    workshop::preview_path(&item.id)
                } else {
                    None
                };
                let mut cover = card_cover(preview, &item.title, 34., 0x78162488);
                let queued = self.download_queue.iter().any(|(queued, _)| queued == &item.id);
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
                    cover = cover.child(
                        div()
                            .absolute()
                            .top_2()
                            .right_2()
                            .px_2()
                            .py_1()
                            .rounded(px(4.))
                            .bg(rgb(bg))
                            .child(mono(div(), 9.).text_color(rgb(fg)).child(label)),
                    );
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
                                if item.subscriptions == 1 { "" } else { "s" }
                            ))),
                    );
                }

                let install_id = item.id.clone();
                let install_title = item.title.clone();
                let remove_id = item.id.clone();
                let remove_title = item.title.clone();
                let downloading_id = item.id.clone();
                grid = grid.child(
                    div()
                        .id(("browse-item".into(), id.clone()))
                        .tag({
                            let key = format!("browse-card:{id}");
                            move || key
                        })
                        .role(gpui_kit::Role::Button)
                        .aria_label(item.title.clone())
                        .interactive()
                        .on_click(cx.listener(move |this, _, _, cx| {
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
                                        .child(one_line(&item.title)),
                                )
                                .child(sans(div().truncate(), 10.).text_color(rgb(MUTED)).child(
                                    format!(
                                        "by {}",
                                        item.creator_name.as_deref().unwrap_or("Unknown creator")
                                    ),
                                )),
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
                format!("grid-browse-{}", self.grid_generation),
                180,
                6.,
                grid,
            ));
        }
        if self.browse_total > 0 || self.browse_page > 1 || !self.browse_items.is_empty() {
            page = page.child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(self.page_button("Previous", "browse-prev", self.browse_page > 1, cx))
                    .child(sans(div(), 11.).text_color(rgb(MUTED)).child(page_text.clone()))
                    .child(self.page_button(
                        "Next",
                        "browse-next",
                        (total_pages > 0 && u64::from(self.browse_page) < total_pages)
                            || (total_pages == 0 && self.browse_items.len() == BROWSE_PAGE),
                        cx,
                    )),
            );
        }
        if self.browse_filters_open {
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
        } else if self.browse_sort_open {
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
