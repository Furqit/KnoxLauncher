use super::super::*;
use super::BROWSE_SORTS;

impl KnoxApp {
    pub(in crate::ui) fn browse_keeps(&self, item: &workshop::WorkshopItem) -> bool {
        let installed = self.browse_installed.contains(&item.id);
        let local = self
            .session
            .mods
            .iter()
            .find(|entry| entry.workshop_id.is_some_and(|id| id.to_string() == item.id));
        if self.browse_hide_installed && installed {
            return false;
        }
        if !self.browse_categories.is_empty() {
            let tagged = item.tags.iter().any(|tag| {
                self.browse_categories.iter().any(|name| name.eq_ignore_ascii_case(tag))
            });
            if !tagged {
                return false;
            }
        } else if let Some(category) = self.browse_category {
            let tagged = item.tags.iter().any(|tag| tag.eq_ignore_ascii_case(category));
            if !tagged {
                return false;
            }
        }
        if let Some(want_jar) = self.browse_bytecode
            && let Some(local) = local
            && local.jars.is_empty() == want_jar
        {
            return false;
        }
        if self.browse_compatible
            && !local.is_some_and(|entry| is_enabled(self.session.list.as_ref(), &entry.id))
        {
            return false;
        }
        if self.browse_deps && !local.is_some_and(|entry| !entry.requires.is_empty()) {
            return false;
        }
        let Some(days) = self.browse_days else {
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
        let Some(local) = self
            .session
            .mods
            .iter()
            .find(|entry| entry.workshop_id.is_some_and(|id| id.to_string() == item.id))
        else {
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
            .map(|(sort, label)| ((*label).to_owned(), self.browse_sort == *sort))
            .collect()
    }

    pub(in crate::ui) fn apply_browse_filters(&mut self, cx: &mut Context<Self>) {
        let pending = self.browse_pending.clone();
        self.browse_build = pending.build;
        self.browse_categories = pending.categories.clone();
        self.browse_category = pending.categories.first().copied();
        self.browse_days = pending.days;
        self.browse_bytecode = pending.bytecode;
        self.browse_compatible = pending.compatible;
        self.browse_deps = pending.deps;
        self.browse_hide_installed = pending.hide_installed;
        self.browse_page = 1;
        self.browse_stream.clear();
        self.browse_stream_page = 1;
        self.browse_stream_key.clear();
        self.fetch_browse(cx);
    }

    pub(in crate::ui) fn reset_browse_filters(&mut self, cx: &mut Context<Self>) {
        self.browse_category = None;
        self.browse_build = None;
        self.browse_days = None;
        self.browse_bytecode = None;
        self.browse_compatible = false;
        self.browse_deps = false;
        self.browse_hide_installed = false;
        self.browse_categories.clear();
        self.browse_pending = BrowseFilters::default();
        self.browse_page = 1;
        self.browse_stream.clear();
        self.browse_stream_page = 1;
        self.browse_stream_key.clear();
        self.fetch_browse(cx);
    }

    pub(in crate::ui) fn render_browse_filters(&self, cx: &mut Context<Self>) -> Stateful<Div> {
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
                self.browse_pending.build == value,
                format!("build-{label}"),
                cx,
                move |this, cx| {
                    this.browse_pending.build = value;
                    cx.notify();
                },
            ));
        }
        content = content.child(Self::filter_group("Game build", build));

        let mut category = div().flex().flex_wrap().gap_1();
        category = category.child(self.filter_chip(
            "browse",
            "All",
            self.browse_pending.categories.is_empty(),
            "category-All".to_owned(),
            cx,
            |this, cx| {
                this.browse_pending.categories.clear();
                cx.notify();
            },
        ));
        for (label, tag) in CATEGORY_FILTERS.iter() {
            let tag = *tag;
            category = category.child(self.filter_chip(
                "browse",
                label,
                self.browse_pending.categories.contains(&tag),
                format!("category-{label}"),
                cx,
                move |this, cx| {
                    if let Some(index) =
                        this.browse_pending.categories.iter().position(|item| *item == tag)
                    {
                        this.browse_pending.categories.remove(index);
                    } else {
                        this.browse_pending.categories.push(tag);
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
                self.browse_pending.days == value,
                format!("updated-{label}"),
                cx,
                move |this, cx| {
                    this.browse_pending.days = value;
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
                self.browse_pending.bytecode == value,
                format!("bytecode-{label}"),
                cx,
                move |this, cx| {
                    this.browse_pending.bytecode = value;
                    cx.notify();
                },
            ));
        }
        content = content.child(Self::filter_group("Bytecode (.jar)", bytecode));

        let mut toggles =
            div().flex().flex_col().gap_1().pt_2().border_t_1().border_color(rgb(RULE));
        for (label, on, field) in [
            (
                "Compatible with active profile",
                self.browse_pending.compatible,
                BrowseToggle::Compatible,
            ),
            ("Has dependencies", self.browse_pending.deps, BrowseToggle::Deps),
            (
                "Hide already installed",
                self.browse_pending.hide_installed,
                BrowseToggle::HideInstalled,
            ),
        ] {
            toggles = toggles.child(self.filter_toggle(
                "browse",
                label,
                on,
                label,
                cx,
                move |this, cx| {
                    match field {
                        BrowseToggle::Compatible => {
                            this.browse_pending.compatible = !this.browse_pending.compatible;
                        }
                        BrowseToggle::Deps => {
                            this.browse_pending.deps = !this.browse_pending.deps;
                        }
                        BrowseToggle::HideInstalled => {
                            this.browse_pending.hide_installed =
                                !this.browse_pending.hide_installed;
                        }
                    }
                    cx.notify();
                },
            ));
        }
        panel = panel.child(content).child(toggles);
        let active = self.browse_pending.active_count();
        panel.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .pt_2()
                .border_t_1()
                .border_color(rgb(RULE))
                .child(mono(div(), 9.).text_color(rgb(MUTED)).child(format!(
                    "{} filter{}",
                    active,
                    if active == 1 { "" } else { "s" }
                )))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            sans(div(), 10.)
                                .id("browse-reset")
                                .tag(|| "browse-reset".to_string())
                                .interactive()
                                .text_color(rgb(ACCENT))
                                .hover(hover_text)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.browse_pending = BrowseFilters::default();
                                    this.reset_browse_filters(cx);
                                }))
                                .child("Reset filters"),
                        )
                        .child(
                            sans(div(), 10.)
                                .id("browse-apply-filters")
                                .tag(|| "browse-apply-filters".to_string())
                                .interactive()
                                .px_2()
                                .py_1()
                                .rounded(px(4.))
                                .bg(rgb(BLUE))
                                .text_color(rgb(INK))
                                .hover(hover_dim)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.apply_browse_filters(cx);
                                }))
                                .child("Apply"),
                        ),
                ),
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
                    this.browse_sort_open = false;
                    this.fetch_browse(cx);
                    cx.notify();
                }),
            ));
        }
        panel
    }

    pub(in crate::ui) fn apply_browse_sort(&mut self, index: usize) {
        if let Some((sort, _)) = BROWSE_SORTS.get(index) {
            self.browse_sort = *sort;
            self.browse_page = 1;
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
            .when(enabled, |el| {
                el.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| {
                    if label == "Next" {
                        this.browse_page += 1;
                    } else {
                        this.browse_page = this.browse_page.saturating_sub(1);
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
        self.browse_query = value.to_owned();
        if let Some(input) = self.browse_input.clone() {
            input.update(cx, |state, cx| {
                state.set_value(value, window, cx);
            });
        }
    }

    pub(in crate::ui) fn has_local_filters(&self) -> bool {
        !self.browse_categories.is_empty()
            || self.browse_bytecode.is_some()
            || self.browse_compatible
            || self.browse_deps
            || self.browse_hide_installed
    }
}
