use super::super::*;

impl KnoxApp {
    pub(in crate::ui) fn render_config_mod(&self, mod_id: &str, cx: &mut Context<Self>) -> Div {
        let Some(settings) = self.config_mods.as_ref() else {
            return div().child(empty_config("Mod Options.ini was not found."));
        };
        let mut list = div()
            .w_full()
            .flex()
            .flex_col()
            .rounded(px(8.))
            .border_1()
            .border_color(rgb(RULE))
            .bg(rgb(CARD))
            .overflow_hidden();
        let mut indices: Vec<usize> = settings
            .options
            .iter()
            .enumerate()
            .filter(|(_, option)| option.mod_id == mod_id)
            .map(|(index, _)| index)
            .collect();
        if indices.is_empty() {
            return empty_config("This mod has no editable settings.");
        }
        indices.sort_by_key(|index| crate::config::pretty_label(&settings.options[*index].key));
        for index in indices {
            let option = &settings.options[index];
            list = list.child(self.render_config_row(
                crate::config::pretty_label(&option.key),
                option.key.clone(),
                option.value.clone(),
                option.value_kind(),
                ConfigTarget::Mod(index),
                cx,
            ));
        }
        list
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::ui) fn render_config_row(
        &self,
        title: String,
        key: String,
        value: String,
        kind: crate::config::ValueKind,
        target: ConfigTarget,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let row_id = match target {
            ConfigTarget::Mod(index) => format!("mod-{index}-{key}"),
            ConfigTarget::LaunchArgs => format!("launch-{key}"),
        };
        let mut controls = div().flex().items_center().gap_2().flex_shrink_0();
        if kind == crate::config::ValueKind::Bool {
            let current = value.eq_ignore_ascii_case("true");
            let next = if current { "false" } else { "true" };
            controls = controls.child(
                div()
                    .id(("config-toggle".into(), row_id.clone()))
                    .tag({
                        let tag = format!("config-toggle:{row_id}");
                        move || tag
                    })
                    .role(gpui_kit::Role::Switch)
                    .aria_label(title.clone())
                    .interactive()
                    .w(px(40.))
                    .h(px(20.))
                    .rounded_full()
                    .bg(rgb(if current { BLUE } else { CARD_2 }))
                    .border_1()
                    .border_color(rgb(if current { BLUE } else { RULE }))
                    .p(px(2.))
                    .flex()
                    .items_center()
                    .when(current, |el| el.justify_end())
                    .when(!current, |el| el.justify_start())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_config_value(target, next, cx);
                    }))
                    .child(div().size(px(14.)).rounded_full().bg(rgb(if current {
                        0xffedec
                    } else {
                        MUTED
                    }))),
            );
        } else {
            if kind == crate::config::ValueKind::Number {
                let current = value.clone();
                controls = controls.child(config_step_button(
                    "remove",
                    row_id.clone(),
                    cx.listener({
                        let current = current.clone();
                        move |this, _, _, cx| {
                            let next = step_number(&current, -1.0);
                            this.set_config_value(target, &next, cx);
                        }
                    }),
                ));
                controls = controls.child(config_step_button(
                    "add",
                    row_id.clone(),
                    cx.listener({
                        let current = current.clone();
                        move |this, _, _, cx| {
                            let next = step_number(&current, 1.0);
                            this.set_config_value(target, &next, cx);
                        }
                    }),
                ));
            }
            controls = controls.child(
                mono(div().max_w(px(280.)).truncate(), 10.)
                    .text_color(rgb(TEXT))
                    .child(value.clone()),
            );
            let edit_title = title.clone();
            controls = controls.child(
                sans(div(), 10.)
                    .id(("config-edit".into(), row_id.clone()))
                    .tag({
                        let tag = format!("config-edit:{row_id}");
                        move || tag
                    })
                    .interactive()
                    .flex()
                    .items_center()
                    .gap_1()
                    .px_2()
                    .py_1()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(rgb(RULE))
                    .text_color(rgb(ACCENT))
                    .hover(hover_surface)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_config_edit(
                            target,
                            edit_title.clone(),
                            value.clone(),
                            window,
                            cx,
                        );
                    }))
                    .child(icon(div(), 13.).child("edit"))
                    .child("Edit"),
            );
        }

        div()
            .id(("config-row".into(), row_id))
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .px_5()
            .py_2()
            .border_b_1()
            .border_color(rgb(RULE))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .min_w_0()
                    .child(sans(div().truncate(), 12.).text_color(rgb(TEXT)).child(title)),
            )
            .child(controls)
    }

    pub(in crate::ui) fn render_config_edit(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let edit = self.config_edit.as_ref().expect("config edit");
        let handle = self.config_focus.clone().expect("config focus");
        let key = match edit.target {
            ConfigTarget::Mod(index) => format!("Mod setting {index}"),
            ConfigTarget::LaunchArgs => "Project Zomboid launch arguments".to_owned(),
        };
        let title = edit.title.clone();
        let input_state = self.config_value_input.as_ref().expect("config value input");
        let input = div()
            .id("config-value")
            .flex()
            .items_center()
            .px_3()
            .py_1()
            .rounded(px(6.))
            .bg(rgb(PAGE))
            .border_1()
            .border_color(rgb(BLUE))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                match event.keystroke.key.as_str() {
                    "enter" => {
                        let target = this.config_edit.as_ref().map(|edit| edit.target);
                        let value = this
                            .config_value_input
                            .as_ref()
                            .map(|input| input.read(cx).value().to_string());
                        if let (Some(target), Some(value)) = (target, value) {
                            this.set_config_value(target, &value, cx);
                        }
                    }
                    "escape" => {
                        this.config_edit = None;
                        this.config_value_input = None;
                    }
                    _ => {}
                }
                cx.notify();
            }))
            .child(div().flex_1().child(Input::new(input_state).appearance(false)));

        div()
            .id("config-edit-backdrop")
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
                    this.config_edit = None;
                    this.config_value_input = None;
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .child(
                div()
                    .id("config-edit-dialog")
                    .track_focus(&handle)
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .w(px(440.))
                    .flex()
                    .flex_col()
                    .rounded(px(6.))
                    .overflow_hidden()
                    .bg(rgb(CARD))
                    .border_1()
                    .border_color(rgb(RULE))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_4()
                            .pl_6()
                            .pr_4()
                            .py_4()
                            .border_b_1()
                            .border_color(rgb(RULE))
                            .child(
                                sans(div(), 18.)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(TEXT))
                                    .child(title),
                            )
                            .child(close_button(
                                "config-edit-close",
                                cx.listener(|this, _, _, cx| {
                                    this.config_edit = None;
                                    this.config_value_input = None;
                                    cx.notify();
                                }),
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .p_6()
                            .child(sans(div(), 11.).text_color(rgb(MUTED)).child(key))
                            .child(input),
                    )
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
                            .child(self.text_button("Cancel", "config-cancel", cx, |this, cx| {
                                this.config_edit = None;
                                this.config_value_input = None;
                                cx.notify();
                            }))
                            .child(
                                sans(div(), 11.)
                                    .id("config-save")
                                    .tag(|| "config-save".to_string())
                                    .interactive()
                                    .px_4()
                                    .py_1()
                                    .rounded(px(4.))
                                    .bg(rgb(BLUE))
                                    .text_color(rgb(INK))
                                    .hover(hover_dim)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        let target =
                                            this.config_edit.as_ref().map(|edit| edit.target);
                                        let value = this
                                            .config_value_input
                                            .as_ref()
                                            .map(|input| input.read(cx).value().to_string());
                                        if let (Some(target), Some(value)) = (target, value) {
                                            this.set_config_value(target, &value, cx);
                                        }
                                    }))
                                    .child("Save"),
                            ),
                    ),
            )
    }
}
