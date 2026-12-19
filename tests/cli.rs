#[test]
fn cli_contracts() {
    let status = std::process::Command::new("python3")
        .args(["-m", "unittest", "discover", "tests", "-v"])
        .env("RAILS", env!("CARGO_BIN_EXE_agent-rails"))
        .status()
        .expect("Python 3 is required for CLI tests");
    assert!(status.success());
}
