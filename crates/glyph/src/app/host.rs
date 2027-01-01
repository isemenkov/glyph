//! What the app takes from the machine it runs on: the environment, its
//! own executable and the programs it starts by name.

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;
use std::{env, fmt, io};

use crate::agent::PROGRAM;
use crate::link::OPENER;
use crate::remote::SSH;

type Variables = Arc<dyn Fn(&str) -> Option<OsString> + Send + Sync>;

#[derive(Clone)]
pub(crate) struct Host {
    variables: Variables,
    /// Started for another project and asked by ssh and git for answers;
    /// `None` looks up the running one each time.
    exe: Option<PathBuf>,
    /// Opens links.
    pub(super) opener: PathBuf,
    pub(super) ssh: PathBuf,
    /// The coding agent.
    pub(super) agent: PathBuf,
}

impl Host {
    /// The machine as this process sees it.
    pub(crate) fn of_process() -> Self {
        Self {
            variables: Arc::new(|name| env::var_os(name)),
            exe: None,
            opener: PathBuf::from(OPENER),
            ssh: PathBuf::from(SSH),
            agent: PathBuf::from(PROGRAM),
        }
    }

    pub(super) fn variable(&self, name: &str) -> Option<OsString> {
        (self.variables)(name)
    }

    pub(super) fn home(&self) -> Option<PathBuf> {
        self.variable("HOME").map(PathBuf::from)
    }

    /// Where the sockets of running Glyphs are.
    pub(super) fn runtime(&self) -> Option<PathBuf> {
        self.variable("XDG_RUNTIME_DIR").map(PathBuf::from)
    }

    /// # Errors
    ///
    /// When the running executable cannot be found.
    pub(super) fn exe(&self) -> io::Result<PathBuf> {
        self.exe.clone().map_or_else(env::current_exe, Ok)
    }
}

impl fmt::Debug for Host {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Host")
            .field("exe", &self.exe)
            .field("opener", &self.opener)
            .field("ssh", &self.ssh)
            .field("agent", &self.agent)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
impl Host {
    /// One that reads nothing of the real machine: `variables` are all it
    /// has, and the programs it starts are those in `programs`.
    pub(super) fn fake(
        variables: std::collections::BTreeMap<&'static str, OsString>,
        programs: &std::path::Path,
    ) -> Self {
        Self {
            variables: Arc::new(move |name| variables.get(name).cloned()),
            exe: Some(programs.join("glyph")),
            opener: programs.join(OPENER),
            ssh: programs.join(SSH),
            agent: programs.join(PROGRAM),
        }
    }
}
