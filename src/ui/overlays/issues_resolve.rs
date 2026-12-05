use super::super::*;
use super::issue_groups::IssueGroup;

impl KnoxApp {
    pub(super) fn resolve_all_issues(&mut self, cx: &mut Context<Self>) {
        let mut resolved = 0usize;
        let mut errors = Vec::new();
        match self.resolve_requirements() {
            Ok(count) => resolved += count,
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
        let result = match group {
            IssueGroup::MissingMods => self.resolve_missing_mods(cx),
            IssueGroup::Loader => self.resolve_loader(cx),
            IssueGroup::Requirements => self.resolve_requirements(),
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

    fn resolve_requirements(&mut self) -> Result<usize, String> {
        self.session.enable_requirements().map_err(|error| error.to_string())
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
            let installed = self.session.mods.iter().any(|item| {
                item.id == id || item.workshop_id.is_some_and(|workshop| workshop.to_string() == id)
            });
            if installed {
                continue;
            }
            self.start_download(id.clone(), format!("Workshop {id}"), cx);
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
