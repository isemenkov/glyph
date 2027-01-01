//! The built binary, run without a display: each start ends by itself.

use std::fs;
use std::path::PathBuf;
use std::process::{self, Command, Output};

/// The directories of one start, removed at the end.
struct Dirs(PathBuf);

impl Dirs {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("glyph-cli-{name}-{}", process::id()));
        for dir in ["project", "home", "config/glyph", "state", "cache"] {
            fs::create_dir_all(root.join(dir)).unwrap_or_else(|err| panic!("{err}"));
        }
        Self(root)
    }

    fn run(&self, args: &[&str], variables: &[(&str, &str)]) -> Output {
        #[expect(
            clippy::disallowed_methods,
            reason = "the glyph just built, with arguments the tests write"
        )]
        let mut command = Command::new(env!("CARGO_BIN_EXE_glyph"));
        for name in [
            "WAYLAND_DISPLAY",
            "WAYLAND_SOCKET",
            "DISPLAY",
            "XDG_RUNTIME_DIR",
            "GLYPH_LOG",
        ] {
            command.env_remove(name);
        }
        command
            .args(args)
            .current_dir(self.0.join("project"))
            .env("HOME", self.0.join("home"))
            .env("XDG_CONFIG_HOME", self.0.join("config"))
            .env("XDG_STATE_HOME", self.0.join("state"))
            .env("XDG_CACHE_HOME", self.0.join("cache"))
            .envs(variables.iter().copied())
            .output()
            .unwrap_or_else(|err| panic!("{err}"))
    }

    fn log(&self) -> String {
        let path = self.0.join("state/glyph/glyph.log");
        fs::read_to_string(&path).unwrap_or_else(|err| panic!("{}: {err}", path.display()))
    }
}

impl Drop for Dirs {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

fn said(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn a_wrong_option_is_refused_with_the_usage() {
    let output = Dirs::new("option").run(&["--no-such"], &[]);
    assert_eq!(output.status.code(), Some(2));
    let said = said(&output);
    assert!(said.starts_with("glyph: "), "{said}");
    assert!(said.contains("--no-such"), "{said}");
    assert!(said.contains("usage: glyph "), "{said}");
}

#[test]
fn a_start_without_a_display_says_so_and_logs_it() {
    let dirs = Dirs::new("display");
    let output = dirs.run(&[], &[]);
    assert_eq!(output.status.code(), Some(1));
    let said = said(&output);
    assert!(said.starts_with("glyph: "), "{said}");
    let log = dirs.log();
    assert!(log.contains("started, logging to"), "{log}");
    assert!(
        log.contains(said.trim().trim_start_matches("glyph: ")),
        "{log}"
    );
}

#[test]
fn a_broken_config_is_named_in_the_log() {
    let dirs = Dirs::new("config");
    let config = dirs.0.join("config/glyph/config.toml");
    fs::write(&config, "font-size = \n").unwrap_or_else(|err| panic!("{err}"));
    assert_eq!(dirs.run(&[], &[]).status.code(), Some(1));
    let log = dirs.log();
    assert!(log.contains(&format!("{}:1", config.display())), "{log}");
}

#[test]
fn a_wrong_log_level_is_ignored_and_told() {
    let dirs = Dirs::new("level");
    let output = dirs.run(&[], &[("GLYPH_LOG", "loud")]);
    assert_eq!(output.status.code(), Some(1));
    let log = dirs.log();
    assert!(
        log.contains("GLYPH_LOG value \"loud\" is not a log level, ignoring it"),
        "{log}"
    );
}

#[test]
fn an_odd_conversation_is_refused_and_a_good_one_starts() {
    let dirs = Dirs::new("resume");
    for odd in ["", "--help", "../a", "a b"] {
        let output = dirs.run(&["--resume", odd], &[]);
        assert_eq!(output.status.code(), Some(2), "{odd:?}");
        let said = said(&output);
        assert!(said.contains("needs the id of a conversation"), "{said}");
    }
    assert_eq!(dirs.run(&["--resume", "5e-a"], &[]).status.code(), Some(1));
    assert!(dirs.log().contains("started, logging to"));
}
