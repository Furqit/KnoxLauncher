use super::super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum IssueGroup {
    MissingMods,
    Loader,
    Requirements,
    Conflicts,
    Duplicates,
    LoadOrder,
    LauncherData,
}

impl IssueGroup {
    pub(super) const ORDER: [Self; 7] = [
        Self::MissingMods,
        Self::Loader,
        Self::Requirements,
        Self::Conflicts,
        Self::Duplicates,
        Self::LoadOrder,
        Self::LauncherData,
    ];

    pub(super) fn key(self) -> &'static str {
        match self {
            Self::MissingMods => "missing-mods",
            Self::Loader => "loader",
            Self::Requirements => "requirements",
            Self::Conflicts => "conflicts",
            Self::Duplicates => "duplicate-ids",
            Self::LoadOrder => "load-order",
            Self::LauncherData => "launcher-data",
        }
    }

    pub(super) fn title(self) -> &'static str {
        match self {
            Self::MissingMods => "Missing mods",
            Self::Loader => "Loader issues",
            Self::Requirements => "Missing requirements",
            Self::Conflicts => "Conflicts",
            Self::Duplicates => "Duplicate IDs",
            Self::LoadOrder => "Load order",
            Self::LauncherData => "Launcher data",
        }
    }

    pub(super) fn block(self) -> bool {
        matches!(self, Self::MissingMods | Self::Loader | Self::Requirements | Self::Conflicts)
    }

    pub(super) fn resolvable(self) -> bool {
        !matches!(self, Self::Duplicates | Self::LauncherData)
    }

    pub(super) fn from_kind(kind: &IssueKind) -> Self {
        match kind {
            IssueKind::MissingMod { .. } => Self::MissingMods,
            IssueKind::MissingLoader { .. } | IssueKind::LoaderMismatch { .. } => Self::Loader,
            IssueKind::MissingRequirement { .. } => Self::Requirements,
            IssueKind::Incompatible { .. } => Self::Conflicts,
            IssueKind::DuplicateId { .. } => Self::Duplicates,
            IssueKind::LoadOrder { .. } => Self::LoadOrder,
        }
    }
}

pub(super) fn group_header(
    group: IssueGroup,
    count: usize,
    expanded: bool,
    cx: &mut Context<KnoxApp>,
) -> Stateful<Div> {
    let key = group.key();
    let block = group.block();
    div()
        .id(format!("issue-group-{key}"))
        .tag(move || format!("issue-group:{key}"))
        .role(gpui_kit::Role::Button)
        .aria_label(format!("{}, {count} {}", group.title(), if block { "Block" } else { "Warn" }))
        .interactive()
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .px_4()
        .py_3()
        .border_b_1()
        .border_color(rgb(RULE))
        .cursor_pointer()
        .hover(hover_surface)
        .on_click(cx.listener(move |this, _, _, cx| {
            if !this.issues_expanded.remove(key) {
                this.issues_expanded.insert(key.to_owned());
            }
            cx.notify();
        }))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .min_w_0()
                .child(icon(div(), 15.).text_color(rgb(MUTED)).child(if expanded {
                    "expand_more"
                } else {
                    "chevron_right"
                }))
                .child(
                    sans(div().truncate(), 12.)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(TEXT))
                        .child(group.title()),
                )
                .child(
                    mono(div().flex_shrink_0(), 9.)
                        .text_color(rgb(if block { ACCENT } else { MUTED }))
                        .child(format!("{count} {}", if block { "Block" } else { "Warn" })),
                ),
        )
        .when(group.resolvable(), |el| {
            el.child(
                div()
                    .id(format!("resolve-group-{key}"))
                    .tag(move || format!("resolve-issue-group:{key}"))
                    .role(gpui_kit::Role::Button)
                    .aria_label(format!("Resolve {}", group.title()))
                    .interactive()
                    .px_2()
                    .py_1()
                    .rounded(px(4.))
                    .bg(rgb(CARD_2))
                    .text_color(rgb(TEXT))
                    .hover(hover_surface)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.resolve_issue_group(group, cx);
                    }))
                    .child(sans(div(), 10.).child("Resolve")),
            )
        })
}
