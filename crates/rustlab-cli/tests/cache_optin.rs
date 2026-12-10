//! Persistent cache: rc / `--cache` set the starting preference;
//! explicit `cache enable` / `cache disable` override it. Only
//! `--no-cache` blocks `cache enable`.

use std::path::Path;
use std::process::{Command, Output};

fn rustlab() -> Command {
    Command::new(env!("CARGO_BIN_EXE_rustlab"))
}

fn isolate(cmd: &mut Command, home: &Path) {
    cmd.env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join("xdg-empty"))
        .env_remove("RUSTLAB_NO_HISTORY");
}

fn script_body() -> &'static str {
    "cache enable\n\
     function y = id(x)\n  y = x\nend\n\
     a = id(3)\n\
     b = id(3)\n\
     cache status\n"
}

fn run_script(home: &Path, script: &Path, extra: &[&str]) -> Output {
    let mut cmd = rustlab();
    isolate(&mut cmd, home);
    cmd.arg("run").arg(script).arg("--plot").arg("none");
    for a in extra {
        cmd.arg(a);
    }
    cmd.output().expect("rustlab run")
}

fn assert_ok(out: &Output) {
    assert!(
        out.status.success(),
        "rustlab run failed: {}\nstdout:\n{}\nstderr:\n{}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
}

#[test]
fn explicit_enable_creates_store_with_rc_false() {
    let home = tempfile::tempdir().unwrap();
    std::fs::write(home.path().join(".rustlabrc"), "[cache]\nenabled = false\n").unwrap();
    let work = tempfile::tempdir().unwrap();
    let script = work.path().join("enable.rlab");
    std::fs::write(&script, script_body()).unwrap();

    let out = run_script(home.path(), &script, &[]);
    assert_ok(&out);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("cache: active"),
        "explicit enable should open under rc false:\n{stdout}"
    );
    assert!(
        work.path().join(".rustlab/cache.db").is_file(),
        "explicit enable must create .rustlab/cache.db"
    );
}

#[test]
fn cache_flag_creates_and_uses_the_store() {
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let script = work.path().join("cached.rlab");
    std::fs::write(&script, script_body()).unwrap();

    let first = run_script(home.path(), &script, &["--cache"]);
    assert_ok(&first);
    let stdout = String::from_utf8_lossy(&first.stdout);
    assert!(
        stdout.contains("cache: active"),
        "first run stdout:\n{stdout}"
    );
    assert!(
        work.path().join(".rustlab/cache.db").is_file(),
        "--cache + enable should create .rustlab/cache.db"
    );

    let second = run_script(home.path(), &script, &["--cache"]);
    assert_ok(&second);
    let stdout = String::from_utf8_lossy(&second.stdout);
    assert!(
        stdout.contains("hits"),
        "second run should hit the store, stdout:\n{stdout}"
    );
}

#[test]
fn no_cache_blocks_explicit_enable_even_with_rc_true() {
    let home = tempfile::tempdir().unwrap();
    std::fs::write(home.path().join(".rustlabrc"), "[cache]\nenabled = true\n").unwrap();
    let work = tempfile::tempdir().unwrap();
    let script = work.path().join("override.rlab");
    std::fs::write(&script, script_body()).unwrap();

    let denied = run_script(home.path(), &script, &["--no-cache"]);
    assert_ok(&denied);
    let stdout = String::from_utf8_lossy(&denied.stdout);
    assert!(
        stdout.contains("cache: disabled"),
        "--no-cache stdout:\n{stdout}"
    );
    assert!(
        !work.path().join(".rustlab").exists(),
        "--no-cache must not create .rustlab/ even when the rc key is true"
    );
}

#[test]
fn disable_overrides_rc_enabled_true() {
    let home = tempfile::tempdir().unwrap();
    std::fs::write(home.path().join(".rustlabrc"), "[cache]\nenabled = true\n").unwrap();
    let work = tempfile::tempdir().unwrap();
    let script = work.path().join("disable.rlab");
    std::fs::write(
        &script,
        "cache enable\n\
         function y = id(x)\n  y = x\nend\n\
         a = id(1)\n\
         cache disable\n\
         cache status\n",
    )
    .unwrap();

    let out = run_script(home.path(), &script, &[]);
    assert_ok(&out);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("cache: active"),
        "enable should open first:\n{stdout}"
    );
    assert!(
        stdout.contains("cache: off"),
        "disable should leave status off even with rc true:\n{stdout}"
    );
    assert!(
        work.path().join(".rustlab/cache.db").is_file(),
        "disable preserves the DB file"
    );
}

/// Drive `rustlab repl` under a PTY so stdin counts as interactive.
fn run_repl_pty(home: &Path, work: &Path, extra: &[&str], lines: &[&str]) -> String {
    let bin = env!("CARGO_BIN_EXE_rustlab");
    let mut input = String::new();
    for line in lines {
        input.push_str(line);
        input.push('\n');
    }
    input.push_str("exit\n");

    let cfg = serde_json::json!({
        "bin": bin,
        "home": home.display().to_string(),
        "work": work.display().to_string(),
        "extra": extra,
        "input": input,
    });
    let cfg_path = work.join("_repl_pty_cfg.json");
    std::fs::write(&cfg_path, cfg.to_string()).expect("write pty cfg");

    let py = r#"
import json, os, pty, select, sys, time
cfg = json.load(open(sys.argv[1]))
bin, home, work = cfg["bin"], cfg["home"], cfg["work"]
extra, payload = cfg["extra"], cfg["input"].encode()
os.chdir(work)
env = os.environ.copy()
env["HOME"] = home
env["XDG_CONFIG_HOME"] = os.path.join(home, "xdg-empty")
env.pop("RUSTLAB_NO_HISTORY", None)
env["TERM"] = "xterm"
pid, fd = pty.fork()
if pid == 0:
    os.execve(bin, [bin, "repl"] + list(extra), env)
os.write(fd, payload)
out = b""
start = time.time()
while time.time() - start < 20.0:
    r, _, _ = select.select([fd], [], [], 0.2)
    if r:
        try:
            chunk = os.read(fd, 4096)
        except OSError:
            break
        if not chunk:
            break
        out += chunk
        if b"bye" in out:
            r2, _, _ = select.select([fd], [], [], 0.3)
            if r2:
                try:
                    out += os.read(fd, 4096)
                except OSError:
                    pass
            break
    else:
        wpid, _ = os.waitpid(pid, os.WNOHANG)
        if wpid != 0:
            break
try:
    os.close(fd)
except OSError:
    pass
try:
    os.waitpid(pid, 0)
except ChildProcessError:
    pass
sys.stdout.buffer.write(out)
"#;
    let out = Command::new("python3")
        .arg("-c")
        .arg(py)
        .arg(&cfg_path)
        .output()
        .expect("python3 pty driver");
    assert!(
        out.status.success(),
        "pty driver failed: {}\nstdout:\n{}\nstderr:\n{}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn interactive_repl_cache_enable_with_rc_false() {
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    std::fs::write(home.path().join(".rustlabrc"), "[cache]\nenabled = false\n").unwrap();

    let out = run_repl_pty(
        home.path(),
        work.path(),
        &[],
        &["cache enable", "cache status"],
    );
    assert!(
        out.contains("cache: active"),
        "typed cache enable should open under rc false:\n{out}"
    );
    assert!(
        work.path().join(".rustlab/cache.db").is_file(),
        "interactive REPL enable must create .rustlab/cache.db"
    );
}

#[test]
fn interactive_repl_no_cache_still_blocks() {
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    std::fs::write(home.path().join(".rustlabrc"), "[cache]\nenabled = true\n").unwrap();

    let out = run_repl_pty(
        home.path(),
        work.path(),
        &["--no-cache"],
        &["cache enable", "cache status"],
    );
    assert!(
        out.contains("cache: disabled"),
        "--no-cache must block typed enable:\n{out}"
    );
    assert!(
        !work.path().join(".rustlab").exists(),
        "--no-cache must not create .rustlab/"
    );
}

#[test]
fn piped_repl_stdin_enable_with_rc_false() {
    let home = tempfile::tempdir().unwrap();
    std::fs::write(home.path().join(".rustlabrc"), "[cache]\nenabled = false\n").unwrap();
    let work = tempfile::tempdir().unwrap();
    let mut cmd = rustlab();
    isolate(&mut cmd, home.path());
    cmd.current_dir(work.path())
        .arg("repl")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let mut child = cmd.spawn().expect("spawn repl");
    {
        use std::io::Write;
        let mut stdin = child.stdin.take().expect("stdin");
        writeln!(stdin, "cache enable").unwrap();
        writeln!(stdin, "cache status").unwrap();
        writeln!(stdin, "exit").unwrap();
    }
    let out = child.wait_with_output().expect("repl exit");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let combined = format!("{stdout}{stderr}");
    assert!(
        combined.contains("cache: active"),
        "piped REPL explicit enable should open under rc false:\n{combined}"
    );
    assert!(
        work.path().join(".rustlab/cache.db").is_file(),
        "piped REPL enable must create .rustlab/cache.db"
    );
}

#[test]
fn piped_repl_no_cache_blocks() {
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let mut cmd = rustlab();
    isolate(&mut cmd, home.path());
    cmd.current_dir(work.path())
        .arg("repl")
        .arg("--no-cache")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let mut child = cmd.spawn().expect("spawn repl");
    {
        use std::io::Write;
        let mut stdin = child.stdin.take().expect("stdin");
        writeln!(stdin, "cache enable").unwrap();
        writeln!(stdin, "exit").unwrap();
    }
    let out = child.wait_with_output().expect("repl exit");
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        combined.contains("cache: disabled"),
        "piped --no-cache must block enable:\n{combined}"
    );
    assert!(!work.path().join(".rustlab").exists());
}

#[test]
fn run_script_from_repl_enable_with_rc_false() {
    let home = tempfile::tempdir().unwrap();
    std::fs::write(home.path().join(".rustlabrc"), "[cache]\nenabled = false\n").unwrap();
    let work = tempfile::tempdir().unwrap();
    let script = work.path().join("from_repl.rlab");
    std::fs::write(&script, script_body()).unwrap();

    let out = run_repl_pty(
        home.path(),
        work.path(),
        &[],
        &[&format!("run {}", script.file_name().unwrap().to_string_lossy())],
    );
    assert!(
        out.contains("cache: active"),
        "run-from-REPL with explicit enable should open under rc false:\n{out}"
    );
    assert!(
        work.path().join(".rustlab/cache.db").is_file(),
        "run-from-REPL enable must create .rustlab/cache.db"
    );
}

#[test]
fn run_script_from_repl_no_cache_blocks() {
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let script = work.path().join("blocked.rlab");
    std::fs::write(&script, script_body()).unwrap();

    let out = run_repl_pty(
        home.path(),
        work.path(),
        &["--no-cache"],
        &[&format!("run {}", script.file_name().unwrap().to_string_lossy())],
    );
    assert!(
        out.contains("cache: disabled"),
        "run-from-REPL --no-cache must block enable:\n{out}"
    );
    assert!(!work.path().join(".rustlab").exists());
}
