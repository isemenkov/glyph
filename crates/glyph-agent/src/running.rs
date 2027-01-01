//! The file Claude Code keeps of each of its processes while it runs. It is
//! not documented, so what is odd in it is left out where that can be.

use std::path::PathBuf;

use serde_json::Value;

/// A process of Claude Code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Running {
    pub pid: i32,
    /// When it started, as `/proc` counts it. The id alone may be another
    /// process's by now.
    pub started: u64,
    /// The namespace its id is of, as `/proc/<pid>/ns/pid` names it.
    pub namespace: Option<String>,
    pub session: String,
    pub folder: PathBuf,
    pub stands: RunStand,
    /// Since when it stands so, in milliseconds since 1970.
    pub since: Option<u64>,
    /// Whether it is the interactive one in a terminal.
    pub in_terminal: bool,
}

/// How such a process stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunStand {
    Works,
    Rests,
    /// It says something not known here.
    Unknown,
}

impl Running {
    /// # Errors
    ///
    /// Says what is missing that the process cannot be told by without.
    pub fn read(file: &[u8]) -> Result<Self, String> {
        let file: Value = serde_json::from_slice(file).map_err(|err| err.to_string())?;
        let text = |name: &str| file.get(name).and_then(Value::as_str);
        let needed = |name: &str| {
            text(name)
                .filter(|text| !text.is_empty())
                .ok_or_else(|| format!("it has no {name}"))
        };
        let pid = file.get("pid").and_then(Value::as_i64);
        Ok(Self {
            pid: pid
                .and_then(|pid| i32::try_from(pid).ok())
                .filter(|pid| *pid > 0)
                .ok_or("it has no pid")?,
            started: needed("procStart")?
                .parse()
                .map_err(|_| "its procStart is no number")?,
            namespace: text("pidDomain")
                .and_then(|domain| Some(domain[domain.rfind("pid:[")?..].to_owned())),
            session: needed("sessionId")?.to_owned(),
            folder: PathBuf::from(needed("cwd")?),
            stands: match text("status") {
                Some("busy") => RunStand::Works,
                Some("idle") => RunStand::Rests,
                _ => RunStand::Unknown,
            },
            since: file.get("statusUpdatedAt").and_then(Value::as_u64),
            in_terminal: text("entrypoint") == Some("cli"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHOLE: &str = r#"{"pid":42,"sessionId":"5e-a","cwd":"/w","startedAt":1,
        "procStart":"9001","version":"2.1.358","kind":"interactive","entrypoint":"cli",
        "pidDomain":"linux:74ca:pid:[4026531836]","status":"busy","statusUpdatedAt":7,
        "peerFeatures":["x"]}"#;

    fn read(file: &str) -> Running {
        Running::read(file.as_bytes()).unwrap_or_else(|err| panic!("{err}"))
    }

    #[test]
    fn a_whole_file_is_read_past_what_is_not_known() {
        assert_eq!(
            read(WHOLE),
            Running {
                pid: 42,
                started: 9001,
                namespace: Some("pid:[4026531836]".to_owned()),
                session: "5e-a".to_owned(),
                folder: PathBuf::from("/w"),
                stands: RunStand::Works,
                since: Some(7),
                in_terminal: true,
            }
        );
        let rests = read(
            &WHOLE
                .replace("busy", "idle")
                .replace("\"cli\"", "\"sdk-cli\""),
        );
        assert_eq!(rests.stands, RunStand::Rests);
        assert!(!rests.in_terminal);
    }

    #[test]
    fn what_is_odd_or_missing_is_left_out() {
        assert_eq!(
            read(&WHOLE.replace("busy", "dreaming")).stands,
            RunStand::Unknown
        );
        let least = read(r#"{"pid":1,"procStart":"2","sessionId":"s","cwd":"/","status":3}"#);
        assert_eq!(least.stands, RunStand::Unknown);
        assert_eq!(
            (least.since, least.namespace, least.in_terminal),
            (None, None, false)
        );
    }

    #[test]
    fn a_process_that_cannot_be_told_is_refused() {
        for name in ["pid", "procStart", "sessionId", "cwd"] {
            let without = WHOLE.replace(&format!("\"{name}\""), "\"other\"");
            let why = Running::read(without.as_bytes());
            assert_eq!(why, Err(format!("it has no {name}")));
        }
        for file in [
            "",
            "nonsense",
            "[]",
            &WHOLE[..WHOLE.len() / 2],
            &WHOLE.replace("9001", "soon"),
            &WHOLE.replace("42", "-1"),
        ] {
            assert!(Running::read(file.as_bytes()).is_err(), "{file}");
        }
    }
}
