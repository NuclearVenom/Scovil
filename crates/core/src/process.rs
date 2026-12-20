use crate::*;
use process_wrap::std::*;
use std::{
    io::{Read, Write},
    process::Stdio,
    thread,
};

pub fn check_command(path: &str, arguments: &[&str], limit: &Limit) -> Result<()> {
    limit.check()?;
    let mut cmd = CommandWrap::with_new(path, |c| {
        c.args(arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
    });
    #[cfg(windows)]
    cmd.wrap(JobObject);
    #[cfg(unix)]
    cmd.wrap(ProcessGroup::leader());
    let mut child = cmd.spawn()?;
    loop {
        if let Some(status) = child.try_wait()? {
            ensure!(status.success(), "process exited {status}");
            return Ok(());
        }
        if let Err(error) = limit.check() {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn process_timeout() {
    let started = Instant::now();
    #[cfg(windows)]
    let result = check_command(
        "powershell.exe",
        &[
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Start-Sleep -Seconds 15",
        ],
        &Limit::new(200),
    );
    #[cfg(unix)]
    let result = check_command("sleep", &["15"], &Limit::new(200));
    assert_eq!(result.unwrap_err().to_string(), "deadline exceeded");
    assert!(started.elapsed() < Duration::from_secs(8));
}

pub fn run_worker(path: &Path, op: &str, input: &Value, limit: &Limit) -> Result<Value> {
    limit.check()?;
    let mut cmd = CommandWrap::with_new(path, |c| {
        c.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
    });
    #[cfg(windows)]
    cmd.wrap(JobObject);
    #[cfg(unix)]
    cmd.wrap(ProcessGroup::leader());
    let mut child = cmd.spawn()?;
    let mut stdin = child.stdin().take().context("worker stdin")?;
    let mut stdout = child.stdout().take().context("worker stdout")?;
    let mut stderr = child.stderr().take().context("worker stderr")?;
    let request = json!({"protocol":1,"operation":op,"input":input}).to_string();
    let writer = thread::spawn(move || stdin.write_all(request.as_bytes()));
    let read = thread::spawn(move || {
        let mut buf = Vec::new();
        stdout
            .by_ref()
            .take(16 * 1024 * 1024 + 1)
            .read_to_end(&mut buf)
            .map(|_| buf)
    });
    let diag = thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stderr.by_ref().take(8192).read_to_end(&mut buf);
        let _ = std::io::copy(&mut stderr, &mut std::io::sink());
        String::from_utf8_lossy(&buf).into_owned()
    });
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if let Err(e) = limit.check() {
            let _ = child.kill();
            let _ = child.wait();
            return Err(e);
        }
        thread::sleep(Duration::from_millis(5));
    };
    let errors = diag.join().unwrap_or_default();
    ensure!(status.success(), "worker exited {status}: {errors}");
    writer.join().map_err(|_| anyhow!("worker write"))??;
    let buf = read.join().map_err(|_| anyhow!("worker read"))??;
    ensure!(
        buf.len() <= 16 * 1024 * 1024,
        "worker result exceeds 16 MiB"
    );
    let reply: Value = serde_json::from_slice(&buf)?;
    ensure!(reply["protocol"] == 1, "worker protocol mismatch");
    if let Some(err) = reply.get("error") {
        bail!("{err}")
    }
    Ok(reply.get("result").context("missing result")?.clone())
}
