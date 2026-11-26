//! Staging folders. gallery-dl saves a Pixiv ugoira (animation) as one file per frame and only
//! turns the frames into a video or GIF after the last one has arrived. Downloading straight
//! into your folder would flood it with frames for a while. So a Pixiv download goes into a
//! hidden folder inside the target folder (same drive, so moving is instant), and whatever is
//! finished is moved into place afterwards, with the same sub-folders gallery-dl made.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The hidden folder inside the target folder. Every job gets its own numbered folder in it.
pub const STAGING_DIR: &str = ".niffler-tmp";

/// Which links are downloaded through a staging folder. Only Pixiv has animations that arrive
/// as frames. To use staging for every site, make this return true.
pub fn needs_staging(url: &str) -> bool {
    let rest = url.trim().split("://").nth(1).unwrap_or("");
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority.rsplit('@').next().unwrap_or("");
    let host = host.split(':').next().unwrap_or("").to_ascii_lowercase();
    ["pixiv.net", "pximg.net"].iter().any(|d| host == *d || host.ends_with(&format!(".{d}")))
}

/// Creates the staging folder of one job. On Windows the hidden folder gets the "hidden" mark
/// (a leading dot hides nothing there).
pub fn create(target: &Path, job: u32) -> std::io::Result<PathBuf> {
    let root = target.join(STAGING_DIR);
    let fresh = !root.exists();
    let stage = root.join(job.to_string());
    fs::create_dir_all(&stage)?;
    if fresh {
        hide(&root);
    }
    Ok(stage)
}

#[cfg(windows)]
fn hide(path: &Path) {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    let _ = Command::new("attrib")
        .arg("+h")
        .arg(path)
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(not(windows))]
fn hide(_path: &Path) {}

/// What a merge did.
#[derive(Debug, Default)]
pub struct Merged {
    /// Files moved into the target folder.
    pub moved: u32,
    /// Files that were already there: the one you had is kept, the staged copy is dropped.
    pub already_there: u32,
    /// Files that could not be moved. They stay in the staging folder.
    pub failed: u32,
    /// The most recently saved file, by its time stamp (where it ended up).
    pub newest: Option<(SystemTime, PathBuf)>,
}

/// Moves everything finished in `stage` into `target`, keeping the folder layout, then removes
/// the staging folder (unless something could not be moved: then it stays, so nothing is lost).
pub fn merge(stage: &Path, target: &Path) -> Merged {
    let mut m = Merged::default();
    walk(stage, target, &mut m);
    if m.failed == 0 {
        let _ = fs::remove_dir_all(stage);
    }
    // the hidden folder itself goes when no job is using it any more
    if let Some(root) = stage.parent() {
        let _ = fs::remove_dir(root);
    }
    m
}

fn walk(from: &Path, to: &Path, m: &mut Merged) {
    let Ok(entries) = fs::read_dir(from) else { return };
    for entry in entries.flatten() {
        let src = entry.path();
        let dest = to.join(entry.file_name());
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_dir() {
            walk(&src, &dest, m); // folders are created only when a file needs them
        } else if src.extension().is_some_and(|e| e == "part") {
            let _ = fs::remove_file(&src); // an unfinished download: nothing worth keeping
        } else if dest.exists() {
            let _ = fs::remove_file(&src);
            m.already_there += 1;
        } else if move_file(&src, &dest) {
            m.moved += 1;
            let t = fs::metadata(&dest).and_then(|x| x.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
            if m.newest.as_ref().map_or(true, |(old, _)| t >= *old) {
                m.newest = Some((t, dest));
            }
        } else {
            m.failed += 1;
        }
    }
}

fn move_file(src: &Path, dest: &Path) -> bool {
    if let Some(parent) = dest.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if fs::rename(src, dest).is_ok() {
        return true;
    }
    // renaming can fail, for instance across drives: copy, then remove the original
    if fs::copy(src, dest).is_ok() {
        let _ = fs::remove_file(src);
        return true;
    }
    false
}

/// Where a path that gallery-dl printed (inside the staging folder) ends up after the merge.
pub fn final_path(printed: &str, stage: &Path, target: &Path) -> Option<PathBuf> {
    Path::new(printed).strip_prefix(stage).ok().map(|rest| target.join(rest))
}

/// Leftovers of a download that never got to merge (Niffler was killed, the power went out):
/// moves them into place too. `busy` says whether a job id is still in use, so a download
/// that is running right now is never touched.
pub fn recover(target: &Path, busy: impl Fn(u32) -> bool) {
    let root = target.join(STAGING_DIR);
    let Ok(entries) = fs::read_dir(&root) else { return };
    for entry in entries.flatten() {
        let Some(id) = entry.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else { continue };
        if !busy(id) {
            merge(&entry.path(), target);
        }
    }
    let _ = fs::remove_dir(&root);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("niffler-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    fn write(p: &Path, text: &str) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }

    #[test]
    fn only_pixiv_links_are_staged() {
        for yes in [
            "https://www.pixiv.net/en/artworks/123",
            "https://pixiv.net/artworks/1",
            "http://touch.pixiv.net/x?y=1",
            "https://i.pximg.net/img-original/a.jpg",
            "HTTPS://WWW.PIXIV.NET/users/5",
            "https://user@www.pixiv.net:443/artworks/1",
        ] {
            assert!(needs_staging(yes), "{yes}");
        }
        for no in [
            "https://example.com/post/1",
            "https://notpixiv.net/a",
            "https://pixiv.net.evil.test/a",
            "https://example.com/?u=https://www.pixiv.net/a",
            "https://example.com/pixiv.net",
            "not a link",
            "",
        ] {
            assert!(!needs_staging(no), "{no}");
        }
    }

    #[test]
    fn finished_files_move_into_place_with_their_folders() {
        let dir = scratch("merge");
        let stage = create(&dir, 7).unwrap();
        write(&stage.join("pixiv/123 artist/a_p0.png"), "a");
        write(&stage.join("pixiv/123 artist/b.mp4"), "video");
        write(&stage.join("loose.txt"), "x");
        write(&stage.join("pixiv/123 artist/half.gif.part"), "unfinished");

        let m = merge(&stage, &dir);
        assert_eq!((m.moved, m.already_there, m.failed), (3, 0, 0));
        assert_eq!(fs::read_to_string(dir.join("pixiv/123 artist/b.mp4")).unwrap(), "video");
        assert!(dir.join("loose.txt").is_file());
        assert!(!dir.join("pixiv/123 artist/half.gif.part").exists(), "unfinished files are dropped");
        assert!(!dir.join(STAGING_DIR).exists(), "the hidden folder is gone when nothing is left");
        assert!(m.newest.is_some());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_you_already_have_is_kept() {
        let dir = scratch("exists");
        write(&dir.join("pixiv/x/a.png"), "mine");
        let stage = create(&dir, 1).unwrap();
        write(&stage.join("pixiv/x/a.png"), "downloaded again");
        write(&stage.join("pixiv/x/new.png"), "new");

        let m = merge(&stage, &dir);
        assert_eq!((m.moved, m.already_there), (1, 1));
        assert_eq!(fs::read_to_string(dir.join("pixiv/x/a.png")).unwrap(), "mine");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_empty_run_leaves_no_folders_behind() {
        let dir = scratch("empty");
        let stage = create(&dir, 3).unwrap();
        fs::create_dir_all(stage.join("pixiv/nothing")).unwrap();
        let m = merge(&stage, &dir);
        assert_eq!(m.moved, 0);
        assert!(!dir.join("pixiv").exists(), "folders are only made for files that need them");
        assert!(!dir.join(STAGING_DIR).exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn printed_paths_are_mapped_to_where_they_end_up() {
        let (target, stage) = (Path::new("/dl"), Path::new("/dl/.niffler-tmp/5"));
        assert_eq!(final_path("/dl/.niffler-tmp/5/pixiv/a.mp4", stage, target), Some(PathBuf::from("/dl/pixiv/a.mp4")));
        assert_eq!(final_path("/elsewhere/a.mp4", stage, target), None);
    }

    #[test]
    fn leftovers_of_a_dead_job_are_recovered_but_a_busy_job_is_left_alone() {
        let dir = scratch("recover");
        let (dead, busy) = (create(&dir, 4).unwrap(), create(&dir, 9).unwrap());
        write(&dead.join("pixiv/a.mp4"), "done");
        write(&busy.join("pixiv/b.mp4"), "still coming");

        recover(&dir, |id| id == 9);
        assert!(dir.join("pixiv/a.mp4").is_file());
        assert!(!dead.exists());
        assert!(busy.join("pixiv/b.mp4").is_file(), "a running job's folder is not touched");
        assert!(!dir.join("pixiv/b.mp4").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
