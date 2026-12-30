//! The key that encrypts the stored secrets (spec: secrets, "The secret
//! key"): `JUKELIGHT_SECRET_KEY` when it is set, otherwise `secret.key` in
//! the data folder, created on the first start for its owner only.

use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

use jukelight_adapter_sqlite::SecretKey;

use crate::settings::Message;

/// The key file's name in the data folder.
pub const KEY_FILE: &str = "secret.key";

/// A key file that can't be used. Names the file, never the key.
#[derive(Debug, thiserror::Error)]
#[error("cannot use the secret key file {}: {reason}", path.display())]
pub struct KeyError {
    path: PathBuf,
    reason: String,
}

/// The key to use, and a warning when the key file is readable by others.
pub fn load(
    data_dir: &Path,
    from_env: Option<&SecretKey>,
) -> Result<(SecretKey, Option<Message>), KeyError> {
    if let Some(key) = from_env {
        return Ok((key.clone(), None));
    }
    let path = data_dir.join(KEY_FILE);
    let fail = |reason: String| KeyError {
        path: path.clone(),
        reason,
    };
    match create(&path) {
        Ok(key) => return Ok((key, None)),
        Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
        Err(error) => return Err(fail(format!("it can't be created ({error})"))),
    }
    let mut bytes = Vec::with_capacity(33);
    std::fs::File::open(&path)
        .and_then(|file| file.take(33).read_to_end(&mut bytes))
        .map_err(|error| fail(format!("it can't be read ({error})")))?;
    let bytes: [u8; 32] = bytes.as_slice().try_into().map_err(|_| {
        fail("it doesn't hold a key of 32 bytes; restore it, or remove it and connect again".into())
    })?;
    let warning = readable_by_others(&path).then(|| {
        Message::Warn(format!(
            "{} can be read by others; make it readable by its owner only (chmod 600)",
            path.display()
        ))
    });
    Ok((SecretKey::from_bytes(bytes), warning))
}

/// Creates the key file with a new key, never replacing one.
fn create(path: &Path) -> std::io::Result<SecretKey> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    let key = SecretKey::generate().map_err(std::io::Error::other)?;
    let written = file
        .write_all(key.as_bytes())
        .and_then(|()| file.sync_all());
    if let Err(error) = written {
        drop(file);
        let _ = std::fs::remove_file(path);
        return Err(error);
    }
    Ok(key)
}

#[cfg(unix)]
fn readable_by_others(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|meta| meta.permissions().mode() & 0o077 != 0)
}

#[cfg(not(unix))]
fn readable_by_others(_path: &Path) -> bool {
    false
}
