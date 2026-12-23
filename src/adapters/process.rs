use super::*;
pub(super) fn execute(
    root: &Path,
    name: &str,
    args: &[&str],
    timeout: Duration,
) -> Result<(i32, String, String)> {
    let mut out = tempfile::tempfile()?;
    let mut err = tempfile::tempfile()?;
    let mut child = Command::new(name)
        .args(args)
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(out.try_clone()?)
        .stderr(err.try_clone()?)
        .spawn()?;
    let start = Instant::now();
    let code = loop {
        if let Some(status) = child.try_wait()? {
            break status.code().context("adapter crash")?;
        }
        if start.elapsed() > timeout {
            let killed = child.kill();
            child.wait()?;
            killed?;
            anyhow::bail!("timeout")
        }
        thread::sleep(Duration::from_millis(2))
    };
    let read = |f: &mut fs::File| -> Result<String> {
        f.rewind()?;
        let mut s = String::new();
        f.read_to_string(&mut s)?;
        Ok(s)
    };
    Ok((code, read(&mut out)?, read(&mut err)?))
}
