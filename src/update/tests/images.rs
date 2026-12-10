// Copyright (c) 2026 Ouranix Contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

// Header-only fixtures: these are parsed, never executed.
pub(super) fn pe(machine: u16) -> Vec<u8> {
    let mut b = vec![0; 512];
    b[..2].copy_from_slice(b"MZ");
    b[60..64].copy_from_slice(&128u32.to_le_bytes());
    b[128..132].copy_from_slice(b"PE\0\0");
    b[132..134].copy_from_slice(&machine.to_le_bytes());
    b[148..150].copy_from_slice(&240u16.to_le_bytes()); // SizeOfOptionalHeader
    b[150..152].copy_from_slice(&0x22u16.to_le_bytes());
    b[152..154].copy_from_slice(&0x20bu16.to_le_bytes()); // PE32+
    b[168..172].copy_from_slice(&0x1000u32.to_le_bytes()); // entry RVA
    b
}

pub(super) fn elf(machine: u16) -> Vec<u8> {
    let mut b = vec![0; 64];
    b[..7].copy_from_slice(b"\x7fELF\x02\x01\x01"); // ELF64, little-endian
    b[16..18].copy_from_slice(&3u16.to_le_bytes()); // ET_DYN (PIE)
    b[18..20].copy_from_slice(&machine.to_le_bytes());
    b[20..24].copy_from_slice(&1u32.to_le_bytes());
    b[24..32].copy_from_slice(&0x1000u64.to_le_bytes());
    b[52..54].copy_from_slice(&64u16.to_le_bytes());
    b
}

pub(super) fn universal(cpus: [u32; 2]) -> Vec<u8> {
    let mut b = vec![0; 576];
    b[..8].copy_from_slice(b"\xca\xfe\xba\xbe\0\0\0\x02");
    for (i, cpu) in cpus.into_iter().enumerate() {
        let record = 8 + i * 20;
        let offset = (i + 1) * 256;
        b[record..record + 4].copy_from_slice(&cpu.to_be_bytes());
        b[record + 8..record + 12].copy_from_slice(&(offset as u32).to_be_bytes());
        b[record + 12..record + 16].copy_from_slice(&64u32.to_be_bytes());
        b[record + 16..record + 20].copy_from_slice(&8u32.to_be_bytes());
        let slice = &mut b[offset..offset + 64];
        slice[..4].copy_from_slice(&0xfeed_facfu32.to_le_bytes());
        slice[4..8].copy_from_slice(&cpu.to_le_bytes());
        slice[12..16].copy_from_slice(&2u32.to_le_bytes()); // MH_EXECUTE
        slice[16..20].copy_from_slice(&1u32.to_le_bytes());
        slice[20..24].copy_from_slice(&24u32.to_le_bytes());
        slice[32..36].copy_from_slice(&0x8000_0028u32.to_le_bytes()); // LC_MAIN
        slice[36..40].copy_from_slice(&24u32.to_le_bytes());
        slice[40..48].copy_from_slice(&56u64.to_le_bytes());
    }
    b
}
