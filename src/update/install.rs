// Copyright (c) 2026 Ouranix Contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::{Result, bundle::Bundle};
use flate2::read::GzDecoder;
use same_file::Handle;
use std::fs;
use std::io::{self, Cursor, Read, Seek, Write};
use std::path::Path;
use tempfile::NamedTempFile;

const MAX_BUNDLE_BYTES: u64 = 128 * 1024 * 1024;
const MAX_EXECUTABLE_BYTES: u64 = 256 * 1024 * 1024;

pub(super) struct Target<'a> {
    path: &'a Path,
    original: Handle,
}

impl<'a> Target<'a> {
    pub(super) fn open(path: &'a Path) -> Result<Self> {
        Ok(Self {
            path,
            original: Handle::from_file(fs::File::open(path)?)?,
        })
    }

    fn lock_if_current(&self) -> Result<()> {
        // Lock the original file object, not a replaceable sidecar. A slower updater must
        // re-check the path under this lock even if the faster updater has already exited.
        self.original.as_file().try_lock().map_err(|e| {
            format!("Cannot lock the executable for update: {e}. Retry from the installed version.")
        })?;
        // A replacement before Target::open can have the right file ID but the wrong version.
        let mut image = self.original.as_file();
        image.rewind()?;
        if self.original != Handle::from_path(self.path)?
            || !super::stamp::matches_running_version(image)?
        {
            return Err(
                "The installed executable changed during this update; run update again".into(),
            );
        }
        Ok(())
    }
}

pub(super) fn install(
    bundle: &Bundle,
    download: impl Read,
    checksum: &str,
    target: Target<'_>,
) -> Result<()> {
    let bytes = ouranix::io_guard::read_bounded(download, MAX_BUNDLE_BYTES, &bundle.filename)?;
    if ouranix::base_atlas::sha256_bytes_hex(&bytes) != checksum {
        return Err(format!("SHA-256 mismatch for {}; update cancelled", bundle.filename).into());
    }

    // Stage on the executable's filesystem. Never unpack a release over a portable data directory.
    let dir = target
        .path
        .parent()
        .ok_or("Executable has no parent directory")?;
    let mut staged = NamedTempFile::new_in(dir)?;
    extract(bundle, &bytes, &mut staged)?;
    drop(bytes);
    bundle
        .image
        .verify(staged.as_file())
        .map_err(|e| format!("Invalid executable in {}: {e}", bundle.filename))?;
    staged
        .as_file()
        .set_permissions(target.original.as_file().metadata()?.permissions())?;
    staged.as_file().sync_all()?;
    target.lock_if_current()?;
    replace(staged, target)
}

fn extract(bundle: &Bundle, bytes: &[u8], out: &mut impl Write) -> Result<()> {
    if bundle.filename.ends_with(".zip") {
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes))?;
        let entry = zip.by_name(&bundle.member)?;
        if !entry.is_file() {
            return Err(format!("{} is not a regular file", bundle.member).into());
        }
        return copy_executable(entry.size(), entry, out);
    }

    let mut tar = tar::Archive::new(GzDecoder::new(bytes).take(512 * 1024 * 1024));
    for entry in tar.entries()? {
        let entry = entry?;
        if entry.path_bytes().as_ref() == bundle.member.as_bytes() {
            if !entry.header().entry_type().is_file() {
                return Err(format!("{} is not a regular file", bundle.member).into());
            }
            return copy_executable(entry.size(), entry, out);
        }
    }
    Err(format!("{} missing from {}", bundle.member, bundle.filename).into())
}

fn copy_executable(size: u64, entry: impl Read, out: &mut impl Write) -> Result<()> {
    if !(1..=MAX_EXECUTABLE_BYTES).contains(&size) {
        return Err(format!("Invalid executable size: {size} bytes").into());
    }
    if io::copy(&mut entry.take(size + 1), out)? != size {
        return Err("Incomplete or oversized executable in release bundle".into());
    }
    Ok(())
}

#[cfg(not(windows))]
fn replace(staged: NamedTempFile, target: Target<'_>) -> Result<()> {
    staged.persist(target.path)?;
    Ok(())
}

#[cfg(windows)]
fn replace(staged: NamedTempFile, target: Target<'_>) -> Result<()> {
    replace_with_backup(target, |exe| {
        staged.persist_noclobber(exe).map(drop).map_err(Into::into)
    })
}

#[cfg(windows)]
pub(super) fn replace_with_backup(
    target: Target<'_>,
    activate: impl FnOnce(&Path) -> io::Result<()>,
) -> Result<()> {
    // A running Windows image can be renamed, but not overwritten. Keep the old image
    // until the verified replacement is in place so a failed rename can be rolled back.
    let exe = target.path;
    let old = tempfile::Builder::new()
        .prefix(".ouranix-previous-")
        .suffix(".exe")
        .tempfile_in(exe.parent().ok_or("Executable has no parent directory")?)?
        .into_temp_path();
    fs::rename(exe, &old)?;
    if let Err(error) = activate(exe) {
        if let Err(mut rollback) = old.persist_noclobber(exe) {
            rollback.path.disable_cleanup(true);
            return Err(format!(
                "Install failed: {error}; restore {} manually: {}",
                rollback.path.display(),
                rollback.error
            )
            .into());
        }
        return Err(error.into());
    }
    // Release the original file handle and exclusive lock before closing the backup; Windows refuses to delete a file we still hold open.
    drop(target);
    let backup = old.to_path_buf();
    if let Err(error) = old.close() {
        eprintln!(
            "Previous executable kept at {} ({error}). You can remove it after all old processes have exited.",
            backup.display()
        );
    }
    Ok(())
}
