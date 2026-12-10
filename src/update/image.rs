// Copyright (c) 2026 Ouranix Contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::Result;
use object::read::macho::{FatArch, MachOFatFile32, MachOFatFile64};
use object::{Architecture, BinaryFormat, FileKind, Object, ObjectKind, ReadCache, ReadRef};
use std::fs::File;

#[derive(Clone, Copy, Debug)]
pub(super) enum Image {
    WindowsX64,
    LinuxX64,
    MacUniversal,
}

impl Image {
    pub(super) fn verify(self, staged: &File) -> Result<()> {
        let cache = ReadCache::new(staged);
        let matches = match self {
            Self::WindowsX64 => matches_thin(&cache, BinaryFormat::Pe, Architecture::X86_64)?,
            Self::LinuxX64 => matches_thin(&cache, BinaryFormat::Elf, Architecture::X86_64)?,
            Self::MacUniversal => match FileKind::parse(&cache)? {
                FileKind::MachOFat32 => matches_universal(
                    &cache,
                    staged.metadata()?.len(),
                    MachOFatFile32::parse(&cache)?.arches(),
                )?,
                FileKind::MachOFat64 => matches_universal(
                    &cache,
                    staged.metadata()?.len(),
                    MachOFatFile64::parse(&cache)?.arches(),
                )?,
                _ => false,
            },
        };
        if !matches {
            return Err(
                format!("Release does not contain a compatible {self:?} executable").into(),
            );
        }
        Ok(())
    }
}

fn matches_thin<'a>(
    data: impl ReadRef<'a>,
    format: BinaryFormat,
    arch: Architecture,
) -> Result<bool> {
    let image = object::File::parse(data)?;
    // A position-independent Linux executable has ELF type ET_DYN and a nonzero entry point.
    Ok(image.format() == format
        && image.architecture() == arch
        && image.is_64()
        && image.is_little_endian()
        && (image.kind() == ObjectKind::Executable
            || (format == BinaryFormat::Elf && image.kind() == ObjectKind::Dynamic))
        && image.entry() > image.relative_address_base())
}

fn matches_universal(cache: &ReadCache<&File>, len: u64, slices: &[impl FatArch]) -> Result<bool> {
    let mut intel = false;
    let mut arm = false;
    for slice in slices {
        let arch = slice.architecture();
        let found = match arch {
            Architecture::X86_64 => &mut intel,
            Architecture::Aarch64 => &mut arm,
            _ => continue,
        };
        let (offset, size) = slice.file_range();
        if *found
            || offset.checked_add(size).is_none_or(|end| end > len)
            || !matches_thin(cache.range(offset, size), BinaryFormat::MachO, arch)?
        {
            return Ok(false);
        }
        *found = true;
    }
    Ok(intel && arm)
}
