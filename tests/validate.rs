use std::path::PathBuf;

use knox_launcher::activefile::ActiveList;
use knox_launcher::model::LoaderKind;
use knox_launcher::mods::InstalledMod;
use knox_launcher::validate::{Issue, IssueKind, Severity, validate};

fn list(ids: &[&str]) -> ActiveList {
    ActiveList {
        version: 1,
        mods: ids.iter().map(|id| (*id).to_owned()).collect(),
        maps: Vec::new(),
    }
}

fn installed(id: &str, loader: LoaderKind) -> InstalledMod {
    InstalledMod {
        id: id.to_owned(),
        name: id.to_owned(),
        dir: PathBuf::from(format!("/mods/{id}")),
        workshop_id: None,
        loader,
        jars: Vec::new(),
        requires: Vec::new(),
        incompatible: Vec::new(),
        load_after: Vec::new(),
        load_before: Vec::new(),
        author: None,
        description: None,
        version: None,
    }
}

fn blocks(issues: &[Issue]) -> usize {
    issues.iter().filter(|issue| issue.severity == Severity::Block).count()
}

fn warns(issues: &[Issue]) -> usize {
    issues.iter().filter(|issue| issue.severity == Severity::Warn).count()
}

#[test]
fn validate_should_block_missing_mod() {
    let report = validate(&list(&["Missing"]), &[], LoaderKind::Vanilla, &[]);

    assert!(!report.can_launch());
    assert_eq!(blocks(&report.issues), 1);
    assert!(report.issues[0].message.contains("Missing"));
    assert!(!report.issues[0].fixes.is_empty());
}

#[test]
fn validate_should_block_disabled_require_and_offer_enable() {
    let mut primary = installed("Primary", LoaderKind::Vanilla);
    primary.requires.push("Dependency".to_owned());
    let dependency = installed("Dependency", LoaderKind::Vanilla);

    let report = validate(&list(&["Primary"]), &[primary, dependency], LoaderKind::Vanilla, &[]);

    assert!(!report.can_launch());
    assert_eq!(blocks(&report.issues), 1);
    assert!(report.issues[0].fixes.iter().any(|fix| fix == "enable `Dependency`"));
}

#[test]
fn validate_should_block_mutual_incompatible_pair() {
    let mut first = installed("First", LoaderKind::Vanilla);
    let mut second = installed("Second", LoaderKind::Vanilla);
    first.incompatible.push("Second".to_owned());
    second.incompatible.push("First".to_owned());

    let report = validate(&list(&["First", "Second"]), &[first, second], LoaderKind::Vanilla, &[]);

    assert!(!report.can_launch());
    assert_eq!(blocks(&report.issues), 1);
    assert!(report.issues[0].message.contains("First"));
    assert!(report.issues[0].message.contains("Second"));
}

#[test]
fn validate_should_block_a_one_sided_incompatible_declaration() {
    let mut first = installed("First", LoaderKind::Vanilla);
    let second = installed("Second", LoaderKind::Vanilla);
    first.incompatible.push("Second".to_owned());

    let report = validate(&list(&["First", "Second"]), &[first, second], LoaderKind::Vanilla, &[]);

    assert!(!report.can_launch());
    assert_eq!(blocks(&report.issues), 1);
    assert!(report.issues[0].message.contains("First"));
    assert!(report.issues[0].message.contains("Second"));
}

#[test]
fn validate_should_block_loader_mismatch_but_ignore_vanilla_mods() {
    let java = installed("JavaMod", LoaderKind::Avrix);
    let lua = installed("LuaMod", LoaderKind::Vanilla);

    let report = validate(
        &list(&["JavaMod", "LuaMod"]),
        &[java, lua],
        LoaderKind::ZombieBuddy,
        &[LoaderKind::ZombieBuddy],
    );

    assert!(!report.can_launch());
    assert_eq!(blocks(&report.issues), 1);
    assert!(report.issues[0].message.contains("Avrix"));
    assert!(report.issues[0].message.contains("ZombieBuddy"));
}

#[test]
fn validate_should_warn_once_about_duplicate_mod_ids() {
    let mut first = installed("Duplicate", LoaderKind::Vanilla);
    let mut second = installed("Duplicate", LoaderKind::Vanilla);
    first.dir = PathBuf::from("/mods/one/Duplicate");
    second.dir = PathBuf::from("/mods/two/Duplicate");

    let report = validate(&list(&["Duplicate"]), &[first, second], LoaderKind::Vanilla, &[]);

    assert!(report.can_launch());
    assert_eq!(warns(&report.issues), 1);
    assert!(report.issues[0].message.contains("/mods/one/Duplicate"));
    assert!(report.issues[0].message.contains("/mods/two/Duplicate"));
}

#[test]
fn validate_should_warn_when_loadmodafter_target_is_later() {
    let mut first = installed("First", LoaderKind::Vanilla);
    first.load_after.push("Second".to_owned());
    let second = installed("Second", LoaderKind::Vanilla);

    let report = validate(&list(&["First", "Second"]), &[first, second], LoaderKind::Vanilla, &[]);

    assert!(report.can_launch());
    assert_eq!(warns(&report.issues), 1);
    assert!(report.issues[0].message.contains("loadModAfter"));
    assert!(report.issues[0].fixes.iter().any(|fix| fix.contains("Second")));
}

#[test]
fn validate_should_warn_when_loadmodbefore_target_is_earlier() {
    let mut first = installed("First", LoaderKind::Vanilla);
    first.load_before.push("Second".to_owned());
    let second = installed("Second", LoaderKind::Vanilla);

    let report = validate(&list(&["Second", "First"]), &[first, second], LoaderKind::Vanilla, &[]);

    assert!(report.can_launch());
    assert_eq!(warns(&report.issues), 1);
    assert!(report.issues[0].message.contains("loadModBefore"));
}

#[test]
fn validate_should_accept_clean_set() {
    let report = validate(
        &list(&["Lua", "Java"]),
        &[installed("Lua", LoaderKind::Vanilla), installed("Java", LoaderKind::ZombieBuddy)],
        LoaderKind::ZombieBuddy,
        &[LoaderKind::ZombieBuddy],
    );

    assert!(report.can_launch());
    assert!(report.issues.is_empty());
}

#[test]
fn validate_should_block_when_the_selected_loader_is_missing() {
    let report = validate(
        &list(&["Java"]),
        &[installed("Java", LoaderKind::ZombieBuddy)],
        LoaderKind::ZombieBuddy,
        &[],
    );

    assert!(!report.can_launch());
    assert!(report.issues.iter().any(|issue| matches!(
        issue.kind,
        IssueKind::MissingLoader { needed: LoaderKind::ZombieBuddy }
    )));
}

#[test]
fn validate_should_allow_the_loader_once_its_files_are_present() {
    let report = validate(
        &list(&["Java"]),
        &[installed("Java", LoaderKind::ZombieBuddy)],
        LoaderKind::ZombieBuddy,
        &[LoaderKind::ZombieBuddy],
    );

    assert!(report.can_launch());
    assert!(report.issues.is_empty());
}

#[test]
fn validate_should_ignore_loader_requirements() {
    let mut primary = installed("Primary", LoaderKind::ZombieBuddy);
    primary.requires.push("ZombieBuddy".to_owned());

    let report = validate(
        &list(&["Primary"]),
        &[primary],
        LoaderKind::ZombieBuddy,
        &[LoaderKind::ZombieBuddy],
    );

    assert!(
        !report
            .issues
            .iter()
            .any(|issue| matches!(&issue.kind, IssueKind::MissingRequirement { .. }))
    );
}

#[test]
fn validate_should_resolve_workshop_requirements_to_installed_mods() {
    let mut primary = installed("Primary", LoaderKind::Vanilla);
    primary.requires.push("3619862853".to_owned());
    let mut dependency = installed("Dependency", LoaderKind::Vanilla);
    dependency.workshop_id = Some(3_619_862_853);

    let report = validate(&list(&["Primary"]), &[primary, dependency], LoaderKind::Vanilla, &[]);

    assert!(report.issues.iter().any(|issue| matches!(
        &issue.kind,
        IssueKind::MissingRequirement { requirement, installed: true, .. }
            if requirement == "Dependency"
    )));
}

#[test]
fn validate_should_accept_an_enabled_workshop_requirement() {
    let mut primary = installed("Primary", LoaderKind::Vanilla);
    primary.requires.push("3619862853".to_owned());
    let mut dependency = installed("Dependency", LoaderKind::Vanilla);
    dependency.workshop_id = Some(3_619_862_853);

    let report = validate(
        &list(&["Primary", "Dependency"]),
        &[primary, dependency],
        LoaderKind::Vanilla,
        &[],
    );

    assert!(
        !report
            .issues
            .iter()
            .any(|issue| matches!(&issue.kind, IssueKind::MissingRequirement { .. }))
    );
}
