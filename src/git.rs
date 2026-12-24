//! Read the base and the changed tree through the `git` command line.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, anyhow, bail};

use crate::lang::is_test_file;
use crate::model::{ChangeSet, FileChange};

pub struct Repo {
    pub root: PathBuf,
}

fn git_cmd(dir: &Path) -> Command {
    let mut c = Command::new("git");
    c.current_dir(dir)
        // Never take the index lock: an agent may be running git at the same time.
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C")
        .stdin(Stdio::null());
    c
}

fn run(dir: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let out = git_cmd(dir)
        .args(args)
        .output()
        .with_context(|| "could not run git; is it installed and on PATH?")?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        bail!("git {} failed: {}", args.first().unwrap_or(&""), err.trim());
    }
    Ok(out.stdout)
}

fn text(bytes: Vec<u8>) -> String {
    String::from_utf8_lossy(&bytes).trim().to_string()
}

impl Repo {
    pub fn discover(cwd: &Path) -> Result<Repo> {
        let out = git_cmd(cwd)
            .args(["rev-parse", "--show-toplevel"])
            .output()
            .with_context(|| "could not run git; is it installed and on PATH?")?;
        if !out.status.success() {
            bail!("not inside a git repository: {}", cwd.display());
        }
        let root = PathBuf::from(text(out.stdout));
        Ok(Repo { root })
    }

    pub fn git(&self, args: &[&str]) -> Result<Vec<u8>> {
        run(&self.root, args)
    }

    pub fn git_dir(&self) -> Result<PathBuf> {
        Ok(PathBuf::from(text(self.git(&["rev-parse", "--absolute-git-dir"])?)))
    }

    /// The id of git's empty tree, for a repository with no commits yet.
    pub fn empty_tree(&self) -> Result<String> {
        Ok(text(self.git(&["hash-object", "-t", "tree", "--stdin"])?))
    }

    /// Resolve a commit. `HEAD` in a repository with no commits gives the empty tree.
    pub fn resolve(&self, rev: &str) -> Result<String> {
        if rev.starts_with('-') {
            bail!("bad revision: {rev}");
        }
        let spec = format!("{rev}^{{commit}}");
        if let Ok(out) = self.git(&["rev-parse", "--verify", "--quiet", &spec]) {
            let id = text(out);
            if !id.is_empty() {
                return Ok(id);
            }
        }
        let tree = format!("{rev}^{{tree}}");
        if let Ok(out) = self.git(&["rev-parse", "--verify", "--quiet", &tree]) {
            let id = text(out);
            if !id.is_empty() {
                return Ok(id);
            }
        }
        if rev == "HEAD" {
            let unborn = self.git(&["rev-parse", "--verify", "--quiet", "HEAD"]).map(text).unwrap_or_default();
            if unborn.is_empty() {
                return self.empty_tree();
            }
        }
        Err(anyhow!("unknown revision: {rev}"))
    }

    /// All files that differ between `base` and `head` (or the working tree when `head` is None).
    /// Contents are loaded for test files only; other files get an empty placeholder.
    pub fn changeset(&self, base: &str, head: Option<&str>) -> Result<ChangeSet> {
        let mut args = vec!["diff", "--no-ext-diff", "--no-textconv", "--no-renames", "--ignore-submodules", "--name-status", "-z", base];
        if let Some(h) = head {
            args.push(h);
        }
        args.push("--");
        let out = self.git(&args)?;
        let mut entries: Vec<(char, String)> = Vec::new();
        let mut parts = out.split(|b| *b == 0).filter(|p| !p.is_empty());
        while let Some(status) = parts.next() {
            let Some(path) = parts.next() else { break };
            let s = status.first().copied().unwrap_or(b'M') as char;
            entries.push((s, String::from_utf8_lossy(path).into_owned()));
        }
        if head.is_none() {
            let untracked = self.git(&["ls-files", "--others", "--exclude-standard", "-z"])?;
            for p in untracked.split(|b| *b == 0).filter(|p| !p.is_empty()) {
                entries.push(('A', String::from_utf8_lossy(p).into_owned()));
            }
        }

        let mut want_before = Vec::new();
        let mut want_after = Vec::new();
        for (s, p) in &entries {
            if !is_test_file(p) {
                continue;
            }
            if *s != 'A' {
                want_before.push(format!("{base}:{p}"));
            }
            if *s != 'D' && head.is_some() {
                want_after.push(format!("{}:{p}", head.unwrap_or_default()));
            }
        }
        let mut before_blobs = self.cat_batch(&want_before)?.into_iter();
        let mut after_blobs = self.cat_batch(&want_after)?.into_iter();

        let mut files = Vec::new();
        for (s, p) in entries {
            let test = is_test_file(&p);
            let before = if s == 'A' {
                None
            } else if test {
                before_blobs.next().flatten()
            } else {
                Some(Vec::new())
            };
            let after = if s == 'D' {
                None
            } else if !test {
                Some(Vec::new())
            } else if head.is_some() {
                after_blobs.next().flatten()
            } else {
                let full = self.root.join(&p);
                if full.is_file() { Some(std::fs::read(&full).with_context(|| format!("cannot read {p}"))?) } else { None }
            };
            if before.is_none() && after.is_none() {
                continue;
            }
            files.push(FileChange { path: p, before, after });
        }
        Ok(ChangeSet { files })
    }

    /// Read many blobs with one `git cat-file --batch` process.
    fn cat_batch(&self, specs: &[String]) -> Result<Vec<Option<Vec<u8>>>> {
        if specs.is_empty() {
            return Ok(Vec::new());
        }
        let mut child = git_cmd(&self.root)
            .args(["cat-file", "--batch"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .context("could not run git cat-file")?;
        let mut stdin = child.stdin.take().context("no stdin")?;
        let input: String = specs.iter().map(|s| format!("{s}\n")).collect();
        let writer = std::thread::spawn(move || {
            let _ = stdin.write_all(input.as_bytes());
        });
        let mut out = Vec::new();
        child.stdout.take().context("no stdout")?.read_to_end(&mut out)?;
        let _ = writer.join();
        child.wait()?;

        let mut res = Vec::with_capacity(specs.len());
        let mut i = 0;
        for _ in specs {
            let Some(nl) = out[i..].iter().position(|b| *b == b'\n') else {
                res.push(None);
                continue;
            };
            let header = String::from_utf8_lossy(&out[i..i + nl]).to_string();
            i += nl + 1;
            if header.ends_with(" missing") || header.ends_with(" ambiguous") {
                res.push(None);
                continue;
            }
            let size: usize = header.rsplit(' ').next().and_then(|s| s.parse().ok()).unwrap_or(0);
            let kind = header.split(' ').nth(1).unwrap_or("");
            let end = (i + size).min(out.len());
            res.push(if kind == "blob" { Some(out[i..end].to_vec()) } else { None });
            i = end + 1;
        }
        Ok(res)
    }
}
