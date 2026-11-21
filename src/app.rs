use std::collections::HashSet;
use std::path::{Path, PathBuf};

use sha2::{Digest as _, Sha256};

use crate::activefile::{self, ActiveList};
use crate::install::{self, DetectEnv};
use crate::launch;
use crate::loaders;
use crate::model::{Install, InstallSource, LoaderKind, Target, TargetKind};
use crate::mods::{self, InstalledMod};
use crate::profile::{self, JarHash, Profile};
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
    pub settings: crate::settings::Settings,
    pub profiles: Vec<crate::profiles::ModProfile>,
    pub active_profile: Option<String>,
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
        let settings = crate::settings::Settings::load();
        let mut env = DetectEnv::from_system();
        env.manual = settings.game_dir.iter().cloned().collect();
        env.cache_dir = settings.cache_dir.clone();
        Self::with_env_and_settings(env, settings)
    }

    #[must_use]
    pub fn blank() -> Self {
        let settings = crate::settings::Settings::load();
        let mut env = DetectEnv::from_system();
        env.manual = settings.game_dir.iter().cloned().collect();
        env.cache_dir = settings.cache_dir.clone();
        let store = crate::profiles::load();
        Self {
            env,
            installs: Vec::new(),
            install: None,
            targets: Vec::new(),
            target: None,
            list: None,
            mods: Vec::new(),
            report: Report::default(),
            loader: LoaderKind::Vanilla,
            settings,
            profiles: store.profiles,
            active_profile: store.active,
        }
    }

    #[must_use]
    pub fn with_env(env: DetectEnv) -> Self {
        Self::with_env_store(
            env,
            crate::settings::Settings::default(),
            crate::profiles::Store::default(),
        )
    }

    #[must_use]
    pub fn with_env_and_settings(env: DetectEnv, settings: crate::settings::Settings) -> Self {
        Self::with_env_store(env, settings, crate::profiles::load())
    }

    fn with_env_store(
        env: DetectEnv,
        settings: crate::settings::Settings,
        store: crate::profiles::Store,
    ) -> Self {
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
            settings,
            profiles: store.profiles,
            active_profile: store.active,
        };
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
        session
    }
    pub fn select_install(&mut self, index: usize) -> Result<(), AppError> {
        let install = self.installs.get(index).cloned().ok_or(AppError::NoInstall)?;
        self.targets = targets::discover(&install.cache_dir);
        self.install = Some(install);
        self.clear_target();
        if !self.targets.is_empty() {
            self.select_target(0)?;
        }
        Ok(())
    }
    pub fn select_target(&mut self, index: usize) -> Result<(), AppError> {
        self.load_target(index, true)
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
            loaders::detect(install).into_iter().map(|entry| entry.kind).collect();
        let report = validate::validate(&list, &mods, self.loader, &available);
        self.target = Some(target);
        self.list = Some(list);
        self.mods = mods;
        self.report = report;
        Ok(())
    }
    pub fn reload(&mut self) -> Result<(), AppError> {
        let Some(current) = self.target.as_ref() else {
            return Err(AppError::NoTarget);
        };
        let path = current.path.clone();
        let index =
            self.targets.iter().position(|target| target.path == path).ok_or(AppError::NoTarget)?;
        self.load_target(index, true)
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
            self.install.as_ref().map_or_else(Vec::new, |install| {
                loaders::detect(install).into_iter().map(|entry| entry.kind).collect()
            });
        let report = validate::validate(&list, &self.mods, self.loader, &available);
        self.target = Some(target);
        self.list = Some(list);
        self.report = report;
        Ok(())
    }
    fn conflicts_for(&self, mod_id: &str) -> std::collections::HashSet<String> {
        let mut conflicts = std::collections::HashSet::new();
        if let Some(found) = self.mods.iter().find(|item| item.id == mod_id) {
            conflicts.extend(found.incompatible.iter().cloned());
        }
        for found in &self.mods {
            if found.incompatible.iter().any(|other| other == mod_id) {
                conflicts.insert(found.id.clone());
            }
        }
        conflicts.remove(mod_id);
        conflicts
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
        let mut mods = self.list.as_ref().ok_or(AppError::NoTarget)?.mods.clone();
        let mut added = 0;
        for item in &self.mods {
            let Some(position) = mods.iter().position(|id| id == &item.id) else {
                continue;
            };
            for requirement in &item.requires {
                if !installed.contains(requirement.as_str())
                    || mods.iter().any(|id| id == requirement)
                {
                    continue;
                }
                let position = mods.iter().position(|id| id == &item.id).unwrap_or(position);
                mods.insert(position, requirement.clone());
                added += 1;
            }
        }
        if added > 0 {
            self.write_enabled(mods)?;
        }
        Ok(added)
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
            self.profiles.push(crate::profiles::ModProfile {
                id,
                name,
                loader,
                mods: list.mods,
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
    ) -> Result<(), AppError> {
        if profile.id.trim().is_empty()
            || self.profiles.iter().any(|existing| existing.id == profile.id)
        {
            profile.id = crate::profiles::new_id();
            if self.profiles.iter().any(|existing| existing.name == profile.name) {
                profile.name = format!("{} (imported)", profile.name);
            }
        }
        self.profiles.push(profile);
        self.persist_profiles()
    }

    #[must_use]
    pub fn active_profile(&self) -> Option<&crate::profiles::ModProfile> {
        let id = self.active_profile.as_ref()?;
        self.profiles.iter().find(|profile| &profile.id == id)
    }

    pub fn activate_profile(&mut self, id: &str) -> Result<(), AppError> {
        let profile = self
            .profiles
            .iter()
            .find(|profile| profile.id == id)
            .cloned()
            .ok_or(AppError::NoTarget)?;
        if self.target.is_some() {
            self.write_enabled(profile.mods)?;
        }
        self.active_profile = Some(profile.id.clone());
        self.loader = profile.loader;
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
        self.profiles.push(crate::profiles::ModProfile {
            id: id.clone(),
            name: name.to_owned(),
            loader: self.loader,
            mods,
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

    fn persist_profiles(&self) -> Result<(), AppError> {
        let store = crate::profiles::Store {
            schema: crate::profiles::SCHEMA,
            active: self.active_profile.clone(),
            profiles: self.profiles.clone(),
        };
        crate::profiles::save(&store).map_err(|source| AppError::Io {
            path: crate::profiles::path().unwrap_or_default(),
            source,
        })
    }

    fn write_enabled(&mut self, mods: Vec<String>) -> Result<(), AppError> {
        let target = self.target.as_ref().ok_or(AppError::NoTarget)?;
        let path = target.path.clone();
        let written = if is_server(&path) {
            let original = read_text(&path)?.unwrap_or_default();
            let mut server = targets::read_server_ini(&path)?;
            server.mods = mods;
            targets::write_server_mods(&original, &server)
        } else {
            let original = read_text(&path)?.unwrap_or_else(empty_list_text);
            activefile::replace_mods(&original, &mods)?
        };
        store::write_guarded(&path, written.as_bytes(), store::game_running())?;
        self.reload_list()
    }

    pub fn export_profile(&self) -> Result<Profile, AppError> {
        let target = self.target.as_ref().ok_or(AppError::NoTarget)?;
        let list = self.list.as_ref().ok_or(AppError::NoTarget)?;
        let enabled: Vec<&str> = list.mods.iter().map(String::as_str).collect();
        let mut jars: Vec<JarHash> = self
            .mods
            .iter()
            .filter(|installed| enabled.contains(&installed.id.as_str()))
            .flat_map(|installed| installed.jars.iter())
            .map(|path| Ok(JarHash { path: path.clone(), sha256: hash_file(path)? }))
            .collect::<Result<_, AppError>>()?;
        jars.sort_by(|left, right| left.path.cmp(&right.path));

        Ok(Profile {
            schema: profile::SCHEMA,
            id: format!("{:x}", Sha256::digest(target.path.to_string_lossy().as_bytes())),
            name: target_label(target),
            target: target.path.clone(),
            loader: self.loader,
            loader_version: None,
            jars,
        })
    }
    fn launch_plan(&self, store: &Path) -> Result<launch::LaunchPlan, AppError> {
        let install = self.install.as_ref().ok_or(AppError::NoInstall)?;
        let detected = loaders::detect(install);
        let files = loaders::files_for(self.loader, &detected);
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

fn hash_file(path: &Path) -> Result<String, AppError> {
    crate::hash::sha256_file(path)
        .map_err(|source| AppError::Io { path: path.to_path_buf(), source })
}

fn target_label(target: &Target) -> String {
    match &target.kind {
        TargetKind::NewGame => "New game".to_owned(),
        TargetKind::Save { mode, name } => format!("{mode} / {name}"),
        TargetKind::Server { name } => format!("Server {name}"),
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
