use std::{fs, process::Command};

#[test]
fn mit_license_is_present() {
    let license = fs::read_to_string("LICENSE").expect("LICENSE must be present");
    assert!(license.contains("MIT License"));
    assert!(license.contains("Permission is hereby granted"));
}

#[test]
fn tracked_files_are_public_safe() {
    let status = Command::new("python3")
        .arg("scripts/check_privacy.py")
        .status()
        .expect("Python 3 is required for the privacy check");
    assert!(status.success(), "Repository privacy check failed");
}
