use std::path::{Path, PathBuf};
use std::process::ExitStatus;

use serde_json::{Map, Value};

use crate::model::{Install, LoaderKind, Platform};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LoaderFiles {
    pub zombiebuddy: Option<PathBuf>,
    pub avrix: Option<PathBuf>,
    pub leaf_proxy: Option<PathBuf>,
    pub leaf_lib: Option<PathBuf>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct LaunchPlan {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub profile_path: PathBuf,
    pub profile: Value,
}

#[derive(Debug, thiserror::Error)]
pub enum LaunchError {
    #[error("cannot read launcher config {path}: {source}")]
    LauncherConfig {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("missing files for the {kind:?} loader")]
    MissingLoader { kind: LoaderKind },
    #[error("cannot write launch profile {path}: {source}")]
    WriteProfile {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("cannot start {program}: {source}")]
    Spawn {
        program: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

fn invalid_data(message: impl std::fmt::Display) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, message.to_string())
}

fn string_array(
    object: &Map<String, Value>,
    key: &str,
    path: &Path,
) -> Result<Vec<String>, LaunchError> {
    let Some(value) = object.get(key) else {
        return Ok(Vec::new());
    };
    let Some(items) = value.as_array() else {
        return Err(LaunchError::LauncherConfig {
            path: path.to_path_buf(),
            source: invalid_data(format!("{key} must be an array")),
        });
    };
    items
        .iter()
        .map(|item| {
            item.as_str().map(str::to_owned).ok_or_else(|| LaunchError::LauncherConfig {
                path: path.to_path_buf(),
                source: invalid_data(format!("{key} has a non-string entry")),
            })
        })
        .collect()
}

fn required(path: Option<&PathBuf>, kind: LoaderKind) -> Result<&Path, LaunchError> {
    path.map(PathBuf::as_path).ok_or(LaunchError::MissingLoader { kind })
}

fn agent(path: &Path) -> String {
    format!("-javaagent:{}", path.display())
}

#[must_use]
pub fn program_path(platform: Platform, game_dir: &Path) -> PathBuf {
    match platform {
        Platform::Windows => game_dir.join("ProjectZomboid64.exe"),
        Platform::Linux => {
            let wrapper = game_dir.join("projectzomboid.sh");
            let parent_wrapper = game_dir.parent().map(|parent| parent.join("projectzomboid.sh"));
            if wrapper.is_file() {
                wrapper
            } else if let Some(parent_wrapper) = parent_wrapper.filter(|path| path.is_file()) {
                parent_wrapper
            } else {
                game_dir.join("ProjectZomboid64")
            }
        }
    }
}

pub fn build(
    install: &Install,
    loader: LoaderKind,
    files: &LoaderFiles,
    runtime_dir: &Path,
) -> Result<LaunchPlan, LaunchError> {
    let config_path = install.game_dir.join("ProjectZomboid64.json");
    let bytes = std::fs::read(&config_path)
        .map_err(|source| LaunchError::LauncherConfig { path: config_path.clone(), source })?;
    let mut object: Map<String, Value> = serde_json::from_slice(&bytes).map_err(|source| {
        LaunchError::LauncherConfig { path: config_path.clone(), source: invalid_data(source) }
    })?;

    let mut vm_args = string_array(&object, "vmArgs", &config_path)?;

    vm_args.retain(|arg| !arg.starts_with("-javaagent:") && !arg.starts_with("-agentlib:"));

    match loader {
        LoaderKind::Vanilla => {}
        LoaderKind::ZombieBuddy => {
            vm_args.push(agent(required(files.zombiebuddy.as_ref(), loader)?))
        }
        LoaderKind::Avrix => {
            let path = required(files.avrix.as_ref(), loader)?;
            object.insert("mainClass".into(), Value::String("com/avrix/Main".into()));
            object.insert(
                "classpath".into(),
                Value::Array(vec![Value::String(path.display().to_string())]),
            );
            vm_args.push("-Davrix.game.dir=.".into());
            vm_args.push("-Davrix.plugin.policy=prompt".into());
        }
        LoaderKind::Leaf => {
            let proxy = required(files.leaf_proxy.as_ref(), loader)?;
            let lib = required(files.leaf_lib.as_ref(), loader)?;
            vm_args.push(format!("{}=-loaderPath={}", agent(proxy), lib.display()));
        }
    }

    object.insert("vmArgs".into(), Value::Array(vm_args.into_iter().map(Value::String).collect()));

    let program = program_path(install.platform, &install.game_dir);
    let profile_path = runtime_dir.join("launch-profile.json");

    Ok(LaunchPlan {
        program,
        args: vec!["-pzexeconfig".into(), profile_path.to_string_lossy().into_owned()],
        cwd: install.game_dir.clone(),
        profile_path,
        profile: Value::Object(object),
    })
}

pub fn write_profile(plan: &LaunchPlan) -> Result<(), LaunchError> {
    let bytes = serde_json::to_string_pretty(&plan.profile)
        .map_err(invalid_data)
        .map_err(|source| LaunchError::WriteProfile { path: plan.profile_path.clone(), source })?;
    if let Some(parent) = plan.profile_path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|source| LaunchError::WriteProfile {
            path: plan.profile_path.clone(),
            source,
        })?;
    }
    std::fs::write(&plan.profile_path, bytes)
        .map_err(|source| LaunchError::WriteProfile { path: plan.profile_path.clone(), source })
}

pub fn apply_overrides(plan: &mut LaunchPlan, heap: Option<&str>, extra: &str, debug: bool) {
    let Some(vm) = plan.profile.get_mut("vmArgs").and_then(serde_json::Value::as_array_mut) else {
        return;
    };
    vm.retain(|arg| arg.as_str().is_none_or(|text| !text.starts_with("-Xmx") && text != "-debug"));
    if let Some(heap) = heap.filter(|heap| !heap.is_empty()) {
        vm.push(serde_json::Value::String(format!("-Xmx{heap}")));
    }
    for arg in extra.split_whitespace() {
        vm.push(serde_json::Value::String(arg.to_owned()));
    }
    if debug {
        vm.push(serde_json::Value::String("-debug".to_owned()));
    }
}

pub fn start(plan: &LaunchPlan) -> Result<std::process::Child, LaunchError> {
    write_profile(plan)?;
    let mut command = std::process::Command::new(&plan.program);
    command
        .args(&plan.args)
        .current_dir(&plan.cwd)
        .env_remove("XDG_ACTIVATION_TOKEN")
        .env_remove("DESKTOP_STARTUP_ID");
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        command.process_group(0);
    }
    command.spawn().map_err(|source| LaunchError::Spawn { program: plan.program.clone(), source })
}

pub fn run(plan: &LaunchPlan) -> Result<ExitStatus, LaunchError> {
    let mut child = start(plan)?;
    child.wait().map_err(|source| LaunchError::Spawn { program: plan.program.clone(), source })
}
