mod cards;
mod filters;

use super::*;

impl KnoxApp {
    pub(in crate::ui) fn refresh_mod_updates(&mut self, cx: &mut Context<Self>) {
        if self.mod_updates_checked {
            return;
        }
        self.mod_updates_checked = true;
        let ids: Vec<String> = self
            .session
            .mods
            .iter()
            .filter_map(|item| item.workshop_id.map(|id| id.to_string()))
            .collect();
        if ids.is_empty() {
            self.mod_updates.clear();
            self.mod_subscribers.clear();
            return;
        }
        self.mod_updates_seq = self.mod_updates_seq.wrapping_add(1);
        let seq = self.mod_updates_seq;
        cx.spawn(async move |this, cx| {
            let details =
                cx.background_executor().spawn(async move { workshop::details(&ids) }).await;
            let _ = this.update(cx, |this, cx| {
                if this.mod_updates_seq != seq {
                    return;
                }
                if let Ok(items) = details {
                    this.mod_updates.clear();
                    this.mod_subscribers.clear();
                    this.mod_tags.clear();
                    let times = workshop::installed_times();
                    for item in items {
                        if this.workshop_updated(&item, &times) {
                            this.mod_updates.insert(item.id.clone());
                        }
                        this.mod_subscribers.insert(item.id.clone(), item.subscriptions);
                        this.mod_tags.insert(item.id.clone(), item.tags.clone());
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(in crate::ui) fn refresh_mod_caches(&mut self) {
        self.mod_recent.clear();
        self.mod_covers.clear();
        for item in &self.session.mods {
            let stamp = std::fs::metadata(&item.dir)
                .and_then(|meta| meta.modified())
                .ok()
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |elapsed| elapsed.as_secs());
            self.mod_recent.insert(item.id.clone(), stamp);
            let cover = item
                .workshop_id
                .and_then(|workshop| workshop::preview_path(&workshop.to_string()))
                .filter(|path| path.is_file())
                .or_else(|| poster_of(item));
            if let Some(cover) = cover {
                self.mod_covers.insert(item.id.clone(), cover);
            }
        }
    }

    pub(in crate::ui) fn render_mods(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        if !self.mod_updates_checked {
            self.refresh_mod_updates(cx);
        }
        let status = self.mod_status;
        let source = self.source;
        let mod_type = self.mod_type;
        let query = self
            .mod_input
            .as_ref()
            .map(|input| input.read(cx).value().trim().to_lowercase())
            .unwrap_or_default();
        let show_disabled = self.mod_show_disabled;
        let jar_filter = self.mod_jar;
        let config_filter = self.mod_config;
        let config_ids: Vec<String> = self
            .config_mods
            .as_ref()
            .map(|settings| settings.options.iter().map(|option| option.mod_id.clone()).collect())
            .unwrap_or_default();
        let enabled_ids: std::collections::HashSet<&str> = self
            .session
            .list
            .as_ref()
            .map(|list| list.mods.iter().map(String::as_str).collect())
            .unwrap_or_default();
        let by_id: std::collections::HashMap<&str, &InstalledMod> =
            self.session.mods.iter().map(|item| (item.id.as_str(), item)).collect();
        let keeps = |item: &InstalledMod| {
            mod_type.keeps(item)
                && source.keeps(item)
                && status.keeps(enabled_ids.contains(item.id.as_str()))
                && (show_disabled || enabled_ids.contains(item.id.as_str()))
                && jar_filter.is_none_or(|want| !item.jars.is_empty() == want)
                && config_filter
                    .is_none_or(|want| config_ids.iter().any(|id| id == &item.id) == want)
                && (self.mod_categories.is_empty()
                    || item.workshop_id.is_some_and(|id| {
                        self.mod_tags.get(&id.to_string()).is_some_and(|tags| {
                            tags.iter().any(|tag| {
                                self.mod_categories
                                    .iter()
                                    .any(|category| tag.eq_ignore_ascii_case(category))
                            })
                        })
                    }))
                && (!self.mod_updates_only
                    || item
                        .workshop_id
                        .is_some_and(|id| self.mod_updates.contains(&id.to_string())))
                && (query.is_empty()
                    || item.name.to_lowercase().contains(&query)
                    || item.id.to_lowercase().contains(&query)
                    || item
                        .author
                        .as_ref()
                        .is_some_and(|author| author.to_lowercase().contains(&query))
                    || item
                        .description
                        .as_ref()
                        .is_some_and(|text| text.to_lowercase().contains(&query)))
        };

        let mut enabled_items: Vec<&InstalledMod> = self
            .session
            .list
            .as_ref()
            .map(|list| {
                list.mods
                    .iter()
                    .filter_map(|id| by_id.get(id.as_str()).copied())
                    .filter(|item| keeps(item))
                    .collect()
            })
            .unwrap_or_default();
        let mut disabled_items: Vec<&InstalledMod> = self
            .session
            .mods
            .iter()
            .filter(|item| !enabled_ids.contains(item.id.as_str()) && keeps(item))
            .collect();
        disabled_items.sort_by(|left, right| left.id.cmp(&right.id));

        match self.mod_sort {
            ModSort::Name => {
                enabled_items.sort_by_cached_key(|item| item.name.to_lowercase());
                disabled_items.sort_by_cached_key(|item| item.name.to_lowercase());
            }
            ModSort::Recent => {
                let stamp =
                    |item: &InstalledMod| self.mod_recent.get(&item.id).copied().unwrap_or(0);
                enabled_items.sort_by_key(|item| std::cmp::Reverse(stamp(item)));
                disabled_items.sort_by_key(|item| std::cmp::Reverse(stamp(item)));
            }
            ModSort::LoadOrder | ModSort::EnabledFirst => {}
        }

        self.mod_visible = enabled_items
            .iter()
            .map(|item| item.id.clone())
            .chain(disabled_items.iter().map(|item| item.id.clone()))
            .collect();
        let active_filters = ModFilters::from_applied(self).active_count();

        let mut page = div().w_full().flex().flex_col().gap_5();

        let search = search_field(self.mod_input.as_ref(), Some(280.));

        let filters_button = self.filters_button(
            "filters-toggle",
            self.filters_open,
            active_filters,
            cx,
            |this, cx| {
                if !this.menu_toggle_allowed() {
                    return;
                }
                let open = this.filters_open;
                if !open {
                    this.mod_pending = ModFilters::from_applied(this);
                }
                this.dismiss_menus(cx);
                this.filters_open = !open;
                cx.notify();
            },
        );

        page = page.child(if self.mod_selected.is_empty() {
            div()
                .relative()
                .flex()
                .items_center()
                .gap_2()
                .child(search)
                .child(sort_button(
                    "mods-sort-button",
                    "mods-sort-button",
                    self.mod_sort.label(),
                    self.mod_sort_menu,
                    cx.listener(|this, _, _, cx| {
                        if !this.menu_toggle_allowed() {
                            return;
                        }
                        this.mod_sort_menu = !this.mod_sort_menu;
                        this.filters_open = false;
                        cx.notify();
                    }),
                ))
                .child(filters_button)
        } else {
            self.render_mod_selection_bar(cx)
        });

        if self.scanning {
            page =
                page.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_4()
                        .px_4()
                        .py_3()
                        .rounded(px(6.))
                        .bg(rgb(CARD))
                        .border_1()
                        .border_color(rgb(RULE))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(spinner("mods:scan-spinner", 16., ACCENT))
                                .child(sans(div(), 12.).text_color(rgb(TEXT)).child(
                                    "Scanning installed mods & checking loader metadata...",
                                )),
                        )
                        .child(
                            div()
                                .w(px(160.))
                                .h(px(6.))
                                .rounded_full()
                                .bg(rgb(HOVER))
                                .overflow_hidden()
                                .child(
                                    div()
                                        .w(gpui_kit::relative(0.75))
                                        .h_full()
                                        .rounded_full()
                                        .bg(rgb(BLUE)),
                                ),
                        ),
                );
            return page;
        }

        if enabled_items.is_empty() && disabled_items.is_empty() {
            page = page.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_6()
                    .rounded(px(8.))
                    .border_1()
                    .border_color(rgb(RULE))
                    .child(sans(div(), 13.).text_color(rgb(MUTED)).child(
                        if self.session.install.is_none() {
                            "No Project Zomboid install found."
                        } else {
                            "No mods match these filters."
                        },
                    ))
                    .child(
                        sans(div(), 11.)
                            .id("mods-empty-reset")
                            .tag(|| "mods-empty-reset".to_string())
                            .interactive()
                            .text_color(rgb(ACCENT))
                            .hover(hover_text)
                            .on_click(cx.listener(|this, _, window, cx| {
                                if let Some(input) = this.mod_input.as_ref() {
                                    input.update(cx, |state, cx| {
                                        state.set_value("", window, cx);
                                    });
                                }
                                this.mod_pending = ModFilters::default();
                                this.apply_mod_filters(cx);
                            }))
                            .child("Reset filters"),
                    ),
            );
        } else {
            let mut grid = div().grid().grid_cols(grid_columns(window)).gap_4();
            let mut index = 0usize;
            for item in &enabled_items {
                let order = self
                    .session
                    .list
                    .as_ref()
                    .and_then(|list| list.mods.iter().position(|id| id == &item.id));
                index += 1;
                grid = grid.child(self.render_mod_card_new(item, true, order, index, cx));
            }
            for item in &disabled_items {
                index += 1;
                grid = grid.child(self.render_mod_card_new(item, false, None, index, cx));
            }
            page = page
                .child(surface_in(format!("grid-mods-{}", self.grid_generation), 180, 6., grid))
                .relative();
        }
        let mut page = page;
        if self.mod_sort_menu {
            let mut options = menu_surface("mod-sort-menu", 200.).top(px(48.)).right(px(0.));
            for candidate in ModSort::ALL {
                let active = self.mod_sort == candidate;
                options = options.child(sort_option(
                    "mods-sort-option",
                    candidate.label(),
                    active,
                    cx.listener(move |this, _, _, cx| {
                        this.mod_sort = candidate;
                        if candidate == ModSort::Recent {
                            this.refresh_mod_caches();
                        }
                        this.mod_sort_menu = false;
                        cx.notify();
                    }),
                ));
            }
            page = page
                .child(deferred(surface_in("menu-mod-sort", 170, -6., options)).with_priority(1));
        }
        if self.filters_open {
            page = page.child(
                deferred(surface_in(
                    "menu-mod-filters",
                    170,
                    -6.,
                    div()
                        .absolute()
                        .top(px(48.))
                        .right(px(0.))
                        .w(px(360.))
                        .child(self.render_filters(cx)),
                ))
                .with_priority(1),
            );
        }
        page
    }

    fn render_mod_selection_bar(&self, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .items_center()
            .justify_between()
            .flex_wrap()
            .gap_3()
            .child(
                sans(div(), 12.)
                    .text_color(rgb(TEXT))
                    .child(format!("{} selected", self.mod_selected.len())),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_wrap()
                    .gap_2()
                    .child(self.bulk_button(
                        "mods-select-all",
                        "check_box",
                        "Select all",
                        false,
                        cx,
                        |this, cx| this.select_all_mods(cx),
                    ))
                    .child(self.bulk_button(
                        "mods-unselect-all",
                        "check_box_outline_blank",
                        "Unselect all",
                        false,
                        cx,
                        |this, cx| this.clear_mod_selection(cx),
                    ))
                    .child(self.bulk_button(
                        "mods-bulk-enable",
                        "check",
                        "Enable",
                        false,
                        cx,
                        |this, cx| this.enable_selected_mods(cx),
                    ))
                    .child(self.bulk_button(
                        "mods-bulk-disable",
                        "close",
                        "Disable",
                        false,
                        cx,
                        |this, cx| this.disable_selected_mods(cx),
                    ))
                    .child(self.bulk_button(
                        "mods-bulk-uninstall",
                        "delete",
                        "Uninstall",
                        true,
                        cx,
                        |this, cx| this.confirm_uninstall_selected(cx),
                    )),
            )
    }

    fn bulk_button(
        &self,
        id: &'static str,
        glyph: &'static str,
        label: &'static str,
        danger: bool,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let key = format!("bulk:{id}");
        div()
            .id((id.into(), label.to_owned()))
            .tag(move || key.clone())
            .role(gpui_kit::Role::Button)
            .aria_label(label)
            .interactive()
            .flex()
            .items_center()
            .gap_1()
            .px_2()
            .py_1()
            .rounded(px(4.))
            .border_1()
            .border_color(rgb(RULE))
            .bg(rgb(CARD))
            .text_color(rgb(if danger { RUST } else { MUTED }))
            .when(danger, |el| el.hover(|el| el.bg(rgb(RUST_DIM)).text_color(rgb(0xffdad7))))
            .when(!danger, |el| el.hover(hover_surface_text))
            .on_click(cx.listener(move |this, _, _, cx| action(this, cx)))
            .child(icon(div(), 14.).child(glyph))
            .child(sans(div(), 11.).child(label))
    }

    fn select_all_mods(&mut self, cx: &mut Context<Self>) {
        self.mod_selected = self.mod_visible.iter().cloned().collect();
        cx.notify();
    }

    pub(in crate::ui) fn clear_mod_selection(&mut self, cx: &mut Context<Self>) {
        self.mod_selected.clear();
        cx.notify();
    }

    fn toggle_mod_selected(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.mod_selected.insert(id.to_owned()) {
            self.mod_selected.remove(id);
        }
        cx.notify();
    }

    fn enable_selected_mods(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<String> = self.mod_selected.iter().cloned().collect();
        match self.session.enable_compatible(&ids) {
            Ok(count) => {
                self.message(format!("Enabled {count} mod(s)"), cx);
                self.clear_mod_selection(cx);
                self.refresh_mod_caches();
                cx.notify();
            }
            Err(error) => self.fail("Could not enable selected mods", &error, cx),
        }
    }

    fn disable_selected_mods(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<String> = self.mod_selected.iter().cloned().collect();
        match self.session.disable_mods(&ids) {
            Ok(count) => {
                self.message(format!("Disabled {count} mod(s)"), cx);
                self.clear_mod_selection(cx);
                self.refresh_mod_caches();
                cx.notify();
            }
            Err(error) => self.fail("Could not disable selected mods", &error, cx),
        }
    }
}
