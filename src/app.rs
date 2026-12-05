use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::activefile::{self, ActiveList};
use crate::install::{self, DetectEnv};
use crate::launch;
use crate::loaders;
use crate::model::{Install, InstallSource, LoaderKind, Target, TargetKind};
use crate::mods::{self, InstalledMod};
use crate::profile;
use crate::store;
use crate::targets;
use crate::validate::{self, Report};

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("no install selected")]
    NoInstall,
    #[error("no target selected")]
    NoTarget,
    #[error("cannot read {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error(transparent)]
    ActiveList(#[from] activefile::ActiveListError),
    #[error(transparent)]
    Target(#[from] targets::TargetError),
    #[error(transparent)]
    Write(#[from] store::WriteError),
    #[error(transparent)]
    Profile(#[from] profile::ProfileError),
    #[error(transparent)]
    Launch(#[from] launch::LaunchError),
    #[error(transparent)]
    Workshop(#[from] crate::steamcmd::SteamcmdError),
}

#[derive(Debug)]
pub struct Session {
    pub env: DetectEnv,
    pub installs: Vec<Install>,
    pub install: Option<Install>,
    pub targets: Vec<Target>,
    pub target: Option<Target>,
    pub list: Option<ActiveList>,
    pub mods: Vec<InstalledMod>,
    pub report: Report,
    pub loader: LoaderKind,
    pub loaders: Vec<loaders::DetectedLoader>,
    pub revision: u64,
    pub settings: crate::settings::Settings,
    pub profiles: Vec<crate::profiles::ModProfile>,
    pub active_profile: Option<String>,
    pub load_notices: Vec<String>,
}

fn now_millis() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}

fn is_server(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("ini"))
}

fn empty_list_text() -> String {
    "VERSION = 1,\n\nmods\n{\n}\n\nmaps\n{\n}\n".to_owned()
}

fn read_text(path: &Path) -> Result<Option<String>, AppError> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(AppError::Io { path: path.to_path_buf(), source }),
    }
}

impl Session {
    #[must_use]
    pub fn discover() -> Self {
        let (settings, settings_notice) = crate::settings::Settings::load();
        let mut env = DetectEnv::from_system();
        env.add_platform_roots();
        env.manual = settings.game_dir.iter().cloned().collect();
        env.cache_dir = settings.cache_dir.clone();
        Self::with_env_store(env, settings, crate::profiles::load(), settings_notice)
    }

    #[must_use]
    pub fn blank() -> Self {
        let (settings, settings_notice) = crate::settings::Settings::load();
        let mut env = DetectEnv::from_system();
        env.manual = settings.game_dir.iter().cloned().collect();
        env.cache_dir = settings.cache_dir.clone();
        let (store, store_notice) = crate::profiles::load();
        let mut session = Self {
            env,
            installs: Vec::new(),
            install: None,
            targets: Vec::new(),
            target: None,
            list: None,
            mods: Vec::new(),
            report: Report::default(),
            loader: LoaderKind::Vanilla,
            loaders: Vec::new(),
            revision: 0,
            settings,
            profiles: store.profiles,
            active_profile: store.active,
            load_notices: Vec::new(),
        };
        session.push_notice(settings_notice);
        session.push_notice(store_notice);
        session
    }

    #[must_use]
    pub fn with_env(env: DetectEnv) -> Self {
        Self::with_env_store(
            env,
            crate::settings::Settings::default(),
            (crate::profiles::ProfileStore::default(), None),
            None,
        )
    }

    #[must_use]
    pub fn with_env_and_settings(env: DetectEnv, settings: crate::settings::Settings) -> Self {
        Self::with_env_store(env, settings, crate::profiles::load(), None)
    }

    fn with_env_store(
        env: DetectEnv,
        settings: crate::settings::Settings,
        store: (crate::profiles::ProfileStore, Option<String>),
        settings_notice: Option<String>,
    ) -> Self {
        let (store, store_notice) = store;
        let installs = install::detect_all(&env);
        let mut session = Self {
            env,
            installs,
            install: None,
            targets: Vec::new(),
            target: None,
            list: None,
            mods: Vec::new(),
            report: Report::default(),
            loader: LoaderKind::Vanilla,
            loaders: Vec::new(),
            revision: 0,
            settings,
            profiles: store.profiles,
            active_profile: store.active,
            load_notices: Vec::new(),
        };
        session.push_notice(settings_notice);
        session.push_notice(store_notice);
        let preferred = session.settings.game_dir.as_ref().and_then(|dir| {
            let wanted = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.clone());
            session.installs.iter().position(|install| {
                std::fs::canonicalize(&install.game_dir)
                    .unwrap_or_else(|_| install.game_dir.clone())
                    == wanted
            })
        });
        if let Some(index) = preferred {
            let _ = session.select_install(index);
        } else if !session.installs.is_empty() {
            let _ = session.select_install(0);
        }
        let _ = session.apply_active_profile();
        session
    }

    fn push_notice(&mut self, notice: Option<String>) {
        if let Some(notice) = notice {
            self.load_notices.push(notice);
        }
    }
    pub fn select_install(&mut self, index: usize) -> Result<(), AppError> {
        let install = self.installs.get(index).cloned().ok_or(AppError::NoInstall)?;
        self.targets = targets::discover(&install.cache_dir);
        self.loaders = loaders::detect(&install);
        self.install = Some(install);
        self.clear_target();
        if !self.targets.is_empty() {
            self.select_target(0)?;
        }
        self.touch();
        Ok(())
    }
    pub fn select_target(&mut self, index: usize) -> Result<(), AppError> {
        self.load_target(index, true)?;
        self.apply_active_profile()
    }

    fn apply_active_profile(&mut self) -> Result<(), AppError> {
        let Some(profile) = self.active_profile().cloned() else {
            return Ok(());
        };
        let Some(target) = self.target.as_ref() else {
            return Err(AppError::NoTarget);
        };
        if !matches!(&target.kind, TargetKind::NewGame) {
            return Ok(());
        }
        self.loader = profile.loader;
        if self.list.as_ref().is_some_and(|list| list.mods == profile.mods) {
            return Ok(());
        }
        self.write_enabled(profile.mods)
    }

    pub fn refresh_loaders(&mut self) {
        self.loaders = self.install.as_ref().map(loaders::detect).unwrap_or_default();
    }

    fn touch(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    fn read_list(&self, target: &Target) -> Result<ActiveList, AppError> {
        if is_server(&target.path) {
            let server = targets::read_server_ini(&target.path)?;
            Ok(ActiveList { version: 1, mods: server.mods, maps: Vec::new() })
        } else {
            let text = read_text(&target.path)?.unwrap_or_else(empty_list_text);
            Ok(activefile::parse(&text)?)
        }
    }

    fn load_target(&mut self, index: usize, infer: bool) -> Result<(), AppError> {
        let target = self.targets.get(index).cloned().ok_or(AppError::NoTarget)?;
        let install = self.install.as_ref().ok_or(AppError::NoInstall)?;
        let list = self.read_list(&target)?;
        let mods = mods::discover(install);
        if infer {
            self.loader = self
                .active_profile()
                .map_or_else(|| infer_loader(&list, &mods), |profile| profile.loader);
        }
        let available: Vec<crate::model::LoaderKind> =
            self.loaders.iter().map(|entry| entry.kind).collect();
        let report = validate::validate(&list, &mods, self.loader, &available);
        self.target = Some(target);
        self.list = Some(list);
        self.mods = mods;
        self.report = report;
        self.touch();
        Ok(())
    }
    pub fn reload(&mut self) -> Result<(), AppError> {
        let Some(current) = self.target.as_ref() else {
            return Err(AppError::NoTarget);
        };
        let path = current.path.clone();
        let index =
            self.targets.iter().position(|target| target.path == path).ok_or(AppError::NoTarget)?;
        self.load_target(index, true)?;
        self.apply_active_profile()
    }

    fn reload_list(&mut self) -> Result<(), AppError> {
        let Some(current) = self.target.as_ref() else {
            return Err(AppError::NoTarget);
        };
        let path = current.path.clone();
        let index =
            self.targets.iter().position(|target| target.path == path).ok_or(AppError::NoTarget)?;
        let target = self.targets.get(index).cloned().ok_or(AppError::NoTarget)?;
        let list = self.read_list(&target)?;
        let available: Vec<crate::model::LoaderKind> =
            self.loaders.iter().map(|entry| entry.kind).collect();
        let report = validate::validate(&list, &self.mods, self.loader, &available);
        self.target = Some(target);
        self.list = Some(list);
        self.report = report;
        Ok(())
    }
    fn conflicts_for(&self, mod_id: &str) -> std::collections::HashSet<String> {
        let Some(found) = self.mods.iter().find(|item| item.id == mod_id) else {
            return std::collections::HashSet::new();
        };
        self.mods
            .iter()
            .filter(|other| other.id != mod_id && validate::incompatible(found, other))
            .map(|other| other.id.clone())
            .collect()
    }

    pub fn toggle(&mut self, mod_id: &str, enabled: bool) -> Result<(), AppError> {
        let mut mods = self.list.as_ref().ok_or(AppError::NoTarget)?.mods.clone();
        if enabled {
            let conflicts = self.conflicts_for(mod_id);
            mods.retain(|other| !conflicts.contains(other));
        }
        crate::activefile::toggle_id(&mut mods, mod_id, enabled);
        self.write_enabled(mods)
    }

    pub fn enable_compatible(&mut self, ids: &[String]) -> Result<usize, AppError> {
        let mut mods = self.list.as_ref().ok_or(AppError::NoTarget)?.mods.clone();
        let mut added = 0;
        for id in ids {
            if mods.iter().any(|other| other == id) {
                continue;
            }
            let conflicts = self.conflicts_for(id);
            if conflicts.iter().any(|other| mods.contains(other)) {
                continue;
            }
            mods.push(id.clone());
            added += 1;
        }
        if added > 0 {
            self.write_enabled(mods)?;
        }
        Ok(added)
    }

    pub fn move_mod(&mut self, id: &str, delta: isize) -> Result<bool, AppError> {
        let mut mods = self.list.as_ref().ok_or(AppError::NoTarget)?.mods.clone();
        let Some(position) = mods.iter().position(|entry| entry == id) else {
            return Ok(false);
        };
        let target = (position as isize + delta).clamp(0, mods.len() as isize - 1) as usize;
        if target == position {
            return Ok(false);
        }
        mods.swap(position, target);
        self.write_enabled(mods)?;
        Ok(true)
    }

    pub fn disable_mods(&mut self, ids: &[String]) -> Result<usize, AppError> {
        let mut mods = self.list.as_ref().ok_or(AppError::NoTarget)?.mods.clone();
        let before = mods.len();
        mods.retain(|id| !ids.iter().any(|other| other == id));
        let removed = before - mods.len();
        if removed > 0 {
            self.write_enabled(mods)?;
        }
        Ok(removed)
    }

    pub fn fix_missing_loader(&mut self, needed: LoaderKind) -> Result<usize, AppError> {
        let ids: Vec<String> = self
            .mods
            .iter()
            .filter(|item| item.loader == needed)
            .map(|item| item.id.clone())
            .collect();
        let removed = if ids.is_empty() { 0 } else { self.disable_mods(&ids)? };
        if self.loader == needed {
            self.loader = LoaderKind::Vanilla;
            let active = self.active_profile.clone();
            if let Some(profile) = active
                .as_ref()
                .and_then(|id| self.profiles.iter_mut().find(|profile| &profile.id == id))
            {
                profile.loader = LoaderKind::Vanilla;
                if let Some(list) = self.list.as_ref() {
                    profile.mods.clone_from(&list.mods);
                }
            }
            self.persist_profiles()?;
            self.reload()?;
        }
        Ok(removed)
    }

    pub fn enable_requirements(&mut self) -> Result<usize, AppError> {
        let installed: HashSet<&str> = self.mods.iter().map(|item| item.id.as_str()).collect();
        let by_workshop: HashMap<String, &str> = self
            .mods
            .iter()
            .filter_map(|item| {
                item.workshop_id.map(|workshop| (workshop.to_string(), item.id.as_str()))
            })
            .collect();
        let mut mods = self.list.as_ref().ok_or(AppError::NoTarget)?.mods.clone();
        let mut added = 0;
        for item in &self.mods {
            let Some(position) = mods.iter().position(|id| id == &item.id) else {
                continue;
            };
            for requirement in &item.requires {
                if loaders::is_loader_requirement(requirement) {
                    continue;
                }
                let resolved = if installed.contains(requirement.as_str()) {
                    requirement.as_str()
                } else if let Some(id) = by_workshop.get(requirement) {
                    *id
                } else {
                    continue;
                };
                if mods.iter().any(|id| id == resolved) {
                    continue;
                }
                let position = mods.iter().position(|id| id == &item.id).unwrap_or(position);
                mods.insert(position, resolved.to_owned());
                added += 1;
            }
        }
        if added > 0 {
            self.write_enabled(mods)?;
        }
        Ok(added)
    }

    pub fn sort_load_order(&mut self) -> Result<usize, AppError> {
        let mut mods = self.list.as_ref().ok_or(AppError::NoTarget)?.mods.clone();
        let original = mods.clone();
        let mut edges: Vec<Vec<usize>> = vec![Vec::new(); mods.len()];
        let mut indegree = vec![0usize; mods.len()];
        for position in 0..mods.len() {
            let Some(item) = self.mods.iter().find(|item| item.id == mods[position]) else {
                continue;
            };
            for target in &item.load_after {
                if let Some(target_position) = mods.iter().position(|id| id == target)
                    && target_position != position
                    && !edges[target_position].contains(&position)
                {
                    edges[target_position].push(position);
                    indegree[position] += 1;
                }
            }
            for target in &item.load_before {
                if let Some(target_position) = mods.iter().position(|id| id == target)
                    && target_position != position
                    && !edges[position].contains(&target_position)
                {
                    edges[position].push(target_position);
                    indegree[target_position] += 1;
                }
            }
        }
        let mut ready: Vec<usize> =
            (0..mods.len()).filter(|position| indegree[*position] == 0).collect();
        ready.sort_unstable();
        let mut order = Vec::with_capacity(mods.len());
        while let Some(position) = ready.first().copied() {
            ready.remove(0);
            order.push(mods[position].clone());
            for next in &edges[position] {
                indegree[*next] -= 1;
                if indegree[*next] == 0 {
                    let index = ready.binary_search(next).unwrap_or_else(|index| index);
                    ready.insert(index, *next);
                }
            }
        }
        if order.len() != mods.len() || order == original {
            return Ok(0);
        }
        let moved = order.iter().zip(&original).filter(|(left, right)| left != right).count();
        mods = order;
        self.write_enabled(mods)?;
        Ok(moved)
    }

    #[must_use]
    pub fn workshop_library(&self) -> Option<PathBuf> {
        match &self.install.as_ref()?.source {
            InstallSource::Steam { library } => Some(library.clone()),
            InstallSource::Gog | InstallSource::Manual => None,
        }
    }

    pub fn remove_workshop_item(&mut self, id: &str) -> Result<(), AppError> {
        let library = self.workshop_library().ok_or(crate::steamcmd::SteamcmdError::NoLibrary)?;
        crate::steamcmd::remove_item(&library, id)?;
        self.forget_mod_everywhere(id)?;
        self.reload()?;
        Ok(())
    }

    pub fn import_game_profiles(&mut self) -> Result<usize, AppError> {
        let install = self.install.as_ref().ok_or(AppError::NoInstall)?;
        let directory = install.cache_dir.join("mods");
        let entries = std::fs::read_dir(&directory)
            .map_err(|source| AppError::Io { path: directory.clone(), source })?;
        let mut added = 0;
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            let is_text = path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("txt"));
            if !is_text {
                continue;
            }
            let Some(stem) = path.file_stem().map(|stem| stem.to_string_lossy().into_owned())
            else {
                continue;
            };
            if stem.eq_ignore_ascii_case("default") || stem.to_lowercase().starts_with("reset") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let Ok(list) = activefile::parse(&text) else {
                continue;
            };
            if list.mods.is_empty() {
                continue;
            }
            let id = format!("game-{stem}");
            if self.profiles.iter().any(|profile| profile.id == id) {
                continue;
            }
            let loader = infer_loader(&list, &self.mods);
            let name = stem.replace(['_', '-'], " ");
            let workshop_ids = self.workshop_ids_for(&list.mods);
            self.profiles.push(crate::profiles::ModProfile {
                id,
                name,
                loader,
                mods: list.mods,
                workshop_ids,
                last_used: None,
                description: None,
            });
            added += 1;
        }
        if added > 0 {
            self.persist_profiles()?;
        }
        Ok(added)
    }

    pub fn import_shared_profile(
        &mut self,
        mut profile: crate::profiles::ModProfile,
    ) -> Result<String, AppError> {
        if profile.id.trim().is_empty()
            || self.profiles.iter().any(|existing| existing.id == profile.id)
        {
            profile.id = crate::profiles::new_id();
            if self.profiles.iter().any(|existing| existing.name == profile.name) {
                profile.name = format!("{} (imported)", profile.name);
            }
        }
        let id = profile.id.clone();
        self.profiles.push(profile);
        self.persist_profiles()?;
        Ok(id)
    }

    #[must_use]
    pub fn active_profile(&self) -> Option<&crate::profiles::ModProfile> {
        let id = self.active_profile.as_ref()?;
        self.profiles.iter().find(|profile| &profile.id == id)
    }

    #[must_use]
    pub fn installed_id_for(&self, id: &str) -> Option<String> {
        self.mods
            .iter()
            .find(|item| {
                item.id == id || item.workshop_id.is_some_and(|workshop| workshop.to_string() == id)
            })
            .map(|item| item.id.clone())
    }

    #[must_use]
    pub fn other_profile_uses(&self, id: &str) -> bool {
        let active = self.active_profile.as_deref();
        self.profiles.iter().any(|profile| {
            Some(profile.id.as_str()) != active && profile.mods.iter().any(|entry| entry == id)
        })
    }

    pub fn activate_profile(&mut self, id: &str) -> Result<(), AppError> {
        let profile = self
            .profiles
            .iter()
            .find(|profile| profile.id == id)
            .cloned()
            .ok_or(AppError::NoTarget)?;
        if self.target.is_none() {
            return Err(AppError::NoTarget);
        }
        let previous_active = self.active_profile.clone();
        let previous_loader = self.loader;
        self.active_profile = Some(profile.id.clone());
        self.loader = profile.loader;
        if let Err(error) = self.write_enabled(profile.mods) {
            self.active_profile = previous_active;
            self.loader = previous_loader;
            let _ = self.reload();
            return Err(error);
        }
        if let Some(entry) = self.profiles.iter_mut().find(|entry| entry.id == id) {
            entry.last_used = Some(now_millis());
        }
        self.persist_profiles()
    }

    pub fn set_profile_loader(&mut self, id: &str, loader: LoaderKind) -> Result<(), AppError> {
        let Some(profile) = self.profiles.iter_mut().find(|profile| profile.id == id) else {
            return Err(AppError::NoTarget);
        };
        let active = self.active_profile.as_deref() == Some(id);
        profile.loader = loader;
        if active {
            self.loader = loader;
        }
        if active && self.target.is_some() {
            self.reload()?;
        }
        self.persist_profiles()
    }

    pub fn save_current_profile(&mut self, name: &str, copy_current: bool) -> Result<(), AppError> {
        let mods = if copy_current {
            self.list.as_ref().map_or_else(Vec::new, |list| list.mods.clone())
        } else {
            Vec::new()
        };
        let id = crate::profiles::new_id();
        let workshop_ids = self.workshop_ids_for(&mods);
        self.profiles.push(crate::profiles::ModProfile {
            id: id.clone(),
            name: name.to_owned(),
            loader: self.loader,
            mods,
            workshop_ids,
            last_used: Some(now_millis()),
            description: None,
        });
        self.active_profile = Some(id);
        self.persist_profiles()
    }

    pub fn rename_profile(&mut self, id: &str, name: &str) -> Result<(), AppError> {
        let Some(profile) = self.profiles.iter_mut().find(|profile| profile.id == id) else {
            return Err(AppError::NoTarget);
        };
        profile.name = name.to_owned();
        self.persist_profiles()
    }

    pub fn duplicate_profile(&mut self, id: &str) -> Result<(), AppError> {
        let source = self
            .profiles
            .iter()
            .find(|profile| profile.id == id)
            .cloned()
            .ok_or(AppError::NoTarget)?;
        self.profiles.push(crate::profiles::ModProfile {
            id: crate::profiles::new_id(),
            name: format!("{} (copy)", source.name),
            last_used: None,
            ..source
        });
        self.persist_profiles()
    }

    pub fn delete_profile(&mut self, id: &str) -> Result<(), AppError> {
        self.profiles.retain(|profile| profile.id != id);
        if self.active_profile.as_deref() == Some(id) {
            self.active_profile = None;
        }
        self.persist_profiles()
    }

    pub fn forget_mod(&mut self, id: &str) -> Result<(), AppError> {
        let in_list =
            self.list.as_ref().is_some_and(|list| list.mods.iter().any(|entry| entry == id));
        if in_list {
            let mut mods = self.list.as_ref().map(|list| list.mods.clone()).unwrap_or_default();
            mods.retain(|entry| entry != id);
            self.write_enabled(mods)?;
        }
        self.forget_active_profile_mod(id)
    }

    pub fn forget_mod_everywhere(&mut self, id: &str) -> Result<(), AppError> {
        let workshop_id = self
            .mods
            .iter()
            .find(|item| item.id == id)
            .and_then(|item| item.workshop_id)
            .map(|workshop| workshop.to_string());
        let in_list =
            self.list.as_ref().is_some_and(|list| list.mods.iter().any(|entry| entry == id));
        if in_list {
            let mut mods = self.list.as_ref().map(|list| list.mods.clone()).unwrap_or_default();
            mods.retain(|entry| entry != id);
            self.write_enabled(mods)?;
        }
        for profile in &mut self.profiles {
            profile.mods.retain(|entry| entry != id);
            if let Some(workshop) = workshop_id.as_ref() {
                profile.workshop_ids.retain(|entry| entry != workshop);
            }
        }
        self.persist_profiles()
    }

    fn sync_active_profile(&mut self) -> Result<(), AppError> {
        let Some(id) = self.active_profile.clone() else {
            return Ok(());
        };
        let Some(mods) = self.list.as_ref().map(|list| list.mods.clone()) else {
            return Ok(());
        };
        let previous = self
            .profiles
            .iter()
            .find(|profile| profile.id == id)
            .map_or_else(Vec::new, |profile| profile.workshop_ids.clone());
        let workshop_ids = self.synced_workshop_ids(&mods, &previous);
        let changed =
            if let Some(profile) = self.profiles.iter_mut().find(|profile| profile.id == id) {
                let changed = profile.mods != mods || profile.workshop_ids != workshop_ids;
                if changed {
                    profile.mods = mods;
                    profile.workshop_ids = workshop_ids;
                }
                changed
            } else {
                false
            };
        if changed {
            self.persist_profiles()?;
        }
        Ok(())
    }

    fn synced_workshop_ids(&self, mods: &[String], previous: &[String]) -> Vec<String> {
        let mut ids = self.workshop_ids_for(mods);
        for old in previous {
            if ids.contains(old) {
                continue;
            }
            let installed = self
                .mods
                .iter()
                .any(|item| item.workshop_id.is_some_and(|workshop| workshop.to_string() == *old));
            if !installed {
                ids.push(old.clone());
            }
        }
        ids
    }

    fn workshop_ids_for(&self, mods: &[String]) -> Vec<String> {
        let ids: Vec<String> = mods
            .iter()
            .filter_map(|id| {
                self.mods
                    .iter()
                    .find(|item| &item.id == id)
                    .and_then(|item| item.workshop_id)
                    .map(|workshop| workshop.to_string())
            })
            .collect();
        let mut seen = HashSet::new();
        ids.into_iter().filter(|id| seen.insert(id.clone())).collect()
    }

    fn forget_active_profile_mod(&mut self, id: &str) -> Result<(), AppError> {
        let Some(active) = self.active_profile.clone() else {
            return Ok(());
        };
        let mut remaining = None;
        let changed =
            if let Some(profile) = self.profiles.iter_mut().find(|profile| profile.id == active) {
                let before = profile.mods.len();
                profile.mods.retain(|entry| entry != id);
                let changed = before != profile.mods.len();
                if changed {
                    remaining = Some((profile.mods.clone(), profile.workshop_ids.clone()));
                }
                changed
            } else {
                false
            };
        if let Some((mods, previous)) = remaining {
            let workshop_ids = self.synced_workshop_ids(&mods, &previous);
            if let Some(profile) = self.profiles.iter_mut().find(|profile| profile.id == active) {
                profile.workshop_ids = workshop_ids;
            }
        }
        if changed {
            self.persist_profiles()?;
        }
        Ok(())
    }

    fn persist_profiles(&mut self) -> Result<(), AppError> {
        let store = crate::profiles::ProfileStore {
            schema: crate::profiles::SCHEMA,
            active: self.active_profile.clone(),
            profiles: self.profiles.clone(),
        };
        crate::profiles::save(&store).map_err(|source| AppError::Io {
            path: crate::profiles::path().unwrap_or_default(),
            source,
        })?;
        self.touch();
        Ok(())
    }

    fn write_enabled(&mut self, mods: Vec<String>) -> Result<(), AppError> {
        let target = self.target.as_ref().ok_or(AppError::NoTarget)?;
        let path = target.path.clone();
        let new_game = matches!(&target.kind, TargetKind::NewGame);
        let previous = std::fs::read(&path).ok();
        let written = if is_server(&path) {
            let original = read_text(&path)?.unwrap_or_default();
            let mut server = targets::read_server_ini(&path)?;
            server.mods = mods;
            targets::write_server_mods(&original, &server)
        } else {
            let original = read_text(&path)?.unwrap_or_else(empty_list_text);
            activefile::replace_mods(&original, &mods)?
        };
        if new_game {
            store::keep_recovery(&path)
                .map_err(|source| AppError::Io { path: path.clone(), source })?;
        }
        store::write_guarded(&path, written.as_bytes(), store::game_running())?;
        if let Err(error) = self.reload_list() {
            restore_native(&path, previous.as_deref());
            return Err(error);
        }
        if let Err(error) = self.sync_active_profile() {
            restore_native(&path, previous.as_deref());
            let _ = self.reload_list();
            return Err(error);
        }
        self.touch();
        Ok(())
    }

    fn launch_plan(&self, store: &Path) -> Result<launch::LaunchPlan, AppError> {
        let install = self.install.as_ref().ok_or(AppError::NoInstall)?;
        let files = loaders::files_for(self.loader, &self.loaders);
        let runtime = store.join("runtime");
        let mut plan = launch::build(install, self.loader, &files, &runtime)?;
        launch::apply_overrides(
            &mut plan,
            self.settings.jvm_heap.as_deref(),
            self.settings.launch_args.as_deref().unwrap_or_default(),
            self.settings.debug,
        );
        Ok(plan)
    }

    pub fn launch(&self, store: &Path) -> Result<std::process::ExitStatus, AppError> {
        Ok(launch::run(&self.launch_plan(store)?)?)
    }

    pub fn start_launch(&self, store: &Path) -> Result<std::process::Child, AppError> {
        Ok(launch::start(&self.launch_plan(store)?)?)
    }

    fn clear_target(&mut self) {
        self.target = None;
        self.list = None;
        self.mods.clear();
        self.report = Report::default();
    }
}

fn restore_native(path: &Path, previous: Option<&[u8]>) {
    match previous {
        Some(bytes) => {
            let _ = store::atomic_write(path, bytes);
        }
        None => {
            let _ = std::fs::remove_file(path);
        }
    }
}

fn infer_loader(list: &ActiveList, mods: &[InstalledMod]) -> LoaderKind {
    let mut zombiebuddy = 0usize;
    let mut avrix = 0usize;
    let mut leaf = 0usize;
    for id in &list.mods {
        let Some(item) = mods.iter().find(|item| &item.id == id) else {
            continue;
        };
        match item.loader {
            LoaderKind::ZombieBuddy => zombiebuddy += 1,
            LoaderKind::Avrix => avrix += 1,
            LoaderKind::Leaf => leaf += 1,
            LoaderKind::Vanilla => {}
        }
    }

    let mut ranked = [
        (LoaderKind::ZombieBuddy, zombiebuddy),
        (LoaderKind::Leaf, leaf),
        (LoaderKind::Avrix, avrix),
    ];
    ranked.sort_by(|left, right| {
        right.1.cmp(&left.1).then_with(|| loader_rank(left.0).cmp(&loader_rank(right.0)))
    });
    match ranked[0] {
        (_, 0) => LoaderKind::Vanilla,
        (loader, _) => loader,
    }
}

fn loader_rank(loader: LoaderKind) -> u8 {
    match loader {
        LoaderKind::ZombieBuddy => 0,
        LoaderKind::Leaf => 1,
        LoaderKind::Avrix => 2,
        LoaderKind::Vanilla => 3,
    }
}
