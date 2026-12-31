//! Multi-file "Open / Open With" handling.
//!
//! Nufolio is a single-book editor, so when the OS hands it several EPUBs at
//! once (multi-select in Finder/Explorer/a Linux file manager, several argv
//! paths, or several dropped files) the first file opens in this window and
//! every additional file gets its own Nufolio instance (separate process and
//! window). Spawned children carry [`INSTANCE_FLAG`] so they never spawn
//! further instances themselves, which makes a spawn loop impossible even if
//! a child somehow receives several paths again.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// Marker argument passed to spawned instances.
pub const INSTANCE_FLAG: &str = "--nufolio-open-instance";

pub fn is_epub_path(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("epub"))
}

/// EPUB file paths from argv (flags and non-EPUB/missing paths skipped),
/// de-duplicated in selection order. Also reports whether this process is a
/// spawned instance.
pub fn epub_args<I>(args: I) -> (Vec<PathBuf>, bool)
where
    I: IntoIterator<Item = PathBuf>,
{
    let mut is_instance = false;
    let mut end_of_options = false;
    let mut paths = Vec::new();
    for arg in args {
        if !end_of_options && arg.as_os_str() == "--" {
            end_of_options = true;
        } else if !end_of_options && arg.as_os_str() == INSTANCE_FLAG {
            is_instance = true;
        } else if arg.is_file() && is_epub_path(&arg) {
            paths.push(arg);
        }
    }
    (dedupe(paths), is_instance)
}

/// De-duplicate preserving order (same file selected twice opens once),
/// comparing canonical paths so `./book.epub` and `book.epub` or symlinks
/// to the same file collapse to one entry.
pub fn dedupe(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    paths
        .into_iter()
        .filter(|path| {
            let key = std::fs::canonicalize(path).unwrap_or_else(|_| path.clone());
            seen.insert(key)
        })
        .collect()
}

/// Split received paths into the file for this window and the files that
/// each need a new instance. Spawned instances keep only their first file.
pub fn plan(paths: Vec<PathBuf>, is_instance: bool) -> (Option<PathBuf>, Vec<PathBuf>) {
    let mut paths = dedupe(paths).into_iter();
    let first = paths.next();
    let extra = if is_instance {
        Vec::new()
    } else {
        paths.collect()
    };
    (first, extra)
}

/// The `.app` bundle containing `exe` (`…/Nufolio.app/Contents/MacOS/nufolio`),
/// when running from a bundle.
pub fn bundle_path(exe: &Path) -> Option<PathBuf> {
    let macos_dir = exe.parent()?;
    if macos_dir.file_name()? != "MacOS" {
        return None;
    }
    let contents = macos_dir.parent()?;
    if contents.file_name()? != "Contents" {
        return None;
    }
    let bundle = contents.parent()?;
    (bundle.extension().and_then(|e| e.to_str()) == Some("app")).then(|| bundle.to_path_buf())
}

/// Spawn a fresh Nufolio instance opening `path`. On macOS a bundled app is
/// relaunched through `open -n` so LaunchServices creates a genuinely new
/// instance/window instead of routing to the running one; the file travels
/// as an argv path after `--args`, not as a document, so it cannot bounce
/// back into this process as an Apple Event.
pub fn spawn_instance(path: &Path) -> std::io::Result<()> {
    let exe = std::env::current_exe()?;
    #[cfg(target_os = "macos")]
    if let Some(bundle) = bundle_path(&exe) {
        Command::new("/usr/bin/open")
            .arg("-n")
            .arg(&bundle)
            .arg("--args")
            .arg(INSTANCE_FLAG)
            .arg(path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        return Ok(());
    }
    Command::new(exe)
        .arg(INSTANCE_FLAG)
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    Ok(())
}

/// Spawn one instance per path; returns the paths that failed to spawn.
pub fn spawn_instances(paths: &[PathBuf]) -> Vec<(PathBuf, std::io::Error)> {
    paths
        .iter()
        .filter_map(|path| spawn_instance(path).err().map(|err| (path.clone(), err)))
        .collect()
}
