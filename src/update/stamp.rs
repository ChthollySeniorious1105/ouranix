// Copyright (c) 2026 Ouranix Contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

use std::io::{self, Read};

// The full, NUL-delimited stamp must exist in the running image as well as the disk image.
pub(super) const RUNNING: &[u8] = concat!(
    "\0Ouranix:cli-update:version=",
    env!("CARGO_PKG_VERSION"),
    "\0"
)
.as_bytes();

pub(super) fn matches_running_version(mut image: impl Read) -> io::Result<bool> {
    // Prevent the compiler or linker from folding or splitting RUNNING so the full stamp stays intact in the binary image.
    let stamp = std::hint::black_box(RUNNING);
    let mut window = vec![0; 64 * 1024 + stamp.len() - 1];
    let mut overlap = 0;
    loop {
        let n = image.read(&mut window[overlap..])?;
        if n == 0 {
            return Ok(false);
        }
        let end = overlap + n;
        if window[..end].windows(stamp.len()).any(|s| s == stamp) {
            return Ok(true);
        }
        overlap = end.min(stamp.len() - 1);
        window.copy_within(end - overlap..end, 0);
    }
}
