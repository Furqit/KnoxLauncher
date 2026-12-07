use super::super::*;

use gpui_kit::component::searchable_list::SearchableVec;
use gpui_kit::component::select::SelectState;

impl KnoxApp {
    pub(in crate::ui) fn render_segment_setting(
        &self,
        title: &'static str,
        detail: &'static str,
        options: &[(&'static str, &'static str)],
        current: &str,
        control: GameControl,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut segments = div()
            .flex()
            .items_center()
            .gap_1()
            .p(px(2.))
            .rounded(px(6.))
            .bg(rgb(PAGE))
            .border_1()
            .border_color(rgb(RULE));
        for (label, value) in options {
            let active = *label == current;
            let value = (*value).to_owned();
            segments = segments.child(
                sans(div(), 11.)
                    .id(("config-seg".into(), format!("{title}-{label}")))
                    .tag({
                        let tag = format!("config-seg:{title}:{label}");
                        move || tag
                    })
                    .interactive()
                    .px_3()
                    .py_1()
                    .rounded(px(4.))
                    .when(active, |el| el.bg(rgb(BLUE)).text_color(rgb(INK)))
                    .when(!active, |el| el.text_color(rgb(MUTED)))
                    .hover(hover_surface)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.apply_game_control(control, &value, cx);
                    }))
                    .child(*label),
            );
        }
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .px_5()
            .py_3()
            .border_b_1()
            .border_color(rgb(RULE))
            .child(self.setting_label(title, detail))
            .child(segments)
    }

    pub(in crate::ui) fn render_select_setting(
        &self,
        title: &'static str,
        detail: &'static str,
        current: &str,
        select: Option<&gpui_kit::Entity<SelectState<SearchableVec<String>>>>,
    ) -> Div {
        let control = select.map_or_else(
            || mono(div(), 10.).text_color(rgb(MUTED)).child(current.to_owned()).into_any_element(),
            |state| {
                div()
                    .w(px(240.))
                    .flex_shrink_0()
                    .child(
                        gpui_kit::component::select::Select::new(state)
                            .placeholder(current.to_owned())
                            .w_full()
                            .rounded(px(4.))
                            .border_1()
                            .border_color(rgb(RULE))
                            .bg(rgb(PAGE)),
                    )
                    .into_any_element()
            },
        );
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .px_5()
            .py_3()
            .border_b_1()
            .border_color(rgb(RULE))
            .child(self.setting_label(title, detail))
            .child(control)
    }

    pub(in crate::ui) fn render_switch_setting(
        &self,
        title: &'static str,
        detail: &'static str,
        on: bool,
        control: GameControl,
        cx: &mut Context<Self>,
    ) -> Div {
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .px_5()
            .py_3()
            .border_b_1()
            .border_color(rgb(RULE))
            .child(self.setting_label(title, detail))
            .child(
                Switch::new(("config-switch".into(), title.to_owned()))
                    .checked(on)
                    .label(title.to_owned())
                    .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                        this.apply_game_control(
                            control,
                            if *checked { "true" } else { "false" },
                            cx,
                        );
                    })),
            )
    }

    pub(in crate::ui) fn render_action_setting(
        &self,
        title: &'static str,
        detail: &'static str,
        value: String,
        target: ConfigTarget,
        cx: &mut Context<Self>,
    ) -> Div {
        let edit_title = title;
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .px_5()
            .py_3()
            .border_b_1()
            .border_color(rgb(RULE))
            .child(self.setting_label(title, detail))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        mono(div().max_w(px(320.)).truncate(), 10.)
                            .text_color(rgb(MUTED))
                            .child(value.clone()),
                    )
                    .child(
                        sans(div(), 10.)
                            .id(("config-action".into(), title))
                            .tag(move || format!("config-action:{title}"))
                            .interactive()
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
                                    edit_title.to_owned(),
                                    value.clone(),
                                    window,
                                    cx,
                                );
                            }))
                            .child("Edit"),
                    ),
            )
    }

    pub(in crate::ui) fn setting_label(&self, title: &'static str, detail: &'static str) -> Div {
        div()
            .flex()
            .flex_col()
            .gap_1()
            .min_w_0()
            .child(sans(div().truncate(), 13.).text_color(rgb(TEXT)).child(title))
            .child(sans(div(), 10.).text_color(rgb(MUTED)).child(detail))
    }
}
