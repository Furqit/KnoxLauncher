use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};

use crate::model::Platform;

#[cfg(windows)]
pub(crate) fn hidden_command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    use std::os::windows::process::CommandExt as _;

    let mut command = Command::new(program);
    command.creation_flags(0x0800_0000);
    command
}

#[cfg(not(windows))]
pub(crate) fn hidden_command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    Command::new(program)
}

pub const LINUX_STEAMCMD_URL: &str =
    "https://steamcdn-a.akamaihd.net/client/installer/steamcmd_linux.tar.gz";
pub const WINDOWS_STEAMCMD_URL: &str =
    "https://steamcdn-a.akamaihd.net/client/installer/steamcmd.zip";

#[must_use]
pub fn current() -> Platform {
    if cfg!(windows) { Platform::Windows } else { Platform::Linux }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandSpec {
    pub program: &'static str,
    pub args: Vec<String>,
}

impl CommandSpec {
    fn new(program: &'static str, args: impl IntoIterator<Item = String>) -> Self {
        Self { program, args: args.into_iter().collect() }
    }

    pub fn spawn(&self) -> std::io::Result<Child> {
        Command::new(self.program).args(&self.args).stdin(Stdio::null()).spawn()
    }

    pub fn output(&self) -> std::io::Result<Output> {
        Command::new(self.program).args(&self.args).output()
    }
}

#[must_use]
pub fn open_path(platform: Platform, path: &Path) -> CommandSpec {
    match platform {
        Platform::Windows => CommandSpec::new("explorer", [path.display().to_string()]),
        Platform::Linux => CommandSpec::new("xdg-open", [path.display().to_string()]),
    }
}

#[must_use]
pub fn open_url(platform: Platform, url: &str) -> CommandSpec {
    match platform {
        Platform::Windows => {
            CommandSpec::new("rundll32", ["url.dll,FileProtocolHandler".to_owned(), url.to_owned()])
        }
        Platform::Linux => CommandSpec::new("xdg-open", [url.to_owned()]),
    }
}

pub fn open_url_now(url: &str) {
    let spec = open_url(crate::platform::current(), url);
    let _ = spec.spawn();
}

#[cfg(windows)]
#[must_use]
pub fn game_pid() -> Option<u32> {
    windows_game_pid()
}

#[cfg(not(windows))]
#[must_use]
pub fn game_pid() -> Option<u32> {
    linux_game_pid()
}

pub fn stop_game(pid: u32) -> std::io::Result<()> {
    let pid = pid.to_string();
    #[cfg(windows)]
    {
        let status = hidden_command("taskkill").args(["/PID", &pid, "/T", "/F"]).status()?;
        return if status.success() {
            Ok(())
        } else {
            Err(std::io::Error::other(format!("stop failed: {status}")))
        };
    }
    #[cfg(not(windows))]
    {
        let alive = hidden_command("kill").args(["-0", pid.as_str()]).status();
        if !alive.is_ok_and(|status| status.success()) {
            return Ok(());
        }
        let group = format!("-{pid}");
        let status = hidden_command("kill").args(["-TERM", "--", group.as_str()]).status()?;
        if status.success() {
            return Ok(());
        }
        let status = hidden_command("kill").args(["-TERM", pid.as_str()]).status()?;
        if status.success() {
            Ok(())
        } else {
            Err(std::io::Error::other(format!("stop failed: {status}")))
        }
    }
}

#[cfg(not(windows))]
fn linux_game_pid() -> Option<u32> {
    for entry in std::fs::read_dir("/proc").ok()?.flatten() {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        let path = entry.path();
        let comm = std::fs::read_to_string(path.join("comm")).unwrap_or_default();
        let comm = comm.trim();
        if is_game_comm(comm) {
            return Some(pid);
        }
        if !comm.is_empty() && comm != "java" {
            continue;
        }
        let Ok(cmdline) = std::fs::read(path.join("cmdline")) else {
            continue;
        };
        if is_game_cmdline(&cmdline) {
            return Some(pid);
        }
    }
    None
}

#[cfg(not(windows))]
fn is_game_comm(comm: &str) -> bool {
    matches!(comm, "ProjectZomboid64" | "ProjectZomboid32" | "ProjectZomboid6")
}

#[cfg(not(windows))]
fn is_game_cmdline(cmdline: &[u8]) -> bool {
    let text = String::from_utf8_lossy(cmdline).replace('\0', " ").to_ascii_lowercase();
    let main = text.contains("zombie/gamestates/mainscreenstate")
        || text.contains("zombie.gamestates.mainscreenstate");
    let game = text.contains("projectzomboid") || text.contains("zomboid.jar");
    main && game
}

#[cfg(windows)]
fn windows_game_pid() -> Option<u32> {
    let output = hidden_command("powershell")
        .args([
            "-NoProfile",
            "-Command",
            "Get-CimInstance Win32_Process | Where-Object { $_.Name -notmatch '^(powershell|pwsh|knox-)' -and ($_.Name -match '^ProjectZomboid(64|32)?\\.exe$' -or $_.CommandLine -match 'projectzomboid|pzexeconfig') } | Select-Object -First 1 -ExpandProperty ProcessId",
        ])
        .output()
        .ok()?;
    String::from_utf8_lossy(&output.stdout).trim().parse().ok()
}

#[must_use]
pub fn config_dir(
    platform: Platform,
    home: Option<&Path>,
    xdg_config: Option<&Path>,
    appdata: Option<&Path>,
) -> Option<PathBuf> {
    match platform {
        Platform::Windows => appdata.map(|dir| dir.join("knox-launcher")),
        Platform::Linux => xdg_config
            .map(|dir| dir.join("knox-launcher"))
            .or_else(|| home.map(|dir| dir.join(".config/knox-launcher"))),
    }
}

#[must_use]
pub fn local_data_dir(
    platform: Platform,
    home: Option<&Path>,
    xdg_data: Option<&Path>,
    local_appdata: Option<&Path>,
) -> Option<PathBuf> {
    match platform {
        Platform::Windows => local_appdata.map(|dir| dir.join("knox-launcher")),
        Platform::Linux => xdg_data
            .map(|dir| dir.join("knox-launcher"))
            .or_else(|| home.map(|dir| dir.join(".local/share/knox-launcher"))),
    }
}

#[must_use]
pub fn steamcmd_root(
    platform: Platform,
    home: Option<&Path>,
    xdg_data: Option<&Path>,
    local_appdata: Option<&Path>,
) -> Option<PathBuf> {
    local_data_dir(platform, home, xdg_data, local_appdata).map(|dir| dir.join("steamcmd"))
}

#[must_use]
pub fn steamcmd_names(platform: Platform) -> &'static [&'static str] {
    match platform {
        Platform::Windows => &["steamcmd.exe"],
        Platform::Linux => &["steamcmd", "steamcmd.sh"],
    }
}

#[must_use]
pub fn steamcmd_known_paths(platform: Platform, home: Option<&Path>) -> Vec<PathBuf> {
    match platform {
        Platform::Windows => vec![
            PathBuf::from(r"C:\Program Files (x86)\Steam\steamcmd\steamcmd.exe"),
            PathBuf::from(r"C:\Program Files\Steam\steamcmd\steamcmd.exe"),
        ],
        Platform::Linux => {
            let mut paths = Vec::new();
            if let Some(home) = home {
                paths.push(home.join(".steam/steamcmd/steamcmd.sh"));
                paths.push(home.join(".local/share/Steam/steamcmd/steamcmd.sh"));
            }
            paths
        }
    }
}

#[must_use]
pub fn pause_process(platform: Platform, pid: &str) -> Option<CommandSpec> {
    match platform {
        Platform::Linux => Some(CommandSpec::new("kill", ["-STOP".to_owned(), pid.to_owned()])),
        Platform::Windows => None,
    }
}

#[must_use]
pub fn resume_process(platform: Platform, pid: &str) -> Option<CommandSpec> {
    match platform {
        Platform::Linux => Some(CommandSpec::new("kill", ["-CONT".to_owned(), pid.to_owned()])),
        Platform::Windows => None,
    }
}

#[must_use]
pub fn folder_dialog(start: &Path) -> CommandSpec {
    let script = format!(
        "$OutputEncoding = [Console]::OutputEncoding = [Text.Encoding]::UTF8; Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.FolderBrowserDialog; $d.SelectedPath = {}; if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {{ $d.SelectedPath }}",
        ps_quote(&start.display().to_string())
    );
    powershell(script)
}

#[must_use]
pub fn file_dialog(start: &Path) -> CommandSpec {
    let script = format!(
        "$OutputEncoding = [Console]::OutputEncoding = [Text.Encoding]::UTF8; Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.OpenFileDialog; $d.InitialDirectory = {}; $d.Filter = 'Zip archives (*.zip)|*.zip|All files (*.*)|*.*'; if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {{ $d.FileName }}",
        ps_quote(&start.display().to_string())
    );
    powershell(script)
}

fn powershell(script: String) -> CommandSpec {
    CommandSpec::new(
        "powershell",
        ["-NoProfile".to_owned(), "-STA".to_owned(), "-Command".to_owned(), script],
    )
}

fn ps_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}
