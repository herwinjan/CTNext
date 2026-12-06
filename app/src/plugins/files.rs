//! A plug-in's files: their fingerprint, and adding, reviewing and removing a plug-in.
#![allow(unsafe_code)] // see AGENTS.md: the system's SHA-256

use super::*;

// ---- adding and removing ----

/// A fingerprint of all the files of a plug-in (names, sizes and contents). A folder
/// that can't be read whole, or is over the limits, or has links or special files in it,
/// has none: it is refused rather than partly checked. (Finder's `.DS_Store` doesn't
/// count: opening the folder in Finder makes one.)
pub fn fingerprint(dir: &Path) -> Result<String, String> {
    #[cfg(test)]
    {
        let mut slow = tests::SLOW.lock().unwrap();
        if let Some(i) = slow.iter().position(|s| s.dir == dir) {
            let s = slow.remove(i);
            drop(slow);
            let _ = s.done.send(s.gate.recv_timeout(Duration::from_secs(10)).is_ok());
        }
    }
    let mut files = Vec::new();
    list_files(dir, dir, 0, &mut files)?;
    files.sort();
    let mut h = Sha256::new();
    let mut total = 0u64;
    let mut buf = vec![0u8; 256 * 1024];
    for (rel, path) in &files {
        let mut f = open_plain(path).map_err(|e| format!("{rel}: {e}"))?;
        let len = f.metadata().map_err(|e| format!("{rel}: {e}"))?.len();
        h.update(rel.as_bytes());
        h.update(&[0]);
        h.update(&len.to_le_bytes());
        let mut read = 0u64;
        loop {
            let n = f.read(&mut buf).map_err(|e| format!("{rel}: {e}"))?;
            if n == 0 {
                break;
            }
            read += n as u64;
            total += n as u64;
            if read > len || total > MAX_BYTES {
                return Err(t!("The plug-in folder is too large").into());
            }
            h.update(&buf[..n]);
        }
        if read != len {
            return Err(t!("{rel} changed while it was read", rel = rel));
        }
    }
    Ok(h.finish().iter().map(|b| format!("{b:02x}")).collect())
}

/// Opens a plain file to read: not through a link, and without waiting on a pipe.
pub(super) fn open_plain(path: &Path) -> std::io::Result<std::fs::File> {
    let mut o = std::fs::OpenOptions::new();
    o.read(true);
    {
        use std::os::unix::fs::OpenOptionsExt;
        // O_NOFOLLOW | O_NONBLOCK
        o.custom_flags(0x0100 | 0x0004);
    }
    let f = o.open(path)?;
    if !f.metadata()?.is_file() {
        return Err(std::io::Error::other(t!("not a plain file").to_string()));
    }
    Ok(f)
}

pub(super) fn ignored(name: &std::ffi::OsStr) -> bool {
    name == ".DS_Store"
}

/// All files of a plug-in folder; refused over the limits, or with a link or anything
/// other than files and folders in it.
pub(super) fn list_files(base: &Path, dir: &Path, depth: usize, out: &mut Vec<(String, PathBuf)>) -> Result<(), String> {
    if depth > MAX_DEPTH {
        return Err(t!("The plug-in folder is nested too deep").into());
    }
    for e in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
        let e = e.map_err(|e| e.to_string())?;
        if ignored(&e.file_name()) {
            continue;
        }
        let path = e.path();
        let meta = std::fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
        let rel = path.strip_prefix(base).map_err(|e| e.to_string())?.to_str().ok_or_else(|| t!("unusual characters in a file name").to_string())?.to_string();
        if meta.is_dir() {
            list_files(base, &path, depth + 1, out)?;
        } else if meta.is_file() {
            out.push((rel, path));
            if out.len() > MAX_FILES {
                return Err(t!("The plug-in folder has too many files").into());
            }
        } else {
            return Err(t!("{rel} is a link or a special file: a plug-in can only have plain files", rel = rel));
        }
    }
    Ok(())
}

/// SHA-256, a piece at a time.
pub(super) struct Sha256 {
    ctx: [u32; 28],
}

unsafe extern "C" {
    fn CC_SHA256_Init(c: *mut [u32; 28]) -> i32;
    fn CC_SHA256_Update(c: *mut [u32; 28], data: *const std::ffi::c_void, len: u32) -> i32;
    fn CC_SHA256_Final(md: *mut u8, c: *mut [u32; 28]) -> i32;
}

impl Sha256 {
    // SAFETY (all three): CommonCrypto's SHA-256 with a context of its documented size
    // (CC_SHA256_CTX is 104 bytes; 112 here), fed in pieces that fit in u32.
    pub(super) fn new() -> Sha256 {
        let mut ctx = [0u32; 28];
        // SAFETY: ctx is a zeroed CC_SHA256_CTX owned here, of the size CommonCrypto expects.
        unsafe {
            CC_SHA256_Init(&mut ctx);
        }
        Sha256 { ctx }
    }
    pub(super) fn update(&mut self, data: &[u8]) {
        for chunk in data.chunks(1 << 30) {
            // SAFETY: pointer and length come from a live byte slice (chunks are under 4 GiB, see the caller), and ctx was initialised by CC_SHA256_Init.
            unsafe {
                CC_SHA256_Update(&mut self.ctx, chunk.as_ptr().cast(), chunk.len() as u32);
            }
        }
    }
    pub(super) fn finish(mut self) -> [u8; 32] {
        let mut out = [0u8; 32];
        // SAFETY: out is a 32-byte buffer, the digest size of SHA-256, and ctx was initialised by CC_SHA256_Init.
        unsafe {
            CC_SHA256_Final(out.as_mut_ptr(), &mut self.ctx);
        }
        out
    }
}

#[cfg(test)]
pub(super) fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(data);
    h.finish()
}

/// What a broken-off adding or replacing left in the staging folder. An old version
/// moved aside (`old-<id>-<n>`) goes back when its place is empty; one that can't go
/// back stays (and is said so). Everything else there goes.
pub(super) fn recover_staging(staging: &Path, plugins: &Path) {
    let Ok(entries) = std::fs::read_dir(staging) else { return };
    for e in entries.flatten() {
        let path = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        // (a new copy, `new-<id>-<n>`, was never allowed: it only goes)
        let old_of = name
            .strip_prefix("old-")
            .and_then(|r| r.rsplit_once('-'))
            .map(|(id, _)| id.to_string())
            .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'));
        if let Some(id) = old_of {
            let dest = plugins.join(&id);
            if std::fs::symlink_metadata(&dest).is_err() {
                let back = std::fs::create_dir_all(plugins).and_then(|_| std::fs::rename(&path, &dest));
                if let Err(e) = back {
                    crate::util::logfile::write(&t!("Plug-in {id} could not be put back ({e}); it is in {p0}", id = id, e = e, p0 = path.display()));
                }
                continue;
            }
        }
        let _ = std::fs::remove_dir_all(&path);
    }
}

/// Where a plug-in being added waits (next to the plug-ins: moving it in is a rename).
pub(super) fn staging_dir() -> PathBuf {
    dirs::config_dir().unwrap_or_default().join("CTnext").join("plugin-staging")
}

/// A plug-in to allow: what it says about itself, read from exactly the files that are
/// allowed (their fingerprint).
#[derive(Clone, Debug)]
pub struct Review {
    pub manifest: Manifest,
    pub fingerprint: String,
    /// A plug-in being added: CTnext's own copy of it, waiting to be moved in.
    staged: Option<PathBuf>,
    /// One already in place: its folder (its name need not be its id).
    dir: Option<PathBuf>,
}

/// Reads a plug-in folder: its description and the fingerprint of its files, both of the
/// same files (read again when they changed in between).
pub(super) fn read_plugin(dir: &Path) -> Result<(Manifest, String), String> {
    for _ in 0..3 {
        let before = fingerprint(dir)?;
        let m = Manifest::read(dir)?;
        let meta = std::fs::symlink_metadata(dir.join(&m.program)).map_err(|_| t!("its program {p0} is missing", p0 = m.program))?;
        if !meta.is_file() {
            return Err(t!("its program {p0} is missing", p0 = m.program));
        }
        if fingerprint(dir)? == before {
            return Ok((m, before));
        }
    }
    Err(t!("The plug-in's files keep changing").into())
}

/// A plug-in folder to add: first copied to a place of CTnext's own, so what is shown
/// and allowed is exactly what gets installed, also when the folder changes meanwhile.
pub fn prepare(from: &Path) -> Result<Review, String> {
    // only to name the copy; everything shown is read from the copy
    let id = Manifest::read(from)?.id;
    std::fs::create_dir_all(staging_dir()).map_err(|e| e.to_string())?;
    let staged = staging_dir().join(format!("new-{id}-{}", now_nanos()));
    let result = (|| {
        let (mut files, mut total) = (0usize, 0u64);
        copy_dir(from, &staged, 0, &mut files, &mut total)?;
        let (manifest, fingerprint) = read_plugin(&staged)?;
        if manifest.id != id {
            return Err(t!("The plug-in's files changed while it was added").to_string());
        }
        Ok(Review { manifest, fingerprint, staged: Some(staged.clone()), dir: None })
    })();
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&staged);
    }
    result
}

pub(super) fn now_nanos() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or_default()
}

/// An added plug-in to allow again: read as its files are now.
pub fn review(id: &str) -> Result<Review, String> {
    let h = host().ok_or_else(|| t!("Plug-ins are not available").to_string())?;
    let dir = {
        let s = h.lk();
        let p = s.plugins.iter().find(|p| p.m.id == id).ok_or_else(|| t!("Plug-in \"{plugin}\" is not installed", plugin = id))?;
        if p.builtin {
            return Err(t!("A plug-in with this id comes with CTnext").into());
        }
        p.dir.clone()
    };
    let (manifest, fingerprint) = read_plugin(&dir)?;
    if manifest.id != id {
        return Err(t!("The plug-in's files changed while it was added").into());
    }
    // what CTnext knows of it is now what was shown
    let mut s = h.lk();
    if let Some(p) = s.plugins.iter_mut().find(|p| p.m.id == id) {
        stop(p);
        p.m = Arc::new(manifest.clone());
        p.fingerprint = fingerprint.clone();
        p.choices.clear();
    }
    drop(s);
    h.tell(Event::Changed);
    Ok(Review { manifest, fingerprint, staged: None, dir: Some(dir) })
}

/// Not allowed after all: CTnext's copy goes.
pub fn discard(r: &Review) {
    if let Some(dir) = &r.staged {
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// Puts an allowed plug-in in place (a new one: its copy is moved in, replacing one with
/// the same id only once the new one is ready). Gives the fingerprint to allow it with;
/// refused when its files are not the ones shown any more.
pub fn install(r: &Review) -> Result<String, String> {
    let Some(staged) = &r.staged else {
        // already in place: still the files that were shown? (in the folder they were read
        // from, which may have another name than the id)
        let dir = r.dir.clone().unwrap_or_else(|| user_dir().join(&r.manifest.id));
        return if fingerprint(&dir)? == r.fingerprint {
            Ok(r.fingerprint.clone())
        } else {
            Err(t!("The plug-in's files changed after you saw them: try again").into())
        };
    };
    if fingerprint(staged)? != r.fingerprint {
        discard(r);
        return Err(t!("The plug-in's files changed after you saw them: try again").into());
    }
    let id = &r.manifest.id;
    if let Some(h) = host() {
        let mut s = h.lk();
        if let Some(p) = s.plugins.iter_mut().find(|p| p.m.id == *id) {
            if p.builtin {
                drop(s);
                discard(r);
                return Err(t!("A plug-in with this id comes with CTnext").into());
            }
            stop(p);
        }
    }
    std::fs::create_dir_all(user_dir()).map_err(|e| e.to_string())?;
    let dest = user_dir().join(id);
    let old = staging_dir().join(format!("old-{id}-{}", now_nanos()));
    let had_old = dest.exists();
    if had_old {
        std::fs::rename(&dest, &old).map_err(|e| {
            discard(r);
            e.to_string()
        })?;
    }
    if let Err(e) = std::fs::rename(staged, &dest) {
        // the old one back
        if had_old {
            let _ = std::fs::rename(&old, &dest);
        }
        discard(r);
        rescan();
        return Err(e.to_string());
    }
    if had_old {
        let _ = std::fs::remove_dir_all(&old);
    }
    rescan();
    Ok(r.fingerprint.clone())
}

pub(super) fn copy_dir(from: &Path, to: &Path, depth: usize, files: &mut usize, total: &mut u64) -> Result<(), String> {
    if depth > MAX_DEPTH {
        return Err(t!("The plug-in folder is nested too deep").into());
    }
    std::fs::create_dir_all(to).map_err(|e| e.to_string())?;
    for e in std::fs::read_dir(from).map_err(|e| e.to_string())? {
        let e = e.map_err(|e| e.to_string())?;
        if ignored(&e.file_name()) {
            continue;
        }
        let path = e.path();
        let meta = std::fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
        let target = to.join(e.file_name());
        if meta.is_dir() {
            copy_dir(&path, &target, depth + 1, files, total)?;
        } else if meta.is_file() {
            *files += 1;
            *total += meta.len();
            if *files > MAX_FILES {
                return Err(t!("The plug-in folder has too many files").into());
            }
            if *total > MAX_BYTES {
                return Err(t!("The plug-in folder is too large").into());
            }
            // read through our own open file: no link, no pipe
            let mut src = open_plain(&path).map_err(|e| e.to_string())?;
            let mut dst = std::fs::File::create(&target).map_err(|e| e.to_string())?;
            // what is copied counts, not what the file said it held: a file that grows
            // meanwhile is stopped at what is left of the limit
            let room = MAX_BYTES - (*total - meta.len());
            let copied = std::io::copy(&mut std::io::Read::take(&mut src, room + 1), &mut dst).map_err(|e| e.to_string())?;
            if copied > room {
                return Err(t!("The plug-in folder is too large").into());
            }
            *total = *total - meta.len() + copied;
            // its permissions, without set-user/group-id
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = meta.permissions().mode() & 0o777;
                std::fs::set_permissions(&target, std::fs::Permissions::from_mode(mode)).map_err(|e| e.to_string())?;
            }
        } else {
            // not left out quietly: the plug-in would be incomplete
            let rel = path.strip_prefix(from).map(|r| r.display().to_string()).unwrap_or_default();
            return Err(t!("{rel} is a link or a special file: a plug-in can only have plain files", rel = rel));
        }
    }
    Ok(())
}

/// Removes an added plug-in (its data folder too).
pub fn remove(id: &str) -> Result<(), String> {
    let Some(h) = host() else { return Ok(()) };
    let dir = {
        let mut s = h.lk();
        let Some(p) = s.plugins.iter_mut().find(|p| p.m.id == id) else { return Ok(()) };
        if p.builtin {
            return Err(t!("This plug-in comes with CTnext; you can turn it off").into());
        }
        stop(p);
        p.dir.clone()
    };
    if !dir.starts_with(user_dir()) {
        return Err(t!("This plug-in is not in CTnext's plug-in folder").into());
    }
    std::fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(data_dir(id));
    rescan();
    Ok(())
}
