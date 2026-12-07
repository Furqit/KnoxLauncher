use super::super::*;

impl KnoxApp {
    pub(in crate::ui) fn render_config_game(&self, cx: &mut Context<Self>) -> Div {
        let settings = &self.shell.session.profile.settings;
        let heap = settings.jvm_heap.clone().unwrap_or_else(|| "8G".to_owned());
        let heap_label = format!("{} GB", heap.trim_end_matches(['G', 'g']));
        let args = settings.launch_args.clone().unwrap_or_default();
        let (fullscreen, borderless) =
            self.config.config_game.as_ref().map_or((false, true), |game| {
                (
                    game.value("fullScreen")
                        .is_some_and(|value| value.eq_ignore_ascii_case("true")),
                    game.value("borderless")
                        .is_some_and(|value| value.eq_ignore_ascii_case("true")),
                )
            });
        let window_label = if fullscreen {
            "Fullscreen"
        } else if borderless {
            "Borderless"
        } else {
            "Windowed"
        };
        let resolution = self.config.config_game.as_ref().map_or_else(
            || "1920 x 1080".to_owned(),
            |game| {
                format!(
                    "{} x {}",
                    game.value("width").unwrap_or("1920"),
                    game.value("height").unwrap_or("1080")
                )
            },
        );
        let fps = self
            .config
            .config_game
            .as_ref()
            .and_then(|game| game.value("frameRate"))
            .unwrap_or("60")
            .to_owned();
        let fps_label = if fps == "0" { "Uncapped".to_owned() } else { format!("{fps} FPS") };
        let vsync = self
            .config
            .config_game
            .as_ref()
            .and_then(|game| game.value("vsync"))
            .is_some_and(|value| value.eq_ignore_ascii_case("true"));

        div()
            .w_full()
            .flex()
            .flex_col()
            .rounded(px(8.))
            .border_1()
            .border_color(rgb(RULE))
            .bg(rgb(CARD))
            .overflow_hidden()
            .child(self.render_segment_setting(
                "JVM heap allocation",
                "Maximum memory reserved for Project Zomboid (-Xmx).",
                &[("4 GB", "4G"), ("6 GB", "6G"), ("8 GB", "8G"), ("12 GB", "12G")],
                &heap_label,
                GameControl::Heap,
                cx,
            ))
            .child(self.render_action_setting(
                "Custom launch arguments",
                "Extra JVM flags appended to the launch profile.",
                if args.is_empty() { "None".to_owned() } else { args.clone() },
                ConfigTarget::LaunchArgs,
                cx,
            ))
            .child(self.render_segment_setting(
                "Window mode",
                "Borderless keeps fast alt-tabbing across displays.",
                &[
                    ("Fullscreen", "Fullscreen"),
                    ("Borderless", "Borderless"),
                    ("Windowed", "Windowed"),
                ],
                window_label,
                GameControl::Window,
                cx,
            ))
            .child(self.render_segment_setting(
                "Resolution",
                "Game window size, stored in options.ini.",
                &[
                    ("1280 x 720", "1280x720"),
                    ("1920 x 1080", "1920x1080"),
                    ("1920 x 1200", "1920x1200"),
                    ("2560 x 1080", "2560x1080"),
                    ("2560 x 1440", "2560x1440"),
                    ("3440 x 1440", "3440x1440"),
                    ("3840 x 2160", "3840x2160"),
                ],
                &resolution,
                GameControl::Resolution,
                cx,
            ))
            .child(self.render_segment_setting(
                "Frame rate limit",
                "Upper bound for the rendered frame rate.",
                &[("60 FPS", "60"), ("120 FPS", "120"), ("144 FPS", "144"), ("Uncapped", "0")],
                &fps_label,
                GameControl::Fps,
                cx,
            ))
            .child(self.render_switch_setting(
                "Vertical sync (VSync)",
                "Synchronize frame pacing with display refresh rate.",
                vsync,
                GameControl::Vsync,
                cx,
            ))
            .child(self.render_switch_setting(
                "Debug mode (-debug)",
                "Enable in-game debug tools, Lua reloader, and script inspector.",
                settings.debug,
                GameControl::Debug,
                cx,
            ))
    }

    pub(in crate::ui) fn apply_game_control(
        &mut self,
        control: GameControl,
        value: &str,
        cx: &mut Context<Self>,
    ) {
        match control {
            GameControl::Heap => {
                self.shell.session.profile.settings.jvm_heap = Some(value.to_owned());
                if let Err(error) = self.shell.session.profile.settings.save() {
                    self.fail("Could not save settings", &error, cx);
                    return;
                }
            }
            GameControl::Window => {
                let (full, borderless) = match value {
                    "Fullscreen" => ("true", "false"),
                    "Borderless" => ("false", "true"),
                    _ => ("false", "false"),
                };
                if !self.apply_game_options(&[("fullScreen", full), ("borderless", borderless)], cx)
                {
                    return;
                }
            }
            GameControl::Resolution => {
                let (width, height) = value.split_once('x').unwrap_or(("1920", "1080"));
                if !self.apply_game_options(&[("width", width), ("height", height)], cx) {
                    return;
                }
            }
            GameControl::Fps => {
                if !self.apply_game_options(&[("frameRate", value)], cx) {
                    return;
                }
            }
            GameControl::Vsync => {
                if !self.apply_game_options(&[("vsync", value)], cx) {
                    return;
                }
            }
            GameControl::Debug => {
                self.shell.session.profile.settings.debug = value == "true";
                if let Err(error) = self.shell.session.profile.settings.save() {
                    self.fail("Could not save settings", &error, cx);
                    return;
                }
            }
        }
        self.message("Config saved", cx);
    }

    pub(in crate::ui) fn apply_game_options(
        &mut self,
        changes: &[(&str, &str)],
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(cache) =
            self.shell.session.detection.install.as_ref().map(|install| install.cache_dir.clone())
        else {
            self.message("options.ini is not loaded", cx);
            return false;
        };
        let path = crate::config::game_path(&cache);
        let game_running = self.shell.session.game_running;
        let mut game = match crate::config::GameSettings::load(&path) {
            Ok(game) => game,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                self.message("options.ini not found; start Project Zomboid once to create it", cx);
                return false;
            }
            Err(error) => {
                self.fail("Could not reload options.ini", &error, cx);
                return false;
            }
        };
        if let Err(error) =
            game.set_keys(changes).and_then(|()| game.save_with_game_running(game_running))
        {
            self.fail("Could not save options.ini", &error, cx);
            return false;
        }
        self.config.config_game = Some(game);
        true
    }

    pub(in crate::ui) fn reset_launch_defaults(&mut self, cx: &mut Context<Self>) {
        self.shell.session.profile.settings.jvm_heap = None;
        self.shell.session.profile.settings.launch_args = None;
        self.shell.session.profile.settings.debug = false;
        match self.shell.session.profile.settings.save() {
            Ok(()) => self.message("Launch defaults restored", cx),
            Err(error) => self.fail("Could not save settings", &error, cx),
        }
    }
}
