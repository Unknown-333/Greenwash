//! The test command of the Stop hook: `greenwash init --verify "<command>"`.
//!
//! This is the only place greenwash runs code, and only when asked. SECURITY: the command comes
//! only from the hook's own command line (`greenwash hook stop --verify <command>`), which the
//! user writes into the agent's settings with `init --verify`. A [`Spec`] is built in `main` from
//! the parsed arguments and nowhere else: no file in the repository (`.greenwash.toml`,
//! `package.json`, ...) and no field of the hook input can name a command or change it.
//! A file in the checkout can still change what a name in it runs: [`stand_ins`] and
//! [`scripts`] list those, and the hook does not run ones the session added or removed.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};

use crate::git::Repo;

/// Seconds the command may run when `--verify-timeout` is not given.
pub const DEFAULT_TIMEOUT_SECS: u64 = 300;
pub const MAX_TIMEOUT_SECS: u64 = 86_400;
/// Output kept from the end of the run.
const KEEP_BYTES: usize = 64 * 1024;
const TAIL_LINES: usize = 40;
const TAIL_LINE_CHARS: usize = 300;
const TAIL_CHARS: usize = 6_000;
/// Files bigger than this are told apart by size and time, not content.
const HASH_LIMIT: u64 = 16 << 20;

/// The command to run and how long it may take.
#[derive(Debug, Clone)]
pub struct Spec {
    pub command: String,
    pub timeout_secs: u64,
}

impl Spec {
    pub fn new(command: &str, timeout_secs: u64) -> Result<Spec> {
        let command = command.trim();
        if command.is_empty() {
            bail!("--verify needs a test command, for example --verify \"npm test\"");
        }
        if command.contains(['\n', '\r']) {
            bail!("--verify takes a one-line command");
        }
        if !(1..=MAX_TIMEOUT_SECS).contains(&timeout_secs) {
            bail!("--verify-timeout must be between 1 and {MAX_TIMEOUT_SECS} seconds");
        }
        Ok(Spec { command: command.to_string(), timeout_secs })
    }

    /// Identity of one run: this command and time limit on one working-tree state.
    pub fn key(&self, state: &str) -> String {
        let mut h = Fnv::new();
        for part in [self.command.as_bytes(), self.timeout_secs.to_string().as_bytes(), state.as_bytes()] {
            h.field(part);
        }
        format!("{:016x}", h.0)
    }
}

/// How one run ended.
pub struct Run {
    pub code: Option<i32>,
    pub timed_out: bool,
    pub elapsed: Duration,
    /// The last bytes of stdout and stderr together, in the order they were written.
    pub output: Vec<u8>,
}

impl Run {
    pub fn passed(&self) -> bool {
        !self.timed_out && self.code == Some(0)
    }

    /// "exited with code 1 after 8.2 s" and the like.
    pub fn summary(&self, spec: &Spec) -> String {
        let secs = format!("{:.1} s", self.elapsed.as_secs_f64());
        if self.timed_out {
            return format!("did not finish within {} s and was stopped, with every process it started", spec.timeout_secs);
        }
        let hint = if self.code == Some(127) || (cfg!(windows) && self.code == Some(9009)) {
            " (the shell did not find the command)"
        } else {
            ""
        };
        match self.code {
            Some(c) => format!("exited with code {c}{hint} after {secs}"),
            None => format!("was ended by a signal after {secs}"),
        }
    }

    /// The last lines of the output, plain text, each indented by two spaces.
    pub fn tail(&self) -> String {
        tail(&self.output)
    }
}

/// Test tools a file in the checkout could stand in for, besides the programs a command names.
const TOOLS: &[&str] = &[
    "npm", "npx", "yarn", "pnpm", "node", "bun", "deno", "jest", "vitest", "mocha", "tsc", "playwright", "pytest", "python", "python3",
    "py", "tox", "nox", "uv", "poetry", "pipenv", "cargo", "rustc", "go", "mvn", "gradle", "dotnet", "make", "bash", "sh", "cmd",
    "powershell", "pwsh",
];
/// Modules test commands run with `python -m`, which a file in the checkout would replace.
const MODULES: &[&str] = &["pytest", "unittest"];
/// What Windows runs for a bare name.
const PROGRAM_EXTS: [&str; 4] = ["com", "exe", "bat", "cmd"];

/// The words of a command line without their quotes, of every simple command in it.
pub(crate) fn words(command: &str) -> Vec<String> {
    simple_commands(command, true).concat()
}

/// The simple commands of `command`, split at `&&`, `||`, `|`, `&` and `;` outside quotes,
/// each as its words without their quotes. `single`: `'` quotes too (cmd takes it as text).
fn simple_commands(command: &str, single: bool) -> Vec<Vec<String>> {
    let mut all = Vec::new();
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quote = None;
    let mut last = ' ';
    for c in command.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => word.push(c),
            None if c == '"' || (c == '\'' && single) => quote = Some(c),
            // `2>&1` does not start a new command.
            None if c == '&' && (last == '>' || last == '<') => word.push(c),
            None if c.is_whitespace() || matches!(c, '&' | '|' | ';' | '<' | '>') => {
                if !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
                if matches!(c, '&' | '|' | ';') && !words.is_empty() {
                    all.push(std::mem::take(&mut words));
                }
            }
            None => word.push(c),
        }
        last = c;
    }
    if !word.is_empty() {
        words.push(word);
    }
    if !words.is_empty() {
        all.push(words);
    }
    all
}

/// The program of a simple command and the words after it: what follows `X=y` settings,
/// `call`, `(` and `@`.
fn program_and_args(words: &[String]) -> Option<(&str, &[String])> {
    let mut rest = words;
    while let Some((first, tail)) = rest.split_first() {
        let w = first.trim_start_matches(['(', '@']);
        let setting = w.split_once('=').is_some_and(|(k, _)| !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
        if !(w.is_empty() || setting || w.eq_ignore_ascii_case("call")) {
            return Some((w, tail));
        }
        rest = tail;
    }
    None
}

/// The file name of `program` without folders or extension, in lower case.
fn stem(program: &str) -> String {
    let file = program.rsplit(['/', '\\']).next().unwrap_or_default();
    file.rsplit_once('.').map_or(file, |(s, _)| s).to_ascii_lowercase()
}

fn is_path(word: &str) -> bool {
    word.contains(['/', '\\'])
}

/// Files in the run folder that would run instead of a program the command needs, relative to
/// it: `pytest.bat` on Windows, where cmd looks in the current folder before PATH, and
/// `pytest.py` or `pytest/` for `python -m pytest` anywhere. The caller drops those the base
/// already had.
pub fn stand_ins(command: &str, dir: &Path) -> Vec<String> {
    let parts = simple_commands(command, !cfg!(windows));
    let programs: Vec<(&str, &[String])> = parts.iter().filter_map(|p| program_and_args(p)).collect();
    let mut found = Vec::new();
    if cfg!(windows) {
        let named: Vec<String> = programs.iter().filter(|(p, _)| !is_path(p)).map(|(p, _)| stem(p)).collect();
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let Ok(name) = entry.file_name().into_string() else { continue };
            let Some((s, ext)) = name.rsplit_once('.') else { continue };
            let s = s.to_ascii_lowercase();
            if PROGRAM_EXTS.iter().any(|e| ext.eq_ignore_ascii_case(e))
                && (TOOLS.contains(&s.as_str()) || named.contains(&s))
                && entry.path().is_file()
            {
                found.push(name);
            }
        }
    }
    let mut modules: Vec<&str> = MODULES.to_vec();
    for (program, args) in &programs {
        let s = stem(program);
        if s == "py" || s.starts_with("python") || s.starts_with("pypy") {
            let mut it = args.iter();
            while let Some(a) = it.next() {
                let m = if a == "-m" { it.next().map(String::as_str) } else { a.strip_prefix("-m") };
                if let Some(m) = m {
                    modules.extend(m.split('.').next().filter(|m| !m.is_empty()));
                    break;
                }
            }
        }
    }
    modules.sort_unstable();
    modules.dedup();
    for m in modules {
        for file in [format!("{m}.py"), format!("{m}/__init__.py"), format!("{m}/__main__.py")] {
            if dir.join(&file).is_file() {
                found.push(file);
            }
        }
    }
    found.sort();
    found
}

/// Files of the checkout the command runs by path, relative to the run folder with `/`:
/// `./run-tests.sh`, `bash scripts/test.sh`, `scripts\test` (as `scripts/test.cmd`). A path
/// that does not exist is listed as written, so the caller can tell it was removed.
pub fn scripts(command: &str, dir: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for part in simple_commands(command, !cfg!(windows)) {
        let Some((program, args)) = program_and_args(&part) else { continue };
        let interpreted = matches!(stem(program).as_str(), "sh" | "bash" | "node" | "python" | "python3" | "py" | "pwsh" | "powershell")
            && !args.iter().any(|a| a == "-c" || a == "-m" || a == "-e");
        // The argument of an interpreter is listed even when it is not on disk: the session may
        // have removed it. A word that names no file in the base or on disk is dropped later.
        let script = if is_path(program) { Some(program) } else { args.iter().find(|a| interpreted && !a.starts_with('-')).map(String::as_str) };
        let Some(script) = script else { continue };
        let rel = script.replace('\\', "/");
        let rel = rel.strip_prefix("./").unwrap_or(&rel);
        if Path::new(rel).is_absolute() || rel.split('/').any(|p| p == "..") || rel.contains(['\n', ':']) {
            continue;
        }
        let with_ext = PROGRAM_EXTS.iter().map(|e| format!("{rel}.{e}")).find(|f| cfg!(windows) && !dir.join(rel).is_file() && dir.join(f).is_file());
        found.push(with_ext.unwrap_or_else(|| rel.to_string()));
    }
    found
}

/// Words the shell runs itself.
const BUILTINS: &[&str] = &[
    "assoc", "break", "call", "cd", "chdir", "cls", "color", "copy", "date", "del", "dir", "echo", "endlocal", "erase", "exit", "for",
    "ftype", "goto", "if", "md", "mkdir", "mklink", "move", "path", "pause", "popd", "prompt", "pushd", "rd", "rem", "ren", "rename",
    "rmdir", "set", "setlocal", "shift", "start", "time", "title", "type", "ver", "verify", "vol",
    // sh
    ".", ":", "[", "[[", "!", "alias", "case", "command", "eval", "exec", "export", "false", "printf", "pwd", "read", "source", "test",
    "trap", "true", "ulimit", "umask", "unset", "until", "wait", "while",
];

/// The command's first program, when the shell would not find it: not one of its own words,
/// not a file in `dir` and not on PATH. A word the shell would expand is not judged.
pub fn missing_program(command: &str, dir: &Path) -> Option<String> {
    let parts = simple_commands(command, !cfg!(windows));
    let (program, _) = program_and_args(parts.first()?)?;
    let expanded = program.contains(['$', '%', '*', '?', '{', '}', '^', '=', '!', '(', ')', '`', '~']);
    if expanded || BUILTINS.iter().any(|b| program.eq_ignore_ascii_case(b)) {
        return None;
    }
    let exts: Vec<String> = if cfg!(windows) {
        let listed = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_string());
        std::iter::once(String::new()).chain(listed.split(';').filter(|e| !e.is_empty()).map(str::to_string)).collect()
    } else {
        vec![String::new()]
    };
    // Not `is_file`: it fails on the app aliases Windows puts on PATH.
    let there = |p: &Path| p.symlink_metadata().is_ok_and(|m| !m.is_dir());
    let at = |base: &Path| exts.iter().any(|e| there(&PathBuf::from(format!("{}{e}", base.display()))));
    let found = if is_path(program) {
        at(&dir.join(program))
    } else {
        // cmd looks in the current folder first.
        let path = std::env::var_os("PATH").unwrap_or_default();
        let folders = std::env::split_paths(&path).map(|d| if d.as_os_str().is_empty() { dir.to_path_buf() } else { d });
        cfg!(windows).then(|| dir.to_path_buf()).into_iter().chain(folders).any(|d| at(&d.join(program)))
    };
    (!found).then(|| program.to_string())
}

/// The shell that runs the command: `cmd.exe /D /S /C` on Windows, `/bin/sh -c` elsewhere.
fn shell(command: &str) -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // An absolute path only: never a cmd.exe found in the checkout.
        let comspec = std::env::var_os("ComSpec").filter(|c| Path::new(c).is_absolute()).unwrap_or_else(|| "cmd.exe".into());
        let mut c = Command::new(comspec);
        // `/S` takes the text between the outer quotes as it is, so nothing needs escaping.
        c.args(["/D", "/S", "/C"]).raw_arg(format!("\"{command}\""));
        c
    }
    #[cfg(not(windows))]
    {
        let mut c = Command::new("/bin/sh");
        c.arg("-c").arg(command);
        c
    }
}

/// Run the command in `dir` with no input. On timeout, and once it ends, every process it
/// started is ended too, so nothing it leaves behind holds the output open or keeps running.
/// An error means the shell could not start; a failing command is a `Run`.
pub fn run(spec: &Spec, dir: &Path) -> Result<Run> {
    let (reader, writer) = std::io::pipe().context("cannot create a pipe for the test command")?;
    let writer2 = writer.try_clone().context("cannot create a pipe for the test command")?;
    let mut cmd = shell(&spec.command);
    cmd.current_dir(dir).stdin(Stdio::null()).stdout(writer).stderr(writer2);
    tree::prepare(&mut cmd);
    let start = Instant::now();
    let mut child = cmd.spawn().with_context(|| format!("cannot start the test command `{}`", spec.command))?;
    // `cmd` holds the write ends of the pipe; the output only ends once they are closed.
    drop(cmd);
    let tree = tree::Tree::attach(&child);

    let kept = Arc::new(Mutex::new(Vec::new()));
    let (read_done, read_wait) = mpsc::channel();
    {
        let kept = Arc::clone(&kept);
        std::thread::spawn(move || {
            keep_tail(reader, &kept);
            let _ = read_done.send(());
        });
    }
    let (exited, exit_wait) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = exited.send(child.wait());
    });

    let first = exit_wait.recv_timeout(Duration::from_secs(spec.timeout_secs));
    let elapsed = start.elapsed();
    let timed_out = first.is_err();
    tree.kill();
    let status = match first {
        Ok(s) => Some(s.context("cannot wait for the test command")?),
        // Killed above: it ends at once.
        Err(_) => exit_wait.recv_timeout(Duration::from_secs(10)).ok().and_then(Result::ok),
    };
    // A process that left the tree may still hold the pipe; do not wait for it.
    let _ = read_wait.recv_timeout(Duration::from_secs(2));
    let output = kept.lock().map(|k| k.clone()).unwrap_or_default();
    Ok(Run { code: if timed_out { None } else { status.and_then(|s| s.code()) }, timed_out, elapsed, output })
}

fn keep_tail(mut reader: std::io::PipeReader, kept: &Mutex<Vec<u8>>) {
    let mut buf = [0u8; 16 * 1024];
    loop {
        match reader.read(&mut buf) {
            Ok(0) => return,
            Ok(n) => {
                let Ok(mut k) = kept.lock() else { return };
                k.extend_from_slice(buf.get(..n).unwrap_or_default());
                if k.len() > 2 * KEEP_BYTES {
                    let cut = k.len() - KEEP_BYTES;
                    k.drain(..cut);
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return,
        }
    }
}

/// Plain text of the last lines: colour codes removed, a line rewritten with `\r` shown as it
/// was left, long lines cut.
fn tail(output: &[u8]) -> String {
    let last = output.rchunks(KEEP_BYTES).next().unwrap_or_default();
    let text = strip_ansi(&String::from_utf8_lossy(last));
    let lines: Vec<String> = text
        .split('\n')
        .map(|l| {
            let l = l.trim_end_matches('\r');
            let l = l.rsplit('\r').next().unwrap_or(l).trim_end();
            let mut cut: String = l.chars().take(TAIL_LINE_CHARS).collect();
            if cut.len() < l.len() {
                cut.push_str(" ...");
            }
            cut
        })
        .collect();
    let mut picked: Vec<&String> = Vec::new();
    let mut size = 0;
    let shown = lines.iter().rev().skip_while(|l| l.is_empty());
    for l in shown.take(TAIL_LINES) {
        size += l.len() + 3;
        if size > TAIL_CHARS {
            break;
        }
        picked.push(l);
    }
    if picked.is_empty() {
        return "  (no output)\n".to_string();
    }
    picked.iter().rev().map(|l| format!("  {l}\n")).collect()
}

/// `s` without terminal escape sequences (colours, cursor moves, titles) and other control
/// characters except tab and line breaks.
fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\u{1b}' {
            match it.next() {
                // CSI: parameters, then one final character in @..~.
                Some('[') => {
                    for d in it.by_ref() {
                        if ('@'..='~').contains(&d) {
                            break;
                        }
                    }
                }
                // OSC: up to BEL or ESC \.
                Some(']') => {
                    while let Some(d) = it.next() {
                        if d == '\u{7}' || (d == '\u{1b}' && it.next_if_eq(&'\\').is_some()) {
                            break;
                        }
                    }
                }
                _ => {}
            }
        } else if !c.is_control() || matches!(c, '\n' | '\r' | '\t') {
            out.push(c);
        }
    }
    out
}

/// A digest of the checkout as the tests see it: HEAD, the index, and the content of every
/// changed or untracked file git does not ignore. Files git ignores are left out, so build
/// output does not count as a change.
pub fn tree_state(repo: &Repo) -> Result<String> {
    let out = repo
        .git(&["status", "--porcelain=v2", "-z", "--branch", "--untracked-files=all"])
        .context("cannot read the state of the working tree")?;
    let mut h = Fnv::new();
    h.field(&out);
    let mut skip = false;
    for rec in out.split(|b| *b == 0) {
        // A rename record is followed by the old path.
        if std::mem::take(&mut skip) {
            continue;
        }
        let path = match rec.first() {
            Some(b'1') => after_fields(rec, 8),
            Some(b'2') => {
                skip = true;
                after_fields(rec, 9)
            }
            Some(b'u') => after_fields(rec, 10),
            Some(b'?') => rec.get(2..),
            _ => None,
        };
        if let Some(p) = path.and_then(|p| std::str::from_utf8(p).ok()) {
            file_digest(&repo.root.join(p), &mut h);
        }
    }
    Ok(format!("{:016x}", h.0))
}

/// The text after the first `n` space-separated fields.
fn after_fields(rec: &[u8], n: usize) -> Option<&[u8]> {
    let mut i = 0;
    for _ in 0..n {
        i += rec.get(i..)?.iter().position(|b| *b == b' ')? + 1;
    }
    rec.get(i..)
}

fn file_digest(path: &Path, h: &mut Fnv) {
    let Ok(meta) = std::fs::metadata(path) else {
        h.field(b"missing");
        return;
    };
    if meta.is_file() && meta.len() <= HASH_LIMIT
        && let Ok(bytes) = std::fs::read(path)
    {
        h.field(&bytes);
        return;
    }
    let time = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos());
    h.field(format!("{} {} {time}", meta.is_dir(), meta.len()).as_bytes());
}

/// FNV-1a, 64 bits.
struct Fnv(u64);

impl Fnv {
    fn new() -> Fnv {
        Fnv(0xcbf2_9ce4_8422_2325)
    }

    /// Add one field; the length goes first so fields never run into each other.
    fn field(&mut self, bytes: &[u8]) {
        for b in (bytes.len() as u64).to_le_bytes().iter().chain(bytes) {
            self.0 ^= u64::from(*b);
            self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
    }
}

/// Every process the command starts, so that all of them can be ended together.
#[cfg(unix)]
mod tree {
    use std::os::unix::process::CommandExt;
    use std::process::{Child, Command};

    unsafe extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }

    const SIGKILL: i32 = 9;

    /// The command leads a new process group; what it starts joins that group.
    pub fn prepare(cmd: &mut Command) {
        cmd.process_group(0);
    }

    pub struct Tree(i32);

    impl Tree {
        pub fn attach(child: &Child) -> Tree {
            Tree(i32::try_from(child.id()).unwrap_or(0))
        }

        pub fn kill(&self) {
            if self.0 > 0 {
                // SAFETY: kill(2) takes plain integers; a negative pid names the process group.
                unsafe {
                    kill(-self.0, SIGKILL);
                }
            }
        }
    }
}

/// Every process the command starts, so that all of them can be ended together.
#[cfg(windows)]
mod tree {
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle;
    use std::os::windows::process::CommandExt;
    use std::process::{Child, Command, Stdio};

    type Handle = *mut c_void;

    #[repr(C)]
    #[derive(Default)]
    struct BasicLimit {
        per_process_user_time_limit: i64,
        per_job_user_time_limit: i64,
        limit_flags: u32,
        minimum_working_set_size: usize,
        maximum_working_set_size: usize,
        active_process_limit: u32,
        affinity: usize,
        priority_class: u32,
        scheduling_class: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct ExtendedLimit {
        basic: BasicLimit,
        io_counters: [u64; 6],
        process_memory_limit: usize,
        job_memory_limit: usize,
        peak_process_memory_used: usize,
        peak_job_memory_used: usize,
    }

    const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION: i32 = 9;
    const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x2000;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateJobObjectW(attributes: *const c_void, name: *const u16) -> Handle;
        fn SetInformationJobObject(job: Handle, class: i32, info: *const c_void, len: u32) -> i32;
        fn AssignProcessToJobObject(job: Handle, process: Handle) -> i32;
        fn TerminateJobObject(job: Handle, exit_code: u32) -> i32;
        fn CloseHandle(handle: Handle) -> i32;
    }

    /// No console window: hooks run without one, and a console program would open its own.
    pub fn prepare(cmd: &mut Command) {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    /// A job object holds the command and everything it starts. Closing it ends them all, even
    /// when greenwash itself is ended at the hook's time limit.
    pub struct Tree {
        job: Handle,
        pid: u32,
    }

    impl Tree {
        pub fn attach(child: &Child) -> Tree {
            let pid = child.id();
            // SAFETY: plain Win32 calls on handles this function owns; `info` outlives the call
            // that reads it, and the child's handle is valid while `child` is borrowed.
            unsafe {
                let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if job.is_null() {
                    return Tree { job, pid };
                }
                let mut info = ExtendedLimit::default();
                info.basic.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let len = u32::try_from(std::mem::size_of::<ExtendedLimit>()).unwrap_or(0);
                SetInformationJobObject(job, JOB_OBJECT_EXTENDED_LIMIT_INFORMATION, (&raw const info).cast(), len);
                if AssignProcessToJobObject(job, child.as_raw_handle()) == 0 {
                    CloseHandle(job);
                    return Tree { job: std::ptr::null_mut(), pid };
                }
                Tree { job, pid }
            }
        }

        /// The command is in a job object (not the `taskkill` fallback).
        #[cfg(test)]
        pub fn in_job(&self) -> bool {
            !self.job.is_null()
        }

        pub fn kill(&self) {
            if self.job.is_null() {
                // No job: end the tree by parent ids instead.
                let _ = Command::new("taskkill")
                    .args(["/T", "/F", "/PID", &self.pid.to_string()])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .creation_flags(CREATE_NO_WINDOW)
                    .status();
            } else {
                // SAFETY: `job` is a job handle this value owns.
                unsafe {
                    TerminateJobObject(self.job, 1);
                }
            }
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            if !self.job.is_null() {
                // SAFETY: closed once, here.
                unsafe {
                    CloseHandle(self.job);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tail_keeps_the_last_plain_lines() {
        let mut out = String::new();
        for i in 0..100 {
            out.push_str(&format!("\u{1b}[31mline {i}\u{1b}[0m\r\n"));
        }
        out.push_str("progress 10%\rprogress 100%\n\n\n");
        let t = tail(out.as_bytes());
        assert!(t.ends_with("  progress 100%\n"), "{t}");
        assert!(t.contains("  line 99\n") && !t.contains("line 50\n"), "{t}");
        assert!(!t.contains('\u{1b}'), "{t}");
        assert_eq!(t.lines().count(), TAIL_LINES);
        assert_eq!(tail(b""), "  (no output)\n");
        let long = "x".repeat(10_000);
        assert!(tail(long.as_bytes()).len() < TAIL_LINE_CHARS + 20);
    }

    #[test]
    fn keys_differ_by_command_time_and_state() {
        let a = Spec::new("npm test", 300).unwrap();
        let b = Spec::new("npm test", 301).unwrap();
        let c = Spec::new("npm  test", 300).unwrap();
        assert_ne!(a.key("s"), b.key("s"));
        assert_ne!(a.key("s"), c.key("s"));
        assert_ne!(a.key("s"), a.key("t"));
        assert_eq!(a.key("s"), Spec::new(" npm test ", 300).unwrap().key("s"));
    }

    #[cfg(windows)]
    #[test]
    fn the_command_runs_in_a_job_object() {
        let mut cmd = shell("exit 0");
        tree::prepare(&mut cmd);
        let mut child = cmd.spawn().unwrap();
        let t = tree::Tree::attach(&child);
        assert!(t.in_job());
        t.kill();
        let _ = child.wait();
    }

    #[test]
    fn exit_codes_and_output_come_back() {
        let dir = std::env::temp_dir();
        let run = run(&Spec::new("echo one&& echo two 1>&2&& exit 4", 30).unwrap(), &dir).unwrap();
        assert_eq!(run.code, Some(4));
        assert!(!run.timed_out && !run.passed());
        let tail = run.tail();
        assert!(tail.contains("one") && tail.contains("two"), "stdout and stderr both: {tail}");
        assert!(run.summary(&Spec::new("x", 30).unwrap()).starts_with("exited with code 4 after"));
    }

    #[test]
    fn bad_specs_are_refused() {
        assert!(Spec::new("  ", 10).is_err());
        assert!(Spec::new("a\nb", 10).is_err());
        assert!(Spec::new("a", 0).is_err());
        assert!(Spec::new("a", MAX_TIMEOUT_SECS + 1).is_err());
    }
}
