use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

pub fn application_support() -> io::Result<PathBuf> {
    let home = std::env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .ok_or_else(|| io::Error::other("home directory unavailable"))?;
    Ok(PathBuf::from(home).join("Library/Application Support/AICC-Dashboard"))
}

// Resolve existing symlinks even if the final directory has yet to be created.
// A dangling symlink or inaccessible parent is an error, not a writable path.
fn resolve(path: &Path) -> io::Result<PathBuf> {
    match path.canonicalize() {
        Ok(path) => Ok(path),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            match path.symlink_metadata() {
                Err(missing) if missing.kind() == io::ErrorKind::NotFound => {}
                _ => return Err(error),
            }
            let parent = path.parent().ok_or(error)?;
            Ok(resolve(parent)?.join(path.file_name().ok_or(io::ErrorKind::InvalidInput)?))
        }
        Err(error) => Err(error),
    }
}

pub(crate) fn inside_app(path: &Path) -> bool {
    path.ancestors().any(|part| {
        part.extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("app"))
    })
}

pub fn data_root(
    configured: Option<&Path>,
    executable: &Path,
    support: &Path,
) -> io::Result<PathBuf> {
    let fallback = support.join("data");
    let candidate = if let Some(path) = configured {
        std::env::current_dir()?.join(path)
    } else if inside_app(executable) {
        fallback.clone()
    } else {
        executable
            .ancestors()
            .find_map(|path| {
                let checkout = path.parent()?;
                (path.file_name().is_some_and(|name| name == "bridge")
                    && path.join("Cargo.toml").is_file())
                .then(|| checkout.join("data"))
            })
            .unwrap_or_else(|| fallback.clone())
    };
    // Check both the requested path and its resolved target.
    let resolved = if inside_app(&candidate) {
        candidate.clone()
    } else {
        resolve(&candidate)?
    };
    if inside_app(&candidate) || inside_app(&resolved) {
        let redirected = resolve(&fallback)?;
        if inside_app(&fallback) || inside_app(&redirected) {
            return Err(io::Error::other("bridge data path is inside an app bundle"));
        }
        eprintln!("[bridge] using Application Support for data");
        return Ok(redirected);
    }
    Ok(resolved)
}

pub fn read_file(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    let file = open_regular(path)?;
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(io::Error::other("file exceeds size limit"));
    }
    Ok(bytes)
}

pub fn open_regular(path: &Path) -> io::Result<File> {
    // Nonblocking prevents a FIFO from stalling startup before the type check.
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("expected a regular file"));
    }
    Ok(file)
}

pub fn atomic_write(path: &Path, data: &[u8]) -> io::Result<()> {
    let directory = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let mut temporary = tempfile::NamedTempFile::new_in(directory)?;
    temporary.write_all(data)?;
    temporary.as_file().sync_all()?;
    temporary.persist(path)?;
    Ok(())
}

pub fn host_id(root: &Path) -> io::Result<String> {
    fs::create_dir_all(root)?;
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(root.join("host_id.lock"))?;
    if !lock.metadata()?.is_file() {
        return Err(io::Error::other("expected a regular lock file"));
    }
    lock.lock()?;

    let path = root.join("host_id");
    if let Ok(bytes) = read_file(&path, 1024) {
        if let Ok(text) = std::str::from_utf8(&bytes) {
            let id = text.trim();
            if !id.is_empty() {
                return Ok(id.to_owned());
            }
        }
    }
    let id = uuid::Uuid::new_v4().simple().to_string();
    atomic_write(&path, id.as_bytes())?;
    Ok(id)
}

#[cfg(test)]
mod tests;
