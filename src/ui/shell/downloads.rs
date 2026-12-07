use super::super::*;

impl KnoxApp {
    pub(in crate::ui) fn render_downloads_popover(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let profile_ids = self
            .profiles
            .profile_download
            .as_ref()
            .map_or(&[][..], |profile| profile.share.workshop_ids.as_slice());
        let is_profile = |id: &str| profile_ids.iter().any(|known| known == id);
        let active = usize::from(self.profiles.profile_download.is_some())
            + usize::from(self.downloads.steamcmd_installing)
            + self.downloads.download.as_ref().is_some_and(|download| !is_profile(&download.id))
                as usize;
        let queued =
            self.downloads.download_queue.iter().filter(|(id, _, _)| !is_profile(id)).count();
        let done_visible = self.downloads.download_done.iter().any(|(id, _, _)| !is_profile(id));
        let size_of = |id: &str| {
            self.browse
                .browse_items
                .iter()
                .find(|item| item.id == id)
                .map_or(0, |item| item.file_size)
        };
        let mut panel = div()
            .id("downloads-popover")
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .flex()
            .flex_col()
            .rounded(px(6.))
            .border_1()
            .border_color(rgb(RULE))
            .bg(rgb(CARD))
            .shadow_md()
            .max_h(px(480.))
            .overflow_y_scroll()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .bg(rgb(SIDEBAR))
                    .border_b_1()
                    .border_color(rgb(RULE))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .min_w_0()
                            .child(icon(div(), 16.).text_color(rgb(ACCENT)).child("downloading"))
                            .child(
                                sans(div(), 13.)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(TEXT))
                                    .child("Downloads"),
                            )
                            .child(
                                mono(div(), 10.)
                                    .text_color(rgb(MUTED))
                                    .child(format!("{active} active \u{00b7} {queued} queued")),
                            ),
                    )
                    .when(done_visible, |el| {
                        el.child(
                            sans(div(), 10.)
                                .id("downloads-clear")
                                .tag(|| "downloads-clear".to_string())
                                .interactive()
                                .text_color(rgb(ACCENT))
                                .hover(|el| el.opacity(0.8))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.downloads.download_done.clear();
                                    cx.notify();
                                }))
                                .child("Clear completed"),
                        )
                    }),
            );

        if let Some(profile) = self.profiles.profile_download.as_ref() {
            let total = profile.share.workshop_ids.len();
            let mut done = 0;
            for id in &profile.share.workshop_ids {
                if self.workshop_installed(id) {
                    done += 1;
                }
            }
            let pct = if total == 0 { 1.0 } else { done as f32 / total as f32 };
            let waiting = done < total;
            panel = panel.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_3()
                    .border_b_1()
                    .border_color(rgb(RULE))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .min_w_0()
                                    .child(
                                        sans(div().truncate(), 12.)
                                            .text_color(rgb(TEXT))
                                            .child(format!("Importing {}", profile.name)),
                                    )
                                    .child(mono(div(), 9.).text_color(rgb(MUTED)).child(format!(
                                        "{done} / {}",
                                        counted(total, "Workshop item", "Workshop items")
                                    ))),
                            )
                            .child(if waiting {
                                let cancel = cx.listener(|this, _, _, cx| {
                                    this.cancel_profile_download(cx);
                                });
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .flex_shrink_0()
                                    .child(spinner("profile-download-spinner", 16., ACCENT))
                                    .child(
                                        div()
                                            .id("profile-download-cancel")
                                            .tag(|| "profile-download-cancel".to_string())
                                            .role(gpui_kit::Role::Button)
                                            .aria_label("Cancel profile import")
                                            .interactive()
                                            .w(px(24.))
                                            .h(px(24.))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .rounded(px(4.))
                                            .text_color(rgb(MUTED))
                                            .hover(hover_icon)
                                            .on_click(cancel)
                                            .child(icon(div(), 15.).child("close")),
                                    )
                                    .into_any_element()
                            } else {
                                icon(div(), 16.)
                                    .text_color(rgb(SAFE))
                                    .child("check_circle")
                                    .into_any_element()
                            }),
                    )
                    .child(
                        div()
                            .h(px(6.))
                            .w_full()
                            .rounded_full()
                            .bg(rgb(HOVER))
                            .overflow_hidden()
                            .child(
                                div()
                                    .h_full()
                                    .w(gpui_kit::relative(pct))
                                    .rounded_full()
                                    .bg(rgb(if waiting { BLUE } else { SAFE })),
                            ),
                    ),
            );
        }

        if self.downloads.steamcmd_installing {
            let pct = self.downloads.steamcmd_progress.clamp(0.0, 1.0);
            let stage = if self.downloads.steamcmd_stage.is_empty() {
                "Installing SteamCMD".to_owned()
            } else if pct > 0.0 {
                format!("{} {:.0}%", self.downloads.steamcmd_stage, pct * 100.0)
            } else {
                self.downloads.steamcmd_stage.clone()
            };
            panel = panel.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_3()
                    .border_b_1()
                    .border_color(rgb(RULE))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                sans(div().truncate(), 12.).text_color(rgb(TEXT)).child("SteamCMD"),
                            )
                            .child(spinner("steamcmd-install-spinner", 16., ACCENT)),
                    )
                    .child(sans(div(), 10.).text_color(rgb(MUTED)).child(stage))
                    .child(
                        div()
                            .h(px(6.))
                            .w_full()
                            .rounded_full()
                            .bg(rgb(HOVER))
                            .overflow_hidden()
                            .child(
                                div()
                                    .h_full()
                                    .w(gpui_kit::relative(if pct > 0.0 { pct } else { 0.35 }))
                                    .relative()
                                    .overflow_hidden()
                                    .rounded_full()
                                    .bg(rgb(BLUE)),
                            ),
                    ),
            );
        }

        if let Some(download) = self.downloads.download.as_ref()
            && !is_profile(&download.id)
        {
            let pct = percent(download.done, download.total);
            let paused_ui = download.paused_ui;
            panel = panel.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_3()
                    .border_b_1()
                    .border_color(rgb(RULE))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .min_w_0()
                                    .child(
                                        sans(div().truncate(), 12.)
                                            .text_color(rgb(TEXT))
                                            .child(download.title.clone()),
                                    )
                                    .when_some(download.stage.clone(), |el, stage| {
                                        el.child(
                                            sans(div(), 10.).text_color(rgb(MUTED)).child(stage),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .flex_shrink_0()
                                    .when(download.pausable, |el| {
                                        el.child(
                                            div()
                                                .id("downloads-pause")
                                                .tag(|| "downloads-pause".to_string())
                                                .role(gpui_kit::Role::Button)
                                                .aria_label(if paused_ui {
                                                    "Resume download"
                                                } else {
                                                    "Pause download"
                                                })
                                                .interactive()
                                                .w(px(24.))
                                                .h(px(24.))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .rounded(px(4.))
                                                .text_color(rgb(MUTED))
                                                .hover(hover_icon)
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    if let Some(download) =
                                                        this.downloads.download.as_mut()
                                                    {
                                                        download.paused_ui = !download.paused_ui;
                                                        download.paused.store(
                                                            download.paused_ui,
                                                            Ordering::SeqCst,
                                                        );
                                                    }
                                                    cx.notify();
                                                }))
                                                .child(icon(div(), 15.).child(if paused_ui {
                                                    "play_arrow"
                                                } else {
                                                    "pause"
                                                })),
                                        )
                                    })
                                    .child(
                                        div()
                                            .id("downloads-cancel")
                                            .tag(|| "downloads-cancel".to_string())
                                            .role(gpui_kit::Role::Button)
                                            .aria_label("Cancel download")
                                            .interactive()
                                            .w(px(24.))
                                            .h(px(24.))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .rounded(px(4.))
                                            .text_color(rgb(MUTED))
                                            .hover(hover_icon)
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                let path = if let Some(download) =
                                                    this.downloads.download.as_mut()
                                                {
                                                    if download.cancel.load(Ordering::SeqCst) {
                                                        return;
                                                    }
                                                    download.cancel.store(true, Ordering::SeqCst);
                                                    download.stage =
                                                        Some("Cancelling...".to_owned());
                                                    crate::ui::downloads::steam_cancel_path(
                                                        download.seq,
                                                    )
                                                } else {
                                                    return;
                                                };
                                                let _ = std::fs::write(path, b"cancel");
                                                this.message("Cancelling download", cx);
                                                cx.notify();
                                            }))
                                            .child(icon(div(), 15.).child("close")),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .h(px(6.))
                            .w_full()
                            .rounded_full()
                            .bg(rgb(HOVER))
                            .overflow_hidden()
                            .child(
                                div()
                                    .h_full()
                                    .w(gpui_kit::relative(pct as f32 / 100.0))
                                    .relative()
                                    .overflow_hidden()
                                    .rounded_full()
                                    .bg(rgb(if paused_ui { ACCENT } else { BLUE })),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(mono(div(), 10.).text_color(rgb(MUTED)).child(format!(
                                "{} / {} \u{00b7} {}/s",
                                size_text(download.done),
                                if download.total > 0 {
                                    size_text(download.total)
                                } else {
                                    "--".to_owned()
                                },
                                size_text(download.speed as u64)
                            )))
                            .child(mono(div(), 10.).text_color(rgb(ACCENT)).child(if paused_ui {
                                "Paused".to_owned()
                            } else {
                                format!("{pct:.0}%")
                            })),
                    ),
            );
        }

        for (queued_index, (id, title, _)) in self.downloads.download_queue.iter().enumerate() {
            if is_profile(id) {
                continue;
            }
            let size = size_of(id);
            panel = panel.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .p_3()
                    .border_b_1()
                    .border_color(rgb(RULE))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .min_w_0()
                            .child(
                                sans(div().truncate(), 12.)
                                    .text_color(rgb(TEXT))
                                    .child(title.clone()),
                            )
                            .child(mono(div(), 9.).text_color(rgb(MUTED)).child(format!(
                                "Queued \u{00b7} {} \u{00b7} ID {id}",
                                size_text(size)
                            ))),
                    )
                    .child(
                        div()
                            .id(("downloads-drop".into(), id.clone()))
                            .tag(move || format!("downloads-drop:{id}"))
                            .role(gpui_kit::Role::Button)
                            .aria_label("Remove from queue")
                            .interactive()
                            .w(px(24.))
                            .h(px(24.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(4.))
                            .text_color(rgb(MUTED))
                            .hover(hover_icon)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if queued_index < this.downloads.download_queue.len() {
                                    this.downloads.download_queue.remove(queued_index);
                                }
                                cx.notify();
                            }))
                            .child(icon(div(), 15.).child("close")),
                    ),
            );
        }

        for (id, title, ok) in &self.downloads.download_done {
            if is_profile(id) {
                continue;
            }
            let size = size_of(id);
            panel = panel.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .p_3()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .min_w_0()
                            .child(
                                sans(div().truncate(), 12.)
                                    .text_color(rgb(TEXT))
                                    .child(title.clone()),
                            )
                            .child(mono(div(), 9.).text_color(rgb(MUTED)).child(
                                if id == "steamcmd" {
                                    if *ok { "Installed".to_owned() } else { "Failed".to_owned() }
                                } else {
                                    format!(
                                        "{} \u{00b7} {} \u{00b7} ID {id}",
                                        if *ok { "Completed" } else { "Failed" },
                                        size_text(size)
                                    )
                                },
                            )),
                    )
                    .child(
                        icon(div(), 16.)
                            .text_color(rgb(if *ok { SAFE } else { RUST }))
                            .child(if *ok { "check_circle" } else { "error" }),
                    ),
            );
        }
        panel
    }
}
