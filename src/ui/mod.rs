use std::path::{Path, PathBuf};
use std::process::ExitStatus;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::activefile::ActiveList;
use crate::app::Session;
use crate::model::{Install, InstallSource, LoaderKind, Platform};
use crate::mods::InstalledMod;
use crate::steamcmd;
use crate::update;
use crate::validate::{IssueKind, Severity};
use crate::workshop;
use gpui_kit::Focusable as _;
use gpui_kit::base::animation::cubic_bezier;
use gpui_kit::base::motion::{Presence, Transition};
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::searchable_list::SearchableVec;
use gpui_kit::component::select::SelectState;
use gpui_kit::component::switch::Switch;
use gpui_kit::{
    Animation, AnimationExt as _, ClipboardItem, Context, Div, FocusHandle, FontWeight,
    KeyDownEvent, MouseButton, ObjectFit, Render, Stateful, Window, deferred, div, ease_in_out,
    ease_out_quint, img, linear_color_stop, linear_gradient, prelude::*, px, rgb, rgba,
};

mod browse;
mod config_screen;
mod downloads;
mod launch;
mod mods;
mod overlays;
mod profiles;
mod settings_screen;
mod setup;
mod shell;
mod workshop_body;
mod workshop_detail;

mod chrome;
mod elements;
mod helpers;
mod render;
mod theme;
mod widgets;

use elements::*;
use helpers::*;
pub use theme::init_kit;
use theme::*;
use widgets::*;

enum BrowseToggle {
    Compatible,
    Deps,
    HideInstalled,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct BrowseFilters {
    build: Option<&'static str>,
    categories: Vec<&'static str>,
    days: Option<u64>,
    bytecode: Option<bool>,
    compatible: bool,
    deps: bool,
    hide_installed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ModFilters {
    status: ModStatus,
    source: ModSource,
    loader: ModType,
    categories: Vec<&'static str>,
    updates_only: bool,
    jar: Option<bool>,
    config: Option<bool>,
    show_disabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ModViewKey {
    query: String,
    sort: ModSort,
    status: ModStatus,
    source: ModSource,
    loader: ModType,
    categories: Vec<&'static str>,
    updates_only: bool,
    jar: Option<bool>,
    config: Option<bool>,
    show_disabled: bool,
    profile_only: bool,
    generation: u64,
}

impl Default for ModFilters {
    fn default() -> Self {
        Self {
            status: ModStatus::All,
            source: ModSource::All,
            loader: ModType::Any,
            categories: Vec::new(),
            updates_only: false,
            jar: None,
            config: None,
            show_disabled: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModStatus {
    All,
    Enabled,
    Disabled,
}

impl ModStatus {
    const ALL: [Self; 3] = [Self::All, Self::Enabled, Self::Disabled];

    fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Enabled => "Enabled",
            Self::Disabled => "Disabled",
        }
    }

    fn keeps(self, enabled: bool) -> bool {
        match self {
            Self::All => true,
            Self::Enabled => enabled,
            Self::Disabled => !enabled,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModSource {
    All,
    Workshop,
    Local,
}

impl ModSource {
    const ALL: [Self; 3] = [Self::All, Self::Workshop, Self::Local];

    fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Workshop => "Workshop",
            Self::Local => "Local",
        }
    }

    fn keeps(self, item: &InstalledMod, index: &crate::mods::WorkshopIndex) -> bool {
        match self {
            Self::All => true,
            Self::Workshop => index.workshop_for(&item.id).is_some(),
            Self::Local => index.workshop_for(&item.id).is_none(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModSort {
    LoadOrder,
    Name,
    Recent,
}

impl ModSort {
    const ALL: [Self; 3] = [Self::LoadOrder, Self::Name, Self::Recent];

    fn label(self) -> &'static str {
        match self {
            Self::LoadOrder => "Load order",
            Self::Name => "Name (A-Z)",
            Self::Recent => "Recently updated",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModType {
    Any,
    Vanilla,
    ZombieBuddy,
    Avrix,
    Leaf,
}

impl ModType {
    const ALL: [Self; 5] = [Self::Any, Self::Vanilla, Self::ZombieBuddy, Self::Leaf, Self::Avrix];

    fn label(self) -> &'static str {
        match self {
            Self::Any => "Any loader",
            Self::Vanilla => "Vanilla",
            Self::ZombieBuddy => "ZombieBuddy",
            Self::Avrix => "Avrix",
            Self::Leaf => "Leaf",
        }
    }

    fn keeps(self, item: &InstalledMod) -> bool {
        match self {
            Self::Any => true,
            Self::Vanilla => item.loader == LoaderKind::Vanilla,
            Self::ZombieBuddy => item.loader == LoaderKind::ZombieBuddy,
            Self::Avrix => item.loader == LoaderKind::Avrix,
            Self::Leaf => item.loader == LoaderKind::Leaf,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Screen {
    Setup,
    Browse,
    Profiles,
    Mods,
    Config,
    Settings,
}

impl Screen {
    const ALL: [Self; 4] = [Self::Profiles, Self::Browse, Self::Mods, Self::Config];

    fn label(self) -> &'static str {
        match self {
            Self::Setup => "Setup",
            Self::Browse => "Browse",
            Self::Profiles => "Profiles",
            Self::Mods => "Installed",
            Self::Settings => "Settings",
            Self::Config => "Config",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::Setup => "rocket_launch",
            Self::Browse => "travel_explore",
            Self::Profiles => "layers",
            Self::Mods => "extension",
            Self::Settings => "settings",
            Self::Config => "display_settings",
        }
    }
}

struct BlockedRow {
    title: String,
    detail: String,
    resolved: Option<u64>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ProfileShareMode {
    Import,
    Export,
}

pub(super) struct ProfileShare {
    mode: ProfileShareMode,
    title: String,
    text: String,
    error: Option<String>,
}

#[derive(Clone)]
pub(super) struct ProfileDownload {
    pub(super) profile_id: String,
    pub(super) name: String,
    pub(super) share: crate::profiles::SharedProfile,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DownloadPurpose {
    Mod,
    Loader(LoaderKind),
}

pub struct DownloadUi {
    seq: u64,
    id: String,
    title: String,
    purpose: DownloadPurpose,
    stage: Option<String>,
    done: u64,
    total: u64,
    speed: f64,
    last_done: u64,
    last_at: Instant,
    cancel: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    paused_ui: bool,
    pausable: bool,
}

pub enum UpdateUi {
    Idle,
    Checking,
    Downloading { version: String },
    Ready { path: PathBuf, update: update::AvailableUpdate },
    Failed { message: String },
    Restarting,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Warning,
    Error,
}

pub struct Toast {
    seq: u64,
    message: String,
    kind: ToastKind,
}

struct BrowseState {
    browse_filters: BrowseFilters,
    browse_pending: Option<BrowseFilters>,
    browse_stream: Vec<workshop::WorkshopItem>,
    browse_stream_page: u32,
    browse_stream_first: u32,
    browse_stream_key: String,
    browse_query: String,
    browse_search_seq: u64,
    browse_last_fetched: String,
    browse_generation: u64,
    browse_previews: std::collections::HashMap<String, PathBuf>,
    browse_images: std::collections::HashMap<String, PathBuf>,
    browse_blocks: Vec<workshop_body::Block>,
    browse_detail_loading: Option<String>,
    browse_updates: std::collections::HashSet<String>,
    browse_input: Option<gpui_kit::Entity<InputState>>,
    browse_sub: Option<gpui_kit::Subscription>,
    browse_sort: workshop::Sort,
    browse_items: Vec<workshop::WorkshopItem>,
    browse_focus: Option<String>,
    browse_handles: std::collections::HashMap<String, FocusHandle>,
    browse_visible: Vec<String>,
    browse_total: u64,
    browse_page: u32,
    browse_sort_open: bool,
    browse_prefetching: bool,
    browse_filters_open: bool,
    browse_loading: bool,
    browse_open: Option<String>,
}

struct ConfigState {
    config_game: Option<crate::config::GameSettings>,
    config_mods: Option<crate::config::ModSettings>,
    config_query: String,
    config_input: Option<gpui_kit::Entity<InputState>>,
    config_sub: Option<gpui_kit::Subscription>,
    config_focus: Option<FocusHandle>,
    config_error: Option<String>,
    config_edit: Option<ConfigEdit>,
    config_tab: ConfigTab,
    config_value_input: Option<gpui_kit::Entity<InputState>>,
    config_resolution_select: Option<gpui_kit::Entity<SelectState<SearchableVec<String>>>>,
    config_resolution_sub: Option<gpui_kit::Subscription>,
}

struct DownloadsState {
    download: Option<DownloadUi>,
    download_queue: std::collections::VecDeque<(String, String, DownloadPurpose)>,
    download_done: Vec<(String, String, bool)>,
    download_seq: u64,
    downloads_open: bool,
    steamcmd_path: Option<PathBuf>,
    steamcmd_installing: bool,
    steamcmd_progress: f32,
    steamcmd_stage: String,
}

struct ModsState {
    mod_filters: ModFilters,
    mod_pending: Option<ModFilters>,
    mod_row_menu: Option<String>,
    mod_selected: std::collections::HashSet<String>,
    mod_visible: Vec<String>,
    mod_search: std::collections::HashMap<String, String>,
    mod_query: String,
    mod_view: Option<(ModViewKey, Vec<String>)>,
    mod_generation: u64,
    enabled_count: usize,
    enabled_ids: std::collections::HashSet<String>,
    profile_jars: std::collections::HashMap<String, usize>,
    session_revision: u64,
    mod_profile_only: bool,
    mod_sort: ModSort,
    mod_focus: Option<String>,
    mod_handles: std::collections::HashMap<String, FocusHandle>,
    detail: Option<String>,
    detail_disk: Option<(String, Option<u64>)>,
    workshop_link_hover: Option<(usize, std::ops::Range<usize>)>,
    blocked_dialog: bool,
    blocked_rows: Vec<BlockedRow>,
    blocked_fade_seq: u64,
    issues_expanded: std::collections::HashSet<String>,
    filters_open: bool,
    mod_sort_menu: bool,
    install_menu: bool,
    install_busy: Option<String>,
    grid_generation: u64,
    scanning: bool,
    mod_input: Option<gpui_kit::Entity<InputState>>,
    mod_sub: Option<gpui_kit::Subscription>,
    mod_recent: std::collections::HashMap<String, u64>,
    mod_tags: std::collections::HashMap<String, Vec<String>>,
    mod_covers: std::collections::HashMap<String, PathBuf>,
    mod_creators: std::collections::HashMap<String, String>,
    mod_workshop_details: std::collections::HashMap<String, workshop::WorkshopItem>,
    mod_matched: std::collections::HashMap<String, u64>,
    mod_images: std::collections::HashMap<String, PathBuf>,
    mod_matches_loaded: bool,
    mod_matches_checked: bool,
    mod_updates: std::collections::HashSet<String>,
    mod_subscribers: std::collections::HashMap<String, u64>,
    mod_updates_checked: bool,
    mod_updates_failed: bool,
    mod_updates_seq: u64,
}

struct ProfilesState {
    profile_dialog: Option<String>,
    profile_rename: Option<String>,
    profile_actions: Option<String>,
    profile_copy: bool,
    profile_input: Option<gpui_kit::Entity<InputState>>,
    profile_share: Option<ProfileShare>,
    profile_share_input: Option<gpui_kit::Entity<TextareaState>>,
    profile_download: Option<ProfileDownload>,
    profile_download_resumed: bool,
    profile_menu: bool,
}

struct SetupState {
    setup_step: u8,
    setup_progress: f32,
    setup_prev_progress: f32,
    setup_seq: u64,
    setup_started: bool,
}

struct ShellState {
    session: Session,
    status: String,
    toast: Option<Toast>,
    toast_seq: u64,
    screen: Screen,
    menu_guard: Option<Instant>,
    confirm: Option<Confirm>,
    dialog_focus: Option<FocusHandle>,
    dialog_key: Option<String>,
    settings_game_input: Option<gpui_kit::Entity<InputState>>,
    settings_cache_input: Option<gpui_kit::Entity<InputState>>,
    discovery_started: bool,
    quickfix_open: bool,
    return_focus: Option<FocusHandle>,
    detected_loaders: Vec<crate::loaders::DetectedLoader>,
    workshop_index: crate::mods::WorkshopIndex,
    game_running: bool,
    game_pid: Option<u32>,
    launched_pid: Option<u32>,
    game_watch_started: bool,
}

struct UpdatesState {
    update: UpdateUi,
    update_seq: u64,
    update_started: bool,
    update_checked_at: u64,
    loader_updates: Vec<crate::loader_update::LoaderUpdate>,
    loader_updates_loading: bool,
    loader_update_seq: u64,
    loader_updates_checked_at: u64,
}

pub struct KnoxApp {
    browse: BrowseState,
    config: ConfigState,
    downloads: DownloadsState,
    mods: ModsState,
    profiles: ProfilesState,
    setup: SetupState,
    shell: ShellState,
    updates: UpdatesState,
}

#[derive(Clone, Copy)]
enum ConfigTarget {
    Mod(usize),
    LaunchArgs,
}

#[derive(Clone, PartialEq, Eq)]
enum ConfigTab {
    Game,
    Mod(String),
}

#[derive(Clone, Copy)]
enum GameControl {
    Heap,
    Window,
    Resolution,
    Fps,
    Vsync,
    Debug,
}

struct ConfigEdit {
    target: ConfigTarget,
    title: String,
}

struct Confirm {
    title: String,
    body: String,
    verb: String,
    kind: ConfirmKind,
    success: &'static str,
    failure: &'static str,
    close_detail: bool,
}

enum ConfirmKind {
    Workshop { id: String },
    Local { id: String, dir: PathBuf },
    Bulk { items: Vec<(String, Option<PathBuf>)> },
    Profile { id: String },
}
