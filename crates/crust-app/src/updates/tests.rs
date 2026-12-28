use super::*;

#[test]
fn semver_ordering_matches_spec() {
    let pre_num = SemVer::parse("v0.2.0-10").unwrap();
    let pre_alpha = SemVer::parse("0.2.0-alpha.1+build.42").unwrap();
    let pre_main = SemVer::parse("v0.2.0-main.10.gabcdef1").unwrap();
    let release = SemVer::parse("0.2.0").unwrap();
    let newer = SemVer::parse("V0.2.1").unwrap();

    assert!(pre_alpha > pre_num); // alphanumeric identifier > numeric prerelease (SemVer §11.4.3)
    assert!(pre_main > pre_alpha); // "main" > "alpha" lexicographically
    assert!(release > pre_num);
    assert!(release > pre_main);
    assert!(newer > release);
    assert_eq!(SemVer::parse("0.1.0+local"), SemVer::parse("v0.1.0"));
}

#[test]
fn semver_rejects_invalid_inputs_and_malformed_build_metadata() {
    assert!(SemVer::parse("").is_err());
    assert!(SemVer::parse("01.0.0").is_err());
    assert!(SemVer::parse("1.2").is_err());
    assert!(SemVer::parse("1.2.3.4").is_err());
    assert!(SemVer::parse("1.2.3-").is_err());
    assert!(SemVer::parse("1.2.3-01").is_err());
    assert!(SemVer::parse("1.2.3-bad!").is_err());
    assert!(SemVer::parse("v0.2.0+").is_err());
    assert!(SemVer::parse("v0.2.0+ci..42").is_err());
    assert!(SemVer::parse("v0.2.0+bad!").is_err());
    assert!(SemVer::parse("v0.2.0+build.42-rc.1").is_ok());
}

#[test]
fn parse_release_json_detects_continuous_prerelease_updates() {
    let newer_prerelease = serde_json::json!({
        "tag_name": "v0.1.0-main.43.g1234567",
        "html_url": "https://github.com/LesserLasagna/Crust/releases/tag/v0.1.0-main.43.g1234567"
    })
    .to_string();
    assert!(matches!(
        parse_latest_release_json("0.1.0-main.42.gabcdef1", &newer_prerelease).unwrap(),
        UpdateCheckState::UpdateAvailable { latest, .. } if latest == "0.1.0-main.43.g1234567"
    ));

    let stable_release = serde_json::json!({
        "tag_name": "v0.1.0",
        "html_url": "https://github.com/LesserLasagna/Crust/releases/tag/v0.1.0"
    })
    .to_string();
    assert!(matches!(
        parse_latest_release_json("0.1.0-main.42.gabcdef1", &stable_release).unwrap(),
        UpdateCheckState::UpdateAvailable { latest, .. } if latest == "0.1.0"
    ));
}

#[test]
fn parse_release_json_detects_update_and_sanitizes_url() {
    let payload = serde_json::json!({
        "tag_name": "v0.2.0",
        "name": "Crust 0.2.0",
        "html_url": "https://github.com/LesserLasagna/Crust/releases/tag/v0.2.0",
        "body": "Line one\n\nLine two"
    })
    .to_string();

    let result = parse_latest_release_json("0.1.0", &payload).unwrap();
    assert_eq!(
        result,
        UpdateCheckState::UpdateAvailable {
            current: "0.1.0".to_owned(),
            latest: "0.2.0".to_owned(),
            tag_name: "v0.2.0".to_owned(),
            release_name: "Crust 0.2.0".to_owned(),
            release_url: "https://github.com/LesserLasagna/Crust/releases/tag/v0.2.0".to_owned(),
            notes_excerpt: Some("Line one\nLine two".to_owned()),
        }
    );

    let build_meta_payload = serde_json::json!({
        "tag_name": "v0.2.0+build.7",
        "html_url": "https://github.com/LesserLasagna/Crust/releases/tag/v0.2.0%2Bbuild.7"
    })
    .to_string();
    assert!(matches!(
        parse_latest_release_json("0.1.0", &build_meta_payload).unwrap(),
        UpdateCheckState::UpdateAvailable { tag_name, latest, .. }
            if tag_name == "v0.2.0+build.7" && latest == "0.2.0"
    ));

    let evil_url_payload = serde_json::json!({
        "tag_name": "v0.2.0",
        "html_url": "https://evil.example.test/phish"
    })
    .to_string();
    assert!(matches!(
        parse_latest_release_json("0.1.0", &evil_url_payload).unwrap(),
        UpdateCheckState::UpdateAvailable { release_url, .. } if release_url == RELEASES_URL
    ));
}

#[test]
fn parse_release_json_detects_up_to_date_and_truncates_notes() {
    let long_notes = "A".repeat(420);
    let up_to_date_payload = serde_json::json!({
        "tag_name": "v0.1.0",
        "html_url": "https://github.com/LesserLasagna/Crust/releases/tag/v0.1.0",
        "body": long_notes
    })
    .to_string();
    assert_eq!(
        parse_latest_release_json("0.1.0", &up_to_date_payload).unwrap(),
        UpdateCheckState::UpToDate {
            current: "0.1.0".to_owned(),
            latest: "0.1.0".to_owned(),
            release_url: "https://github.com/LesserLasagna/Crust/releases/tag/v0.1.0".to_owned(),
        }
    );

    let truncated = truncate_release_notes(&"é".repeat(400)).unwrap();
    assert!(truncated.ends_with("..."));
    assert_eq!(truncated.chars().count(), MAX_NOTES_CHARS + 3);
    assert!(truncate_release_notes("\n   \n").is_none());
}

#[test]
fn parse_release_json_rejects_malformed_or_missing_tag() {
    assert!(parse_latest_release_json("0.1.0", "{not json").is_err());
    assert!(parse_latest_release_json("0.1.0", "{}").is_err());
}

#[test]
fn app_metadata_and_external_url_validation_match_contract() {
    let meta = AppMetadata::current();
    assert_eq!(meta.version, running_version());
    assert_eq!(meta.license, env!("CARGO_PKG_LICENSE"));
    assert!(!meta.target.is_empty());
    assert_eq!(meta.wiki_url, WIKI_URL);
    assert_eq!(meta.releases_url, RELEASES_URL);
    assert_eq!(meta.repository_url, REPOSITORY_URL);

    let ctx = egui::Context::default();
    assert!(open_external_url(&ctx, WIKI_URL));
    assert!(open_external_url(&ctx, RELEASES_URL));
    assert!(open_external_url(&ctx, REPOSITORY_URL));
    assert!(!open_external_url(
        &ctx,
        "https://github.com/LesserLasagna/Crust.evil"
    ));
    assert!(!open_external_url(&ctx, "https://evil.example.test/"));
    assert!(!open_external_url(
        &ctx,
        "https://github.com/LesserLasagna/Crust/wiki\n"
    ));
    assert!(!open_external_url(
        &ctx,
        " https://github.com/LesserLasagna/Crust/wiki"
    ));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn fetch_latest_release_handles_local_http_responses() {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn serve_once(status_line: &str, body: String) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let status = status_line.to_owned();
        thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut req = [0_u8; 1024];
                let _ = stream.read(&mut req);
                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });
        format!("http://{addr}/releases/latest")
    }

    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(5)))
        .proxy(None)
        .build()
        .new_agent();

    let update_url = serve_once(
        "200 OK",
        r#"{"tag_name":"v0.9.0","name":"v0.9.0","html_url":"https://github.com/LesserLasagna/Crust/releases/tag/v0.9.0"}"#.to_owned(),
    );
    assert!(matches!(
        fetch_latest_release_with_agent(&agent, &update_url, "0.1.0"),
        UpdateCheckState::UpdateAvailable { latest, .. } if latest == "0.9.0"
    ));

    let err_url = serve_once("500 Internal Server Error", "{}".to_owned());
    assert!(matches!(
        fetch_latest_release_with_agent(&agent, &err_url, "0.1.0"),
        UpdateCheckState::Error(_)
    ));
}

#[test]
fn sha256_hex_matches_nist_vectors() {
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn parse_sha256sums_and_verify_archive_rejects_mismatch() {
    let payload = b"crust-binary-payload";
    let digest = sha256_hex(payload);
    let sums = format!("{digest}  crust-linux-x86_64.tar.gz\n");
    assert!(verify_archive_sha256(payload, &sums, "crust-linux-x86_64.tar.gz").is_ok());
    assert!(verify_archive_sha256(b"tampered", &sums, "crust-linux-x86_64.tar.gz").is_err());
    assert!(verify_archive_sha256(payload, &sums, "missing.tar.gz").is_err());
}

#[test]
fn check_install_writable_flags_system_and_sticky_paths() {
    let sys_err = check_install_writable(std::path::Path::new("/usr/bin/crust")).unwrap_err();
    assert!(sys_err.contains("package manager") || sys_err.contains("Releases"));
    #[cfg(unix)]
    {
        let sticky_err =
            check_install_writable(std::path::Path::new("/tmp/crust-bin")).unwrap_err();
        assert!(sticky_err.contains("sticky") || sticky_err.contains("private"));
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn atomic_replace_preserves_existing_bak_and_bak_named_executables() {
    let base = std::env::temp_dir().join(format!("crust-self-update-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();

    let target = base.join("crust");
    let user_bak = base.join("crust.bak");
    let staged = base.join("crust.new");
    std::fs::write(&target, b"old-bin").unwrap();
    std::fs::write(&user_bak, b"user-important-bak").unwrap();
    std::fs::write(&staged, b"new-bin").unwrap();

    atomic_replace_binary(&target, &staged).unwrap();
    assert_eq!(std::fs::read(&target).unwrap(), b"new-bin");
    assert_eq!(std::fs::read(&user_bak).unwrap(), b"user-important-bak");

    // Replacing an executable literally named `crust.bak` works too.
    let staged2 = base.join("crust.new2");
    std::fs::write(&staged2, b"newer-bak-bin").unwrap();
    atomic_replace_binary(&user_bak, &staged2).unwrap();
    assert_eq!(std::fs::read(&user_bak).unwrap(), b"newer-bak-bin");

    // Missing staged binary leaves target intact.
    let err = atomic_replace_binary(&target, &base.join("missing")).unwrap_err();
    assert!(!err.is_empty());
    assert_eq!(std::fs::read(&target).unwrap(), b"new-bin");
    let _ = std::fs::remove_dir_all(&base);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn tar_listing_validation_rejects_symlinks_traversal_and_oversized_archives() {
    assert!(validate_tar_listing("-rwxr-xr-x root/root 1024 2026-01-01 00:00 crust\n").is_ok());
    assert!(
        validate_tar_listing("lrwxrwxrwx root/root 0 2026-01-01 00:00 crust -> /etc/passwd\n")
            .is_err()
    );
    assert!(validate_tar_listing("-rwxr-xr-x root/root 1024 2026-01-01 00:00 ../crust\n").is_err());
    assert!(
        validate_tar_listing("-rwxr-xr-x root/root 200000000 2026-01-01 00:00 crust\n").is_err()
    );
    assert!(relaunch_executable(std::path::Path::new("/nonexistent/crust-bin")).is_err());
}

#[test]
fn parse_same_origin_version_json_detects_newer_web_release() {
    let newer = r#"{"version":"9.9.9","tag":"v9.9.9"}"#;
    assert!(matches!(
        parse_web_version_json_for("0.1.0", newer),
        Ok(UpdateCheckState::UpdateAvailable { latest, .. }) if latest == "9.9.9"
    ));
    let same = r#"{"version":"0.1.0","tag":"v0.1.0"}"#;
    assert!(matches!(
        parse_web_version_json_for("0.1.0", same),
        Ok(UpdateCheckState::UpToDate { .. })
    ));
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn validate_tar_listing_accepts_bsdtar_and_gnu_formats() {
    let gnu = "-rwxr-xr-x root/root 4096 2026-12-28 08:00 crust\n";
    let bsd = "-rwxr-xr-x  0 root   root     4096 Dec 28 08:00 crust\n";
    assert!(validate_tar_listing(gnu).is_ok());
    assert!(validate_tar_listing(bsd).is_ok());

    let bsd_oversized = "-rwxr-xr-x  0 root   root     200000000 Dec 28 08:00 crust\n";
    assert!(validate_tar_listing(bsd_oversized).is_err());
}

#[cfg(unix)]
#[test]
fn atomic_replace_binary_succeeds_for_execute_only_target() {
    use std::os::unix::fs::PermissionsExt;

    let base = std::env::temp_dir().join(format!("crust_exec_only_replace_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let target = base.join("crust");
    let staged = base.join("crust.staged");
    std::fs::write(&target, b"old-bin").unwrap();
    std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o100)).unwrap();
    std::fs::write(&staged, b"new-bin").unwrap();
    std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755)).unwrap();

    atomic_replace_binary(&target, &staged).unwrap();
    assert_eq!(std::fs::read(&target).unwrap(), b"new-bin");
    let _ = std::fs::remove_dir_all(&base);
}
