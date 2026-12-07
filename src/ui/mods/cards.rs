use super::super::*;

impl KnoxApp {
    #[allow(clippy::too_many_arguments)]
    pub(in crate::ui) fn render_mod_card_new(
        &self,
        item: &InstalledMod,
        enabled: bool,
        order: Option<usize>,
        index: usize,
        focus: &FocusHandle,
        tabbable: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let id = item.id.clone();
        let selected = self.mods.mod_selected.contains(&item.id);
        let detail_id = id.clone();
        let menu_id = id.clone();
        let toggle_id = id.clone();
        let up_id = id.clone();
        let down_id = id.clone();
        let can_up = enabled && order.is_some_and(|value| value > 0);
        let can_down = enabled
            && order.is_some_and(|value| {
                self.shell.session.list.as_ref().is_some_and(|list| value + 1 < list.mods.len())
            });
        let preview = self.mods.mod_covers.get(&item.id).cloned();
        let workshop_id = self.mod_workshop_id(item);
        let has_update =
            workshop_id.is_some_and(|id| self.mods.mod_updates.contains(&id.to_string()));
        let author = workshop_id
            .and_then(|id| self.mods.mod_creators.get(&id.to_string()).cloned())
            .or_else(|| item.author.clone())
            .unwrap_or_else(|| "Unknown author".to_owned());
        let has_config =
            self.config.config_mods.as_ref().is_some_and(|settings| {
                settings.options.iter().any(|option| option.mod_id == item.id)
            });
        let config_id = id.clone();
        let mut cover = card_cover(preview, &item.name, 40., 0x78162466);
        cover = cover.child(
            div()
                .absolute()
                .top_2()
                .left_2()
                .px_2()
                .py_1()
                .rounded(px(4.))
                .bg(rgba(0x060709e6))
                .child(mono(div(), 9.).text_color(rgb(TEXT)).child(if enabled {
                    order.map_or_else(
                        || format!("#{:03}", index),
                        |value| format!("#{:03}", value + 1),
                    )
                } else {
                    "Disabled".to_owned()
                })),
        );
        let mut badges = div().absolute().top_2().right_2().flex().items_center().gap_1();
        if !item.jars.is_empty() {
            badges = badges.child(badge("JAR", BADGE_JAR_FG, BADGE_JAR_BG));
        }
        badges = badges.child(badge(loader_label(item.loader), BADGE_LOADER_FG, BADGE_LOADER_BG));
        cover = cover.child(badges);
        if let Some(subscribers) =
            workshop_id.and_then(|id| self.mods.mod_subscribers.get(&id.to_string()).copied())
        {
            cover = cover.child(
                div()
                    .absolute()
                    .bottom_2()
                    .right_2()
                    .px_2()
                    .py_1()
                    .rounded(px(4.))
                    .bg(rgba(0x060709e6))
                    .child(
                        mono(div(), 9.)
                            .text_color(rgb(TEXT))
                            .child(format!("{} subscribers", compact(subscribers))),
                    ),
            );
        }
        if selected {
            cover = cover.child(
                div()
                    .absolute()
                    .bottom_2()
                    .left_2()
                    .size(px(22.))
                    .rounded_full()
                    .bg(rgb(BLUE))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(div(), 14.).text_color(rgb(INK)).child("check")),
            );
        }

        div()
            .id(("mod-card".into(), id.clone()))
            .tag({
                let key = format!("mod-card:{id}");
                move || key
            })
            .role(gpui_kit::Role::Button)
            .aria_label(format!(
                "{} mod {}",
                if selected { "Selected" } else { "Open details" },
                item.name
            ))
            .aria_selected(selected)
            .track_focus(focus)
            .interactive()
            .tab_stop(tabbable)
            .on_key_down(cx.listener({
                let key_id = id.clone();
                move |this, event: &KeyDownEvent, window, cx| {
                    let key = event.keystroke.key.as_str();
                    if !matches!(key, "left" | "right" | "up" | "down") {
                        return;
                    }
                    let Some(current) = this
                        .mods
                        .mod_visible
                        .iter()
                        .position(|entry| entry.as_str() == key_id.as_str())
                    else {
                        return;
                    };
                    let len = this.mods.mod_visible.len();
                    let step = grid_columns(window) as usize;
                    let next = match key {
                        "left" => current.checked_sub(1),
                        "right" => (current + 1 < len).then_some(current + 1),
                        "up" => current.checked_sub(step),
                        "down" => (current + step < len).then_some(current + step),
                        _ => None,
                    };
                    let Some(next) = next else {
                        return;
                    };
                    let target = this.mods.mod_visible[next].clone();
                    this.mods.mod_focus = Some(target.clone());
                    if let Some(handle) = this.mods.mod_handles.get(&target) {
                        window.focus(handle, cx);
                    }
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |this, event: &gpui_kit::ClickEvent, _, cx| {
                this.mods.mod_focus = Some(detail_id.clone());
                if event.modifiers().shift || !this.mods.mod_selected.is_empty() {
                    this.toggle_mod_selected(&detail_id, cx);
                } else {
                    this.open_mod_detail(detail_id.clone(), cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _, _, cx| {
                    if !this.menu_toggle_allowed() {
                        return;
                    }
                    let open = this.mods.mod_row_menu.as_deref() == Some(menu_id.as_str());
                    this.dismiss_menus(cx);
                    this.mods.mod_row_menu = if open { None } else { Some(menu_id.clone()) };
                    cx.notify();
                }),
            )
            .w_full()
            .flex()
            .flex_col()
            .justify_between()
            .rounded(px(8.))
            .bg(rgb(if selected { CARD_2 } else { CARD }))
            .border_1()
            .border_color(rgb(if selected { BLUE } else { RULE }))
            .hover(|el| el.border_color(rgb(BLUE)))
            .child(
                div().flex().flex_col().child(cover).child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .p_4()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_2()
                                .child(
                                    sans(div().truncate(), 14.)
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(TEXT))
                                        .child(item.name.clone()),
                                )
                                .when(item.version.is_some(), |el| {
                                    el.child(
                                        mono(div().flex_shrink_0(), 10.)
                                            .text_color(rgb(MUTED))
                                            .child(format!(
                                                "v{}",
                                                item.version.clone().unwrap_or_default()
                                            )),
                                    )
                                }),
                        )
                        .child(
                            sans(div().truncate(), 10.)
                                .text_color(rgb(MUTED))
                                .child(format!("by {author}")),
                        ),
                ),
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
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(compact_arrow(
                                "keyboard_arrow_up",
                                format!("{id}-up"),
                                can_up,
                                cx.listener(move |this, _, _, cx| {
                                    if let Ok(true) = this.shell.session.move_mod(&up_id, -1) {
                                        cx.notify();
                                    }
                                }),
                            ))
                            .child(compact_arrow(
                                "keyboard_arrow_down",
                                format!("{id}-down"),
                                can_down,
                                cx.listener(move |this, _, _, cx| {
                                    if let Ok(true) = this.shell.session.move_mod(&down_id, 1) {
                                        cx.notify();
                                    }
                                }),
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .relative()
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation()
                                    })
                                    .child(card_icon_button(
                                        "more_vert",
                                        ("mod-more", id.clone()),
                                        cx.listener({
                                            let menu_id = id.clone();
                                            move |this, _, _, cx| {
                                                if !this.menu_toggle_allowed() {
                                                    return;
                                                }
                                                let open = this.mods.mod_row_menu.as_deref()
                                                    == Some(menu_id.as_str());
                                                this.dismiss_menus(cx);
                                                this.mods.mod_row_menu =
                                                    if open { None } else { Some(menu_id.clone()) };
                                                cx.notify();
                                            }
                                        }),
                                    ))
                                    .when(
                                        self.mods.mod_row_menu.as_deref() == Some(id.as_str()),
                                        |el| {
                                            el.child(
                                                deferred(
                                                    div()
                                                        .absolute()
                                                        .right(px(0.))
                                                        .top(px(28.))
                                                        .w(px(216.))
                                                        .child(surface_in(
                                                            format!("menu-card-{id}"),
                                                            170,
                                                            -6.,
                                                            self.render_card_menu(item, cx),
                                                        )),
                                                )
                                                .with_priority(1),
                                            )
                                        },
                                    ),
                            )
                            .when(has_update, |el| {
                                let update_id = item
                                    .workshop_id
                                    .map_or_else(|| item.id.clone(), |id| id.to_string());
                                let update_title = item.name.clone();
                                el.child(
                                    sans(div(), 10.)
                                        .id(("mod-update".into(), id.clone()))
                                        .tag({
                                            let tag = format!("mod-update:{id}");
                                            move || tag
                                        })
                                        .interactive()
                                        .px_2()
                                        .py_1()
                                        .rounded(px(4.))
                                        .bg(rgb(BLUE))
                                        .text_color(rgb(INK))
                                        .hover(hover_dim)
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                            cx.stop_propagation()
                                        })
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.start_download(
                                                update_id.clone(),
                                                update_title.clone(),
                                                cx,
                                            );
                                        }))
                                        .child("Update"),
                                )
                            })
                            .when(has_config, |el| {
                                el.child(card_icon_button(
                                    "tune",
                                    ("mod-config", config_id.clone()),
                                    cx.listener(move |this, _, _, cx| {
                                        this.load_config_silent();
                                        this.config.config_tab = ConfigTab::Mod(config_id.clone());
                                        this.go(Screen::Config, cx);
                                    }),
                                ))
                            })
                            .child(
                                div()
                                    .id(format!("mod-switch-wrap-{toggle_id}"))
                                    .tag({
                                        let tag = format!("mod-switch:{toggle_id}");
                                        move || tag
                                    })
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation()
                                    })
                                    .on_click(|_, _, cx| cx.stop_propagation())
                                    .child(
                                        Switch::new(("card-toggle".into(), toggle_id.clone()))
                                            .checked(enabled)
                                            .accessibility_label(item.name.clone())
                                            .tooltip(item.name.clone())
                                            .on_click(cx.listener(
                                                move |this, checked: &bool, _, cx| {
                                                    match this
                                                        .shell
                                                        .session
                                                        .toggle(&toggle_id, *checked)
                                                    {
                                                        Ok(()) => this.message(
                                                            "Updated the active profile",
                                                            cx,
                                                        ),
                                                        Err(error) => {
                                                            this.fail("Toggle failed", &error, cx)
                                                        }
                                                    }
                                                },
                                            )),
                                    ),
                            ),
                    ),
            )
    }

    pub(in crate::ui) fn render_card_menu(
        &self,
        item: &InstalledMod,
        cx: &mut Context<Self>,
    ) -> Div {
        let id = item.id.clone();
        let detail_id = id.clone();
        let folder = item.dir.clone();
        let remove_local = folder.clone();
        let remove_name = if item.name.is_empty() { item.id.clone() } else { item.name.clone() };
        let workshop = item.workshop_id;
        let copy_workshop = workshop.map(|value| value.to_string());
        let remove_workshop = copy_workshop.clone();
        let mut menu = div()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .flex()
            .flex_col()
            .gap_1()
            .p_1()
            .rounded(px(6.))
            .border_1()
            .border_color(rgb(RULE))
            .bg(rgb(CARD))
            .shadow_md()
            .overflow_hidden()
            .child(menu_item(
                "menu",
                "info",
                "View mod details",
                false,
                cx.listener(move |this, _, _, cx| {
                    this.open_mod_detail(detail_id.clone(), cx);
                    this.mods.mod_row_menu = None;
                }),
            ))
            .child(menu_item("menu", "folder_open", "Open mod folder", false, move |_, _, _| {
                open_with_desktop(&folder);
            }))
            .when(workshop.is_some(), |el| {
                el.child(menu_item(
                    "menu",
                    "open_in_new",
                    "View on Workshop",
                    false,
                    move |_, _, _| {
                        if let Some(id) = workshop {
                            workshop::open_external(&workshop::page_url(&id.to_string()));
                        }
                    },
                ))
            })
            .when(copy_workshop.is_some(), |el| {
                let copy_value = copy_workshop.clone().unwrap_or_default();
                el.child(menu_item(
                    "menu",
                    "content_copy",
                    "Copy Workshop ID",
                    false,
                    cx.listener(move |this, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(copy_value.clone()));
                        this.mods.mod_row_menu = None;
                        this.message(format!("Copied Workshop ID {copy_value}"), cx);
                    }),
                ))
            });
        if let Some(workshop_id) = remove_workshop {
            let remove_name = remove_name.clone();
            menu = menu.child(menu_divider());
            menu = menu.child(menu_item(
                "menu",
                "delete",
                "Uninstall",
                true,
                cx.listener(move |this, _, _, cx| {
                    this.confirm_uninstall(
                        workshop_id.clone(),
                        &remove_name,
                        None,
                        "Uninstalled",
                        "Uninstall failed",
                        false,
                        cx,
                    );
                }),
            ));
        } else {
            let remove_name = remove_name.clone();
            menu = menu.child(menu_divider());
            menu = menu.child(menu_item(
                "menu",
                "delete",
                "Uninstall",
                true,
                cx.listener(move |this, _, _, cx| {
                    this.confirm_uninstall(
                        id.clone(),
                        &remove_name,
                        Some(remove_local.clone()),
                        "Uninstalled",
                        "Uninstall failed",
                        false,
                        cx,
                    );
                }),
            ));
        }
        menu
    }
}
