use super::*;

mod downloads;
mod loader_updates;
mod sidebar;
mod topbar;
mod update;

impl KnoxApp {
    pub fn new() -> Self {
        let session = if false { Session::discover() } else { Session::blank() };
        let steamcmd_path = crate::steamcmd::detect(&session.profile.settings);
        let detected_loaders = session.loaders.clone();
        let setup_needed = !session.profile.settings.setup_done;
        let status = if !false {
            "Scanning...".to_owned()
        } else if session.detection.install.is_none() {
            "No install found".to_owned()
        } else if session.report.issues.is_empty() {
            "Launcher operational".to_owned()
        } else {
            let issues = session.report.issues.len();
            format!("{} attention", counted(issues, "issue needs", "issues need"))
        };
        let mut app = Self {
            browse: BrowseState {
                browse_filters: BrowseFilters::default(),
                browse_pending: None,
                browse_stream: Vec::new(),
                browse_stream_page: 1,
                browse_stream_first: 1,
                browse_stream_key: String::new(),
                browse_query: String::new(),
                browse_search_seq: 0,
                browse_last_fetched: String::new(),
                browse_generation: 0,
                browse_previews: std::collections::HashMap::new(),
                browse_images: std::collections::HashMap::new(),
                browse_blocks: Vec::new(),
                browse_detail_loading: None,
                browse_updates: std::collections::HashSet::new(),
                browse_input: None,
                browse_sub: None,
                browse_sort: workshop::Sort::Popular,
                browse_items: Vec::new(),
                browse_focus: None,
                browse_handles: std::collections::HashMap::new(),
                browse_visible: Vec::new(),
                browse_total: 0,
                browse_page: 1,
                browse_sort_open: false,
                browse_prefetching: false,
                browse_filters_open: false,
                browse_loading: false,
                browse_open: None,
            },
            config: ConfigState {
                config_game: None,
                config_mods: None,
                config_query: String::new(),
                config_input: None,
                config_sub: None,
                config_focus: None,
                config_error: None,
                config_edit: None,
                config_tab: ConfigTab::Game,
                config_value_input: None,
                config_resolution_select: None,
                config_resolution_sub: None,
            },
            downloads: DownloadsState {
                download: None,
                download_queue: std::collections::VecDeque::new(),
                download_done: Vec::new(),
                download_seq: 0,
                downloads_open: false,
                steamcmd_path,
                steamcmd_installing: false,
                steamcmd_progress: 0.0,
                steamcmd_stage: String::new(),
            },
            mods: ModsState {
                mod_filters: ModFilters::default(),
                mod_pending: None,
                mod_row_menu: None,
                mod_selected: std::collections::HashSet::new(),
                mod_visible: Vec::new(),
                mod_search: std::collections::HashMap::new(),
                mod_query: String::new(),
                mod_view: None,
                mod_generation: 0,
                enabled_count: 0,
                enabled_ids: std::collections::HashSet::new(),
                profile_jars: std::collections::HashMap::new(),
                session_revision: 0,
                mod_profile_only: true,
                mod_sort: ModSort::LoadOrder,
                mod_focus: None,
                mod_handles: std::collections::HashMap::new(),
                detail: None,
                detail_disk: None,
                workshop_link_hover: None,
                blocked_dialog: false,
                blocked_rows: Vec::new(),
                blocked_fade_seq: 0,
                issues_expanded: std::collections::HashSet::new(),
                filters_open: false,
                mod_sort_menu: false,
                install_menu: false,
                install_busy: None,
                grid_generation: 0,
                scanning: false,
                mod_input: None,
                mod_sub: None,
                mod_recent: std::collections::HashMap::new(),
                mod_tags: std::collections::HashMap::new(),
                mod_covers: std::collections::HashMap::new(),
                mod_creators: std::collections::HashMap::new(),
                mod_workshop_details: std::collections::HashMap::new(),
                mod_matched: std::collections::HashMap::new(),
                mod_images: std::collections::HashMap::new(),
                mod_matches_loaded: false,
                mod_matches_checked: false,
                mod_updates: std::collections::HashSet::new(),
                mod_subscribers: std::collections::HashMap::new(),
                mod_updates_checked: false,
                mod_updates_failed: false,
                mod_updates_seq: 0,
            },
            profiles: ProfilesState {
                profile_dialog: None,
                profile_rename: None,
                profile_share: None,
                profile_share_input: None,
                profile_download: crate::ui::profiles::load_pending_download().and_then(
                    |(profile_id, code)| {
                        let share = crate::profiles::decode_share(&code).ok()?;
                        Some(ProfileDownload { profile_id, name: share.name.clone(), share })
                    },
                ),
                profile_download_resumed: false,
                profile_actions: None,
                profile_copy: false,
                profile_input: None,
                profile_menu: false,
            },
            setup: SetupState {
                setup_step: 0,
                setup_progress: 0.0,
                setup_prev_progress: 0.0,
                setup_seq: 0,
                setup_started: false,
            },
            shell: ShellState {
                session,
                status,
                toast: None,
                toast_seq: 0,
                screen: if setup_needed { Screen::Setup } else { Screen::Mods },
                menu_guard: None,
                confirm: None,
                dialog_focus: None,
                dialog_key: None,
                settings_game_input: None,
                settings_cache_input: None,
                discovery_started: false,
                quickfix_open: false,
                return_focus: None,
                detected_loaders,
                workshop_index: crate::mods::WorkshopIndex::default(),
                game_running: false,
                game_pid: None,
                launched_pid: None,
                game_watch_started: false,
            },
            updates: UpdatesState {
                update: crate::update::take_failure()
                    .map_or(UpdateUi::Idle, |message| UpdateUi::Failed { message }),
                update_seq: 0,
                update_started: false,
                update_checked_at: 0,
                loader_updates: Vec::new(),
                loader_updates_loading: false,
                loader_update_seq: 0,
                loader_updates_checked_at: 0,
            },
        };
        app.refresh_session_caches();
        app
    }

    pub(in crate::ui) fn message(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        self.show_toast(ToastKind::Info, text, cx);
    }

    pub(in crate::ui) fn warn(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        self.show_toast(ToastKind::Warning, text, cx);
    }

    pub(in crate::ui) fn show_toast(
        &mut self,
        kind: ToastKind,
        text: impl Into<String>,
        cx: &mut Context<Self>,
    ) {
        self.shell.toast_seq = self.shell.toast_seq.wrapping_add(1);
        let seq = self.shell.toast_seq;
        let transient = kind != ToastKind::Error;
        self.shell.toast = Some(Toast { seq, message: text.into(), kind });
        cx.notify();
        if !transient {
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(6)).await;
            let _ = this.update(cx, |this, cx| {
                if this.shell.toast.as_ref().is_some_and(|toast| toast.seq == seq) {
                    this.shell.toast = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(in crate::ui) fn fail(
        &mut self,
        label: &str,
        error: &impl std::fmt::Display,
        cx: &mut Context<Self>,
    ) {
        self.show_toast(ToastKind::Error, format!("{label}: {error}"), cx);
    }

    pub(in crate::ui) fn go(&mut self, screen: Screen, cx: &mut Context<Self>) {
        if screen != Screen::Mods && !self.mods.mod_selected.is_empty() {
            self.clear_mod_selection(cx);
        }
        if screen == Screen::Settings {
            self.refresh_session_caches();
        } else if screen == Screen::Mods {
            self.refresh_mod_caches();
            self.refresh_browse_caches();
            self.mods.mod_updates_failed = false;
        } else if screen == Screen::Browse {
            self.refresh_browse_caches();
            if self.browse.browse_items.is_empty() && !self.browse.browse_loading {
                self.fetch_browse(cx);
            }
        }
        self.shell.screen = screen;
        if screen == Screen::Config {
            self.load_config(cx);
        }
        let blocks = self.shell.session.report.issues.len();
        self.shell.status = if self.shell.session.detection.install.is_none() {
            "No install found".to_owned()
        } else if blocks == 0 {
            "Ready".to_owned()
        } else {
            format!("{} attention", counted(blocks, "issue needs", "issues need"))
        };
        cx.notify();
    }
}
