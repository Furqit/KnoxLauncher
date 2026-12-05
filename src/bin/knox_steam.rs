use std::path::PathBuf;
use std::time::{Duration, Instant};

use knox_launcher::steam_client::{Phase, SteamClient};

fn fail(message: &str) -> ! {
    println!("{}", serde_json::json!({"phase": "error", "message": message}));
    std::process::exit(2)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cancel_path = args.get(2).map(PathBuf::from);
    let (command, id) = match args.as_slice() {
        [command, id, ..] => {
            (command.as_str(), id.parse::<u64>().unwrap_or_else(|_| fail("invalid workshop id")))
        }
        _ => fail("usage: knox-steam <status|install|uninstall> <workshop-id>"),
    };
    let client = SteamClient::init().unwrap_or_else(|error| fail(&error));

    match command {
        "status" => {
            let state = client.state(id);
            let path = client.install_path(id);
            println!(
                "{}",
                serde_json::json!({
                    "phase": "state",
                    "subscribed": client.subscribed(id),
                    "installed": path,
                    "state": format!("{state:?}"),
                })
            );
        }
        "install" => {
            client.start(id);
            let deadline = Instant::now() + Duration::from_secs(1800);
            let mut last = None;
            loop {
                if let Some(path) = cancel_path.as_ref()
                    && path.exists()
                {
                    let _ = std::fs::remove_file(path);
                    client.unsubscribe(id);
                    let stop = Instant::now() + Duration::from_secs(10);
                    loop {
                        client.pump();
                        match client.phase() {
                            Some(Phase::Removed) => {
                                println!("{}", serde_json::json!({"phase": "cancelled"}));
                                return;
                            }
                            Some(Phase::Failed(message)) => {
                                fail(&format!("could not cancel: {message}"));
                            }
                            _ => {}
                        }
                        if Instant::now() > stop {
                            fail("Steam did not cancel the download");
                        }
                        std::thread::sleep(Duration::from_millis(100));
                    }
                }
                client.pump();
                if let Some(phase) = client.phase()
                    && last.as_ref() != Some(&phase)
                {
                    match &phase {
                        Phase::Waiting => {
                            println!("{}", serde_json::json!({"phase": "waiting"}));
                        }
                        Phase::Downloading { done, total } => {
                            println!(
                                "{}",
                                serde_json::json!({
                                    "phase": "downloading",
                                    "done": done,
                                    "total": total,
                                })
                            );
                        }
                        Phase::Installed { path } => {
                            println!("{}", serde_json::json!({"phase": "installed", "path": path}));
                            return;
                        }
                        Phase::Removed => {
                            println!("{}", serde_json::json!({"phase": "removed"}));
                            return;
                        }
                        Phase::Failed(message) => {
                            println!(
                                "{}",
                                serde_json::json!({"phase": "error", "message": message})
                            );
                            std::process::exit(1);
                        }
                    }
                    last = Some(phase);
                }
                if Instant::now() > deadline {
                    fail("Steam did not finish the download");
                }
                std::thread::sleep(Duration::from_millis(200));
            }
        }
        "uninstall" => {
            client.unsubscribe(id);
            let deadline = Instant::now() + Duration::from_secs(30);
            loop {
                client.pump();
                match client.phase() {
                    Some(Phase::Removed) => {
                        println!("{}", serde_json::json!({"phase": "removed"}));
                        return;
                    }
                    Some(Phase::Failed(message)) => {
                        println!("{}", serde_json::json!({"phase": "error", "message": message}));
                        std::process::exit(1);
                    }
                    _ => {}
                }
                if Instant::now() > deadline {
                    fail("Steam did not remove the item");
                }
                std::thread::sleep(Duration::from_millis(200));
            }
        }
        _ => fail("usage: knox-steam <status|install|uninstall> <workshop-id>"),
    }
}
