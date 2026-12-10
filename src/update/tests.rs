// Copyright (c) 2026 Ouranix Contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

mod images;

use super::*;
use bundle::Bundle;
use flate2::{Compression, write::GzEncoder};
use std::{fs, io::Cursor};
use zip::write::SimpleFileOptions;

#[test]
fn accepts_only_version_tags_from_upstream_releases() {
    let tag = format!("{RELEASES}/tag/v1.10.0");
    for location in [format!("{GITHUB}{tag}"), tag] {
        assert_eq!(release_version(&location).unwrap(), Version::new(1, 10, 0));
    }
    for location in [
        format!("https://example.org{RELEASES}/tag/v1.10.0"),
        format!("{GITHUB}/other/ouranix/releases/tag/v1.10.0"),
        format!("{RELEASES}/tag/v1.10.0/other"),
        format!("{RELEASES}/tag/nightly"),
    ] {
        assert!(release_version(&location).is_err(), "{location}");
    }
}

#[test]
fn only_a_newer_version_and_an_explicit_yes_start_an_update() {
    let current = Version::new(1, 9, 0);
    for latest in ["1.9.0", "1.9.0+build.2", "1.9.0-rc.1", "1.8.99"] {
        let mut input = Cursor::new(b"Y\n");
        let mut output = Vec::new();
        assert!(
            !confirm_update(&current, &latest.parse().unwrap(), &mut input, &mut output).unwrap()
        );
        assert_eq!(input.position(), 0);
        assert!(!String::from_utf8(output).unwrap().contains("[y/N]"));
    }
    let long = format!("Y{}X\n", " ".repeat(64));
    for (answer, expected) in [
        ("Y\n", true),
        (" y \r\n", true),
        ("yes\n", false),
        ("Y", false),
        ("N\n", false),
        ("\n", false),
        ("", false),
        (long.as_str(), false),
    ] {
        let mut output = Vec::new();
        let confirmed = confirm_update(
            &current,
            &Version::new(1, 10, 0),
            answer.as_bytes(),
            &mut output,
        )
        .unwrap();
        assert_eq!(confirmed, expected, "{answer:?}");
        assert!(String::from_utf8(output).unwrap().contains("[y/N]"));
    }
}

fn zip_bytes(member: &str, contents: &[u8], symlink: bool) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default();
    zip.start_file("ouranix_config.json", options).unwrap();
    zip.write_all(b"bundled defaults").unwrap();
    if symlink {
        zip.add_symlink(member, "ouranix_config.json", options)
            .unwrap();
    } else {
        zip.start_file(member, options).unwrap();
        zip.write_all(contents).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn tar_bytes(member: &str, contents: &[u8]) -> Vec<u8> {
    let mut tar = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
    let mut header = tar::Header::new_gnu();
    header.set_size(contents.len() as u64);
    header.set_mode(0o755);
    tar.append_data(&mut header, member, contents).unwrap();
    tar.into_inner().unwrap().finish().unwrap()
}

#[test]
fn installs_only_the_expected_executable_from_each_portable_format() {
    for (os, member, payload) in [
        (
            "windows",
            "Ouranix-v2.0.0-win64/ouranix.exe",
            images::pe(0x8664),
        ),
        ("linux", "Ouranix-v2.0.0-linux-x64/ouranix", images::elf(62)),
        (
            "macos",
            "Ouranix-v2.0.0-macos-universal/ouranix",
            images::universal([0x0100_0007, 0x0100_000c]),
        ),
    ] {
        let bundle = Bundle::for_target(&Version::new(2, 0, 0), os, "x86_64").unwrap();
        let bytes = if os == "linux" {
            tar_bytes(member, &payload)
        } else {
            zip_bytes(member, &payload, false)
        };
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("renamed ouranix");
        let config = dir.path().join("ouranix_config.json");
        fs::write(&exe, stamp::RUNNING).unwrap();
        fs::write(&config, b"user config").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&exe, fs::Permissions::from_mode(0o751)).unwrap();
        }
        let checksum = ouranix::base_atlas::sha256_bytes_hex(&bytes);
        install::install(
            &bundle,
            &bytes[..],
            &checksum,
            install::Target::open(&exe).unwrap(),
        )
        .unwrap();
        assert_eq!(fs::read(&exe).unwrap(), payload);
        assert_eq!(fs::read(config).unwrap(), b"user config");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(exe).unwrap().permissions().mode() & 0o777,
                0o751
            );
        }
    }
}

#[test]
fn rejected_downloads_leave_the_installed_executable_and_directory_untouched() {
    let bundle = Bundle::for_target(&Version::new(2, 0, 0), "windows", "x86_64").unwrap();
    let good = zip_bytes(&bundle.member, &images::pe(0x8664), false);
    let dir = tempfile::tempdir().unwrap();
    let exe = dir.path().join("ouranix.exe");
    fs::write(&exe, b"installed").unwrap();
    assert!(
        install::install(
            &bundle,
            &good[..],
            &"0".repeat(64),
            install::Target::open(&exe).unwrap()
        )
        .is_err()
    );
    for bytes in [
        good[..good.len() / 2].to_vec(),
        zip_bytes("wrong/ouranix.exe", b"new", false),
        zip_bytes(&bundle.member, b"", true),
        zip_bytes(&bundle.member, b"", false),
        zip_bytes(&bundle.member, b"not a binary", false),
        zip_bytes(&bundle.member, &images::pe(0xaa64), false),
        zip_bytes(&bundle.member, &images::elf(62), false),
    ] {
        let checksum = ouranix::base_atlas::sha256_bytes_hex(&bytes);
        assert!(
            install::install(
                &bundle,
                &bytes[..],
                &checksum,
                install::Target::open(&exe).unwrap()
            )
            .is_err()
        );
    }
    assert_eq!(fs::read(exe).unwrap(), b"installed");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn a_slower_update_cannot_overwrite_a_newer_installation() {
    let dir = tempfile::tempdir().unwrap();
    let exe = dir.path().join("ouranix");
    fs::write(&exe, stamp::RUNNING).unwrap();
    let slow = install::Target::open(&exe).unwrap();
    let fast = install::Target::open(&exe).unwrap();
    let update = |version, target| {
        let bundle = Bundle::for_target(&Version::new(version, 0, 0), "windows", "x86_64").unwrap();
        let mut data = images::pe(0x8664);
        data.push(version as u8);
        let bytes = zip_bytes(&bundle.member, &data, false);
        install::install(
            &bundle,
            &bytes[..],
            &ouranix::base_atlas::sha256_bytes_hex(&bytes),
            target,
        )
    };
    update(3, fast).unwrap();
    assert!(update(2, slow).unwrap_err().to_string().contains("changed"));
    // An old process can first open this path only after the new image is already installed.
    let late = install::Target::open(&exe).unwrap();
    assert!(update(2, late).unwrap_err().to_string().contains("changed"));
    let mut expected = images::pe(0x8664);
    expected.push(3);
    assert_eq!(fs::read(exe).unwrap(), expected);
}

#[test]
fn the_running_binary_contains_its_own_update_stamp() {
    let exe = fs::File::open(std::env::current_exe().unwrap()).unwrap();
    assert!(stamp::matches_running_version(exe).unwrap());
    let mut split = vec![0; 64 * 1024 - 1];
    split.extend_from_slice(stamp::RUNNING);
    assert!(stamp::matches_running_version(&split[..]).unwrap());
}

#[test]
fn another_writers_lock_leaves_the_executable_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let exe = dir.path().join("ouranix");
    fs::write(&exe, b"installed").unwrap();
    let target = install::Target::open(&exe).unwrap();
    let writer = fs::File::open(&exe).unwrap();
    writer.try_lock().unwrap();
    let bundle = Bundle::for_target(&Version::new(2, 0, 0), "windows", "x86_64").unwrap();
    let bytes = zip_bytes(&bundle.member, &images::pe(0x8664), false);
    let checksum = ouranix::base_atlas::sha256_bytes_hex(&bytes);
    assert!(
        install::install(&bundle, &bytes[..], &checksum, target)
            .unwrap_err()
            .to_string()
            .contains("Cannot lock")
    );
    drop(writer);
    assert_eq!(fs::read(exe).unwrap(), b"installed");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[cfg(windows)]
#[test]
fn failed_windows_activation_restores_the_old_exe_or_keeps_its_backup() {
    for occupied in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("ouranix.exe");
        fs::write(&exe, b"old executable").unwrap();
        let target = install::Target::open(&exe).unwrap();
        let error = install::replace_with_backup(target, |path| {
            assert!(!path.exists());
            if occupied {
                fs::write(path, b"other installation")?;
            }
            Err(io::Error::other("activation failed"))
        })
        .unwrap_err();
        if occupied {
            assert_eq!(fs::read(&exe).unwrap(), b"other installation");
            let backup = fs::read_dir(dir.path())
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .find(|path| path != &exe)
                .unwrap();
            assert_eq!(fs::read(&backup).unwrap(), b"old executable");
            assert!(error.to_string().contains(&backup.display().to_string()));
        } else {
            assert_eq!(fs::read(&exe).unwrap(), b"old executable");
            assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
            assert_eq!(error.to_string(), "activation failed");
        }
    }
}

#[test]
fn other_architectures_and_incomplete_universal_images_are_rejected() {
    let x64 = 0x0100_0007;
    let arm64 = 0x0100_000c;
    let mut wrong_slice = images::universal([x64, arm64]);
    wrong_slice[516..520].copy_from_slice(&x64.to_le_bytes());
    for (format, data) in [
        (image::Image::LinuxX64, images::elf(183)),
        (image::Image::MacUniversal, images::universal([x64, x64])),
        (image::Image::MacUniversal, wrong_slice),
    ] {
        let mut file = tempfile::tempfile().unwrap();
        file.write_all(&data).unwrap();
        assert!(format.verify(&file).is_err());
    }
}
