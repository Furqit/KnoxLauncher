use std::collections::{HashMap, HashSet};

use crate::activefile::ActiveList;
use crate::loaders;
use crate::model::LoaderKind;
use crate::mods::InstalledMod;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Block,
    Warn,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IssueKind {
    MissingMod { id: String },
    MissingRequirement { mod_id: String, requirement: String, installed: bool },
    Incompatible { first: String, second: String },
    LoaderMismatch { mod_id: String, needed: LoaderKind },
    MissingLoader { needed: LoaderKind },
    DuplicateId { id: String, paths: Vec<String> },
    LoadOrder { mod_id: String, target: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub severity: Severity,
    pub kind: IssueKind,
    pub message: String,
    pub fixes: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    pub issues: Vec<Issue>,
}

impl Report {
    #[must_use]
    pub fn can_launch(&self) -> bool {
        !self.issues.iter().any(|issue| issue.severity == Severity::Block)
    }

    #[must_use]
    pub fn blocks(&self) -> usize {
        self.issues.iter().filter(|issue| issue.severity == Severity::Block).count()
    }

    #[must_use]
    pub fn warns(&self) -> usize {
        self.issues.iter().filter(|issue| issue.severity == Severity::Warn).count()
    }
}

fn resolve_requirement<'a>(required: &str, mods: &'a [InstalledMod]) -> Option<&'a str> {
    mods.iter()
        .find(|item| item.id == required)
        .or_else(|| {
            mods.iter().find(|item| {
                item.workshop_id.is_some_and(|workshop| workshop.to_string() == required)
            })
        })
        .map(|item| item.id.as_str())
}

#[must_use]
pub fn incompatible(first: &InstalledMod, second: &InstalledMod) -> bool {
    first.incompatible.iter().any(|id| id == &second.id)
        || second.incompatible.iter().any(|id| id == &first.id)
}

pub fn validate(
    list: &ActiveList,
    mods: &[InstalledMod],
    loader: LoaderKind,
    available: &[LoaderKind],
) -> Report {
    let mut issues = Vec::new();
    let enabled: HashSet<&str> = list.mods.iter().map(String::as_str).collect();
    let mut by_id: HashMap<&str, Vec<&InstalledMod>> = HashMap::new();
    for installed in mods {
        by_id.entry(installed.id.as_str()).or_default().push(installed);
    }

    let mut missing = HashSet::new();
    for id in &list.mods {
        if !by_id.contains_key(id.as_str()) && missing.insert(id.as_str()) {
            issues.push(Issue {
                severity: Severity::Block,
                kind: IssueKind::MissingMod { id: id.clone() },
                message: format!("`{id}` is in the active list but is not installed"),
                fixes: vec![
                    format!("install `{id}`"),
                    format!("remove `{id}` from the active list"),
                ],
            });
        }
    }

    for installed in mods {
        if !enabled.contains(installed.id.as_str()) {
            continue;
        }
        for required in &installed.requires {
            if loaders::is_loader_requirement(required) {
                continue;
            }
            let resolved = resolve_requirement(required, mods);
            let target = resolved.unwrap_or(required.as_str());
            if enabled.contains(target) {
                continue;
            }
            let (message, fixes) = if resolved.is_some() {
                (
                    format!(
                        "`{}` requires `{}`, which is installed but disabled",
                        installed.id, target
                    ),
                    vec![format!("enable `{target}`")],
                )
            } else {
                (
                    format!("`{}` requires `{}`, which is not installed", installed.id, target),
                    vec![
                        format!("install `{target}`"),
                        format!("remove `{target}` from `{}`'s require list", installed.id),
                    ],
                )
            };
            issues.push(Issue {
                severity: Severity::Block,
                kind: IssueKind::MissingRequirement {
                    mod_id: installed.id.clone(),
                    requirement: target.to_owned(),
                    installed: resolved.is_some(),
                },
                message,
                fixes,
            });
        }
    }

    for (index, first) in mods.iter().enumerate() {
        if !enabled.contains(first.id.as_str()) {
            continue;
        }
        for second in mods.iter().skip(index + 1) {
            if !enabled.contains(second.id.as_str()) || !incompatible(first, second) {
                continue;
            }
            issues.push(Issue {
                severity: Severity::Block,
                kind: IssueKind::Incompatible {
                    first: first.id.clone(),
                    second: second.id.clone(),
                },
                message: format!("`{}` and `{}` are incompatible", first.id, second.id),
                fixes: vec![format!("disable `{}`", first.id), format!("disable `{}`", second.id)],
            });
        }
    }

    for installed in mods {
        if !enabled.contains(installed.id.as_str()) || installed.loader == LoaderKind::Vanilla {
            continue;
        }
        let compatible = loader == installed.loader;
        if !compatible {
            issues.push(Issue {
                severity: Severity::Block,
                kind: IssueKind::LoaderMismatch {
                    mod_id: installed.id.clone(),
                    needed: installed.loader,
                },
                message: format!(
                    "`{}` needs the {:?} loader but the profile uses {loader:?}",
                    installed.id, installed.loader
                ),
                fixes: vec![
                    format!("select the {:?} loader", installed.loader),
                    format!("disable `{}`", installed.id),
                ],
            });
        }
    }

    if loader != LoaderKind::Vanilla && !available.contains(&loader) {
        issues.push(Issue {
            severity: Severity::Block,
            kind: IssueKind::MissingLoader { needed: loader },
            message: format!("the {loader:?} loader is selected but its files are not installed"),
            fixes: vec![
                format!("install the {loader:?} loader"),
                "switch this profile to Vanilla".to_owned(),
            ],
        });
    }

    let mut duplicates = HashSet::new();
    for installed in mods {
        if let Some(entries) = by_id.get(installed.id.as_str())
            && entries.len() > 1
            && duplicates.insert(installed.id.as_str())
        {
            let paths: Vec<String> =
                entries.iter().map(|entry| entry.dir.display().to_string()).collect();
            issues.push(Issue {
                severity: Severity::Warn,
                kind: IssueKind::DuplicateId { id: installed.id.clone(), paths: paths.clone() },
                message: format!(
                    "multiple installed mods use the id `{}`: {}",
                    installed.id,
                    paths.join(", ")
                ),
                fixes: vec![format!("remove or rename duplicate `{}` folders", installed.id)],
            });
        }
    }

    let positions: HashMap<&str, usize> =
        list.mods.iter().enumerate().map(|(index, id)| (id.as_str(), index)).collect();
    for installed in mods {
        let Some(&position) = positions.get(installed.id.as_str()) else {
            continue;
        };
        for target in &installed.load_after {
            if let Some(&other) = positions.get(target.as_str())
                && other > position
            {
                issues.push(Issue {
                    severity: Severity::Warn,
                    kind: IssueKind::LoadOrder {
                        mod_id: installed.id.clone(),
                        target: target.clone(),
                    },
                    message: format!(
                        "`{}` lists `{target}` in loadModAfter, but `{target}` loads after it",
                        installed.id
                    ),
                    fixes: vec![format!("move `{target}` before `{}`", installed.id)],
                });
            }
        }
        for target in &installed.load_before {
            if let Some(&other) = positions.get(target.as_str())
                && other < position
            {
                issues.push(Issue {
                    severity: Severity::Warn,
                    kind: IssueKind::LoadOrder {
                        mod_id: installed.id.clone(),
                        target: target.clone(),
                    },
                    message: format!(
                        "`{}` lists `{target}` in loadModBefore, but `{target}` loads before it",
                        installed.id
                    ),
                    fixes: vec![format!("move `{target}` after `{}`", installed.id)],
                });
            }
        }
    }

    Report { issues }
}
