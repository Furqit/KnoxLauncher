use super::*;

mod downloads;
mod sidebar;
mod topbar;
mod update;

impl KnoxApp {
    pub fn new() -> Self {
        let mut session = if false { Session::discover() } else { Session::blank() };
        let steamcmd_path = crate::steamcmd::detect(&session.settings);
        let detected_loaders =
            session.install.as_ref().map(crate::loaders::detect).unwrap_or_default();
        let setup_needed = !session.settings.setup_done;
        let _ = session.import_game_profiles();
        let status = if !false {
            "Scanning...".to_owned()
        } else if session.install.is_none() {
            "No install found".to_owned()
        } else if session.report.issues.is_empty() {
            "Launcher operational".to_owned()
        } else {
            let blocks = session
                .report
                .issues
                .iter()
                .filter(|issue| issue.severity == Severity::Block)
                .count();
            format!("{blocks} checks need attention")
        };
        let mut app = Self {
            session,
            status,
            settings_flash: None,
            screen: if setup_needed { Screen::Setup } else { Screen::Mods },
            mod_status: ModStatus::All,
            source: ModSource::All,
            mod_type: ModType::Any,
            mod_row_menu: None,
            mod_sort: ModSort::LoadOrder,
            detail: None,
            detail_disk: None,
            hovered: std::collections::HashSet::new(),
            menu_guard: None,
            blocked_dialog: false,
            blocked_rows: Vec::new(),
            blocked_fade_seq: 0,
            download: None,
            download_open: false,
            download_queue: Vec::new(),
            download_done: Vec::new(),
            download_seq: 0,
            downloads_open: false,
            profile_dialog: None,
            profile_rename: None,
            profile_share: None,
            profile_share_input: None,
            profile_actions: None,
            confirm: None,
            dialog_focus: None,
            dialog_key: None,
            profile_copy: true,
            profile_input: None,
            settings_game_input: None,
            settings_cache_input: None,
            filters_open: false,
            mod_sort_menu: false,
            mod_jar: None,
            mod_config: None,
            mod_show_disabled: true,
            browse_pending: BrowseFilters::default(),
            browse_categories: Vec::new(),
            browse_stream: Vec::new(),
            browse_stream_page: 1,
            browse_stream_key: String::new(),
            mod_pending: ModFilters::default(),
            browse_query: String::new(),
            browse_search_seq: 0,
            browse_last_fetched: String::new(),
            browse_generation: 0,
            browse_previews: std::collections::HashSet::new(),
            browse_images: std::collections::HashMap::new(),
            browse_detail_loading: None,
            browse_installed: std::collections::HashSet::new(),
            browse_updates: std::collections::HashSet::new(),
            browse_input: None,
            browse_sub: None,
            browse_sort: workshop::Sort::Trending,
            browse_items: workshop::load_browse_cache().map_or_else(Vec::new, |cache| cache.items),
            browse_total: 0,
            browse_page: 1,
            browse_category: None,
            browse_build: None,
            browse_sort_open: false,
            browse_filters_open: false,
            browse_days: None,
            browse_bytecode: None,
            browse_compatible: false,
            browse_deps: false,
            browse_hide_installed: false,
            browse_loading: false,
            grid_generation: 0,
            scanning: false,
            discovery_started: false,
            busy: None,
            profile_menu: false,
            browse_open: None,
            mod_input: None,
            mod_sub: None,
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
            quickfix_open: false,
            focus_key: None,
            return_focus: None,
            steamcmd_path,
            steamcmd_installing: false,
            steamcmd_progress: 0.0,
            steamcmd_stage: String::new(),
            detected_loaders,
            mod_recent: std::collections::HashMap::new(),
            mod_categories: Vec::new(),
            mod_updates_only: false,
            mod_tags: std::collections::HashMap::new(),
            mod_covers: std::collections::HashMap::new(),
            mod_updates: std::collections::HashSet::new(),
            mod_subscribers: std::collections::HashMap::new(),
            mod_updates_checked: false,
            mod_updates_seq: 0,
            setup_step: 0,
            setup_progress: 0.0,
            setup_prev_progress: 0.0,
            setup_seq: 0,
            setup_started: false,
            game_running: false,
            game_pid: None,
            game_watch_started: false,
            update: UpdateUi::Idle,
            update_seq: 0,
            update_started: false,
        };
        app.refresh_session_caches();
        app
    }

    pub(in crate::ui) fn message(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        self.status = text.into();
        cx.notify();
    }

    pub(in crate::ui) fn flash(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        let text = text.into();
        self.settings_flash = Some(text.clone());
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(1800)).await;
            let _ = this.update(cx, |this, cx| {
                if this.settings_flash.as_deref() == Some(text.as_str()) {
                    this.settings_flash = None;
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
        self.message(format!("{label}: {error}"), cx);
    }

    pub(in crate::ui) fn go(&mut self, screen: Screen, cx: &mut Context<Self>) {
        if screen == Screen::Settings {
            self.refresh_session_caches();
        } else if screen == Screen::Mods {
            self.refresh_mod_caches();
            self.refresh_browse_caches();
        }
        self.screen = screen;
        self.settings_flash = None;
        if screen == Screen::Config {
            self.status = "Config loaded".to_owned();
            self.load_config(cx);
        }
        let blocks = self
            .session
            .report
            .issues
            .iter()
            .filter(|issue| issue.severity == Severity::Block)
            .count();
        self.status = if self.session.install.is_none() {
            "No install found".to_owned()
        } else if blocks == 0 {
            "Ready".to_owned()
        } else {
            format!("{blocks} checks need attention")
        };
        cx.notify();
    }
}
