use std::fs;
use std::path::{Path, PathBuf};

use knox_launcher::launch::{self, LaunchError, LaunchPlan, LoaderFiles};
use knox_launcher::model::{Install, InstallSource, LoaderKind, Platform};
use tempfile::TempDir;

const GAME_CONFIG: &str = include_str!("fixtures/launch/ProjectZomboid64.json");

struct Game {
    temp: TempDir,
    install: Install,
}

impl Game {
    fn new(platform: Platform) -> Self {
        let temp = TempDir::new().expect("create temp game dir");
        let game_dir = temp.path().join("game");
        fs::create_dir_all(&game_dir).expect("create game dir");
        fs::write(game_dir.join("ProjectZomboid64.json"), GAME_CONFIG).expect("write game config");
        fs::write(game_dir.join("projectzomboid.jar"), b"jar").expect("write game jar");
        let cache_dir = temp.path().join("cache");
        Self {
            temp,
            install: Install { game_dir, cache_dir, platform, source: InstallSource::Manual },
        }
    }

    fn runtime(&self) -> PathBuf {
        self.temp.path().join("runtime")
    }
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/launch").join(name)
}

fn plan(game: &Game, loader: LoaderKind, files: &LoaderFiles) -> LaunchPlan {
    launch::build(&game.install, loader, files, &game.runtime()).expect("build launch plan")
}

fn vm_args(plan: &LaunchPlan) -> Vec<String> {
    plan.profile["vmArgs"]
        .as_array()
        .expect("vmArgs is an array")
        .iter()
        .map(|value| value.as_str().expect("vm arg is a string").to_owned())
        .collect()
}

fn agents(plan: &LaunchPlan) -> Vec<String> {
    vm_args(plan).into_iter().filter(|arg| arg.starts_with("-javaagent:")).collect()
}

#[test]
fn vanilla_plan_should_preserve_config_strip_agents_and_use_wrapper() {
    let game = Game::new(Platform::Linux);
    let wrapper = game.install.game_dir.join("projectzomboid.sh");
    fs::write(&wrapper, "#!/bin/sh\n").expect("write wrapper");

    let plan = plan(&game, LoaderKind::Vanilla, &LoaderFiles::default());
    let args = vm_args(&plan);

    assert_eq!(plan.profile["mainClass"], "zombie/Main");
    assert_eq!(plan.profile["classpath"], serde_json::json!([".", "projectzomboid.jar"]));
    assert!(args.iter().any(|arg| arg == "-Xmx4096m"));
    assert!(args.iter().any(|arg| arg == "-Dzombie.debug=true"));
    assert!(
        args.iter().all(|arg| !arg.starts_with("-javaagent:") && !arg.starts_with("-agentlib:"))
    );
    assert_eq!(plan.program, wrapper);
    assert_eq!(plan.cwd, game.install.game_dir);
    assert_eq!(plan.profile_path, game.runtime().join("launch-profile.json"));
    assert_eq!(
        plan.args,
        vec![
            "-pzexeconfig".to_owned(),
            game.runtime().join("launch-profile.json").to_string_lossy().into_owned(),
        ]
    );
}

#[test]
fn linux_plan_should_use_binary_when_wrapper_is_absent() {
    let game = Game::new(Platform::Linux);

    let plan = plan(&game, LoaderKind::Vanilla, &LoaderFiles::default());

    assert_eq!(plan.program, game.install.game_dir.join("ProjectZomboid64"));
}

#[test]
fn windows_plan_should_use_exe() {
    let game = Game::new(Platform::Windows);

    let plan = plan(&game, LoaderKind::Vanilla, &LoaderFiles::default());

    assert_eq!(plan.program, game.install.game_dir.join("ProjectZomboid64.exe"));
}

#[test]
fn zombiebuddy_plan_should_add_exactly_one_agent() {
    let game = Game::new(Platform::Linux);
    let files =
        LoaderFiles { zombiebuddy: Some(fixture("ZombieBuddy.jar")), ..LoaderFiles::default() };

    let plan = plan(&game, LoaderKind::ZombieBuddy, &files);

    assert_eq!(agents(&plan), vec![format!("-javaagent:{}", fixture("ZombieBuddy.jar").display())]);
    assert!(vm_args(&plan).iter().all(|arg| !arg.starts_with("-agentlib:")));
}

#[test]
fn avrix_plan_should_replace_main_class_and_classpath_and_add_flags() {
    let game = Game::new(Platform::Linux);
    let files = LoaderFiles { avrix: Some(fixture("Avrix-Loader.jar")), ..LoaderFiles::default() };

    let plan = plan(&game, LoaderKind::Avrix, &files);
    let args = vm_args(&plan);

    assert_eq!(plan.profile["mainClass"], "com/avrix/Main");
    assert_eq!(
        plan.profile["classpath"],
        serde_json::json!([fixture("Avrix-Loader.jar").to_string_lossy()])
    );
    assert!(args.iter().any(|arg| arg == "-Davrix.game.dir=."));
    assert!(args.iter().any(|arg| arg == "-Davrix.plugin.policy=prompt"));
    assert!(agents(&plan).is_empty());
}

#[test]
fn leaf_plan_should_add_proxy_with_loader_path() {
    let game = Game::new(Platform::Linux);
    let files = LoaderFiles {
        leaf_proxy: Some(fixture("loader-proxy.jar")),
        leaf_lib: Some(fixture("lib")),
        ..LoaderFiles::default()
    };

    let plan = plan(&game, LoaderKind::Leaf, &files);

    assert_eq!(
        agents(&plan),
        vec![format!(
            "-javaagent:{}=-loaderPath={}",
            fixture("loader-proxy.jar").display(),
            fixture("lib").display()
        )]
    );
}

#[test]
fn build_should_fail_for_each_missing_loader_file() {
    let game = Game::new(Platform::Linux);
    let cases = [
        (LoaderKind::ZombieBuddy, LoaderFiles::default(), LoaderKind::ZombieBuddy),
        (LoaderKind::Avrix, LoaderFiles::default(), LoaderKind::Avrix),
        (
            LoaderKind::Leaf,
            LoaderFiles { leaf_lib: Some(fixture("lib")), ..LoaderFiles::default() },
            LoaderKind::Leaf,
        ),
        (
            LoaderKind::Leaf,
            LoaderFiles { leaf_proxy: Some(fixture("loader-proxy.jar")), ..LoaderFiles::default() },
            LoaderKind::Leaf,
        ),
    ];

    for (loader, files, expected) in cases {
        let error = launch::build(&game.install, loader, &files, &game.runtime())
            .expect_err("missing loader file should fail");
        assert!(matches!(
            error,
            LaunchError::MissingLoader { kind } if kind == expected
        ));
    }
}

#[test]
fn build_should_fail_when_game_config_is_missing() {
    let game = Game::new(Platform::Linux);
    fs::remove_file(game.install.game_dir.join("ProjectZomboid64.json"))
        .expect("remove game config");

    let error =
        launch::build(&game.install, LoaderKind::Vanilla, &LoaderFiles::default(), &game.runtime())
            .expect_err("missing config should fail");

    assert!(matches!(error, LaunchError::LauncherConfig { .. }));
    assert!(error.to_string().contains("ProjectZomboid64.json"));
}

#[test]
fn build_should_fail_when_game_config_is_invalid() {
    let game = Game::new(Platform::Linux);
    fs::write(game.install.game_dir.join("ProjectZomboid64.json"), "{oops")
        .expect("write invalid config");

    let error =
        launch::build(&game.install, LoaderKind::Vanilla, &LoaderFiles::default(), &game.runtime())
            .expect_err("invalid config should fail");

    assert!(matches!(error, LaunchError::LauncherConfig { .. }));
}

#[test]
fn write_profile_should_create_directory_and_valid_pretty_json() {
    let game = Game::new(Platform::Linux);
    let plan = plan(&game, LoaderKind::Vanilla, &LoaderFiles::default());
    assert!(!plan.profile_path.exists());

    launch::write_profile(&plan).expect("write profile");

    let text = fs::read_to_string(&plan.profile_path).expect("read profile");
    let parsed: serde_json::Value = serde_json::from_str(&text).expect("parse profile");
    assert_eq!(parsed, plan.profile);
    assert!(text.contains("\n  \"mainClass\":"));
}

#[test]
fn vanilla_plan_should_use_parent_wrapper_when_game_dir_has_none() {
    let game = Game::new(Platform::Linux);
    let wrapper = game.temp.path().join("projectzomboid.sh");
    fs::write(&wrapper, "#!/bin/sh\n").expect("write wrapper");

    let plan = plan(&game, LoaderKind::Vanilla, &LoaderFiles::default());

    assert_eq!(plan.program, wrapper);
}

#[cfg(unix)]
#[test]
fn run_should_write_profile_and_start_program_with_cwd_and_argument() {
    use std::os::unix::fs::PermissionsExt;

    let game = Game::new(Platform::Linux);
    let capture = game.temp.path().join("argv.txt");
    let script = include_str!("fixtures/launch/record-argv.sh")
        .replace("@CAPTURE@", &capture.to_string_lossy());
    let wrapper = game.install.game_dir.join("projectzomboid.sh");
    fs::write(&wrapper, script).expect("write fake launcher");
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o755))
        .expect("make fake launcher executable");
    let plan = plan(&game, LoaderKind::Vanilla, &LoaderFiles::default());

    let status = launch::run(&plan).expect("run launch plan");

    assert!(status.success());
    let recorded = fs::read_to_string(&capture).expect("read captured argv");
    let lines: Vec<_> = recorded.lines().collect();
    assert_eq!(lines[0], format!("cwd={}", game.install.game_dir.display()));
    assert_eq!(lines[1], "arg=-pzexeconfig");
    assert_eq!(lines[2], format!("arg={}", plan.profile_path.display()));
    assert!(plan.profile_path.is_file());
}
