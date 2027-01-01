//! Files a drawing names by a path saved on the machine that wrote it:
//! raster images, underlays and external references.
//!
//! The saved path is rarely valid where the drawing is opened: it is a
//! Windows path (`\` separators, a drive letter), absolute on another
//! machine, or relative to the drawing's folder, and its case need not match
//! the file's on a case-sensitive file system. A [`Lookup`] looks the file
//! up in the caller's folders the way AutoCAD looks through its support
//! paths.
//!
//! The path is also text of the drawing, and a drawing may come from
//! anyone. Unless the caller says its drawings are trusted
//! ([`CompileOptions::follow_saved_paths`](super::CompileOptions::follow_saved_paths)),
//! a lookup never leaves the folders it was given: see [`Lookup::find_from`].

use std::io::Read;
use std::path::{Component, Path, PathBuf};

/// Most trailing folders of a saved path that are tried under a folder.
const MAX_TAIL: usize = 8;

/// Where the files a drawing names are looked for, and how far a saved path
/// is trusted.
pub(crate) struct Lookup<'a> {
    dirs: &'a [PathBuf],
    follow_saved_paths: bool,
    /// The folders of `dirs` that exist, with their links resolved: what a
    /// file must lie in when saved paths are not followed.
    roots: Vec<PathBuf>,
    max_bytes: u64,
}

impl<'a> Lookup<'a> {
    /// A lookup in `dirs`, in that order, for files of `max_bytes` at most.
    pub(crate) fn new(dirs: &'a [PathBuf], follow_saved_paths: bool, max_bytes: u64) -> Self {
        let roots = if follow_saved_paths {
            Vec::new()
        } else {
            dirs.iter()
                .filter_map(|dir| real(dir).ok())
                .collect()
        };
        Self {
            dirs,
            follow_saved_paths,
            roots,
            max_bytes,
        }
    }

    /// No folder to look in.
    pub(crate) fn is_empty(&self) -> bool {
        self.dirs.is_empty()
    }

    /// The file saved as `stored`, looked up in the folders.
    pub(crate) fn find(&self, stored: &str) -> Option<PathBuf> {
        self.find_from(None, stored)
    }

    /// The file saved as `stored` by a drawing that lies in `folder` (an
    /// external reference that was found on disk; `None` for the host),
    /// looked up from that folder first, then in the folders of the lookup.
    ///
    /// From each folder in turn: a relative path resolved from the folder
    /// (`.` and `..` included), then the longest tail of the path that
    /// exists under it, down to the file name alone, so a project moved as
    /// a whole keeps its subfolders. Names compare without regard to case,
    /// `\` and `/` are alike and a drive letter is dropped.
    ///
    /// When saved paths are followed, the path as it is written comes
    /// before all of that, absolute or relative to the working directory of
    /// the process, and a `..` climbs wherever it leads.
    ///
    /// When they are not, the path is never opened as written, a `..` that
    /// would leave the folders of the lookup ends that attempt, and the
    /// file that is found must lie in one of those folders once the links
    /// on its way are resolved. (Where the system cannot resolve them, a
    /// file reached without any `..` is taken: it lies under the folder by
    /// its name.)
    pub(crate) fn find_from(&self, folder: Option<&Path>, stored: &str) -> Option<PathBuf> {
        let stored = stored.trim();
        if stored.is_empty() {
            return None;
        }
        if self.follow_saved_paths {
            let direct = Path::new(stored);
            if direct.is_file() {
                return Some(direct.to_path_buf());
            }
        }
        let (absolute, parts) = split(stored);
        let names: Vec<&str> = parts.iter().copied().filter(|part| *part != "..").collect();
        for dir in folder.into_iter().chain(self.dirs.iter().map(PathBuf::as_path)) {
            if !absolute {
                if let Some(found) = self.descend(dir, &parts) {
                    return Some(found);
                }
            }
            let longest = names.len().min(MAX_TAIL);
            for keep in (1..=longest).rev() {
                let tail = &names[names.len() - keep..];
                // The whole relative path was tried above.
                if !absolute && tail.len() == parts.len() {
                    continue;
                }
                if let Some(found) = self.descend(dir, tail) {
                    return Some(found);
                }
            }
        }
        None
    }

    /// The file reached from `dir` through `parts`, each matched exactly
    /// or, when no entry has that name, without regard to case.
    fn descend(&self, dir: &Path, parts: &[&str]) -> Option<PathBuf> {
        let mut at = dir.to_path_buf();
        let mut climbed = false;
        for part in parts {
            if *part == ".." {
                // Up from a named folder is its parent; up from `.`, `..`
                // or nothing is one more `..`.
                match at.components().next_back() {
                    Some(Component::Normal(_)) => {
                        at.pop();
                    }
                    Some(Component::RootDir | Component::Prefix(_)) => return None,
                    Some(Component::CurDir | Component::ParentDir) | None => at.push(".."),
                }
                climbed = true;
                if !self.follow_saved_paths && !self.holds(&at) {
                    return None;
                }
                continue;
            }
            if !self.follow_saved_paths && !is_name(part) {
                return None;
            }
            let exact = at.join(part);
            at = if exact.exists() {
                exact
            } else {
                let wanted = part.to_lowercase();
                std::fs::read_dir(or_here(&at))
                    .ok()?
                    .flatten()
                    .find(|entry| entry.file_name().to_string_lossy().to_lowercase() == wanted)?
                    .path()
            };
        }
        if !at.is_file() {
            return None;
        }
        if self.follow_saved_paths {
            return Some(at);
        }
        match real(&at) {
            Ok(resolved) => self.roots.iter().any(|root| resolved.starts_with(root)),
            Err(_) => !climbed,
        }
        .then_some(at)
    }

    /// Whether `path`, with its links resolved, lies in one of the folders
    /// of the lookup.
    fn holds(&self, path: &Path) -> bool {
        real(path).is_ok_and(|resolved| self.roots.iter().any(|root| resolved.starts_with(root)))
    }

    /// The bytes of `path`; the error says why not, to follow the name of
    /// the file in a message. A file larger than the limit of the lookup
    /// is not read.
    pub(crate) fn read(&self, path: &Path) -> Result<Vec<u8>, String> {
        let too_large = || format!("is larger than the {} bytes that are read", self.max_bytes);
        let file = std::fs::File::open(path).map_err(|error| format!("could not be read: {error}"))?;
        if file.metadata().is_ok_and(|metadata| metadata.len() > self.max_bytes) {
            return Err(too_large());
        }
        // The size above is what the system says; the read itself stops
        // one byte past the limit whatever the file turns out to be.
        let mut bytes = Vec::new();
        file.take(self.max_bytes.saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(|error| format!("could not be read: {error}"))?;
        if bytes.len() as u64 > self.max_bytes {
            return Err(too_large());
        }
        Ok(bytes)
    }
}

/// `path` with its links resolved; the current folder for an empty one.
fn real(path: &Path) -> std::io::Result<PathBuf> {
    or_here(path).canonicalize()
}

/// `path`, or the current folder when it is empty.
fn or_here(path: &Path) -> &Path {
    if path.as_os_str().is_empty() {
        Path::new(".")
    } else {
        path
    }
}

/// Whether `part` is one plain name to the system: not a root, a drive or a
/// step up or down that `join` would follow out of the folder.
fn is_name(part: &str) -> bool {
    let mut components = Path::new(part).components();
    matches!(
        (components.next(), components.next()),
        (Some(Component::Normal(_)), None)
    )
}

/// Whether `stored` is absolute (a root or a drive letter), and its
/// components without the drive, empty ones and `.`.
fn split(stored: &str) -> (bool, Vec<&str>) {
    let mut rest = stored;
    let mut absolute = false;
    let mut chars = rest.chars();
    if let (Some(drive), Some(':')) = (chars.next(), chars.next()) {
        if drive.is_ascii_alphabetic() {
            rest = chars.as_str();
            absolute = true;
        }
    }
    if rest.starts_with(['\\', '/']) {
        absolute = true;
    }
    let parts = rest
        .split(['\\', '/'])
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    (absolute, parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lookup of a trusted drawing: the behaviour of AutoCAD.
    fn find(dirs: &[PathBuf], stored: &str) -> Option<PathBuf> {
        Lookup::new(dirs, true, u64::MAX).find(stored)
    }

    /// The lookup of a drawing from anyone.
    fn find_inside(dirs: &[PathBuf], stored: &str) -> Option<PathBuf> {
        Lookup::new(dirs, false, u64::MAX).find(stored)
    }

    fn project(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(name);
        _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("drawings")).unwrap();
        std::fs::create_dir_all(root.join("Xref").join("Maps")).unwrap();
        std::fs::write(root.join("Xref").join("Maps").join("Site Plan.dwg"), b"x").unwrap();
        std::fs::write(root.join("drawings").join("logo.PNG"), b"x").unwrap();
        root
    }

    /// `found` names the file `wanted` names. Not its spelling: where the
    /// file system compares names without regard to case (NTFS, APFS) a
    /// name is found as it was asked for, elsewhere as the folder spells it.
    #[track_caller]
    fn assert_same_file(found: &Path, wanted: &Path) {
        assert_eq!(
            found.canonicalize().unwrap(),
            wanted.canonicalize().unwrap(),
            "{} is not {}",
            found.display(),
            wanted.display()
        );
    }

    #[test]
    fn splits_windows_paths() {
        assert_eq!(
            split(r"C:\Users\a\b.dwg"),
            (true, vec!["Users", "a", "b.dwg"])
        );
        assert_eq!(split(r".\xref\b.dwg"), (false, vec!["xref", "b.dwg"]));
        assert_eq!(
            split(r"..\xref/b.dwg"),
            (false, vec!["..", "xref", "b.dwg"])
        );
        assert_eq!(split("/srv/b.dwg"), (true, vec!["srv", "b.dwg"]));
        assert_eq!(split("b.dwg"), (false, vec!["b.dwg"]));
    }

    #[test]
    fn a_relative_path_is_resolved_from_the_folder_whatever_its_case() {
        let root = project("acadrust-resources-relative");
        let dirs = [root.join("drawings")];
        let wanted = root.join("Xref").join("Maps").join("Site Plan.dwg");
        assert_same_file(&find(&dirs, r"..\xref\maps\SITE PLAN.DWG").unwrap(), &wanted);
        let logo = root.join("drawings").join("logo.PNG");
        assert_same_file(&find(&dirs, "LOGO.png").unwrap(), &logo);
    }

    #[test]
    fn a_path_of_another_machine_is_found_by_its_longest_tail() {
        let root = project("acadrust-resources-tail");
        let stored = r"D:\Projects\Bridge\Xref\Maps\Site Plan.dwg";
        // The project root holds the `Xref\Maps` tail, the folder itself only the name.
        for dir in [root.clone(), root.join("Xref").join("Maps")] {
            assert_eq!(
                find(&[dir], stored).unwrap(),
                root.join("Xref").join("Maps").join("Site Plan.dwg")
            );
        }
        assert_eq!(find(&[root.join("drawings")], stored), None);
        assert_eq!(find(&[root], ""), None);
    }

    #[test]
    fn a_path_is_not_followed_out_of_the_folders_unless_it_is_trusted() {
        let root = project("acadrust-resources-inside");
        std::fs::write(root.join("secret.png"), b"x").unwrap();
        let dirs = [root.join("drawings")];
        let secret = root.join("secret.png");
        let absolute = secret.to_string_lossy().into_owned();
        for stored in ["../secret.png", r"..\Xref\Maps\Site Plan.dwg", absolute.as_str()] {
            assert_eq!(find_inside(&dirs, stored), None, "{stored}");
            assert!(find(&dirs, stored).is_some(), "{stored}");
        }
        // Inside the folder nothing changes: the name, a tail, and a `..`
        // that comes back.
        let logo = root.join("drawings").join("logo.PNG");
        assert_same_file(&find_inside(&dirs, "LOGO.png").unwrap(), &logo);
        assert_same_file(
            &find_inside(&dirs, r"C:\Users\x\drawings\logo.png").unwrap(),
            &logo,
        );
        // With the project root listed too, a `..` between its folders
        // stays inside what is listed.
        let both = [root.join("drawings"), root.clone()];
        assert_same_file(
            &find_inside(&both, r"..\Xref\Maps\Site Plan.dwg").unwrap(),
            &root.join("Xref").join("Maps").join("Site Plan.dwg"),
        );
        // The same from the folder of a nested drawing, which is not
        // listed itself: up to the listed root and no further.
        let listed = [root.join("Xref")];
        let nested = Lookup::new(&listed, false, u64::MAX);
        let maps = root.join("Xref").join("Maps");
        assert!(nested.find_from(Some(&maps), r"..\Maps\Site Plan.dwg").is_some());
        assert_eq!(nested.find_from(Some(&maps), r"..\..\secret.png"), None);
        assert_eq!(nested.find_from(Some(&maps), r"..\..\drawings\logo.PNG"), None);
    }

    #[test]
    fn a_drive_or_a_root_inside_a_path_is_not_a_name() {
        assert!(is_name("Site Plan.dwg"));
        assert!(!is_name(".."));
        assert!(!is_name("/etc"));
        #[cfg(windows)]
        {
            assert!(!is_name("C:"));
            assert!(!is_name("C:secret.png"));
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_link_that_leaves_the_folders_is_not_followed() {
        let root = project("acadrust-resources-link");
        std::fs::write(root.join("secret.png"), b"x").unwrap();
        let drawings = root.join("drawings");
        std::os::unix::fs::symlink(root.join("secret.png"), drawings.join("out.png")).unwrap();
        std::os::unix::fs::symlink(root.join("Xref"), drawings.join("far")).unwrap();
        std::os::unix::fs::symlink(drawings.join("logo.PNG"), drawings.join("in.png")).unwrap();
        let dirs = [drawings.clone()];
        assert_eq!(find_inside(&dirs, "out.png"), None);
        assert_eq!(find_inside(&dirs, "far/Maps/Site Plan.dwg"), None);
        assert_eq!(find_inside(&dirs, "in.png").unwrap(), drawings.join("in.png"));
        assert!(find(&dirs, "out.png").is_some());
        // A listed folder that is a link itself is the folder it leads to.
        std::os::unix::fs::symlink(&drawings, root.join("alias")).unwrap();
        assert!(find_inside(&[root.join("alias")], "logo.png").is_some());
    }

    #[test]
    fn a_step_up_from_a_relative_folder_is_its_parent() {
        // `..` from `.` is `..`, not the current folder again.
        let lookup = Lookup::new(&[], true, u64::MAX);
        assert_eq!(
            lookup.descend(Path::new("."), &["..", "no-such-file-anywhere"]),
            None
        );
        let here = std::env::current_dir().unwrap();
        let (Some(name), Some(parent)) = (here.file_name(), here.parent()) else {
            return;
        };
        // The manifest of the crate, reached as `../<this folder>/Cargo.toml`.
        if !here.join("Cargo.toml").is_file() || !parent.join(name).is_dir() {
            return;
        }
        let name = name.to_string_lossy();
        let found = lookup
            .descend(Path::new("."), &["..", &name, "Cargo.toml"])
            .unwrap();
        assert_eq!(found.canonicalize().unwrap(), here.join("Cargo.toml").canonicalize().unwrap());
    }

    #[test]
    fn a_file_over_the_limit_is_not_read() {
        let root = project("acadrust-resources-limit");
        let path = root.join("drawings").join("logo.PNG");
        std::fs::write(&path, [7u8; 100]).unwrap();
        let dirs = [root.join("drawings")];
        assert_eq!(Lookup::new(&dirs, false, 100).read(&path).unwrap().len(), 100);
        let refused = Lookup::new(&dirs, false, 99).read(&path).unwrap_err();
        assert_eq!(refused, "is larger than the 99 bytes that are read");
        let missing = Lookup::new(&dirs, false, 99).read(&root.join("none")).unwrap_err();
        assert!(missing.starts_with("could not be read: "), "{missing}");
    }
}
