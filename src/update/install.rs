// Copyright (c) 2026 Ouranix Contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::{Result, bundle::Bundle};
use flate2::read::GzDecoder;
use std::fs;
use std::io::{self, Cursor, Read, Write};
use std::path::Path;
use tempfile::NamedTempFile;

const MAX_BUNDLE_BYTES: u64 = 128 * 1024 * 1024;
const MAX_EXECUTABLE_BYTES: u64 = 256 * 1024 * 1024;

pub(super) fn install(
    bundle: &Bundle,
    download: impl Read,
    checksum: &str,
    exe: &Path,
) -> Result<()> {
    let bytes = ouranix::io_guard::read_bounded(download, MAX_BUNDLE_BYTES, &bundle.filename)?;
    if ouranix::base_atlas::sha256_bytes_hex(&bytes) != checksum {
        return Err(format!("SHA-256 mismatch for {}; update cancelled", bundle.filename).into());
    }

    // Stage on the executable's filesystem. Never unpack a release over a portable data directory.
    let dir = exe.parent().ok_or("Executable has no parent directory")?;
    let mut staged = NamedTempFile::new_in(dir)?;
    extract(bundle, &bytes, &mut staged)?;
    staged
        .as_file()
        .set_permissions(fs::metadata(exe)?.permissions())?;
    staged.as_file().sync_all()?;
    replace(staged, exe)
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
fn replace(staged: NamedTempFile, exe: &Path) -> Result<()> {
    staged.persist(exe)?;
    Ok(())
}

#[cfg(windows)]
fn replace(staged: NamedTempFile, exe: &Path) -> Result<()> {
    // A running Windows image can be renamed, but not overwritten. Keep the old image
    // until the verified replacement is in place so a failed rename can be rolled back.
    let old = tempfile::Builder::new()
        .prefix(".ouranix-previous-")
        .suffix(".exe")
        .tempfile_in(exe.parent().ok_or("Executable has no parent directory")?)?
        .into_temp_path();
    fs::rename(exe, &old)?;
    if let Err(error) = staged.persist_noclobber(exe) {
        if let Err(mut rollback) = old.persist_noclobber(exe) {
            rollback.path.disable_cleanup(true);
            return Err(format!(
                "Install failed: {error}; restore {} manually: {}",
                rollback.path.display(),
                rollback.error
            )
            .into());
        }
        return Err(error.error.into());
    }
    if fs::remove_file(&old).is_err()
        && let Err(error) = self_replace::self_delete_at(&old)
    {
        eprintln!(
            "Warning: could not clean up previous executable {}: {error}",
            old.display()
        );
    }
    Ok(())
}
