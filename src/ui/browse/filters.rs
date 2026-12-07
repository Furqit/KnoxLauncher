use super::super::*;
use super::BROWSE_SORTS;

impl KnoxApp {
    fn browse_pending_mut(&mut self) -> &mut BrowseFilters {
        self.browse.browse_pending.as_mut().expect("browse filter panel open")
    }

    pub(in crate::ui) fn browse_keeps(&self, item: &workshop::WorkshopItem) -> bool {
        let installed = self.workshop_installed(&item.id);
        let local = self.mod_for_workshop(&item.id);
        if self.browse.browse_filters.hide_installed && installed {
            return false;
        }
        if !self.browse.browse_filters.categories.is_empty() {
            let tagged = item.tags.iter().any(|tag| {
                self.browse
                    .browse_filters
                    .categories
                    .iter()
                    .any(|name| name.eq_ignore_ascii_case(tag))
            });
            if !tagged {
                return false;
            }
        }
        if let Some(want_jar) = self.browse.browse_filters.bytecode
            && let Some(local) = local
            && local.jars.is_empty() == want_jar
        {
            return false;
        }
        if self.browse.browse_filters.compatible
            && !local.is_some_and(|entry| is_enabled(self.shell.session.list.as_ref(), &entry.id))
        {
            return false;
        }
        if self.browse.browse_filters.deps && !local.is_some_and(|entry| !entry.requires.is_empty())
        {
            return false;
        }
        let Some(days) = self.browse.browse_filters.days else {
            return true;
        };
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs());
        item.time_updated >= now.saturating_sub(days * 86_400)
    }

    pub(in crate::ui) fn workshop_updated(
        &self,
        item: &workshop::WorkshopItem,
        times: &std::collections::HashMap<String, u64>,
    ) -> bool {
        let Some(local) = self.mod_for_workshop(&item.id) else {
            return false;
        };
        let stamp = times.get(&item.id).copied().or_else(|| {
            std::fs::metadata(&local.dir)
                .and_then(|metadata| metadata.modified())
                .ok()
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|elapsed| elapsed.as_secs())
        });
        stamp.is_some_and(|stamp| item.time_updated > stamp.saturating_add(60))
    }

    pub(in crate::ui) fn browse_sort_options(&self) -> Vec<(String, bool)> {
        BROWSE_SORTS
            .iter()
            .map(|(sort, label)| ((*label).to_owned(), self.browse.browse_sort == *sort))
            .collect()
    }

    pub(in crate::ui) fn apply_browse_filters(&mut self, cx: &mut Context<Self>) {
        let Some(pending) = self.browse.browse_pending.clone() else {
            return;
        };
        self.browse.browse_filters = pending;
        self.browse.browse_page = 1;
        self.browse.browse_stream.clear();
        self.browse.browse_stream_page = 1;
        self.browse.browse_stream_first = 1;
        self.browse.browse_stream_key.clear();
        self.fetch_browse(cx);
    }

    pub(in crate::ui) fn reset_browse_filters(&mut self, cx: &mut Context<Self>) {
        self.browse.browse_filters = BrowseFilters::default();
        self.browse.browse_pending = Some(BrowseFilters::default());
        self.browse.browse_page = 1;
        self.browse.browse_stream.clear();
        self.browse.browse_stream_page = 1;
        self.browse.browse_stream_first = 1;
        self.browse.browse_stream_key.clear();
        self.fetch_browse(cx);
    }

    pub(in crate::ui) fn render_browse_filters(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let pending = self.browse.browse_pending.as_ref().expect("browse filter panel open");
        let mut panel = div()
            .id("browse-filters-popover")
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(|_, _, cx| cx.stop_propagation())
            .w_full()
            .flex()
            .flex_col()
            .p_2()
            .rounded(px(6.))
            .bg(rgb(CARD))
            .border_1()
            .border_color(rgb(RULE))
            .shadow_md();
        let mut content = div()
            .id("browse-filters-content")
            .flex()
            .flex_col()
            .gap_3()
            .max_h(px(520.))
            .overflow_y_scroll();

        let mut build = div().flex().flex_wrap().gap_1();
        for (label, value) in
            [("Any build", None), ("Build 42", Some("Build 42")), ("Build 41", Some("Build 41"))]
        {
            build = build.child(self.filter_chip(
                "browse",
                label,
                pending.build == value,
                format!("build-{label}"),
                cx,
                move |this, cx| {
                    this.browse_pending_mut().build = value;
                    cx.notify();
                },
            ));
        }
        content = content.child(Self::filter_group("Game build", build));

        let mut category = div().flex().flex_wrap().gap_1();
        category = category.child(self.filter_chip(
            "browse",
            "All",
            pending.categories.is_empty(),
            "category-All".to_owned(),
            cx,
            |this, cx| {
                this.browse_pending_mut().categories.clear();
                cx.notify();
            },
        ));
        for (label, tag) in CATEGORY_FILTERS.iter() {
            let tag = *tag;
            category = category.child(self.filter_chip(
                "browse",
                label,
                pending.categories.contains(&tag),
                format!("category-{label}"),
                cx,
                move |this, cx| {
                    let pending = this.browse_pending_mut();
                    if let Some(index) = pending.categories.iter().position(|item| *item == tag) {
                        pending.categories.remove(index);
                    } else {
                        pending.categories.push(tag);
                    }
                    cx.notify();
                },
            ));
        }
        content = content.child(Self::filter_group("Category", category));

        let mut updated = div().flex().flex_wrap().gap_1();
        for (label, value) in [
            ("Anytime", None),
            ("Today", Some(1)),
            ("Past 7 days", Some(7)),
            ("Past 30 days", Some(30)),
            ("Past year", Some(365)),
        ] {
            updated = updated.child(self.filter_chip(
                "browse",
                label,
                pending.days == value,
                format!("updated-{label}"),
                cx,
                move |this, cx| {
                    this.browse_pending_mut().days = value;
                    cx.notify();
                },
            ));
        }
        content = content.child(Self::filter_group("Updated", updated));

        let mut bytecode = div().flex().flex_wrap().gap_1();
        for (label, value) in
            [("All", None), ("Lua only", Some(false)), ("Includes .jar", Some(true))]
        {
            bytecode = bytecode.child(self.filter_chip(
                "browse",
                label,
                pending.bytecode == value,
                format!("bytecode-{label}"),
                cx,
                move |this, cx| {
                    this.browse_pending_mut().bytecode = value;
                    cx.notify();
                },
            ));
        }
        content = content.child(Self::filter_group("Bytecode", bytecode));

        let mut toggles =
            div().flex().flex_col().gap_1().pt_2().border_t_1().border_color(rgb(RULE));
        for (label, on, field) in [
            ("Compatible with active profile", pending.compatible, BrowseToggle::Compatible),
            ("Has dependencies", pending.deps, BrowseToggle::Deps),
            ("Hide already installed", pending.hide_installed, BrowseToggle::HideInstalled),
        ] {
            toggles = toggles.child(self.filter_toggle(
                "browse",
                label,
                on,
                label,
                cx,
                move |this, cx| {
                    let pending = this.browse_pending_mut();
                    match field {
                        BrowseToggle::Compatible => pending.compatible = !pending.compatible,
                        BrowseToggle::Deps => pending.deps = !pending.deps,
                        BrowseToggle::HideInstalled => {
                            pending.hide_installed = !pending.hide_installed;
                        }
                    }
                    cx.notify();
                },
            ));
        }
        panel = panel.child(content).child(toggles);
        let active = pending.active_count();
        panel.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .pt_2()
                .border_t_1()
                .border_color(rgb(RULE))
                .child(
                    mono(div(), 9.)
                        .text_color(rgb(MUTED))
                        .child(counted(active, "filter", "filters")),
                )
                .child(div().flex().items_center().gap_2().child(self.filter_footer(
                    "browse-reset",
                    "browse-apply-filters",
                    cx,
                    |this, _, cx| this.reset_browse_filters(cx),
                    |this, cx| this.apply_browse_filters(cx),
                ))),
        )
    }

    pub(in crate::ui) fn render_browse_sort_menu(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let options = self.browse_sort_options();
        let mut panel = menu_surface("browse-sort-menu", 200.)
            .on_click(|_, _, cx| cx.stop_propagation())
            .top(px(48.))
            .right(px(0.));
        for (index, (label, active)) in options.into_iter().enumerate() {
            panel = panel.child(sort_option(
                "browse-sort-option",
                &label,
                active,
                cx.listener(move |this, _, _, cx| {
                    this.apply_browse_sort(index);
                    this.browse.browse_sort_open = false;
                    this.fetch_browse(cx);
                    cx.notify();
                }),
            ));
        }
        panel
    }

    pub(in crate::ui) fn apply_browse_sort(&mut self, index: usize) {
        if let Some((sort, _)) = BROWSE_SORTS.get(index) {
            self.browse.browse_sort = *sort;
            self.browse.browse_page = 1;
        }
    }

    pub(in crate::ui) fn page_button(
        &self,
        label: &'static str,
        id: &'static str,
        enabled: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let key = if id.ends_with("-top") {
            format!("page:{id}:{label}")
        } else {
            format!("page:{label}")
        };
        div()
            .id((id.into(), label))
            .tag(move || key)
            .role(gpui_kit::Role::Button)
            .aria_label(label)
            .focusable()
            .tab_stop(enabled)
            .focus_visible(|style| style.shadow(vec![focus_ring()]))
            .when(enabled, |el| {
                el.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| {
                    if label == "Next" {
                        this.browse.browse_page += 1;
                    } else {
                        this.browse.browse_page = this.browse.browse_page.saturating_sub(1);
                    }
                    this.fetch_browse(cx);
                }))
            })
            .px_3()
            .py_1()
            .rounded_full()
            .border_1()
            .border_color(rgb(if enabled { RULE } else { CARD_2 }))
            .text_color(rgb(if enabled { TEXT } else { MUTED }))
            .when(enabled, |el| el.hover(hover_surface))
            .child(sans(div(), 11.).child(label))
    }

    pub(in crate::ui) fn set_browse_query(
        &mut self,
        value: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.browse.browse_query = value.to_owned();
        if let Some(input) = self.browse.browse_input.clone() {
            input.update(cx, |state, cx| {
                state.set_value(value, window, cx);
            });
        }
    }

    pub(in crate::ui) fn has_local_filters(&self) -> bool {
        self.browse.browse_filters.active_count() > 0
    }
}
