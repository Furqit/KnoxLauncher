use super::super::*;

impl KnoxApp {
    pub(in crate::ui) fn filter_chip(
        &self,
        prefix: &'static str,
        label: &'static str,
        active: bool,
        key: String,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        sans(div(), 10.)
            .id(format!("{prefix}-{key}"))
            .tag(move || format!("{prefix}-filter-chip:{key}"))
            .role(gpui_kit::Role::Button)
            .aria_label(label)
            .aria_selected(active)
            .interactive()
            .px_2()
            .py_1()
            .rounded_full()
            .when(active, |el| el.bg(rgb(BLUE)).text_color(rgb(INK)))
            .when(!active, |el| el.bg(rgb(CARD_2)).text_color(rgb(MUTED)).hover(hover_text))
            .on_click(cx.listener(move |this, _, _, cx| {
                action(this, cx);
                cx.notify();
            }))
            .child(label)
    }

    pub(in crate::ui) fn filter_group(title: &'static str, chips: Div) -> Div {
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(sans(div(), 9.).text_color(rgb(MUTED)).child(title))
            .child(chips)
    }

    pub(in crate::ui) fn filter_toggle(
        &self,
        prefix: &'static str,
        label: &'static str,
        on: bool,
        key: &'static str,
        cx: &mut Context<Self>,
        action: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        div()
            .id(format!("{prefix}-{key}"))
            .tag(move || format!("{prefix}-filter-toggle:{key}"))
            .role(gpui_kit::Role::CheckBox)
            .aria_label(label)
            .aria_toggled(if on { gpui_kit::Toggled::True } else { gpui_kit::Toggled::False })
            .interactive()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .px_2()
            .py_1()
            .rounded(px(4.))
            .hover(hover_surface)
            .on_click(cx.listener(move |this, _, _, cx| {
                action(this, cx);
                cx.notify();
            }))
            .child(sans(div(), 11.).text_color(rgb(TEXT)).child(label))
            .child(icon(div(), 16.).text_color(rgb(if on { ACCENT } else { MUTED })).child(if on {
                "check_box"
            } else {
                "check_box_outline_blank"
            }))
    }

    pub(in crate::ui) fn render_filters(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let pending = self.mod_pending.as_ref().expect("mod filter panel open");
        let mut panel = div()
            .id("mods-filters")
            .w_full()
            .flex()
            .flex_col()
            .gap_3()
            .p_2()
            .rounded(px(6.))
            .border_1()
            .border_color(rgb(RULE))
            .bg(rgb(CARD))
            .shadow_md()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(|_, _, cx| cx.stop_propagation());

        let mut status = div().flex().flex_wrap().gap_1();
        for value in ModStatus::ALL {
            status = status.child(self.filter_chip(
                "mod",
                value.label(),
                pending.status == value,
                format!("status-{}", value.label()),
                cx,
                move |this, _| this.mod_pending_mut().status = value,
            ));
        }
        panel = panel.child(Self::filter_group("Status", status));

        let mut source = div().flex().flex_wrap().gap_1();
        for value in ModSource::ALL {
            source = source.child(self.filter_chip(
                "mod",
                value.label(),
                pending.source == value,
                format!("source-{}", value.label()),
                cx,
                move |this, _| this.mod_pending_mut().source = value,
            ));
        }
        panel = panel.child(Self::filter_group("Source", source));

        let mut loader = div().flex().flex_wrap().gap_1();
        for value in ModType::ALL {
            loader = loader.child(self.filter_chip(
                "mod",
                value.label(),
                pending.loader == value,
                format!("loader-{}", value.label()),
                cx,
                move |this, _| this.mod_pending_mut().loader = value,
            ));
        }
        panel = panel.child(Self::filter_group("Loader", loader));

        let mut categories = div().flex().flex_wrap().gap_1();
        categories = categories.child(self.filter_chip(
            "mod",
            "All",
            pending.categories.is_empty(),
            "category-All".to_owned(),
            cx,
            |this, _| this.mod_pending_mut().categories.clear(),
        ));
        for (label, tag) in CATEGORY_FILTERS {
            categories = categories.child(self.filter_chip(
                "mod",
                label,
                pending.categories.contains(&tag),
                format!("category-{label}"),
                cx,
                move |this, _| {
                    let pending = this.mod_pending_mut();
                    if let Some(index) = pending.categories.iter().position(|item| *item == tag) {
                        pending.categories.remove(index);
                    } else {
                        pending.categories.push(tag);
                    }
                },
            ));
        }
        panel = panel.child(Self::filter_group("Category", categories));

        let mut install = div().flex().flex_wrap().gap_1();
        for (label, value) in [("All", false), ("Update available", true)] {
            install = install.child(self.filter_chip(
                "mod",
                label,
                pending.updates_only == value,
                format!("updates-{label}"),
                cx,
                move |this, _| this.mod_pending_mut().updates_only = value,
            ));
        }
        panel = panel.child(Self::filter_group("Install state", install));

        let jar = [None, Some(false), Some(true)];
        let mut bytecode = div().flex().flex_wrap().gap_1();
        for value in jar {
            let label = match value {
                None => "All mods",
                Some(false) => "Lua only",
                Some(true) => "Includes .jar",
            };
            bytecode = bytecode.child(self.filter_chip(
                "mod",
                label,
                pending.jar == value,
                format!("jar-{label}"),
                cx,
                move |this, _| this.mod_pending_mut().jar = value,
            ));
        }
        panel = panel.child(Self::filter_group("Bytecode", bytecode));

        let config = [None, Some(true), Some(false)];
        let mut configs = div().flex().flex_wrap().gap_1();
        for value in config {
            let label = match value {
                None => "All mods",
                Some(true) => "Has config",
                Some(false) => "No config",
            };
            configs = configs.child(self.filter_chip(
                "mod",
                label,
                pending.config == value,
                format!("config-{label}"),
                cx,
                move |this, _| this.mod_pending_mut().config = value,
            ));
        }
        panel = panel.child(Self::filter_group("Config", configs));

        panel = panel.child(
            div().flex().flex_col().gap_1().pt_2().border_t_1().border_color(rgb(RULE)).child(
                self.filter_toggle(
                    "mod",
                    "Show disabled",
                    pending.show_disabled,
                    "show-disabled",
                    cx,
                    |this, _| {
                        let pending = this.mod_pending_mut();
                        pending.show_disabled = !pending.show_disabled;
                    },
                ),
            ),
        );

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
                                .id("mods-reset-filters")
                                .tag(|| "mods-reset-filters".to_string())
                                .interactive()
                                .text_color(rgb(ACCENT))
                                .hover(hover_text)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    if let Some(input) = this.mod_input.as_ref() {
                                        input.update(cx, |state, cx| {
                                            state.set_value("", window, cx);
                                        });
                                    }
                                    this.mod_pending = Some(ModFilters::default());
                                    this.apply_mod_filters(cx);
                                }))
                                .child("Reset filters"),
                        )
                        .child(
                            sans(div(), 10.)
                                .id("mods-apply-filters")
                                .tag(|| "mods-apply-filters".to_string())
                                .interactive()
                                .px_2()
                                .py_1()
                                .rounded(px(4.))
                                .bg(rgb(BLUE))
                                .text_color(rgb(INK))
                                .hover(hover_dim)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.apply_mod_filters(cx);
                                }))
                                .child("Apply"),
                        ),
                ),
        )
    }

    pub(in crate::ui) fn apply_mod_filters(&mut self, cx: &mut Context<Self>) {
        if let Some(pending) = &self.mod_pending {
            self.mod_filters = pending.clone();
        }
        cx.notify();
    }

    fn mod_pending_mut(&mut self) -> &mut ModFilters {
        self.mod_pending.as_mut().expect("mod filter panel open")
    }

    pub(in crate::ui) fn mod_name(&self, id: &str) -> String {
        self.session
            .mods
            .iter()
            .find(|item| item.id == id)
            .map_or_else(|| id.to_owned(), |item| item.name.clone())
    }
}
