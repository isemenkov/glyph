mod activity;
mod agent;
mod app;
mod askpass;
mod blink;
mod clipboard;
mod config_files;
mod config_watch;
mod files;
mod find;
mod format;
mod git;
mod grep;
mod instance;
mod keys;
mod laravel;
mod link;
mod log_file;
mod logo;
mod lsp;
mod module_path;
mod mouse;
mod outcome;
mod package;
mod parse;
mod paths;
mod profile;
mod project;
mod recovery;
mod remote;
mod session;
mod shell;
mod switch;
#[cfg(test)]
mod test_dir;
mod undo;
mod words;
mod workers;

use std::collections::BTreeSet;
use std::env;
use std::ffi::OsString;
use std::path::{self, Path, PathBuf};
use std::process;
use std::sync::Arc;
use std::thread;
use std::time::Instant;

use glyph_config::EXPERIMENTS;
use glyph_editor::{Editor, ProjectAt, RecentProjects};
use log::{LevelFilter, Log, debug, error, info, warn};

use crate::agent::AgentFiles;
use crate::files::walk;
use crate::log_file::{FileLogger, PanicLog, StderrLogger};
use crate::paths::{Paths, PathsError};
use crate::recovery::Shared;
use crate::undo::UndoFiles;

const USAGE: &str = "usage: glyph [--resume ID] [--] [FILE | ssh://[USER@]HOST[:PORT][/PATH]]";

/// The option to go on with a conversation with the agent.
const RESUME: &str = "--resume";

fn main() {
    if let Some(socket) = env::var_os(askpass::SOCKET_ENV) {
        process::exit(askpass::helper(&socket, env::args_os().skip(1)));
    }
    let started = Instant::now();
    let activation = project::take_activation_token();
    let (file, target, resume) = arguments();
    let paths = Paths::resolve(|name| env::var_os(name));
    let (env_level, log_path, panic_log) = init_logging(&paths);
    let dir = env::current_dir();
    let authority = target.as_ref().map(remote::authority);
    let instance = dir
        .as_ref()
        .ok()
        .filter(|_| target.is_none())
        .and_then(|dir| {
            join_or_own(
                dir,
                file.as_deref(),
                resume.as_deref(),
                activation.as_deref(),
            )
        });
    let shared = paths
        .as_ref()
        .ok()
        .map(|paths| Shared::on(paths.recovery_dir(), authority.clone()));
    let groups = lsp::Groups::default();
    recovery::install_hook(
        shared.clone(),
        panic_log,
        thread::current().id(),
        groups.clone(),
    );
    let mut editor = Editor::with_builtin_commands();
    if let Err(err) = laravel::register(&mut editor) {
        warn!("{err}");
    }
    let loaded = load_config(&paths, &mut editor, env_level);
    debug!("keymap has {} bindings", loaded.keymap.len());
    use_config(&mut editor, &loaded);
    editor.set_home(env::var_os("HOME").map(PathBuf::from));
    let root = if target.is_some() {
        None
    } else {
        set_directories(&mut editor, dir)
    };
    if let Some(session) = resume {
        editor.take_up_agent(session);
    }
    let restore = loaded.settings.config.restore_session;
    let session_files = paths.as_ref().ok().map(|paths| {
        let files = session::Files::new(paths, root.as_deref(), restore, file.is_some());
        files.on_target(authority)
    });
    let workspace = load_session(session_files.as_ref(), &mut editor);
    let config = app::ConfigFiles {
        dir: paths.as_ref().ok().map(|paths| paths.config.clone()),
        env_level,
        settings: loaded.settings,
        languages: loaded.languages,
        snippets: loaded.snippets,
    };
    let run = app::run(
        app::Start {
            at: started,
            config_files: config,
            editor,
            keymap: loaded.keymap,
            file,
            state: app::StateFiles {
                log: log_path,
                recovery: shared.clone(),
                undo: undo_files(&paths, target.as_ref()),
                groups,
                agent_files: paths.as_ref().map_or_default(AgentFiles::of),
                session: session_files,
                workspace,
                activation,
                instance,
                remote: target,
            },
        },
        forced_present_mode(),
        app::Host::of_process(),
    );
    if let Err(message) = run {
        error!("{message}");
        eprintln!("glyph: {message}");
        keep_for_recovery(shared.as_deref());
        log::logger().flush();
        process::exit(1);
    }
}

/// The absolute path of the file, the target and the conversation to start
/// with, one at most; ends the process when the command line is wrong.
fn arguments() -> (
    Option<PathBuf>,
    Option<glyph_remote::Target>,
    Option<String>,
) {
    let (file, target, resume) = match parse_args(env::args_os().skip(1)) {
        Ok(Some(Arg::File(file))) => (Some(file), None, None),
        Ok(Some(Arg::Target(target))) => (None, Some(target), None),
        Ok(Some(Arg::Resume(session))) => (None, None, Some(session)),
        Ok(None) => (None, None, None),
        Err(message) => {
            eprintln!("glyph: {message}\n{USAGE}");
            process::exit(2);
        }
    };
    match file.map(path::absolute).transpose() {
        Ok(file) => (file, target, resume),
        Err(err) => {
            eprintln!("glyph: cannot resolve the file path: {err}");
            process::exit(2);
        }
    }
}

/// Gives the editor what of the config it holds itself.
fn use_config(editor: &mut Editor, loaded: &config_files::Loaded) {
    editor.set_languages(laravel::languages(
        &loaded.languages,
        &loaded.settings.config.experimental,
    ));
    editor.set_snippets(loaded.snippets.values().flatten().cloned().collect());
    editor.set_theme_names(loaded.theme_names.clone());
    editor.set_theme_name(loaded.settings.config.theme.clone());
}

/// The kept undo histories, for the files of `target` or local ones.
fn undo_files(
    paths: &Result<Paths, PathsError>,
    target: Option<&glyph_remote::Target>,
) -> Option<Arc<UndoFiles>> {
    let paths = paths.as_ref().ok()?;
    Some(UndoFiles::new(
        paths.undo_dir(),
        target.map(remote::authority),
    ))
}

/// The config files over the defaults, their problems logged and the
/// first one shown, the log level they set, and the experiments list
/// written into `config.toml`.
fn load_config(
    paths: &Result<Paths, PathsError>,
    editor: &mut Editor,
    env_level: Option<LevelFilter>,
) -> config_files::Loaded {
    let loaded = config_files::load(
        paths.as_ref().ok().map(|paths| paths.config.as_path()),
        editor.registry(),
    );
    for problem in &loaded.problems {
        warn!("{problem}");
    }
    if let Some(message) = config_files::startup_message(&loaded.problems) {
        editor.set_message(message);
    }
    log::set_max_level(log_file::effective_level(
        env_level,
        loaded.settings.config.log_level,
    ));
    if let Ok(paths) = paths {
        debug!(
            "config dir {}, state dir {}, cache dir {}",
            paths.config.display(),
            paths.state.display(),
            paths.cache.display()
        );
        match config_files::sync_experiments(&paths.config, &loaded.config_text, EXPERIMENTS) {
            Ok(Some(line)) => info!("{line}"),
            Ok(None) => {}
            Err(problem) => warn!("{problem}"),
        }
    }
    loaded
}

fn forced_present_mode() -> Option<wgpu::PresentMode> {
    app::parse_present_mode(env::var_os("GLYPH_PRESENT_MODE").as_deref()).unwrap_or_else(|value| {
        warn!("GLYPH_PRESENT_MODE value {value:?} is not mailbox or fifo, ignoring it");
        None
    })
}

/// Hands the start to the Glyph that owns the project and exits, or
/// owns the project when none does.
fn join_or_own(
    dir: &Path,
    file: Option<&Path>,
    resume: Option<&str>,
    activation: Option<&str>,
) -> Option<instance::Listening> {
    let runtime = env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    let files: Vec<PathBuf> = file.map(Path::to_path_buf).into_iter().collect();
    let root = walk::project_root(dir);
    let claim = match resume {
        Some(session) => instance::claim_to_take_up(runtime.as_deref(), &root, session, activation),
        None => instance::claim(runtime.as_deref(), &root, &files, activation),
    };
    match claim {
        instance::Claim::Joined => {
            log::logger().flush();
            process::exit(0);
        }
        instance::Claim::Own(listening) => Some(listening),
        instance::Claim::Alone => None,
    }
}

/// The working directory and its project root given to the editor; the
/// root, unless the working directory cannot be read.
fn set_directories(editor: &mut Editor, dir: std::io::Result<PathBuf>) -> Option<PathBuf> {
    match dir {
        Ok(dir) => {
            let root = walk::project_root(&dir);
            debug!("project root {}", root.display());
            editor.set_directories(dir, root.clone());
            Some(root)
        }
        Err(err) => {
            warn!("cannot read the working directory: {err}");
            None
        }
    }
}

/// Seeds the editor with the saved history and recent projects, local
/// ones whose directory is gone hidden, and returns the workspace to restore;
/// what could not be read joins the start-up message.
fn load_session(
    files: Option<&session::Files>,
    editor: &mut Editor,
) -> Option<glyph_editor::Workspace> {
    let loaded = session::load(files?);
    if let Some(history) = loaded.history {
        editor.seed_history(history);
    }
    if let Some(projects) = loaded.projects {
        let hidden = gone_projects(&projects);
        editor.seed_projects(&projects, hidden);
    }
    if !loaded.problems.is_empty() {
        let problems = loaded.problems.join("; ");
        let message = match editor.message() {
            Some(before) => format!("{before}; {problems}"),
            None => problems,
        };
        editor.set_message(message);
    }
    loaded.workspace
}

/// The local projects whose root is no directory; remote ones are never
/// looked up, a host being down meaning no gone project.
fn gone_projects(projects: &RecentProjects) -> BTreeSet<ProjectAt> {
    projects
        .projects
        .iter()
        .filter(|project| !project.at.is_remote() && !project.at.root.is_dir())
        .map(|project| project.at.clone())
        .collect()
}

/// After a fatal error: writes what the snapshot has not written yet and
/// keeps the session's files for the next start.
fn keep_for_recovery(recovery: Option<&Shared>) {
    let Some(shared) = recovery else {
        return;
    };
    match shared.keep() {
        Ok(0) => {}
        Ok(kept) => {
            info!("{kept} unsaved documents kept for recovery");
            eprintln!("glyph: unsaved changes kept for recovery");
        }
        Err(err) => {
            error!("cannot write recovery files: {err}");
            eprintln!("glyph: cannot write recovery files: {err}");
        }
    }
}

/// What the command line names.
#[derive(Debug, PartialEq, Eq)]
enum Arg {
    File(PathBuf),
    Target(glyph_remote::Target),
    /// A conversation of the project, by what the agent knows it by.
    Resume(String),
}

/// The one optional file path, `ssh://` target or conversation; `--` ends
/// options, so a file may start with `-`.
fn parse_args(args: impl IntoIterator<Item = OsString>) -> Result<Option<Arg>, String> {
    let alone = || format!("{RESUME} goes with no file, target or other conversation");
    let mut found = None;
    let mut options = true;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        if options && arg == "--" {
            options = false;
            continue;
        }
        if options && arg.as_encoded_bytes().starts_with(b"-") {
            if arg == RESUME {
                let session = args.next().and_then(|name| name.into_string().ok());
                let session = session
                    .filter(|name| agent::is_session(name))
                    .ok_or_else(|| format!("{RESUME} needs the id of a conversation"))?;
                if found.replace(Arg::Resume(session)).is_some() {
                    return Err(alone());
                }
                continue;
            }
            return Err(format!("unknown option {}", arg.to_string_lossy()));
        }
        if matches!(found, Some(Arg::Resume(_))) {
            return Err(alone());
        }
        if found.is_some() {
            return Err("only one file can be opened".to_owned());
        }
        let bytes = arg.as_encoded_bytes();
        found = Some(if glyph_remote::is_target(bytes) {
            let target = glyph_remote::Target::parse(bytes)
                .map_err(|err| format!("{}: {err}", arg.to_string_lossy()))?;
            Arg::Target(target)
        } else {
            Arg::File(PathBuf::from(arg))
        });
    }
    Ok(found)
}

/// Starts logging at the `GLYPH_LOG` level or `info`; returns the
/// `GLYPH_LOG` level if it names one, and the log file and its panic
/// writer unless logging went to stderr.
fn init_logging(
    paths: &Result<Paths, PathsError>,
) -> (Option<LevelFilter>, Option<PathBuf>, Option<PanicLog>) {
    let (env_level, bad_level) = match log_file::parse_level(env::var_os("GLYPH_LOG").as_deref()) {
        Ok(level) => (level, None),
        Err(value) => (None, Some(value)),
    };
    let opened = match paths {
        Ok(paths) => open_log_file(paths),
        Err(error) => Err(error.to_string()),
    };
    let (logger, log_path, panic_log): (Box<dyn Log>, Result<PathBuf, String>, _) = match opened {
        Ok((logger, path)) => {
            let panic_log = logger.panic_log();
            (Box::new(logger), Ok(path), Some(panic_log))
        }
        Err(reason) => (Box::new(StderrLogger), Err(reason), None),
    };
    if log::set_boxed_logger(logger).is_ok() {
        log::set_max_level(env_level.unwrap_or(LevelFilter::Info));
    }

    if let Some(value) = bad_level {
        warn!("GLYPH_LOG value {value:?} is not a log level, ignoring it");
    }
    match &log_path {
        Ok(path) => info!(
            "glyph {} started, logging to {}",
            env!("CARGO_PKG_VERSION"),
            path.display()
        ),
        Err(reason) => {
            warn!("{reason}, logging to stderr");
            info!("glyph {} started", env!("CARGO_PKG_VERSION"));
        }
    }
    (env_level, log_path.ok(), panic_log)
}

fn open_log_file(paths: &Paths) -> Result<(FileLogger, PathBuf), String> {
    paths
        .ensure_state_dir()
        .map_err(|e| format!("cannot create {}: {e}", paths.state.display()))?;
    let path = paths.log_file();
    FileLogger::open(path.clone(), log_file::MAX_BYTES)
        .map(|logger| (logger, path.clone()))
        .map_err(|e| format!("cannot open {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Option<PathBuf>, String> {
        parse_args(args.iter().map(OsString::from)).map(|arg| {
            arg.map(|arg| match arg {
                Arg::File(file) => file,
                other => panic!("{other:?} is not a file"),
            })
        })
    }

    #[test]
    fn no_arguments_open_no_file() {
        assert_eq!(parse(&[]), Ok(None));
        assert_eq!(parse(&["--"]), Ok(None));
    }

    #[test]
    fn one_path_is_the_file() {
        assert_eq!(parse(&["a.txt"]), Ok(Some(PathBuf::from("a.txt"))));
        assert_eq!(parse(&["--", "-x"]), Ok(Some(PathBuf::from("-x"))));
        assert_eq!(parse(&["--", "--"]), Ok(Some(PathBuf::from("--"))));
        assert_eq!(parse(&["a", "--"]), Ok(Some(PathBuf::from("a"))));
    }

    #[test]
    fn ssh_urls_are_targets_and_other_paths_files() {
        let parsed = parse_args(["ssh://me@box:2222/srv"].map(OsString::from));
        let Ok(Some(Arg::Target(target))) = parsed else {
            panic!("{parsed:?}");
        };
        assert_eq!(target.authority(), "ssh://me@box:2222");
        assert_eq!(parse(&["./ssh://x"]), Ok(Some(PathBuf::from("./ssh://x"))));
        assert_eq!(
            parse_args(["ssh://"].map(OsString::from)),
            Err("ssh://: the target names no host".to_owned())
        );
    }

    #[test]
    fn a_conversation_is_named_alone_and_by_an_id() {
        let parsed = parse_args(["--resume", "5e-a"].map(OsString::from));
        assert_eq!(parsed, Ok(Some(Arg::Resume("5e-a".to_owned()))));
        for args in [
            &["--resume"] as &[&str],
            &["--resume", ""],
            &["--resume", "--", "a"],
            &["--resume", "../a"],
            &["--resume", "a b"],
            &["--resume", "a\nb"],
        ] {
            let why = "--resume needs the id of a conversation";
            assert_eq!(parse(args), Err(why.to_owned()), "{args:?}");
        }
        for args in [
            ["--resume", "a", "b"],
            ["b", "--resume", "a"],
            ["ssh://box", "--resume", "a"],
        ] {
            let why = "--resume goes with no file, target or other conversation";
            assert_eq!(parse(&args), Err(why.to_owned()), "{args:?}");
        }
        assert_eq!(
            parse(&["--", "--resume"]),
            Ok(Some(PathBuf::from("--resume")))
        );
    }

    #[test]
    fn options_and_extra_paths_are_errors() {
        assert_eq!(parse(&["-x"]), Err("unknown option -x".to_owned()));
        assert_eq!(parse(&["--help"]), Err("unknown option --help".to_owned()));
        assert_eq!(
            parse(&["a", "b"]),
            Err("only one file can be opened".to_owned())
        );
        assert_eq!(
            parse(&["--", "a", "b"]),
            Err("only one file can be opened".to_owned())
        );
    }

    #[test]
    fn only_local_projects_whose_root_is_gone_are_hidden() {
        let dir = crate::test_dir::TestDir::new("gone-projects");
        let mut projects = RecentProjects::default();
        let here = ProjectAt::local(dir.path().to_path_buf());
        let gone = ProjectAt::local(dir.path().join("gone"));
        let remote = ProjectAt::remote("ssh://box".to_owned(), dir.path().join("gone"));
        for (n, at) in [&here, &gone, &remote].into_iter().enumerate() {
            projects.touch(at.clone(), n as u64);
        }
        assert_eq!(gone_projects(&projects), BTreeSet::from([gone]));
    }
}
