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
use gpui_kit::component::switch::Switch;
use gpui_kit::{
    Animation, AnimationExt as _, ClipboardItem, Context, Div, FocusHandle, FontWeight,
    KeyDownEvent, MouseButton, ObjectFit, Render, Stateful, Window, deferred, div, ease_in_out,
    ease_out_quint, img, linear_color_stop, linear_gradient, prelude::*, pulsating_between, px,
    rgb, rgba,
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

    fn keeps(self, item: &InstalledMod) -> bool {
        match self {
            Self::All => true,
            Self::Workshop => item.workshop_id.is_some(),
            Self::Local => item.workshop_id.is_none(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModSort {
    LoadOrder,
    Name,
    EnabledFirst,
    Recent,
}

impl ModSort {
    const ALL: [Self; 4] = [Self::LoadOrder, Self::Name, Self::EnabledFirst, Self::Recent];

    fn label(self) -> &'static str {
        match self {
            Self::LoadOrder => "Load order",
            Self::Name => "Name (A-Z)",
            Self::EnabledFirst => "Enabled first",
            Self::Recent => "Recently updated",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModType {
    Any,
    Vanilla,
    Jar,
    ZombieBuddy,
    Avrix,
    Leaf,
}

impl ModType {
    const ALL: [Self; 6] =
        [Self::Any, Self::Vanilla, Self::Jar, Self::ZombieBuddy, Self::Avrix, Self::Leaf];

    fn label(self) -> &'static str {
        match self {
            Self::Any => "Any loader",
            Self::Vanilla => "Vanilla",
            Self::Jar => "Jar",
            Self::ZombieBuddy => "ZombieBuddy",
            Self::Avrix => "Avrix",
            Self::Leaf => "Leaf",
        }
    }

    fn keeps(self, item: &InstalledMod) -> bool {
        match self {
            Self::Any => true,
            Self::Vanilla => item.loader == LoaderKind::Vanilla,
            Self::Jar => !item.jars.is_empty(),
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

pub struct DownloadUi {
    seq: u64,
    id: String,
    title: String,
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
    error: Option<String>,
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

pub struct KnoxApp {
    session: Session,
    status: String,
    toast: Option<Toast>,
    toast_seq: u64,
    screen: Screen,
    mod_status: ModStatus,
    source: ModSource,
    mod_type: ModType,
    mod_row_menu: Option<String>,
    mod_selected: std::collections::HashSet<String>,
    mod_visible: Vec<String>,
    mod_sort: ModSort,
    detail: Option<String>,
    detail_disk: Option<(String, u64)>,
    hovered: std::collections::HashSet<String>,
    menu_guard: Option<Instant>,
    blocked_dialog: bool,
    blocked_rows: Vec<BlockedRow>,
    blocked_fade_seq: u64,
    download: Option<DownloadUi>,
    download_open: bool,
    download_queue: Vec<(String, String)>,
    download_done: Vec<(String, String, bool)>,
    download_seq: u64,
    downloads_open: bool,
    profile_dialog: Option<String>,
    profile_rename: Option<String>,
    profile_actions: Option<String>,
    confirm: Option<Confirm>,
    dialog_focus: Option<FocusHandle>,
    dialog_key: Option<String>,
    profile_copy: bool,
    profile_input: Option<gpui_kit::Entity<InputState>>,
    profile_share: Option<ProfileShare>,
    profile_share_input: Option<gpui_kit::Entity<TextareaState>>,
    settings_game_input: Option<gpui_kit::Entity<InputState>>,
    settings_cache_input: Option<gpui_kit::Entity<InputState>>,
    filters_open: bool,
    mod_sort_menu: bool,
    mod_jar: Option<bool>,
    mod_config: Option<bool>,
    mod_show_disabled: bool,
    browse_pending: BrowseFilters,
    browse_categories: Vec<&'static str>,
    browse_stream: Vec<workshop::WorkshopItem>,
    browse_stream_page: u32,
    browse_stream_key: String,
    mod_pending: ModFilters,
    browse_query: String,
    browse_search_seq: u64,
    browse_last_fetched: String,
    browse_generation: u64,
    browse_previews: std::collections::HashSet<String>,
    browse_images: std::collections::HashMap<String, PathBuf>,
    browse_detail_loading: Option<String>,
    browse_installed: std::collections::HashSet<String>,
    browse_updates: std::collections::HashSet<String>,
    browse_input: Option<gpui_kit::Entity<InputState>>,
    browse_sub: Option<gpui_kit::Subscription>,
    browse_sort: workshop::Sort,
    browse_items: Vec<workshop::WorkshopItem>,
    browse_total: u64,
    browse_page: u32,
    browse_category: Option<&'static str>,
    browse_build: Option<&'static str>,
    browse_sort_open: bool,
    browse_prefetching: bool,
    browse_filters_open: bool,
    browse_days: Option<u64>,
    browse_bytecode: Option<bool>,
    browse_compatible: bool,
    browse_deps: bool,
    browse_hide_installed: bool,
    browse_loading: bool,
    grid_generation: u64,
    scanning: bool,
    discovery_started: bool,
    busy: Option<String>,
    profile_menu: bool,
    browse_open: Option<String>,
    mod_input: Option<gpui_kit::Entity<InputState>>,
    mod_sub: Option<gpui_kit::Subscription>,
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
    quickfix_open: bool,
    focus_key: Option<&'static str>,
    return_focus: Option<FocusHandle>,
    steamcmd_path: Option<PathBuf>,
    steamcmd_installing: bool,
    steamcmd_progress: f32,
    steamcmd_stage: String,
    detected_loaders: Vec<crate::loaders::DetectedLoader>,
    mod_recent: std::collections::HashMap<String, u64>,
    mod_categories: Vec<&'static str>,
    mod_updates_only: bool,
    mod_tags: std::collections::HashMap<String, Vec<String>>,
    mod_covers: std::collections::HashMap<String, PathBuf>,
    mod_updates: std::collections::HashSet<String>,
    mod_subscribers: std::collections::HashMap<String, u64>,
    mod_updates_checked: bool,
    mod_updates_seq: u64,
    setup_step: u8,
    setup_progress: f32,
    setup_prev_progress: f32,
    setup_seq: u64,
    setup_started: bool,
    game_running: bool,
    game_pid: Option<u32>,
    game_watch_started: bool,
    update: UpdateUi,
    update_seq: u64,
    update_started: bool,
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
