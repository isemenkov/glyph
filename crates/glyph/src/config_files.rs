use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use glyph_config::{
    Config, ConfigError, DEFAULT_THEME, Experiment, KeymapFile, Languages, Overrides, Snippet,
    Synced, SyntaxStyle, Theme, ThemeFile, UserConfig, keymap, snippets,
};
use glyph_core::Rope;
use glyph_editor::edit::snippet;
use glyph_editor::{Encoding, Keymap, Registry};
use glyph_syntax::{GRAMMARS, Grammar};

use crate::files::file;

pub(crate) const CONFIG_FILE: &str = "config.toml";
pub(crate) const KEYMAP_FILE: &str = "keymap.toml";
pub(crate) const LANGUAGES_FILE: &str = "languages.toml";
pub(crate) const THEMES_DIR: &str = "themes";
pub(crate) const SNIPPETS_DIR: &str = "snippets";

/// The snippets of each file of the `snippets` dir.
pub(crate) type Snippets = BTreeMap<PathBuf, Vec<Snippet>>;

/// `config.toml` with the theme it names under its `[colors]`, and the
/// theme's syntax colors; with the file's settings, what `:set` gave over
/// them and the theme apart.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Settings {
    pub(crate) config: Config,
    pub(crate) syntax: BTreeMap<String, SyntaxStyle>,
    user: UserConfig,
    overrides: Overrides,
    theme: Theme,
}

impl Settings {
    pub(crate) fn defaults() -> Self {
        Self::over(
            &UserConfig::default(),
            Overrides::default(),
            Theme::default(),
        )
    }

    fn over(user: &UserConfig, overrides: Overrides, theme: Theme) -> Self {
        let below = Config {
            colors: theme.colors,
            ..Config::defaults()
        };
        Self {
            config: overrides.user().apply(&user.apply(&below)),
            syntax: theme.syntax.clone(),
            user: user.clone(),
            overrides,
            theme,
        }
    }

    /// The same `config.toml` over the theme `name` instead of the one it
    /// names.
    pub(crate) fn with_theme(&self, name: &str, theme: Theme) -> Self {
        let mut settings = Self::over(&self.user, self.overrides.clone(), theme);
        name.clone_into(&mut settings.config.theme);
        settings
    }

    pub(crate) const fn overrides(&self) -> &Overrides {
        &self.overrides
    }

    /// The same files and theme under `overrides`; a theme they name is
    /// still to be read.
    pub(crate) fn with_overrides(&self, overrides: Overrides) -> Self {
        let mut settings = Self::over(&self.user, overrides, self.theme.clone());
        settings.config.theme.clone_from(&self.config.theme);
        settings
    }

    /// The theme the settings name, which `config.theme` is once read.
    pub(crate) fn wanted_theme(&self) -> &str {
        theme_of(&self.user, &self.overrides)
    }

    /// The settings after `:set` gave `key` the value `typed`, or went
    /// back to the file's without one. What commands toggled since the
    /// files were read, which `config` holds, stays but for `key`.
    ///
    /// # Errors
    ///
    /// What is wrong with the value, or that `key` was not set.
    pub(crate) fn set(
        &self,
        key: &str,
        typed: Option<&str>,
        theme_names: &[String],
    ) -> Result<Self, String> {
        let mut overrides = self.overrides.clone();
        match typed {
            Some(typed) => overrides.set(key, typed)?,
            None if !overrides.unset(key) => {
                return Err(format!("{key} was not changed with :set"));
            }
            None => {}
        }
        let mut settings = self.with_overrides(overrides);
        let theme = settings.wanted_theme();
        if key == "theme" && typed.is_some() && !theme_names.iter().any(|name| name == theme) {
            return Err(format!("no theme named {theme}"));
        }
        let (config, toggled) = (&mut settings.config, &self.config);
        if key != "soft-wrap" {
            config.soft_wrap = toggled.soft_wrap;
        }
        if key != "code-blocks" {
            config.code_blocks = toggled.code_blocks;
        }
        if key != "picker-preview" {
            config.picker_preview = toggled.picker_preview;
        }
        Ok(settings)
    }
}

fn theme_of<'a>(user: &'a UserConfig, overrides: &'a Overrides) -> &'a str {
    let given = overrides.user().theme.as_deref();
    given.or(user.theme.as_deref()).unwrap_or(DEFAULT_THEME)
}

/// What `config.toml` held when it was loaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ConfigText {
    Absent,
    Parsed(String),
    /// Bad, unreadable or without a config dir: never written.
    Rejected,
}

#[derive(Debug)]
pub(crate) struct Loaded {
    pub(crate) settings: Settings,
    pub(crate) config_text: ConfigText,
    pub(crate) keymap: Keymap,
    pub(crate) languages: Languages,
    pub(crate) snippets: Snippets,
    /// The built-in themes and those of the `themes` dir, sorted.
    pub(crate) theme_names: Vec<String>,
    /// One line each, for the log.
    pub(crate) problems: Vec<String>,
}

/// The files read and parsed, all but the keymap applied over what is
/// in use; `resolve` finishes it where the commands are.
#[derive(Debug)]
pub(crate) struct Read {
    settings: Settings,
    config_text: ConfigText,
    config_problems: Vec<String>,
    keymap_path: PathBuf,
    keymap: Result<KeymapFile, Vec<String>>,
    languages: Languages,
    languages_problems: Vec<String>,
    snippets: Snippets,
    snippets_problems: Vec<String>,
    theme_names: Vec<String>,
}

/// The files from `dir` over the built-in defaults; without a dir only
/// the defaults.
pub(crate) fn load(dir: Option<&Path>, registry: &Registry) -> Loaded {
    let read = read_all(
        dir,
        &Settings::defaults(),
        &Languages::builtin(),
        &Snippets::new(),
    );
    resolve(read, registry, &builtin_keymap(registry))
}

/// Every file of `dir`, each bad one keeping its value of `previous`,
/// `languages` and `snippets`; the defaults without a dir.
pub(crate) fn read_all(
    dir: Option<&Path>,
    previous: &Settings,
    languages: &Languages,
    snippets: &Snippets,
) -> Read {
    let Some(dir) = dir else {
        return Read {
            settings: Settings::defaults(),
            config_text: ConfigText::Rejected,
            config_problems: Vec::new(),
            keymap_path: PathBuf::new(),
            keymap: Ok(KeymapFile::default()),
            languages: Languages::builtin(),
            languages_problems: Vec::new(),
            snippets: Snippets::new(),
            snippets_problems: Vec::new(),
            theme_names: theme_names(None),
        };
    };
    let mut config_problems = Vec::new();
    let (settings, config_text) = load_config(dir, previous, &mut config_problems);
    let mut languages_problems = Vec::new();
    let languages = load_languages(dir, languages, &mut languages_problems);
    let mut snippets_problems = Vec::new();
    let snippets = load_snippets(dir, snippets, &mut snippets_problems);
    Read {
        settings,
        config_text,
        config_problems,
        keymap_path: dir.join(KEYMAP_FILE),
        keymap: read_keymap(dir),
        languages,
        languages_problems,
        snippets,
        snippets_problems,
        theme_names: theme_names(Some(dir)),
    }
}

/// The keymap of `read` resolved against `registry`, or `previous` if
/// it is bad.
pub(crate) fn resolve(read: Read, registry: &Registry, previous: &Keymap) -> Loaded {
    let mut problems = read.config_problems;
    let keymap = resolve_keymap(
        &read.keymap_path,
        read.keymap,
        registry,
        previous,
        &mut problems,
    );
    problems.extend(read.languages_problems);
    problems.extend(read.snippets_problems);
    Loaded {
        settings: read.settings,
        config_text: read.config_text,
        keymap,
        languages: read.languages,
        snippets: read.snippets,
        theme_names: read.theme_names,
        problems,
    }
}

/// Which of the files a reload changed the result of.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Changes {
    pub(crate) config: bool,
    pub(crate) theme: bool,
    pub(crate) keymap: bool,
    pub(crate) languages: bool,
    pub(crate) snippets: bool,
}

impl Changes {
    pub(crate) fn between(
        loaded: &Loaded,
        settings: &Settings,
        keymap: &Keymap,
        languages: &Languages,
        snippets: &Snippets,
    ) -> Self {
        Self {
            config: loaded.settings.user != settings.user,
            theme: loaded.settings.theme != settings.theme
                || loaded.settings.config.theme != settings.config.theme,
            keymap: loaded.keymap != *keymap,
            languages: loaded.languages != *languages,
            snippets: loaded.snippets != *snippets,
        }
    }

    /// The files named in the message, the theme by its name.
    fn names(self, theme: &str) -> Vec<String> {
        [
            (self.config, CONFIG_FILE.to_owned()),
            (self.theme, format!("theme {theme}")),
            (self.keymap, KEYMAP_FILE.to_owned()),
            (self.languages, LANGUAGES_FILE.to_owned()),
            (self.snippets, SNIPPETS_DIR.to_owned()),
        ]
        .into_iter()
        .filter_map(|(changed, name)| changed.then_some(name))
        .collect()
    }
}

/// The minibuffer line after a reload: its first problem, else what
/// changed, else for a reload asked for that nothing did.
pub(crate) fn reload_message(
    problems: &[String],
    changes: Changes,
    theme: &str,
    asked: bool,
) -> Option<String> {
    if let Some(message) = startup_message(problems) {
        return Some(message);
    }
    let names = changes.names(theme);
    if names.is_empty() {
        return asked.then(|| "config unchanged".to_owned());
    }
    Some(format!("reloaded {}", names.join(", ")))
}

pub(crate) fn builtin_keymap(registry: &Registry) -> Keymap {
    Keymap::resolve(&keymap::defaults(), &KeymapFile::default(), registry).unwrap_or_default()
}

/// `config.toml` over the defaults and its theme, or `previous` if the
/// file is bad; with the text it parsed from. A bad theme file keeps the
/// theme of `previous`.
pub(crate) fn load_config(
    dir: &Path,
    previous: &Settings,
    problems: &mut Vec<String>,
) -> (Settings, ConfigText) {
    let path = dir.join(CONFIG_FILE);
    let parsed = match read(&path) {
        Ok(None) => Ok((UserConfig::default(), ConfigText::Absent)),
        Ok(Some(source)) => UserConfig::parse(&source, &path)
            .map(|(user, warnings)| {
                problems.extend(lines(warnings));
                (user, ConfigText::Parsed(source))
            })
            .map_err(|e| vec![e.to_string()]),
        Err(problem) => Err(vec![problem]),
    };
    match parsed {
        Ok((user, text)) => {
            let overrides = previous.overrides.clone();
            let name = theme_of(&user, &overrides);
            let theme = load_theme(dir, name, &previous.theme, problems);
            (Settings::over(&user, overrides, theme), text)
        }
        Err(errors) => {
            reject(&path, "settings", errors, problems);
            (previous.clone(), ConfigText::Rejected)
        }
    }
}

/// Writes `config.toml` in `dir` with every experiment of `known` it
/// lacks and without the gone ones set to `false`, creating `dir` when
/// needed; the line for the log when it wrote. A rejected file is left
/// alone.
///
/// # Errors
///
/// The line for the log when `dir` or the file cannot be written.
pub(crate) fn sync_experiments(
    dir: &Path,
    text: &ConfigText,
    known: &[Experiment],
) -> Result<Option<String>, String> {
    let source = match text {
        ConfigText::Absent => None,
        ConfigText::Parsed(source) => Some(source.as_str()),
        ConfigText::Rejected => return Ok(None),
    };
    let Some(synced) = glyph_config::sync(source, known) else {
        return Ok(None);
    };
    let path = dir.join(CONFIG_FILE);
    fs::create_dir_all(dir).map_err(|error| format!("cannot create {}: {error}", dir.display()))?;
    file::save_over(&path, &Rope::from_str(&synced.text), Encoding::Utf8)
        .map_err(|error| format!("cannot write {}: {error}", path.display()))?;
    Ok(Some(format!(
        "{}: {}",
        path.display(),
        synced_line(source.is_none(), &synced)
    )))
}

fn synced_line(created: bool, synced: &Synced) -> String {
    fn features(names: &[impl AsRef<str>]) -> String {
        let list: Vec<&str> = names.iter().map(AsRef::as_ref).collect();
        let noun = if list.len() == 1 {
            "feature"
        } else {
            "features"
        };
        format!("experimental {noun} {}", list.join(", "))
    }
    if created {
        return "created with the experimental features list".to_owned();
    }
    let mut parts = Vec::new();
    if !synced.added.is_empty() {
        parts.push(format!("added {}", features(&synced.added)));
    }
    if !synced.removed.is_empty() {
        parts.push(format!("removed {}", features(&synced.removed)));
    }
    if parts.is_empty() {
        return "added the [experimental] table".to_owned();
    }
    parts.join("; ")
}

/// What looking for a theme by name found.
enum Found {
    Theme(Box<Theme>),
    NotAName,
    Missing,
    /// The file is bad: its problems, the last naming the file.
    Bad(Vec<String>),
}

/// `themes/<name>.toml` from `dir`, else the built-in theme of that name.
fn find_theme(dir: Option<&Path>, name: &str) -> Found {
    if Path::new(name).file_name().and_then(|n| n.to_str()) != Some(name) {
        return Found::NotAName;
    }
    let builtin = || ThemeFile::builtin(name).map(|file| Box::new(file.resolve()));
    let Some(dir) = dir else {
        return builtin().map_or(Found::Missing, Found::Theme);
    };
    let path = dir.join(THEMES_DIR).join(format!("{name}.toml"));
    let parsed = match read(&path) {
        Ok(Some(source)) => ThemeFile::parse(&source, &path).map_err(|e| vec![e.to_string()]),
        Ok(None) => return builtin().map_or(Found::Missing, Found::Theme),
        Err(problem) => Err(vec![problem]),
    };
    match parsed {
        Ok(file) => Found::Theme(Box::new(file.resolve())),
        Err(errors) => {
            let mut problems = Vec::new();
            reject(&path, "theme", errors, &mut problems);
            Found::Bad(problems)
        }
    }
}

/// `themes/<name>.toml` from `dir`, else the built-in theme of that name;
/// the built-in default when there is neither, `previous` when the file
/// is bad.
pub(crate) fn load_theme(
    dir: &Path,
    name: &str,
    previous: &Theme,
    problems: &mut Vec<String>,
) -> Theme {
    match find_theme(Some(dir), name) {
        Found::Theme(theme) => *theme,
        Found::NotAName => {
            problems.push(format!(
                "theme {name:?} is not a file name, using {DEFAULT_THEME}"
            ));
            Theme::default()
        }
        Found::Missing => {
            problems.push(format!("no theme named {name}, using {DEFAULT_THEME}"));
            Theme::default()
        }
        Found::Bad(found) => {
            problems.extend(found);
            previous.clone()
        }
    }
}

/// The theme `name` asked for by `:theme`, or the problems that keep the
/// one in use.
pub(crate) fn switch_theme(dir: Option<&Path>, name: &str) -> Result<Theme, Vec<String>> {
    match find_theme(dir, name) {
        Found::Theme(theme) => Ok(*theme),
        Found::NotAName | Found::Missing => Err(vec![format!("no theme named {name}")]),
        Found::Bad(problems) => Err(problems),
    }
}

/// The built-in theme names and the `.toml` stems of `dir`'s `themes`
/// dir, sorted, each once.
pub(crate) fn theme_names(dir: Option<&Path>) -> Vec<String> {
    let mut names: Vec<String> = ThemeFile::builtin_names().map(str::to_owned).collect();
    if let Some(entries) = dir.and_then(|dir| fs::read_dir(dir.join(THEMES_DIR)).ok()) {
        names.extend(entries.flatten().filter_map(|entry| {
            let path = entry.path();
            if path.extension().is_none_or(|ext| ext != "toml") {
                return None;
            }
            path.file_stem()?.to_str().map(str::to_owned)
        }));
    }
    names.sort_unstable();
    names.dedup();
    names
}

/// `languages.toml` over the built-in languages, or `previous` if the
/// file is bad.
pub(crate) fn load_languages(
    dir: &Path,
    previous: &Languages,
    problems: &mut Vec<String>,
) -> Languages {
    let path = dir.join(LANGUAGES_FILE);
    let names: Vec<&str> = GRAMMARS
        .into_iter()
        .filter(|grammar| !grammar.injected_only())
        .map(Grammar::name)
        .collect();
    let user = match read(&path) {
        Ok(None) => Ok(Languages::default()),
        Ok(Some(source)) => Languages::parse(&source, &path, &names).map_err(lines),
        Err(problem) => Err(vec![problem]),
    };
    match user {
        Ok(user) => Languages::builtin().merged(&user),
        Err(errors) => {
            reject(&path, "languages", errors, problems);
            previous.clone()
        }
    }
}

/// The snippets of every file in `dir`'s `snippets` dir, a bad file
/// keeping its snippets of `previous`; a bad entry is left out alone.
pub(crate) fn load_snippets(
    dir: &Path,
    previous: &Snippets,
    problems: &mut Vec<String>,
) -> Snippets {
    let dir = dir.join(SNIPPETS_DIR);
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Snippets::new(),
        Err(error) => {
            let error = format!("cannot read {}: {error}", dir.display());
            reject(&dir, "snippets", vec![error], problems);
            return previous.clone();
        }
    };
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| snippets::is_snippet_file(path) && !path.is_dir())
        .collect();
    paths.sort_unstable();
    let mut loaded = Snippets::new();
    for path in paths {
        let parsed = match read(&path) {
            Ok(None) => continue,
            Ok(Some(source)) => {
                snippets::parse(&source, &path, &snippet::check).map_err(|e| e.to_string())
            }
            Err(problem) => Err(problem),
        };
        match parsed {
            Ok((found, errors)) => {
                problems.extend(lines(errors));
                loaded.insert(path, found);
            }
            Err(error) => {
                reject(&path, "snippets", vec![error], problems);
                if let Some(kept) = previous.get(&path) {
                    loaded.insert(path, kept.clone());
                }
            }
        }
    }
    loaded
}

fn read_keymap(dir: &Path) -> Result<KeymapFile, Vec<String>> {
    let path = dir.join(KEYMAP_FILE);
    match read(&path) {
        Ok(None) => Ok(KeymapFile::default()),
        Ok(Some(source)) => keymap::parse(&source, &path).map_err(lines),
        Err(problem) => Err(vec![problem]),
    }
}

fn resolve_keymap(
    path: &Path,
    user: Result<KeymapFile, Vec<String>>,
    registry: &Registry,
    previous: &Keymap,
    problems: &mut Vec<String>,
) -> Keymap {
    let resolved = user.and_then(|user| {
        Keymap::resolve_with_warnings(&keymap::defaults(), &user, registry).map_err(lines)
    });
    match resolved {
        Ok((keymap, warnings)) => {
            problems.extend(lines(warnings));
            keymap
        }
        Err(errors) => {
            reject(path, "keymap", errors, problems);
            previous.clone()
        }
    }
}

/// The first problem for the minibuffer, with how many more the log has.
pub(crate) fn startup_message(problems: &[String]) -> Option<String> {
    let first = problems.first()?;
    Some(match problems.len() {
        1 => first.clone(),
        n => format!("{first} ({} more in the log)", n - 1),
    })
}

fn lines(errors: Vec<ConfigError>) -> Vec<String> {
    errors.into_iter().map(|e| e.to_string()).collect()
}

fn reject(path: &Path, what: &str, errors: Vec<String>, problems: &mut Vec<String>) {
    problems.extend(errors);
    problems.push(format!(
        "{} not applied, keeping the previous {what}",
        path.display()
    ));
}

fn read(path: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(path) {
        Ok(source) => Ok(Some(source)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("cannot read {}: {error}", path.display())),
    }
}

#[cfg(test)]
mod tests {
    use glyph_config::{Color, Key, KeySequence, LogLevel};
    use glyph_editor::{Editor, Lookup, Mode};

    use super::*;
    use crate::test_dir::TestDir;

    /// `keymap.toml` over the built-in keymap, or `previous` if the file is
    /// bad.
    fn load_keymap(
        dir: &Path,
        registry: &Registry,
        previous: &Keymap,
        problems: &mut Vec<String>,
    ) -> Keymap {
        resolve_keymap(
            &dir.join(KEYMAP_FILE),
            read_keymap(dir),
            registry,
            previous,
            problems,
        )
    }

    fn keys(text: &str) -> Vec<Key> {
        KeySequence::parse(text).map_or_default(|seq| seq.keys().to_vec())
    }

    fn write(dir: &TestDir, name: &str, source: &str) {
        assert!(fs::write(dir.path().join(name), source).is_ok());
    }

    fn load_from(dir: &TestDir) -> Loaded {
        load(Some(dir.path()), Editor::with_builtin_commands().registry())
    }

    #[test]
    fn missing_files_give_defaults_and_no_problem() {
        let dir = TestDir::new("config");
        let loaded = load_from(&dir);
        assert_eq!(loaded.settings, Settings::defaults());
        assert_eq!(loaded.settings.config, Config::defaults());
        assert_eq!(loaded.languages, Languages::builtin());
        assert_eq!(
            loaded.keymap,
            builtin_keymap(Editor::with_builtin_commands().registry())
        );
        assert!(!loaded.keymap.is_empty());
        assert_eq!(loaded.problems, Vec::<String>::new());
    }

    #[test]
    fn missing_dir_gives_defaults() {
        let dir = TestDir::new("config");
        let loaded = load(
            Some(&dir.path().join("absent")),
            Editor::with_builtin_commands().registry(),
        );
        assert_eq!(loaded.settings, Settings::defaults());
        assert_eq!(loaded.problems, Vec::<String>::new());
        let loaded = load(None, Editor::with_builtin_commands().registry());
        assert_eq!(loaded.settings, Settings::defaults());
        assert_eq!(loaded.languages, Languages::builtin());
        assert!(!loaded.keymap.is_empty());
    }

    #[test]
    fn good_files_are_applied() {
        let dir = TestDir::new("config");
        write(&dir, CONFIG_FILE, "log-level = \"debug\"\n");
        write(&dir, KEYMAP_FILE, "[normal]\nu = \"redo\"\n");
        let loaded = load_from(&dir);
        assert_eq!(loaded.settings.config.log_level, LogLevel::Debug);
        assert_eq!(
            loaded.keymap.lookup(Mode::Normal, &keys("u")),
            Lookup::Command("redo")
        );
        assert_eq!(loaded.problems, Vec::<String>::new());
    }

    #[test]
    fn gone_experiments_are_warnings_and_the_files_apply() {
        let dir = TestDir::new("config");
        write(
            &dir,
            CONFIG_FILE,
            "log-level = \"debug\"\n\n[experimental]\ngone = true\n",
        );
        write(
            &dir,
            KEYMAP_FILE,
            "[normal]\nu = \"redo\"\nx = \"exp_gone\"\n[select]\ny = \"exp_gone_run\"\n",
        );
        let loaded = load_from(&dir);
        let config = dir.path().join(CONFIG_FILE);
        let keymap = dir.path().join(KEYMAP_FILE);
        assert_eq!(
            loaded.problems,
            [
                format!(
                    "{}:4: no experimental feature named gone, ignored",
                    config.display()
                ),
                format!("{}:3: no command named exp_gone, ignored", keymap.display()),
                format!(
                    "{}:5: no command named exp_gone_run, ignored",
                    keymap.display()
                ),
            ]
        );
        assert_eq!(loaded.settings.config.log_level, LogLevel::Debug);
        assert_eq!(
            loaded.keymap.lookup(Mode::Normal, &keys("u")),
            Lookup::Command("redo")
        );
        assert_eq!(
            loaded.keymap.lookup(Mode::Normal, &keys("x")),
            builtin_keymap(Editor::with_builtin_commands().registry())
                .lookup(Mode::Normal, &keys("x"))
        );
    }

    #[test]
    fn bad_keymap_keeps_defaults_and_names_each_problem() {
        let dir = TestDir::new("config");
        write(
            &dir,
            KEYMAP_FILE,
            "[normal]\nu = \"redo\"\nw = \"move_wrod\"\n\"S-a\" = \"undo\"\n",
        );
        let loaded = load_from(&dir);
        let path = dir.path().join(KEYMAP_FILE);
        let path = path.display();
        assert_eq!(
            loaded.problems,
            [
                format!(
                    "{path}:4: \"S-a\": S-a: S- goes only with named keys, write the character it types (A)"
                ),
                format!("{path} not applied, keeping the previous keymap"),
            ]
        );
        assert_eq!(
            loaded.keymap.lookup(Mode::Normal, &keys("u")),
            Lookup::Command("undo")
        );
    }

    #[test]
    fn unknown_command_keeps_defaults() {
        let dir = TestDir::new("config");
        write(
            &dir,
            KEYMAP_FILE,
            "[normal]\nu = \"redo\"\nw = \"move_wrod\"\n",
        );
        let loaded = load_from(&dir);
        let path = dir.path().join(KEYMAP_FILE);
        let path = path.display();
        assert_eq!(
            loaded.problems,
            [
                format!("{path}:3: no command named move_wrod"),
                format!("{path} not applied, keeping the previous keymap"),
            ]
        );
        assert_eq!(
            loaded.keymap.lookup(Mode::Normal, &keys("u")),
            Lookup::Command("undo")
        );
    }

    #[test]
    fn bad_config_keeps_the_previous_one() {
        let dir = TestDir::new("config");
        write(&dir, CONFIG_FILE, "log-level = \"loud\"\n");
        let mut previous = Settings::defaults();
        previous.config.log_level = LogLevel::Trace;
        previous.syntax = BTreeMap::new();
        let mut problems = Vec::new();
        let (settings, text) = load_config(dir.path(), &previous, &mut problems);
        assert_eq!(settings, previous);
        assert_eq!(text, ConfigText::Rejected);
        let path = dir.path().join(CONFIG_FILE);
        let path = path.display();
        assert_eq!(
            problems,
            [
                format!(
                    "{path}:1: log-level: \"loud\" is not a log level, use off, error, warn, info, debug or trace"
                ),
                format!("{path} not applied, keeping the previous settings"),
            ]
        );
    }

    #[test]
    fn bad_keymap_keeps_the_previous_one() {
        let dir = TestDir::new("config");
        let registry = Editor::with_builtin_commands();
        let mut problems = Vec::new();
        write(&dir, KEYMAP_FILE, "[normal]\nu = \"redo\"\n");
        let good = load_keymap(
            dir.path(),
            registry.registry(),
            &Keymap::default(),
            &mut problems,
        );
        write(&dir, KEYMAP_FILE, "[normal]\nu = \n");
        let kept = load_keymap(dir.path(), registry.registry(), &good, &mut problems);
        assert_eq!(kept, good);
        assert_eq!(problems.len(), 2);
    }

    #[test]
    fn unreadable_file_is_a_problem() {
        let dir = TestDir::new("config");
        assert!(fs::create_dir(dir.path().join(CONFIG_FILE)).is_ok());
        let loaded = load_from(&dir);
        assert_eq!(loaded.settings, Settings::defaults());
        assert_eq!(loaded.problems.len(), 2);
        let path = dir.path().join(CONFIG_FILE);
        assert!(
            loaded.problems[0].starts_with(&format!("cannot read {}: ", path.display())),
            "{:?}",
            loaded.problems
        );
    }

    fn themes(dir: &TestDir) -> std::path::PathBuf {
        let themes = dir.path().join(THEMES_DIR);
        assert!(fs::create_dir_all(&themes).is_ok());
        themes
    }

    #[test]
    fn the_default_settings_are_dark_with_its_syntax_colors() {
        let settings = Settings::defaults();
        assert_eq!(settings.config, Config::defaults());
        assert_eq!(
            settings.syntax.get("keyword"),
            Some(&SyntaxStyle::from(Color::rgb(0xcf, 0x8e, 0x6d)))
        );
    }

    #[test]
    fn colors_apply_over_the_named_theme() {
        let dir = TestDir::new("config");
        write(
            &dir,
            CONFIG_FILE,
            "theme = \"mine\"\n[colors]\ncursor = \"#010203\"\n",
        );
        let themes = themes(&dir);
        assert!(
            fs::write(
                themes.join("mine.toml"),
                "[ui]\nbackground = \"#000000\"\ncursor = \"#ffffff\"\n[syntax]\nkeyword = \"#ff0000\"\n"
            )
            .is_ok()
        );
        let loaded = load_from(&dir);
        assert_eq!(loaded.problems, Vec::<String>::new());
        let colors = loaded.settings.config.colors;
        assert_eq!(colors.background, Color::rgb(0, 0, 0));
        assert_eq!(colors.cursor, Color::rgb(1, 2, 3));
        assert_eq!(colors.foreground, Config::defaults().colors.foreground);
        assert_eq!(
            loaded.settings.syntax,
            BTreeMap::from([(
                "keyword".to_owned(),
                SyntaxStyle::from(Color::rgb(0xff, 0, 0))
            )])
        );
    }

    #[test]
    fn a_user_theme_wins_over_the_builtin_of_its_name() {
        let dir = TestDir::new("config");
        let themes = themes(&dir);
        assert!(fs::write(themes.join("dark.toml"), "[syntax]\nstring = \"#00ff00\"\n").is_ok());
        let loaded = load_from(&dir);
        assert_eq!(
            loaded.settings.syntax,
            BTreeMap::from([(
                "string".to_owned(),
                SyntaxStyle::from(Color::rgb(0, 0xff, 0))
            )])
        );
    }

    #[test]
    fn unknown_or_bad_themes_fall_back_with_a_problem() {
        let dir = TestDir::new("config");
        write(&dir, CONFIG_FILE, "theme = \"nope\"\n");
        let loaded = load_from(&dir);
        assert_eq!(loaded.problems, ["no theme named nope, using dark"]);
        assert_eq!(loaded.settings.syntax, Settings::defaults().syntax);
        assert_eq!(loaded.settings.config.theme, "nope");

        write(&dir, CONFIG_FILE, "theme = \"catppuccin-mocha\"\n");
        let loaded = load_from(&dir);
        assert_eq!(
            loaded.problems,
            ["no theme named catppuccin-mocha, using dark"]
        );
        assert_eq!(loaded.settings.config.colors, Config::defaults().colors);
        assert_eq!(loaded.settings.syntax, Settings::defaults().syntax);
        write(&dir, CONFIG_FILE, "theme = \"nope\"\n");

        let themes = themes(&dir);
        assert!(fs::write(themes.join("nope.toml"), "[ui]\ncaret = \"#000000\"\n").is_ok());
        let loaded = load_from(&dir);
        let path = themes.join("nope.toml");
        assert_eq!(loaded.problems.len(), 2, "{:?}", loaded.problems);
        assert!(
            loaded.problems[0]
                .starts_with(&format!("{}:2: ui: unknown field `caret`", path.display()))
        );
        assert_eq!(
            loaded.problems[1],
            format!("{} not applied, keeping the previous theme", path.display())
        );
        assert_eq!(loaded.settings.syntax, Settings::defaults().syntax);

        let mut problems = Vec::new();
        let theme = load_theme(dir.path(), "../x", &Theme::default(), &mut problems);
        assert_eq!(theme, Theme::default());
        assert_eq!(problems, ["theme \"../x\" is not a file name, using dark"]);
    }

    #[test]
    fn languages_file_adds_and_bad_one_keeps_the_previous() {
        let dir = TestDir::new("config");
        write(
            &dir,
            LANGUAGES_FILE,
            "[[language]]\nname = \"jsonc\"\ngrammar = \"json\"\nfile-types = [\"jsonc\"]\n",
        );
        let loaded = load_from(&dir);
        assert_eq!(loaded.problems, Vec::<String>::new());
        let found = loaded
            .languages
            .language_for(Path::new("a.jsonc"))
            .map(|language| language.grammar.as_str());
        assert_eq!(found, Some("json"));

        write(
            &dir,
            LANGUAGES_FILE,
            "[[language]]\nname = \"py\"\ngrammar = \"cobol\"\n",
        );
        let mut problems = Vec::new();
        let kept = load_languages(dir.path(), &loaded.languages, &mut problems);
        assert_eq!(kept, loaded.languages);
        let path = dir.path().join(LANGUAGES_FILE);
        assert_eq!(
            problems,
            [
                format!(
                    "{}:3: py: no built-in grammar \"cobol\", use one of css, go, html, javascript, json, lua, markdown, pascal, php, python, rust, scss, sql, toml, tsx, typescript, vue",
                    path.display()
                ),
                format!(
                    "{} not applied, keeping the previous languages",
                    path.display()
                ),
            ]
        );

        write(
            &dir,
            LANGUAGES_FILE,
            "[[language]]\nname = \"notes\"\ngrammar = \"markdown_inline\"\n",
        );
        let mut problems = Vec::new();
        let kept = load_languages(dir.path(), &loaded.languages, &mut problems);
        assert_eq!(kept, loaded.languages);
        assert!(
            problems[0].contains("notes: no built-in grammar \"markdown_inline\""),
            "{problems:?}"
        );
    }

    #[test]
    fn startup_message_is_the_first_problem() {
        assert_eq!(startup_message(&[]), None);
        let one = ["a:1: bad".to_owned()];
        assert_eq!(startup_message(&one).as_deref(), Some("a:1: bad"));
        let three = ["a:1: bad".to_owned(), "b".to_owned(), "c".to_owned()];
        assert_eq!(
            startup_message(&three).as_deref(),
            Some("a:1: bad (2 more in the log)")
        );
    }

    const AB: &[Experiment] = &[
        Experiment {
            name: "a",
            about: "about a",
        },
        Experiment {
            name: "b",
            about: "about b",
        },
    ];

    fn sync_in(dir: &Path) -> Result<Option<String>, String> {
        let (_, text) = load_config(dir, &Settings::defaults(), &mut Vec::new());
        sync_experiments(dir, &text, AB)
    }

    fn read_config(dir: &Path) -> String {
        fs::read_to_string(dir.join(CONFIG_FILE)).unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn a_start_without_config_creates_it_and_the_next_one_keeps_it() {
        let dir = TestDir::new("config");
        let config = dir.path().join("glyph");
        let path = config.join(CONFIG_FILE);
        assert_eq!(
            sync_in(&config),
            Ok(Some(format!(
                "{}: created with the experimental features list",
                path.display()
            )))
        );
        let created = read_config(&config);
        assert_eq!(
            created,
            "[experimental]\n# about a\na = false\n# about b\nb = false\n"
        );
        assert_eq!(sync_in(&config), Ok(None));
        assert_eq!(read_config(&config), created);
    }

    #[test]
    fn missing_and_gone_experiments_are_reported() {
        let dir = TestDir::new("config");
        let path = dir.path().join(CONFIG_FILE);
        write(&dir, CONFIG_FILE, "[experimental]\nz = false\ny = false\n");
        assert_eq!(
            sync_in(dir.path()),
            Ok(Some(format!(
                "{}: added experimental features a, b; removed experimental features z, y",
                path.display()
            )))
        );
        write(&dir, CONFIG_FILE, "[experimental]\nb = true\n");
        assert_eq!(
            sync_in(dir.path()),
            Ok(Some(format!(
                "{}: added experimental feature a",
                path.display()
            )))
        );
        assert_eq!(
            synced_line(
                false,
                &Synced {
                    text: String::new(),
                    added: Vec::new(),
                    removed: Vec::new(),
                }
            ),
            "added the [experimental] table"
        );
    }

    #[test]
    fn a_bad_config_is_not_rewritten() {
        let dir = TestDir::new("config");
        write(&dir, CONFIG_FILE, "log-level = \"loud\"\n");
        assert_eq!(sync_in(dir.path()), Ok(None));
        assert_eq!(read_config(dir.path()), "log-level = \"loud\"\n");
        assert_eq!(
            sync_experiments(dir.path(), &ConfigText::Rejected, AB),
            Ok(None)
        );
        assert_eq!(read_config(dir.path()), "log-level = \"loud\"\n");
    }

    #[test]
    fn an_unwritable_dir_is_a_problem_and_nothing_else() {
        use std::os::unix::fs::PermissionsExt;
        let dir = TestDir::new("config");
        let set_mode = |mode| {
            fs::set_permissions(dir.path(), fs::Permissions::from_mode(mode))
                .unwrap_or_else(|e| panic!("{e}"));
        };
        set_mode(0o500);
        let result = sync_in(dir.path());
        let created = dir.path().join(CONFIG_FILE).exists();
        set_mode(0o700);
        let problem = result.err().unwrap_or_default();
        assert!(
            problem.starts_with(&format!(
                "cannot write {}: ",
                dir.path().join(CONFIG_FILE).display()
            )),
            "{problem}"
        );
        assert!(!created);
    }

    #[test]
    fn loading_reports_what_config_toml_held() {
        let dir = TestDir::new("config");
        assert_eq!(load_from(&dir).config_text, ConfigText::Absent);
        write(&dir, CONFIG_FILE, "log-level = \"debug\"\n");
        assert_eq!(
            load_from(&dir).config_text,
            ConfigText::Parsed("log-level = \"debug\"\n".into())
        );
        assert_eq!(
            load(None, Editor::with_builtin_commands().registry()).config_text,
            ConfigText::Rejected
        );
        assert!(!dir.path().join(KEYMAP_FILE).exists());
    }

    fn reload(dir: &TestDir, current: &Loaded) -> Loaded {
        let registry = Editor::with_builtin_commands();
        let read = read_all(
            Some(dir.path()),
            &current.settings,
            &current.languages,
            &current.snippets,
        );
        resolve(read, registry.registry(), &current.keymap)
    }

    fn changes(loaded: &Loaded, current: &Loaded) -> Changes {
        Changes::between(
            loaded,
            &current.settings,
            &current.keymap,
            &current.languages,
            &current.snippets,
        )
    }

    fn write_snippets(dir: &TestDir, name: &str, source: &str) {
        let snippets = dir.path().join(SNIPPETS_DIR);
        fs::create_dir_all(&snippets).unwrap_or_else(|e| panic!("{e}"));
        fs::write(snippets.join(name), source).unwrap_or_else(|e| panic!("{e}"));
    }

    fn prefixes(loaded: &Loaded) -> Vec<&str> {
        loaded
            .snippets
            .values()
            .flatten()
            .flat_map(|snippet| &snippet.prefixes)
            .map(String::as_str)
            .collect()
    }

    #[test]
    fn a_broken_snippet_file_is_reported_and_the_others_load() {
        let dir = TestDir::new("config");
        write_snippets(&dir, "rust.json", r#"{"a": {"prefix": "a", "body": "$1"}}"#);
        write_snippets(
            &dir,
            "my.code-snippets",
            "{\n\"b\": {\"prefix\": \"b\", \"body\": \"b\", \"scope\": \"go\"},\n\"c\": {\"prefix\": \"c\", \"body\": \"${1\"}\n}",
        );
        write_snippets(&dir, "go.json", "{\n");
        write_snippets(&dir, "notes.txt", "{");
        let loaded = load_from(&dir);
        assert_eq!(prefixes(&loaded), ["b", "a"]);
        let at = |name: &str| dir.path().join(SNIPPETS_DIR).join(name);
        assert_eq!(
            loaded.problems,
            [
                format!("{}:1: Unterminated object", at("go.json").display()),
                format!(
                    "{} not applied, keeping the previous snippets",
                    at("go.json").display()
                ),
                format!(
                    "{}:3: \"c\": ${{1 is not closed",
                    at("my.code-snippets").display()
                ),
            ]
        );
    }

    #[test]
    fn a_reload_picks_up_new_snippets_and_keeps_those_of_a_file_gone_bad() {
        let dir = TestDir::new("config");
        let current = load_from(&dir);
        assert_eq!(prefixes(&current), Vec::<&str>::new());
        write_snippets(&dir, "rust.json", r#"{"a": {"prefix": "a", "body": "a"}}"#);
        let loaded = reload(&dir, &current);
        assert_eq!(prefixes(&loaded), ["a"]);
        let changed = changes(&loaded, &current);
        assert_eq!(
            changed,
            Changes {
                snippets: true,
                ..Changes::default()
            }
        );
        assert_eq!(
            reload_message(&loaded.problems, changed, DEFAULT_THEME, false).as_deref(),
            Some("reloaded snippets")
        );

        write_snippets(&dir, "rust.json", "{");
        write_snippets(&dir, "go.json", r#"{"b": {"prefix": "b", "body": "b"}}"#);
        let broken = reload(&dir, &loaded);
        assert_eq!(prefixes(&broken), ["b", "a"]);
        assert_eq!(broken.problems.len(), 2, "{:?}", broken.problems);

        fs::remove_dir_all(dir.path().join(SNIPPETS_DIR)).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(prefixes(&reload(&dir, &broken)), Vec::<&str>::new());
    }

    #[test]
    fn a_bad_file_on_reload_keeps_what_is_in_use_not_the_default() {
        let dir = TestDir::new("config");
        write(
            &dir,
            CONFIG_FILE,
            "log-level = \"debug\"\ntheme = \"mine\"\n",
        );
        write(&dir, KEYMAP_FILE, "[normal]\nu = \"redo\"\n");
        write(
            &dir,
            LANGUAGES_FILE,
            "[[language]]\nname = \"jsonc\"\ngrammar = \"json\"\nfile-types = [\"jsonc\"]\n",
        );
        let themes = themes(&dir);
        write(
            &dir,
            "themes/mine.toml",
            "[syntax]\nkeyword = \"#ff0000\"\n",
        );
        let current = load_from(&dir);
        assert_eq!(current.problems, Vec::<String>::new());

        write(&dir, CONFIG_FILE, "log-level = \"loud\"\n");
        write(&dir, KEYMAP_FILE, "[normal]\nu = \n");
        write(&dir, LANGUAGES_FILE, "[[language]]\nname = 1\n");
        let loaded = reload(&dir, &current);
        assert_eq!(loaded.settings, current.settings);
        assert_eq!(loaded.keymap, current.keymap);
        assert_eq!(loaded.languages, current.languages);
        assert_eq!(loaded.config_text, ConfigText::Rejected);
        assert_eq!(changes(&loaded, &current), Changes::default());
        let kept: Vec<&String> = loaded
            .problems
            .iter()
            .filter(|problem| problem.contains("not applied"))
            .collect();
        assert_eq!(kept.len(), 3, "{:?}", loaded.problems);

        write(
            &dir,
            CONFIG_FILE,
            "log-level = \"debug\"\ntheme = \"mine\"\n",
        );
        assert!(fs::write(themes.join("mine.toml"), "[syntax]\nkeyword = 1\n").is_ok());
        let loaded = reload(&dir, &current);
        assert_eq!(loaded.settings, current.settings);
        let theme = format!(
            "{} not applied, keeping the previous theme",
            themes.join("mine.toml").display()
        );
        assert!(loaded.problems.contains(&theme), "{:?}", loaded.problems);
    }

    #[test]
    fn changes_name_each_file_whose_result_changed() {
        let dir = TestDir::new("config");
        let current = load_from(&dir);
        assert_eq!(
            changes(&reload(&dir, &current), &current),
            Changes::default()
        );

        write(&dir, CONFIG_FILE, "mouse = false\n");
        let loaded = reload(&dir, &current);
        let changed = changes(&loaded, &current);
        assert_eq!(
            changed,
            Changes {
                config: true,
                ..Changes::default()
            }
        );
        assert_eq!(
            reload_message(&loaded.problems, changed, DEFAULT_THEME, false).as_deref(),
            Some("reloaded config.toml")
        );

        write(&dir, CONFIG_FILE, "");
        write(&dir, KEYMAP_FILE, "[normal]\nu = \"redo\"\n");
        let _ = themes(&dir);
        write(
            &dir,
            "themes/dark.toml",
            "[syntax]\nkeyword = \"#ff0000\"\n",
        );
        let loaded = reload(&dir, &current);
        let changed = changes(&loaded, &current);
        assert_eq!(
            changed,
            Changes {
                theme: true,
                keymap: true,
                ..Changes::default()
            }
        );
        assert_eq!(
            reload_message(&[], changed, DEFAULT_THEME, true).as_deref(),
            Some("reloaded theme dark, keymap.toml")
        );
        assert_eq!(
            reload_message(&[], Changes::default(), DEFAULT_THEME, true).as_deref(),
            Some("config unchanged")
        );
        assert_eq!(
            reload_message(&[], Changes::default(), DEFAULT_THEME, false),
            None
        );
        let problems = ["a:1: bad".to_owned(), "b".to_owned()];
        assert_eq!(
            reload_message(&problems, changed, DEFAULT_THEME, true).as_deref(),
            Some("a:1: bad (1 more in the log)")
        );
    }

    #[test]
    fn switching_the_theme_keeps_the_colors_of_config_toml_over_it() {
        let dir = TestDir::new("config");
        write(&dir, CONFIG_FILE, "[colors]\ncursor = \"#010203\"\n");
        let themes = themes(&dir);
        assert!(
            fs::write(
                themes.join("mine.toml"),
                "[ui]\nbackground = \"#000000\"\ncursor = \"#ffffff\"\n"
            )
            .is_ok()
        );
        let current = load_from(&dir);
        let theme = switch_theme(Some(dir.path()), "mine").unwrap_or_else(|e| panic!("{e:?}"));
        let switched = current.settings.with_theme("mine", theme);
        assert_eq!(switched.config.theme, "mine");
        assert_eq!(switched.config.colors.background, Color::rgb(0, 0, 0));
        assert_eq!(switched.config.colors.cursor, Color::rgb(1, 2, 3));

        let loaded = reload(
            &dir,
            &Loaded {
                settings: switched,
                ..load_from(&dir)
            },
        );
        assert_eq!(loaded.settings, current.settings);

        assert_eq!(
            switch_theme(Some(dir.path()), "nope"),
            Err(vec!["no theme named nope".to_owned()])
        );
        assert_eq!(
            switch_theme(Some(dir.path()), "../mine"),
            Err(vec!["no theme named ../mine".to_owned()])
        );
        assert!(fs::write(themes.join("bad.toml"), "[ui]\ncaret = 1\n").is_ok());
        let bad = switch_theme(Some(dir.path()), "bad")
            .err()
            .unwrap_or_default();
        assert_eq!(bad.len(), 2, "{bad:?}");
        assert_eq!(
            switch_theme(None, DEFAULT_THEME).ok(),
            Some(Theme::default())
        );
    }

    #[test]
    fn set_goes_over_the_file_until_it_is_reset_and_a_reload_keeps_it() {
        let dir = TestDir::new("config");
        write(&dir, CONFIG_FILE, "tab-width = 8\nscroll-lines = 5\n");
        let loaded = load_from(&dir);
        let set = |settings: &Settings, key, typed| {
            settings
                .set(key, typed, &loaded.theme_names)
                .unwrap_or_else(|e| panic!("{e}"))
        };
        let changed = set(&loaded.settings, "tab-width", Some("2"));
        assert_eq!(changed.config.tab_width, 2);
        assert_eq!(changed.config.scroll_lines, 5);
        assert_eq!(
            changed.set("tab-width", Some("99"), &loaded.theme_names),
            Err("tab-width: must be between 1 and 16, got 99".to_owned())
        );

        write(&dir, CONFIG_FILE, "tab-width = 6\nscroll-lines = 7\n");
        let current = Loaded {
            settings: changed,
            ..load_from(&dir)
        };
        let reloaded = reload(&dir, &current);
        assert_eq!(reloaded.settings.config.tab_width, 2);
        assert_eq!(reloaded.settings.config.scroll_lines, 7);

        let reset = set(&reloaded.settings, "tab-width", None);
        assert_eq!(reset.config.tab_width, 6);
        assert_eq!(reset, load_from(&dir).settings);
        assert_eq!(
            reset.set("tab-width", None, &loaded.theme_names),
            Err("tab-width was not changed with :set".to_owned())
        );
    }

    #[test]
    fn set_keeps_the_switched_theme_and_the_toggles_of_other_settings() {
        let mut settings = Settings::defaults().with_theme("mine", Theme::default());
        settings.config.soft_wrap = true;
        settings.config.code_blocks = false;
        settings.config.picker_preview = false;
        let changed = settings
            .set("tab-width", Some("2"), &[])
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(changed.config.theme, "mine");
        assert!(changed.config.soft_wrap);
        assert!(!changed.config.code_blocks);
        assert!(!changed.config.picker_preview);
        let changed = changed
            .set("soft-wrap", Some("false"), &[])
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(!changed.config.soft_wrap);
        assert!(!changed.config.code_blocks);
    }

    #[test]
    fn set_theme_takes_a_known_name_and_a_reload_reads_it() {
        let dir = TestDir::new("config");
        assert!(
            fs::write(
                themes(&dir).join("mine.toml"),
                "[ui]\nbackground = \"#000000\"\n"
            )
            .is_ok()
        );
        let loaded = load_from(&dir);
        assert_eq!(
            loaded
                .settings
                .set("theme", Some("nope"), &loaded.theme_names),
            Err("no theme named nope".to_owned())
        );
        let settings = loaded
            .settings
            .set("theme", Some("mine"), &loaded.theme_names)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(settings.wanted_theme(), "mine");
        assert_eq!(settings.config.theme, DEFAULT_THEME);
        let reloaded = reload(&dir, &Loaded { settings, ..loaded });
        assert_eq!(reloaded.settings.config.theme, "mine");
        assert_eq!(
            reloaded.settings.config.colors.background,
            Color::rgb(0, 0, 0)
        );
        let reset = reloaded
            .settings
            .set("theme", None, &reloaded.theme_names)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(reset.wanted_theme(), DEFAULT_THEME);
    }

    #[test]
    fn theme_names_are_the_builtin_ones_and_the_theme_files() {
        let dir = TestDir::new("config");
        assert_eq!(theme_names(Some(dir.path())), [DEFAULT_THEME]);
        let themes = themes(&dir);
        for name in ["b.toml", "a.toml", "notes.txt", "dark.toml"] {
            assert!(fs::write(themes.join(name), "").is_ok());
        }
        assert_eq!(theme_names(Some(dir.path())), ["a", "b", DEFAULT_THEME]);
        assert_eq!(theme_names(None), [DEFAULT_THEME]);
        assert_eq!(load_from(&dir).theme_names, ["a", "b", DEFAULT_THEME]);
    }
}
