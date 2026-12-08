use super::*;

pub(super) fn dialogs_disabled() -> bool {
    false
}

pub(super) fn open_with_desktop(path: &Path) {
    if dialogs_disabled() {
        return;
    }
    let spec = crate::platform::open_path(crate::platform::current(), path);
    let _ = spec.spawn();
}

pub(super) fn open_link(url: &str) {
    if dialogs_disabled() {
        return;
    }
    crate::platform::open_url_now(url);
}

pub(super) fn has_picker() -> bool {
    if dialogs_disabled() {
        return false;
    }
    if crate::platform::current() == Platform::Windows {
        return true;
    }
    ["kdialog", "zenity"]
        .iter()
        .any(|program| std::process::Command::new(program).arg("--version").output().is_ok())
}

pub(super) fn run_spec(spec: &crate::platform::CommandSpec) -> Option<PathBuf> {
    let output = spec.output().ok()?;
    if !output.status.success() {
        return None;
    }
    let path = String::from_utf8_lossy(&output.stdout);
    let path = path.trim_start_matches('\u{feff}').trim().to_owned();
    if path.is_empty() { None } else { Some(PathBuf::from(path)) }
}

fn run_picker(candidates: [(&str, Vec<&str>); 2]) -> Option<PathBuf> {
    for (program, args) in candidates {
        match std::process::Command::new(program).args(&args).output() {
            Ok(output) => {
                if !output.status.success() {
                    return None;
                }
                let path = String::from_utf8_lossy(&output.stdout).trim().to_owned();
                return if path.is_empty() { None } else { Some(PathBuf::from(path)) };
            }
            Err(_) => continue,
        }
    }
    None
}

pub(super) fn pick_directory(start: &Path) -> Option<PathBuf> {
    if dialogs_disabled() {
        return None;
    }
    if crate::platform::current() == Platform::Windows {
        return run_spec(&crate::platform::folder_dialog(start));
    }
    let start_text = start.display().to_string();
    let zenity_start = format!("--filename={start_text}/");
    run_picker([
        ("kdialog", vec!["--getexistingdirectory", &start_text]),
        ("zenity", vec!["--file-selection", "--directory", &zenity_start]),
    ])
}

pub(super) fn pick_file(start: &Path) -> Option<PathBuf> {
    if dialogs_disabled() {
        return None;
    }
    if crate::platform::current() == Platform::Windows {
        return run_spec(&crate::platform::file_dialog(start));
    }
    let start_text = start.display().to_string();
    let zenity_start = format!("--filename={start_text}/");
    run_picker([
        ("kdialog", vec!["--getopenfilename", &start_text, "*.zip"]),
        (
            "zenity",
            vec!["--file-selection", "--file-filter=Zip archives (*.zip) | *.zip", &zenity_start],
        ),
    ])
}

pub(super) fn relative_time(stamp: Option<u64>) -> String {
    let Some(stamp) = stamp.filter(|value| *value > 0) else {
        return "never used".to_owned();
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64);
    let seconds = now.saturating_sub(stamp) / 1000;
    match seconds {
        0..=59 => "just used".to_owned(),
        60..=3599 => format!("used {}m ago", seconds / 60),
        3600..=86_399 => format!("used {}h ago", seconds / 3600),
        _ => format!("used {}d ago", seconds / 86_400),
    }
}

pub(super) fn counted(count: usize, singular: &str, plural: &str) -> String {
    format!("{count} {}", if count == 1 { singular } else { plural })
}

pub(super) fn plural(count: u64) -> &'static str {
    if count == 1 { "" } else { "s" }
}

pub(super) fn checked_ago(stamp: u64) -> String {
    if stamp == 0 {
        return "Not checked yet".to_owned();
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    let seconds = now.saturating_sub(stamp);
    match seconds {
        0..=59 => "Checked just now".to_owned(),
        60..=3599 => format!("Checked {}m ago", seconds / 60),
        3600..=86_399 => format!("Checked {}h ago", seconds / 3600),
        _ => format!("Checked {}d ago", seconds / 86_400),
    }
}

pub(super) fn compact(value: u64) -> String {
    if value >= 1_000_000 {
        format!("{:.1}m", value as f64 / 1_000_000.0)
    } else if value >= 1_000 {
        format!("{:.1}k", value as f64 / 1_000.0)
    } else {
        value.to_string()
    }
}

pub(super) fn size_text(bytes: u64) -> String {
    if bytes >= 1_048_576 {
        format!("{:.1} MB", bytes as f64 / 1_048_576.0)
    } else if bytes >= 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

pub(super) fn this_installed(
    this: &mut KnoxApp,
    path: &std::path::Path,
    workshop_id: &str,
) -> Vec<String> {
    let ids: Vec<String> = this
        .shell
        .session
        .mods
        .iter()
        .filter(|item| {
            this.mod_workshop_id(item).is_some_and(|workshop| workshop.to_string() == workshop_id)
                || item.dir == path
                || item.dir.starts_with(path)
        })
        .map(|item| item.id.clone())
        .collect();
    workshop::mark_installed(workshop_id);
    this.mods.mod_updates.remove(workshop_id);
    ids
}

pub(super) fn logo_path() -> Option<&'static std::path::Path> {
    static LOGO: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    LOGO.get_or_init(|| {
        let dir = crate::settings::config_dir()?.join("cache");
        std::fs::create_dir_all(&dir).ok()?;
        let path = dir.join("knox-logo.svg");
        const BYTES: &[u8] = include_bytes!("../../assets/knox-logo.svg");
        if std::fs::read(&path).map_or(true, |existing| existing != BYTES) {
            std::fs::write(&path, BYTES).ok()?;
        }
        Some(path)
    })
    .as_deref()
}
