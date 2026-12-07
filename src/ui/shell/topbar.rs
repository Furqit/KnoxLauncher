use super::super::*;

impl KnoxApp {
    pub(in crate::ui) fn render_topbar(&self, _window: &mut Window, cx: &mut Context<Self>) -> Div {
        let blocks = self.shell.session.report.blocks();
        let subtitle = match self.shell.screen {
            Screen::Setup => "First launch setup",
            Screen::Browse => "Steam Workshop",
            Screen::Profiles => "Active profile & loadouts",
            Screen::Mods => "Installed mods & load order",
            Screen::Config => "Game & mod configuration",
            Screen::Settings => "Paths, SteamCMD and loaders",
        };

        let mut right = div().flex().items_center().gap_2();
        if self.mods.scanning {
            right = right.child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .px_3()
                    .py_2()
                    .rounded(px(6.))
                    .bg(rgb(CARD))
                    .border_1()
                    .border_color(rgb(RULE))
                    .text_color(rgb(MUTED))
                    .child(spinner("top:scan-spinner", 16., MUTED))
                    .child(mono(div(), 11.).child("Scanning...")),
            );
        } else if self.browse.browse_loading && self.shell.screen == Screen::Browse {
            right = right.child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .px_3()
                    .py_2()
                    .rounded(px(6.))
                    .bg(rgb(CARD))
                    .border_1()
                    .border_color(rgb(RULE))
                    .text_color(rgb(MUTED))
                    .child(spinner("top:load-spinner", 16., MUTED))
                    .child(mono(div(), 11.).child("Loading...")),
            );
        }
        if !self.mods.scanning
            && !(self.browse.browse_loading && self.shell.screen == Screen::Browse)
        {
            right = right.child(
                div()
                    .id("rescan")
                    .tag(|| "top:rescan".to_string())
                    .role(gpui_kit::Role::Button)
                    .aria_label("Rescan")
                    .interactive()
                    .flex()
                    .items_center()
                    .gap_1()
                    .px_3()
                    .py_2()
                    .h(px(42.))
                    .rounded(px(6.))
                    .bg(rgb(CARD))
                    .border_1()
                    .border_color(rgb(RULE))
                    .text_color(rgb(TEXT))
                    .hover(|el| el.bg(rgb(HOVER)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.rediscover(
                            |this, cx| {
                                if this.shell.session.detection.install.is_some() {
                                    this.message(
                                        format!(
                                            "Rescan found {}",
                                            counted(
                                                this.shell.session.detection.installs.len(),
                                                "install",
                                                "installs"
                                            )
                                        ),
                                        cx,
                                    );
                                } else {
                                    this.message("No install found", cx);
                                }
                            },
                            cx,
                        );
                    }))
                    .child(icon(div(), 18.).child("refresh"))
                    .child(sans(div(), 13.).child("Rescan")),
            );
        }

        right = right.child(
            div()
                .id("fix-issues")
                .tag(|| "top:fix".to_string())
                .role(gpui_kit::Role::Button)
                .aria_label(if blocks > 0 {
                    format!("Issues, {blocks} need attention")
                } else {
                    "Issues".to_owned()
                })
                .interactive()
                .flex()
                .items_center()
                .gap_2()
                .px_4()
                .py_2()
                .h(px(42.))
                .rounded(px(6.))
                .bg(rgb(SIDEBAR))
                .border_1()
                .border_color(rgba(0x781624aa))
                .text_color(rgb(TEXT))
                .hover(|el| el.bg(rgba(0x78162422)))
                .on_click(cx.listener(|this, _, _, cx| {
                    if !this.menu_toggle_allowed() {
                        return;
                    }
                    let open = this.shell.quickfix_open;
                    this.dismiss_menus(cx);
                    this.shell.quickfix_open = !open;
                    cx.notify();
                }))
                .child(sans(div(), 13.).child(if blocks > 0 {
                    format!("Issues ({blocks})")
                } else {
                    "Issues".to_owned()
                })),
        );

        div()
            .relative()
            .h(px(56.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_between()
            .px_6()
            .bg(rgb(SIDEBAR))
            .border_b_1()
            .border_color(rgb(RULE))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        sans(div(), 20.)
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(TEXT))
                            .child(self.shell.screen.label()),
                    )
                    .child(sans(div(), 12.).text_color(rgb(MUTED)).child(subtitle)),
            )
            .child(right)
    }
}
