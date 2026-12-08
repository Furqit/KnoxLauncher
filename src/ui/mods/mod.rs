mod cards;
mod filters;

use super::*;

impl KnoxApp {
    pub(in crate::ui) fn mod_workshop_id(&self, item: &InstalledMod) -> Option<u64> {
        self.shell.workshop_index.workshop_for(&item.id)
    }

    pub(in crate::ui) fn mod_for_workshop(&self, workshop_id: &str) -> Option<&InstalledMod> {
        self.shell
            .session
            .mods
            .iter()
            .find(|item| self.shell.workshop_index.matches(item, workshop_id))
    }

    pub(in crate::ui) fn workshop_installed(&self, workshop_id: &str) -> bool {
        self.shell.workshop_index.contains(workshop_id)
    }

    pub(in crate::ui) fn unlink_workshop_match(&mut self, mod_id: &str, cx: &mut Context<Self>) {
        if self.mods.mod_matched.remove(mod_id).is_none() {
            return;
        }
        workshop::save_mod_matches(&self.mods.mod_matched);
        self.mods.mod_updates_checked = false;
        self.mods.mod_updates_failed = false;
        self.refresh_mod_caches();
        self.refresh_mod_updates(cx);
        self.message("Workshop match removed", cx);
        cx.notify();
    }

    pub(in crate::ui) fn start_mod_matching(&mut self, cx: &mut Context<Self>) {
        if self.mods.mod_matches_checked {
            return;
        }
        self.mods.mod_matches_checked = true;
        if !self.mods.mod_matches_loaded {
            self.mods.mod_matched = workshop::load_mod_matches();
            self.mods.mod_matches_loaded = true;
            self.refresh_mod_caches();
        }
        let pending: Vec<(String, String)> = self
            .shell
            .session
            .mods
            .iter()
            .filter(|item| self.mod_workshop_id(item).is_none())
            .filter_map(|item| {
                let name = item.name.trim();
                (!name.is_empty()).then(|| (item.id.clone(), name.to_owned()))
            })
            .take(10)
            .collect();
        if pending.is_empty() {
            return;
        }
        cx.spawn(async move |this, cx| {
            let matches = cx
                .background_executor()
                .spawn(async move {
                    let mut found = Vec::new();
                    for (id, name) in pending {
                        let Ok((items, _)) =
                            workshop::browse(&name, workshop::Sort::Popular, 1, &[], None)
                        else {
                            continue;
                        };
                        let target = normalize_mod_title(&name);
                        if let Some(item) = items
                            .into_iter()
                            .find(|item| normalize_mod_title(&item.title) == target)
                            && let Ok(workshop_id) = item.id.parse::<u64>()
                        {
                            found.push((id, workshop_id));
                        }
                    }
                    found
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if matches.is_empty() {
                    return;
                }
                for (id, workshop_id) in matches {
                    this.mods.mod_matched.insert(id, workshop_id);
                }
                workshop::save_mod_matches(&this.mods.mod_matched);
                this.mods.mod_updates_checked = false;
                this.mods.mod_updates_failed = false;
                this.refresh_mod_caches();
                this.refresh_mod_updates(cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::ui) fn refresh_mod_updates(&mut self, cx: &mut Context<Self>) {
        if self.mods.mod_updates_checked || self.mods.mod_updates_failed {
            return;
        }
        self.mods.mod_updates_checked = true;
        let ids: Vec<String> = self
            .shell
            .session
            .mods
            .iter()
            .filter(|item| {
                matches!(
                    self.shell.workshop_index.source_for(&item.id),
                    Some(crate::mods::MatchSource::Direct | crate::mods::MatchSource::Manual)
                )
            })
            .filter_map(|item| self.mod_workshop_id(item).map(|id| id.to_string()))
            .collect();
        if ids.is_empty() {
            self.mods.mod_updates.clear();
            self.mods.mod_subscribers.clear();
            return;
        }
        self.mods.mod_updates_seq = self.mods.mod_updates_seq.wrapping_add(1);
        let seq = self.mods.mod_updates_seq;
        cx.spawn(async move |this, cx| {
            let details =
                cx.background_executor().spawn(async move { workshop::details(&ids) }).await;
            let _ = this.update(cx, |this, cx| {
                if this.mods.mod_updates_seq != seq {
                    return;
                }
                match details {
                    Ok(items) => {
                        this.mods.mod_updates.clear();
                        this.mods.mod_subscribers.clear();
                        this.mods.mod_tags.clear();
                        this.mods.mod_creators.clear();
                        this.mods.mod_workshop_details.clear();
                        let times = workshop::installed_times();
                        let previews = items.clone();
                        let mut pending_creators: Vec<(String, String)> = Vec::new();
                        for item in items {
                            if this.workshop_updated(&item, &times) {
                                this.mods.mod_updates.insert(item.id.clone());
                            }
                            this.mods.mod_subscribers.insert(item.id.clone(), item.subscriptions);
                            this.mods.mod_tags.insert(item.id.clone(), item.tags.clone());
                            let creator = item.creator_name.clone().filter(|name| !name.is_empty());
                            if creator.is_none() && !item.creator.is_empty() {
                                pending_creators.push((item.id.clone(), item.creator.clone()));
                            }
                            this.mods.mod_creators.insert(
                                item.id.clone(),
                                creator.unwrap_or_else(|| item.creator.clone()),
                            );
                            this.mods.mod_workshop_details.insert(item.id.clone(), item.clone());
                        }
                        if !pending_creators.is_empty() {
                            let pending_for_lookup = pending_creators.clone();
                            cx.spawn(async move |this, cx| {
                                let names = cx
                                    .background_executor()
                                    .spawn(async move {
                                        let mut ids: Vec<String> = pending_for_lookup
                                            .iter()
                                            .map(|(_, id)| id.clone())
                                            .collect();
                                        ids.sort();
                                        ids.dedup();
                                        let mut names = Vec::new();
                                        for chunk in ids.chunks(6) {
                                            std::thread::scope(|scope| {
                                                let handles: Vec<_> = chunk
                                                    .iter()
                                                    .map(|id| {
                                                        let id = id.clone();
                                                        scope.spawn(move || {
                                                            let name = workshop::creator_name(&id);
                                                            (id, name)
                                                        })
                                                    })
                                                    .collect();
                                                for handle in handles {
                                                    if let Ok(pair) = handle.join() {
                                                        names.push(pair);
                                                    }
                                                }
                                            });
                                        }
                                        names
                                    })
                                    .await;
                                let _ = this.update(cx, |this, cx| {
                                    let mut changed = false;
                                    for (workshop_id, creator_id) in pending_creators {
                                        if let Some((_, Some(name))) =
                                            names.iter().find(|(id, _)| id == &creator_id)
                                        {
                                            this.mods
                                                .mod_creators
                                                .insert(workshop_id, name.clone());
                                            changed = true;
                                        }
                                    }
                                    if changed {
                                        cx.notify();
                                    }
                                });
                            })
                            .detach();
                        }
                        cx.spawn(async move |this, cx| {
                            cx.background_executor()
                                .spawn(async move { workshop::download_previews(&previews) })
                                .await;
                            let _ = this.update(cx, |this, cx| {
                                this.refresh_mod_caches();
                                cx.notify();
                            });
                        })
                        .detach();
                        cx.notify();
                    }
                    Err(_) => {
                        this.mods.mod_updates_checked = false;
                        this.mods.mod_updates_failed = true;
                    }
                }
                this.mods.mod_generation = this.mods.mod_generation.wrapping_add(1);
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::ui) fn refresh_mod_caches(&mut self) {
        self.mods.mod_generation = self.mods.mod_generation.wrapping_add(1);
        self.mods.mod_view = None;
        self.mods.session_revision = self.shell.session.revision;
        self.shell.workshop_index =
            crate::mods::WorkshopIndex::build(&self.shell.session.mods, &self.mods.mod_matched);
        self.mods.enabled_ids = self
            .shell
            .session
            .list
            .as_ref()
            .map(|list| list.mods.iter().cloned().collect())
            .unwrap_or_default();
        self.mods.enabled_count =
            enabled_count(self.shell.session.list.as_ref(), &self.shell.session.mods);
        self.mods.mod_search.clear();
        self.mods.mod_recent.clear();
        self.mods.mod_covers.clear();
        let by_id: std::collections::HashMap<&str, &InstalledMod> =
            self.shell.session.mods.iter().map(|item| (item.id.as_str(), item)).collect();
        self.mods.profile_jars.clear();
        for profile in &self.shell.session.profile.profiles {
            let jars = profile
                .mods
                .iter()
                .filter_map(|id| by_id.get(id.as_str()))
                .map(|item| item.jars.len())
                .sum();
            self.mods.profile_jars.insert(profile.id.clone(), jars);
        }
        for item in &self.shell.session.mods {
            let stamp = std::fs::metadata(&item.dir)
                .and_then(|meta| meta.modified())
                .ok()
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |elapsed| elapsed.as_secs());
            self.mods.mod_recent.insert(item.id.clone(), stamp);
            let search = format!(
                "{} {} {} {}",
                item.name,
                item.id,
                item.author.as_deref().unwrap_or_default(),
                item.description.as_deref().unwrap_or_default()
            )
            .to_lowercase();
            self.mods.mod_search.insert(item.id.clone(), search);
            let cover = self
                .mod_workshop_id(item)
                .and_then(|workshop| workshop::display_thumbnail(&workshop.to_string()))
                .or_else(|| poster_of(item));
            if let Some(cover) = cover {
                self.mods.mod_covers.insert(item.id.clone(), cover);
            }
        }
    }

    pub(in crate::ui) fn sync_session_derived(&mut self) {
        if self.mods.session_revision != self.shell.session.revision {
            self.refresh_mod_caches();
        }
    }

    pub(in crate::ui) fn render_mods(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        if !self.mods.mod_updates_checked {
            self.refresh_mod_updates(cx);
        }
        let filters = &self.mods.mod_filters;
        let status = filters.status;
        let source = filters.source;
        let mod_type = filters.loader;
        let query = self.mods.mod_query.clone();
        let show_disabled = filters.show_disabled;
        let jar_filter = filters.jar;
        let config_filter = filters.config;
        let key = ModViewKey {
            query: query.clone(),
            sort: self.mods.mod_sort,
            status,
            source,
            loader: mod_type,
            categories: filters.categories.clone(),
            updates_only: filters.updates_only,
            jar: jar_filter,
            config: config_filter,
            show_disabled,
            profile_only: self.mods.mod_profile_only,
            generation: self.mods.mod_generation,
        };
        let cached = self.mods.mod_view.as_ref().is_some_and(|(existing, _)| existing == &key);
        let ordered: Vec<String> = if cached {
            match self.mods.mod_view.take() {
                Some((existing, ids)) => {
                    self.mods.mod_view = Some((existing, ids.clone()));
                    ids
                }
                None => Vec::new(),
            }
        } else {
            let config_ids: Vec<String> = self
                .config
                .config_mods
                .as_ref()
                .map(|settings| {
                    settings.options.iter().map(|option| option.mod_id.clone()).collect()
                })
                .unwrap_or_default();
            let enabled_ids = &self.mods.enabled_ids;
            let by_id: std::collections::HashMap<&str, &InstalledMod> =
                self.shell.session.mods.iter().map(|item| (item.id.as_str(), item)).collect();
            let profile_mods: Option<std::collections::HashSet<&str>> = self
                .shell
                .session
                .active_profile()
                .map(|profile| profile.mods.iter().map(String::as_str).collect());
            let profile_only = self.mods.mod_profile_only;
            let updates_only = filters.updates_only;
            let categories = filters.categories.clone();
            let tags = &self.mods.mod_tags;
            let updates = &self.mods.mod_updates;
            let search = &self.mods.mod_search;
            let workshop_index = &self.shell.workshop_index;
            let keeps = |item: &InstalledMod| {
                mod_type.keeps(item)
                    && (!profile_only
                        || profile_mods.as_ref().is_none_or(|mods| mods.contains(item.id.as_str())))
                    && source.keeps(item, workshop_index)
                    && status.keeps(enabled_ids.contains(item.id.as_str()))
                    && (show_disabled || enabled_ids.contains(item.id.as_str()))
                    && jar_filter.is_none_or(|want| !item.jars.is_empty() == want)
                    && config_filter
                        .is_none_or(|want| config_ids.iter().any(|id| id == &item.id) == want)
                    && (categories.is_empty()
                        || workshop_index.workshop_for(&item.id).is_some_and(|id| {
                            tags.get(&id.to_string()).is_some_and(|tags| {
                                tags.iter().any(|tag| {
                                    categories
                                        .iter()
                                        .any(|category| tag.eq_ignore_ascii_case(category))
                                })
                            })
                        }))
                    && (!updates_only
                        || workshop_index
                            .workshop_for(&item.id)
                            .is_some_and(|id| updates.contains(&id.to_string())))
                    && (query.is_empty()
                        || search.get(&item.id).is_some_and(|text| text.contains(&query)))
            };

            let mut enabled_items: Vec<&InstalledMod> = self
                .shell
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
                .shell
                .session
                .mods
                .iter()
                .filter(|item| !enabled_ids.contains(item.id.as_str()) && keeps(item))
                .collect();
            disabled_items.sort_by(|left, right| left.id.cmp(&right.id));

            match self.mods.mod_sort {
                ModSort::Name => {
                    enabled_items.sort_by_cached_key(|item| item.name.to_lowercase());
                    disabled_items.sort_by_cached_key(|item| item.name.to_lowercase());
                }
                ModSort::Recent => {
                    let recent = &self.mods.mod_recent;
                    let stamp = |item: &InstalledMod| recent.get(&item.id).copied().unwrap_or(0);
                    enabled_items.sort_by_key(|item| std::cmp::Reverse(stamp(item)));
                    disabled_items.sort_by_key(|item| std::cmp::Reverse(stamp(item)));
                }
                ModSort::LoadOrder => {}
            }

            let ids: Vec<String> = enabled_items
                .iter()
                .map(|item| item.id.clone())
                .chain(disabled_items.iter().map(|item| item.id.clone()))
                .collect();
            self.mods.mod_view = Some((key, ids.clone()));
            ids
        };
        self.mods.mod_visible.clone_from(&ordered);
        let visible = self.mods.mod_visible.clone();
        if self
            .mods
            .mod_focus
            .as_deref()
            .is_none_or(|id| !visible.iter().any(|entry| entry.as_str() == id))
        {
            self.mods.mod_focus = visible.first().cloned();
        }
        for id in &visible {
            if !self.mods.mod_handles.contains_key(id) {
                self.mods.mod_handles.insert(id.clone(), cx.focus_handle());
            }
        }
        let active_filters = self.mods.mod_filters.active_count();

        let mut page = div().w_full().flex().flex_col().gap_5();

        let search = search_field(self.mods.mod_input.as_ref(), Some(280.));

        let filters_button = self.filters_button(
            "filters-toggle",
            self.mods.filters_open,
            active_filters,
            cx,
            |this, cx| {
                if !this.menu_toggle_allowed() {
                    return;
                }
                let open = this.mods.filters_open;
                this.dismiss_menus(cx);
                if !open {
                    this.mods.mod_pending = Some(this.mods.mod_filters.clone());
                }
                this.mods.filters_open = !open;
                cx.notify();
            },
        );

        page = page.child(if self.mods.mod_selected.is_empty() {
            div()
                .relative()
                .flex()
                .items_center()
                .gap_2()
                .child(search)
                .child(sort_button(
                    "mods-sort-button",
                    "mods-sort-button",
                    self.mods.mod_sort.label(),
                    self.mods.mod_sort_menu,
                    cx.listener(|this, _, _, cx| {
                        if !this.menu_toggle_allowed() {
                            return;
                        }
                        this.mods.mod_sort_menu = !this.mods.mod_sort_menu;
                        this.mods.filters_open = false;
                        cx.notify();
                    }),
                ))
                .child(filters_button)
                .child(self.mod_scope_button(cx))
                .child(self.install_mod_button(cx))
        } else {
            self.render_mod_selection_bar(cx)
        });

        if self.mods.scanning || self.mods.install_busy.is_some() {
            let busy = self
                .mods
                .install_busy
                .as_deref()
                .unwrap_or("Scanning installed mods & checking loader metadata...");
            page = page.child(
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
                            .child(sans(div(), 12.).text_color(rgb(TEXT)).child(busy.to_owned())),
                    )
                    .child(sans(div(), 11.).text_color(rgb(MUTED)).child("This can take a moment")),
            );
            return page;
        }

        let profile_empty =
            self.mods.mod_profile_only && self.shell.session.active_profile().is_some();

        if ordered.is_empty() {
            let mut empty = empty_state(
                if self.shell.session.detection.install.is_none() {
                    "No Project Zomboid install found."
                } else if profile_empty {
                    "This profile has no mods yet."
                } else {
                    "No mods match these filters."
                },
                if profile_empty {
                    "Use All installed to add mods from your library."
                } else {
                    "Results are cached, so the last search opens instantly next time."
                },
            );
            if profile_empty {
                empty = empty.child(
                    sans(div(), 11.)
                        .id("mods-empty-show-all")
                        .tag(|| "mods-empty-show-all".to_string())
                        .interactive()
                        .text_color(rgb(ACCENT))
                        .hover(hover_text)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.mods.mod_profile_only = false;
                            cx.notify();
                        }))
                        .child("Show all installed"),
                );
            } else {
                empty = empty.child(
                    sans(div(), 11.)
                        .id("mods-empty-reset")
                        .tag(|| "mods-empty-reset".to_string())
                        .interactive()
                        .text_color(rgb(ACCENT))
                        .hover(hover_text)
                        .on_click(cx.listener(|this, _, window, cx| {
                            if let Some(input) = this.mods.mod_input.as_ref() {
                                input.update(cx, |state, cx| {
                                    state.set_value("", window, cx);
                                });
                            }
                            this.mods.mod_pending = Some(ModFilters::default());
                            this.apply_mod_filters(cx);
                        }))
                        .child("Reset filters"),
                );
            }
            empty = empty.child(
                sans(div(), 10.)
                    .text_color(rgb(MUTED))
                    .child("Drop a .zip or mod folder here to install it."),
            );
            page = page.child(empty);
        } else {
            let by_id: std::collections::HashMap<&str, &InstalledMod> =
                self.shell.session.mods.iter().map(|item| (item.id.as_str(), item)).collect();
            let order_by_id: std::collections::HashMap<&str, usize> = self
                .shell
                .session
                .list
                .as_ref()
                .map(|list| {
                    list.mods.iter().enumerate().map(|(index, id)| (id.as_str(), index)).collect()
                })
                .unwrap_or_default();
            let enabled_ids = &self.mods.enabled_ids;
            let mut grid = div().grid().grid_cols(grid_columns(window)).gap_4();
            let mut index = 0usize;
            for id in &ordered {
                let Some(item) = by_id.get(id.as_str()) else {
                    continue;
                };
                let enabled = enabled_ids.contains(id.as_str());
                let order = if enabled { order_by_id.get(id.as_str()).copied() } else { None };
                index += 1;
                let tabbable = self.mods.mod_focus.as_deref() == Some(item.id.as_str());
                let focus = self.mods.mod_handles.get(&item.id).cloned().expect("mod card focus");
                grid = grid.child(
                    self.render_mod_card_new(item, enabled, order, index, &focus, tabbable, cx),
                );
            }
            page = page
                .child(surface_in(
                    format!("grid-mods-{}", self.mods.grid_generation),
                    180,
                    6.,
                    grid,
                ))
                .relative();
        }
        let mut page = page.relative();
        if self.mods.mod_sort_menu {
            let mut options = menu_surface("mod-sort-menu", 200.).top(px(48.)).right(px(0.));
            for candidate in ModSort::ALL {
                let active = self.mods.mod_sort == candidate;
                options = options.child(sort_option(
                    "mods-sort-option",
                    candidate.label(),
                    active,
                    cx.listener(move |this, _, _, cx| {
                        this.mods.mod_sort = candidate;
                        if candidate == ModSort::Recent {
                            this.refresh_mod_caches();
                        }
                        this.mods.mod_sort_menu = false;
                        cx.notify();
                    }),
                ));
            }
            page = page
                .child(deferred(surface_in("menu-mod-sort", 170, -6., options)).with_priority(1));
        }
        if self.mods.filters_open {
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
        if self.mods.install_menu {
            let menu = menu_surface("mod-install-menu", 210.)
                .top(px(48.))
                .right(px(0.))
                .child(sort_option(
                    "mods-install-folder",
                    "From folder...",
                    false,
                    cx.listener(|this, _, _, cx| this.install_manual_dialog(true, cx)),
                ))
                .child(sort_option(
                    "mods-install-zip",
                    "From zip...",
                    false,
                    cx.listener(|this, _, _, cx| this.install_manual_dialog(false, cx)),
                ));
            page = page
                .child(deferred(surface_in("menu-mod-install", 170, -6., menu)).with_priority(1));
        }
        page
    }

    fn mod_scope_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let label = if self.mods.mod_profile_only { "This profile" } else { "All installed" };
        let key = format!("mods-scope:{label}");
        div()
            .id("mods-scope")
            .tag(move || key.clone())
            .role(gpui_kit::Role::Button)
            .aria_label(label)
            .interactive()
            .flex()
            .items_center()
            .h(px(38.))
            .flex_shrink_0()
            .px_3()
            .py_2()
            .rounded(px(4.))
            .border_1()
            .border_color(rgb(if self.mods.mod_profile_only { BLUE } else { RULE }))
            .bg(rgb(CARD))
            .text_color(rgb(if self.mods.mod_profile_only { TEXT } else { MUTED }))
            .hover(hover_surface)
            .on_click(cx.listener(|this, _, _, cx| {
                this.mods.mod_profile_only = !this.mods.mod_profile_only;
                cx.notify();
            }))
            .child(sans(div(), 11.).child(label))
    }

    fn install_mod_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        div()
            .id("mods-install")
            .tag(|| "mods-install".to_string())
            .role(gpui_kit::Role::Button)
            .aria_label("Install mod")
            .interactive()
            .flex()
            .items_center()
            .gap_1()
            .h(px(38.))
            .flex_shrink_0()
            .px_3()
            .py_2()
            .rounded(px(4.))
            .border_1()
            .border_color(rgb(RULE))
            .bg(rgb(CARD))
            .text_color(rgb(TEXT))
            .hover(hover_surface)
            .on_click(cx.listener(|this, _, _, cx| {
                if !this.menu_toggle_allowed() {
                    return;
                }
                let open = this.mods.install_menu;
                this.dismiss_menus(cx);
                this.mods.install_menu = !open;
                cx.notify();
            }))
            .child(icon(div(), 15.).child("add"))
            .child(sans(div(), 11.).child("Install mod"))
    }

    fn install_picker_start(&self) -> PathBuf {
        if let Some(install) = self.shell.session.detection.install.as_ref() {
            let mods = install.cache_dir.join("mods");
            if mods.is_dir() {
                return mods;
            }
            if install.cache_dir.is_dir() {
                return install.cache_dir.clone();
            }
        }
        crate::model::home_dir().unwrap_or_else(|| PathBuf::from("."))
    }

    pub(in crate::ui) fn install_manual_dialog(&mut self, folder: bool, cx: &mut Context<Self>) {
        self.mods.install_menu = false;
        if self.shell.session.game_running {
            self.warn("Close Project Zomboid before installing mods", cx);
            return;
        }
        if self.shell.session.detection.install.is_none() {
            self.warn("Set the Project Zomboid folder before installing mods", cx);
            return;
        }
        if !has_picker() {
            self.warn("No picker available", cx);
            return;
        }
        let start = self.install_picker_start();
        let picked = if folder { pick_directory(&start) } else { pick_file(&start) };
        let Some(path) = picked else {
            self.message("Install cancelled", cx);
            return;
        };
        self.install_manual_paths(vec![path], cx);
    }

    pub(in crate::ui) fn install_manual_paths(
        &mut self,
        paths: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        if self.shell.session.game_running {
            self.warn("Close Project Zomboid before installing mods", cx);
            return;
        }
        if self.mods.scanning || self.mods.install_busy.is_some() {
            return;
        }
        let Some(install) = self.shell.session.detection.install.clone() else {
            self.warn("Set the Project Zomboid folder before installing mods", cx);
            return;
        };
        let paths: Vec<PathBuf> = paths.into_iter().filter(|path| path.exists()).collect();
        if paths.is_empty() {
            self.warn("That drop contained no files or folders", cx);
            return;
        }
        self.mods.install_menu = false;
        self.mods.install_busy = Some("Installing manual mods...".to_owned());
        cx.notify();
        let root = install.cache_dir.join("mods");
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { crate::manual::install(&paths, &root) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.mods.install_busy = None;
                match result {
                    Ok(report) => {
                        let message = format!("Installed {}", report.names.join(", "));
                        this.rediscover(move |this, cx| this.message(message, cx), cx);
                    }
                    Err(error) => this.fail("Could not install the mod", &error, cx),
                }
                cx.notify();
            });
        })
        .detach();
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
                    .child(format!("{} selected", self.mods.mod_selected.len())),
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
                    ))
                    .child(self.bulk_button(
                        "mods-selection-done",
                        "done",
                        "Done",
                        false,
                        cx,
                        |this, cx| this.clear_mod_selection(cx),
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
        self.mods.mod_selected = self.mods.mod_visible.iter().cloned().collect();
        cx.notify();
    }

    pub(in crate::ui) fn clear_mod_selection(&mut self, cx: &mut Context<Self>) {
        self.mods.mod_selected.clear();
        cx.notify();
    }

    fn toggle_mod_selected(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.mods.mod_selected.insert(id.to_owned()) {
            self.mods.mod_selected.remove(id);
        }
        cx.notify();
    }

    fn enable_selected_mods(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<String> = self.mods.mod_selected.iter().cloned().collect();
        match self.shell.session.enable_compatible(&ids) {
            Ok(count) => {
                self.message(format!("Enabled {}", counted(count, "mod", "mods")), cx);
                self.clear_mod_selection(cx);
                self.refresh_mod_caches();
                cx.notify();
            }
            Err(error) => self.fail("Could not enable selected mods", &error, cx),
        }
    }

    fn disable_selected_mods(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<String> = self.mods.mod_selected.iter().cloned().collect();
        match self.shell.session.disable_mods(&ids) {
            Ok(count) => {
                self.message(format!("Disabled {}", counted(count, "mod", "mods")), cx);
                self.clear_mod_selection(cx);
                self.refresh_mod_caches();
                cx.notify();
            }
            Err(error) => self.fail("Could not disable selected mods", &error, cx),
        }
    }
}

fn normalize_mod_title(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}
