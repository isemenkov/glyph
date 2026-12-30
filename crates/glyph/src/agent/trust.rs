//! The folders the user trusts an agent in, a JSON list of their paths.

use std::fs;
use std::io;
use std::path::Path;

use crate::session::write_atomic;

/// Whether `folder` is in the list, links resolved. A folder in a trusted
/// one is not: its own settings run too.
pub(super) fn holds(file: &Path, folder: &Path) -> Result<bool, String> {
    let name = name_of(folder)?;
    Ok(read(file)?.contains(&name))
}

pub(super) fn add(file: &Path, folder: &Path) -> Result<(), String> {
    let name = name_of(folder)?;
    let mut folders = read(file)?;
    if folders.contains(&name) {
        return Ok(());
    }
    folders.push(name);
    let bytes = serde_json::to_vec_pretty(&folders).map_err(|err| err.to_string())?;
    write_atomic(file, &bytes).map_err(|err| err.to_string())
}

fn name_of(folder: &Path) -> Result<String, String> {
    let folder = fs::canonicalize(folder).map_err(|err| err.to_string())?;
    folder
        .into_os_string()
        .into_string()
        .map_err(|_| "the folder's path is not UTF-8".to_owned())
}

fn read(file: &Path) -> Result<Vec<String>, String> {
    match fs::read(file) {
        Ok(bytes) => {
            serde_json::from_slice(&bytes).map_err(|err| format!("{}: {err}", file.display()))
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(err) => Err(format!("{}: {err}", file.display())),
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;
    use crate::test_dir::TestDir;

    #[test]
    fn only_the_folder_said_yes_to_is_trusted() {
        let dir = TestDir::new("trust");
        let file = dir.path().join("state/agents.json");
        let project = dir.path().join("project");
        fs::create_dir_all(project.join("inner")).unwrap_or_else(|err| panic!("{err}"));
        assert_eq!(holds(&file, &project), Ok(false));
        assert!(!file.exists());
        assert_eq!(add(&file, &project), Ok(()));
        assert_eq!(add(&file, &project), Ok(()));
        assert_eq!(holds(&file, &project), Ok(true));
        assert_eq!(holds(&file, &project.join("inner")), Ok(false));
        assert_eq!(holds(&file, dir.path()), Ok(false));
        assert_eq!(read(&file).map(|folders| folders.len()), Ok(1));
    }

    #[test]
    fn a_link_is_trusted_as_the_folder_it_leads_to() {
        let dir = TestDir::new("trust-link");
        let file = dir.path().join("agents.json");
        let (one, two) = (dir.path().join("one"), dir.path().join("two"));
        let link = dir.path().join("link");
        for folder in [&one, &two] {
            fs::create_dir(folder).unwrap_or_else(|err| panic!("{err}"));
        }
        symlink(&one, &link).unwrap_or_else(|err| panic!("{err}"));
        assert_eq!(add(&file, &link), Ok(()));
        assert_eq!(holds(&file, &one), Ok(true));
        fs::remove_file(&link).unwrap_or_else(|err| panic!("{err}"));
        symlink(&two, &link).unwrap_or_else(|err| panic!("{err}"));
        assert_eq!(holds(&file, &link), Ok(false));
    }

    #[test]
    fn a_broken_list_trusts_nothing_and_stays() {
        let dir = TestDir::new("trust-broken");
        let file = dir.path().join("agents.json");
        fs::write(&file, "nonsense").unwrap_or_else(|err| panic!("{err}"));
        assert!(holds(&file, dir.path()).is_err());
        assert!(add(&file, dir.path()).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap_or_default(), "nonsense");
    }
}
