use super::super::*;
use super::issue_groups::IssueGroup;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

fn requirement_cache() -> &'static Mutex<HashMap<String, (String, String)>> {
    static CACHE: OnceLock<Mutex<HashMap<String, (String, String)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

enum RequirementOutcome {
    Resolved(usize),
    Started,
}

fn is_loader_workshop_id(id: &str) -> bool {
    [LoaderKind::ZombieBuddy, LoaderKind::Avrix, LoaderKind::Leaf]
        .into_iter()
        .filter_map(crate::loaders::workshop_id)
        .any(|workshop| workshop == id)
}

fn title_has_word(title: &str, needle: &str) -> bool {
    let title = title.to_lowercase();
    let needle = needle.to_lowercase();
    let words: Vec<&str> = title
        .split(|value: char| !value.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let search: Vec<&str> = needle
        .split(|value: char| !value.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    !search.is_empty() && search.iter().all(|word| words.contains(word))
}

impl KnoxApp {
    pub(super) fn resolve_all_issues(&mut self, cx: &mut Context<Self>) {
        let mut resolved = 0usize;
        let mut started = false;
        let mut errors = Vec::new();
        match self.resolve_requirements(cx) {
            Ok(RequirementOutcome::Resolved(count)) => resolved += count,
            Ok(RequirementOutcome::Started) => started = true,
            Err(error) => errors.push(error),
        }
        match self.resolve_conflicts() {
            Ok(count) => resolved += count,
            Err(error) => errors.push(error),
        }
        match self.resolve_loader(cx) {
            Ok(count) => resolved += count,
            Err(error) => errors.push(error),
        }
        match self.resolve_missing_mods(cx) {
            Ok(count) => resolved += count,
            Err(error) => errors.push(error),
        }
        match self.resolve_load_order() {
            Ok(count) => resolved += count,
            Err(error) => errors.push(error),
        }
        if started {
            cx.notify();
            return;
        }
        if resolved == 0 {
            if let Some(error) = errors.first() {
                self.warn(error.clone(), cx);
            } else {
                self.warn("Nothing could be resolved automatically", cx);
            }
        } else {
            self.message(format!("Resolved {resolved} issue(s)"), cx);
        }
        cx.notify();
    }

    pub(super) fn resolve_issue_group(&mut self, group: IssueGroup, cx: &mut Context<Self>) {
        if group == IssueGroup::Requirements {
            match self.resolve_requirements(cx) {
                Ok(RequirementOutcome::Resolved(0)) => {
                    self.warn("Nothing could be resolved in this category", cx);
                }
                Ok(RequirementOutcome::Resolved(count)) => {
                    self.message(format!("Resolved {count} issue(s)"), cx);
                }
                Ok(RequirementOutcome::Started) => {}
                Err(error) => self.fail("Could not resolve the category", &error, cx),
            }
            cx.notify();
            return;
        }
        let result = match group {
            IssueGroup::MissingMods => self.resolve_missing_mods(cx),
            IssueGroup::Loader => self.resolve_loader(cx),
            IssueGroup::Requirements => unreachable!(),
            IssueGroup::Conflicts => self.resolve_conflicts(),
            IssueGroup::LoadOrder => self.resolve_load_order(),
            IssueGroup::Duplicates | IssueGroup::LauncherData => {
                self.warn("This category needs manual changes", cx);
                return;
            }
        };
        match result {
            Ok(0) => self.warn("Nothing could be resolved in this category", cx),
            Ok(count) => self.message(format!("Resolved {count} issue(s)"), cx),
            Err(error) => self.fail("Could not resolve the category", &error, cx),
        }
        cx.notify();
    }

    fn resolve_requirements(
        &mut self,
        cx: &mut Context<Self>,
    ) -> Result<RequirementOutcome, String> {
        let enabled = self.session.enable_requirements().map_err(|error| error.to_string())?;
        let mut missing = Vec::new();
        for issue in &self.session.report.issues {
            if let IssueKind::MissingRequirement { requirement, installed: false, .. } = &issue.kind
            {
                let requirement = requirement.trim().trim_start_matches('\\');
                if !requirement.is_empty() && !missing.iter().any(|entry| entry == requirement) {
                    missing.push(requirement.to_owned());
                }
            }
        }
        if missing.is_empty() {
            return Ok(RequirementOutcome::Resolved(enabled));
        }
        let mut direct = 0usize;
        let mut search = Vec::new();
        for requirement in &missing {
            if crate::model::is_workshop_id(requirement) {
                self.start_download(
                    requirement.clone(),
                    format!("Required Workshop item {requirement}"),
                    cx,
                );
                direct += 1;
            } else {
                search.push(requirement.clone());
            }
        }
        if search.is_empty() {
            return Ok(if direct > 0 {
                RequirementOutcome::Started
            } else {
                RequirementOutcome::Resolved(enabled)
            });
        }
        let installed: Vec<String> = self
            .session
            .mods
            .iter()
            .filter_map(|item| item.workshop_id.map(|workshop| workshop.to_string()))
            .collect();
        self.message("Looking up the missing Workshop requirements", cx);
        cx.spawn(async move |this, cx| {
            let found = cx
                .background_executor()
                .spawn(async move {
                    let mut found = Vec::new();
                    for requirement in search {
                        if let Some(cached) = requirement_cache()
                            .lock()
                            .ok()
                            .and_then(|cache| cache.get(&requirement).cloned())
                        {
                            found.push(cached);
                            continue;
                        }
                        let needle = requirement.to_lowercase();
                        let mut value = None;
                        for page in 1..=2 {
                            let Ok((items, _)) = crate::workshop::browse(
                                &requirement,
                                crate::workshop::Sort::Popular,
                                page,
                                &[],
                                None,
                            ) else {
                                continue;
                            };
                            let best = items
                                .iter()
                                .enumerate()
                                .filter(|(_, item)| {
                                    !installed.contains(&item.id)
                                        && !is_loader_workshop_id(&item.id)
                                        && title_has_word(&item.title, &needle)
                                })
                                .min_by_key(|(index, item)| {
                                    let title = item.title.to_lowercase();
                                    let rank = if title == needle {
                                        0
                                    } else if title.ends_with(&needle) {
                                        1
                                    } else if title.starts_with(&needle) {
                                        2
                                    } else {
                                        3
                                    };
                                    (rank, *index)
                                });
                            if let Some((_, item)) = best {
                                value = Some((item.id.clone(), item.title.clone()));
                                break;
                            }
                        }
                        if let Some(value) = value {
                            if let Ok(mut cache) = requirement_cache().lock() {
                                cache.insert(requirement, value.clone());
                            }
                            found.push(value);
                        }
                    }
                    found
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let mut queued = 0usize;
                for (id, title) in found {
                    if this.download.as_ref().is_some_and(|download| download.id == id)
                        || this.download_queue.iter().any(|(pending, _, _)| pending == &id)
                    {
                        continue;
                    }
                    this.start_download(id, title, cx);
                    queued += 1;
                }
                if queued == 0 {
                    this.warn("No missing Workshop requirements were found", cx);
                }
            });
        })
        .detach();
        Ok(RequirementOutcome::Started)
    }

    fn resolve_conflicts(&mut self) -> Result<usize, String> {
        let mut ids: Vec<String> = self
            .session
            .report
            .issues
            .iter()
            .filter_map(|issue| match &issue.kind {
                IssueKind::Incompatible { second, .. } => Some(second.clone()),
                _ => None,
            })
            .collect();
        ids.sort();
        ids.dedup();
        if ids.is_empty() {
            return Ok(0);
        }
        self.session.disable_mods(&ids).map_err(|error| error.to_string())
    }

    fn resolve_loader(&mut self, cx: &mut Context<Self>) -> Result<usize, String> {
        let mut mismatches: Vec<LoaderKind> = Vec::new();
        let mut missing: Vec<LoaderKind> = Vec::new();
        for issue in &self.session.report.issues {
            match &issue.kind {
                IssueKind::LoaderMismatch { needed, .. } => {
                    if !mismatches.contains(needed) {
                        mismatches.push(*needed);
                    }
                }
                IssueKind::MissingLoader { needed } if !missing.contains(needed) => {
                    missing.push(*needed);
                }
                _ => {}
            }
        }
        if !mismatches.is_empty() {
            if mismatches.len() > 1 {
                return Err("The enabled mods need different loaders".to_owned());
            }
            let needed = mismatches[0];
            let Some(profile_id) = self.session.active_profile.clone() else {
                self.session.loader = needed;
                self.refresh_detection();
                if !self.detected_loaders.iter().any(|loader| loader.kind == needed) {
                    self.install_loader(needed, cx);
                }
                return Ok(1);
            };
            self.change_profile_loader(&profile_id, needed, cx);
            return Ok(1);
        }
        if missing.is_empty() {
            return Ok(0);
        }
        let mut started = 0;
        for needed in missing {
            if !self.detected_loaders.iter().any(|loader| loader.kind == needed) {
                self.install_loader(needed, cx);
                started += 1;
            }
        }
        if started == 0 {
            return Err("The required loaders are already installed".to_owned());
        }
        Ok(started)
    }

    fn resolve_missing_mods(&mut self, cx: &mut Context<Self>) -> Result<usize, String> {
        let mut workshop_ids = self
            .session
            .active_profile()
            .map(|profile| profile.workshop_ids.clone())
            .unwrap_or_default();
        workshop_ids.sort();
        workshop_ids.dedup();
        let mut queued = 0;
        for id in workshop_ids {
            let installed = self.session.mods.iter().any(|item| item.workshop_matches(&id));
            if installed {
                continue;
            }
            self.start_workshop_download(id, cx);
            queued += 1;
        }
        if queued == 0 {
            Err("No Workshop downloads are available for the missing mods".to_owned())
        } else {
            Ok(queued)
        }
    }

    fn resolve_load_order(&mut self) -> Result<usize, String> {
        self.session.sort_load_order().map_err(|error| error.to_string())
    }
}
