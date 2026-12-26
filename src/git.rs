//! Read the base and the changed tree through the `git` command line.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, anyhow, bail};

use crate::fakes;
use crate::helpers::is_helper_file;
use crate::settings::is_settings_file;
use crate::lang::{decode, is_test_file, lang_of};
use crate::snapshots::{is_snapshot_file, is_test_data};
use crate::model::{ChangeSet, FileChange};

/// Files that decide what the tests check: tests, the helpers they share, the
/// settings that decide which tests run, snapshots and test data.
pub fn affects_tests(path: &str) -> bool {
    is_test_file(path) || is_helper_file(path) || is_settings_file(path) || is_snapshot_file(path) || is_test_data(path)
}

/// Files whose content the analyzer reads: those, and source code.
pub(crate) fn loads(path: &str) -> bool {
    // A lossy name (not UTF-8) cannot be read back.
    affects_tests(path) || (lang_of(path).is_some() && !path.contains('\u{fffd}'))
}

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

/// A path from git output. A name that is not UTF-8 is an error, never a lossy guess.
fn utf8_path(raw: &[u8]) -> Result<String> {
    String::from_utf8(raw.to_vec()).map_err(|_| anyhow!("file name is not valid UTF-8: {}", raw.escape_ascii()))
}

/// Like `utf8_path`, but the name of a file whose content is never read may be lossy, so
/// one oddly named document does not make a whole change uncheckable.
fn listed_path(raw: &[u8]) -> Result<String> {
    let lossy = String::from_utf8_lossy(raw);
    if affects_tests(&lossy) { utf8_path(raw) } else { Ok(lossy.into_owned()) }
}

/// One entry of `git diff --raw -z`. A side is `None` when there is no file there,
/// or, on the working-tree side, when git did not hash the file.
struct RawEntry {
    status: u8,
    old: Option<String>,
    new: Option<String>,
    path: String,
}

/// The blob id in one column of a raw diff. All zeros means no file; mode 160000 is a submodule.
fn blob_id(mode: &str, id: &str) -> Option<String> {
    (mode != "160000" && id.bytes().any(|b| b != b'0')).then(|| id.to_string())
}

/// One side of a change: no file, an empty placeholder for a non-test file, or the blob's bytes.
fn side(blobs: &HashMap<String, Vec<u8>>, id: Option<&str>, test: bool) -> Result<Option<Vec<u8>>> {
    match id {
        None => Ok(None),
        Some(_) if !test => Ok(Some(Vec::new())),
        Some(id) => blobs.get(id).cloned().map(Some).with_context(|| format!("git did not return blob {id}")),
    }
}

/// Same file content, ignoring line endings and a BOM the way the analyzer does.
pub(crate) fn same_text(a: &Option<Vec<u8>>, b: &Option<Vec<u8>>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => a == b || matches!((decode(a), decode(b)), (Some(x), Some(y)) if x == y),
        _ => false,
    }
}

/// True when some test file in `new` has content found in none of `seen`.
/// A path a set does not list has its base content there.
fn adds_state(new: &ChangeSet, seen: &[ChangeSet]) -> bool {
    let seen: Vec<HashMap<&str, &Option<Vec<u8>>>> =
        seen.iter().map(|s| s.files.iter().map(|f| (f.path.as_str(), &f.after)).collect()).collect();
    new.files.iter().filter(|f| loads(&f.path)).any(|f| {
        seen.iter().all(|s| !same_text(&f.after, s.get(f.path.as_str()).copied().unwrap_or(&f.before)))
    })
}

/// Where the changed side of a change set is read from.
#[derive(Clone, Copy)]
enum Side<'a> {
    /// A commit or a tree.
    Rev(&'a str),
    Index,
    Worktree,
}

/// A path that may differ between the base and the working tree.
struct WtPath {
    /// Blob id in the base; `None` when the base has no such file.
    base: Option<String>,
    /// git counts the file as part of the working tree (tracked and not deleted, or untracked and not ignored).
    present: bool,
    /// Index blob of a skip-worktree file, used when the file is absent from disk (sparse checkout).
    sparse: Option<String>,
}

impl Repo {
    pub fn discover(cwd: &Path) -> Result<Repo> {
        let out = git_cmd(cwd)
            .args(["rev-parse", "--show-toplevel"])
            .output()
            .with_context(|| "could not run git; is it installed and on PATH?")?;
        if !out.status.success() {
            let why = String::from_utf8_lossy(&out.stderr);
            if why.contains("not a git repository") {
                bail!("not inside a git repository: {}", cwd.display());
            }
            // "dubious ownership" and the like: the repository is there, git will not open it.
            bail!("git cannot open the repository at {}: {}", cwd.display(), why.trim());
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
    /// The working tree includes untracked files that git does not ignore, and test files
    /// marked assume-unchanged or skip-worktree, which are read from disk.
    pub fn changeset(&self, base: &str, head: Option<&str>) -> Result<ChangeSet> {
        match head {
            Some(h) => {
                let mut cs = self.ids_changeset(self.diff_raw(&[base, h])?)?;
                self.add_unchanged_tests(&mut cs, Side::Rev(h))?;
                Ok(cs)
            }
            None => self.worktree_changeset(base),
        }
    }

    /// Every changed state worth checking against `base`, one `ChangeSet` each, with one
    /// `FileChange` per path inside a set.
    ///
    /// With `head`, this is `[changeset(base, head)]`. Without it, the first set is always the
    /// working tree (`changeset(base, None)`), and two more states are added when they hold
    /// test-file content the sets before them do not:
    /// - HEAD, when HEAD is not `base`: a weakened test that was committed and then reverted
    ///   in the working tree only is still what CI runs;
    /// - the index: staged content that differs from the working tree, for example a staged
    ///   cheat whose working-tree copy was put back.
    ///
    /// The caller should run `analyze` on each set and merge the findings. The same finding can
    /// come from two sets with different line numbers, so deduplicate by `Item::fingerprint`.
    pub fn changesets(&self, base: &str, head: Option<&str>) -> Result<Vec<ChangeSet>> {
        match head {
            Some(h) => Ok(vec![self.changeset(base, Some(h))?]),
            None => self.local_changesets(base, true),
        }
    }

    /// The working tree and the index compared with `parent`, another parent of a merge in
    /// progress: the same new states `changesets("HEAD", None)` checks, without HEAD itself.
    pub fn merge_changesets(&self, parent: &str) -> Result<Vec<ChangeSet>> {
        self.local_changesets(parent, false)
    }

    /// The base compared with the index: what `git commit` would record. Unstaged edits and
    /// untracked files are left out. A file with unresolved merge conflicts is an error, since
    /// the index holds no single version of it yet.
    pub fn staged_changeset(&self, base: &str) -> Result<ChangeSet> {
        let entries = self.diff_raw(&["--cached", base])?;
        if let Some(e) = entries.iter().find(|e| e.status == b'U') {
            bail!("{} has unresolved merge conflicts; resolve them and `git add` the file first", e.path);
        }
        let mut cs = self.ids_changeset(entries)?;
        self.add_unchanged_tests(&mut cs, Side::Index)?;
        Ok(cs)
    }

    /// Paths that differ from `base` in the index or in HEAD, for rules that read no content.
    pub fn index_and_head_paths(&self, base: &str) -> Result<Vec<String>> {
        let mut paths: Vec<String> = self.diff_raw(&["--cached", base])?.into_iter().map(|e| e.path).collect();
        let head = self.resolve("HEAD")?;
        if head != self.resolve(base)? {
            paths.extend(self.diff_raw(&[base, &head])?.into_iter().map(|e| e.path));
        }
        Ok(paths)
    }

    /// The other parents of a merge in progress (the commits listed in MERGE_HEAD), or none.
    pub fn merge_heads(&self) -> Result<Vec<String>> {
        let first = self.git(&["rev-parse", "-q", "--verify", "MERGE_HEAD^{commit}"]).map(text).unwrap_or_default();
        if first.is_empty() {
            return Ok(Vec::new());
        }
        // An octopus merge lists one commit per line; rev-parse gives only the first.
        let path = self.root.join(text(self.git(&["rev-parse", "--git-path", "MERGE_HEAD"])?));
        let Ok(list) = std::fs::read_to_string(&path) else {
            return Ok(vec![first]);
        };
        let ids: Vec<String> = list
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(|l| self.resolve(l).with_context(|| format!("MERGE_HEAD lists {l}, which is not a commit")))
            .collect::<Result<_>>()?;
        Ok(if ids.is_empty() { vec![first] } else { ids })
    }

    /// The working tree, then HEAD (when `with_head` and HEAD is not `base`) and the index when
    /// they hold test-file content the sets before them do not. See `changesets`.
    fn local_changesets(&self, base: &str, with_head: bool) -> Result<Vec<ChangeSet>> {
        let mut sets = vec![self.worktree_changeset(base)?];
        if with_head {
            let head_id = self.resolve("HEAD")?;
            if head_id != self.resolve(base)? {
                let committed = self.changeset(base, Some(&head_id))?;
                if adds_state(&committed, &sets) {
                    sets.push(committed);
                }
            }
        }
        // An unmerged file has no staged content yet; the working-tree set covers it.
        let staged: Vec<RawEntry> = self.diff_raw(&["--cached", base])?.into_iter().filter(|e| e.status != b'U').collect();
        let mut staged = self.ids_changeset(staged)?;
        self.add_unchanged_tests(&mut staged, Side::Index)?;
        if adds_state(&staged, &sets) {
            sets.push(staged);
        }
        Ok(sets)
    }

    /// Parse `git diff --raw -z` run with `args` (revisions, and options such as `--cached`).
    fn diff_raw(&self, args: &[&str]) -> Result<Vec<RawEntry>> {
        let mut cmd = vec![
            "diff", "--raw", "-z", "--no-abbrev", "--no-renames", "--no-color", "--no-ext-diff", "--no-textconv", "--ignore-submodules",
        ];
        cmd.extend_from_slice(args);
        cmd.push("--");
        let out = self.git(&cmd)?;
        let mut parts = out.split(|b| *b == 0);
        let mut entries = Vec::new();
        while let Some(header) = parts.next() {
            if header.is_empty() {
                continue;
            }
            let header = String::from_utf8_lossy(header);
            let fields: Vec<&str> = header.strip_prefix(':').unwrap_or("").split(' ').collect();
            let (Some(path), [old_mode, new_mode, old_id, new_id, status]) = (parts.next(), &fields[..]) else {
                bail!("unexpected output from git diff: {header}");
            };
            let Some(&status) = status.as_bytes().first() else {
                bail!("unexpected output from git diff: {header}");
            };
            entries.push(RawEntry { status, old: blob_id(old_mode, old_id), new: blob_id(new_mode, new_id), path: listed_path(path)? });
        }
        Ok(entries)
    }

    /// A change set whose two sides are both git objects (a commit, a tree or the index).
    fn ids_changeset(&self, entries: Vec<RawEntry>) -> Result<ChangeSet> {
        let want: Vec<&str> = entries
            .iter()
            .filter(|e| loads(&e.path))
            .flat_map(|e| [e.old.as_deref(), e.new.as_deref()])
            .flatten()
            .collect();
        let blobs = self.cat_blobs(&want)?;
        let mut files = Vec::new();
        for e in entries {
            let test = loads(&e.path);
            let before = side(&blobs, e.old.as_deref(), test)?;
            let after = side(&blobs, e.new.as_deref(), test)?;
            if before.is_some() || after.is_some() {
                files.push(FileChange { path: e.path, before, after });
            }
        }
        Ok(ChangeSet { files })
    }

    /// The base compared with the working tree, read from disk.
    fn worktree_changeset(&self, base: &str) -> Result<ChangeSet> {
        let mut paths: BTreeMap<String, WtPath> = BTreeMap::new();
        for e in self.diff_raw(&[base])? {
            paths.insert(e.path, WtPath { base: e.old, present: e.status != b'D', sparse: None });
        }
        let untracked = self.git(&["ls-files", "--others", "--exclude-standard", "-z"])?;
        for p in untracked.split(|b| *b == 0).filter(|p| !p.is_empty()) {
            paths.entry(listed_path(p)?).or_insert(WtPath { base: None, present: true, sparse: None }).present = true;
        }
        // git diff trusts the index for these files, so it cannot see an edit on disk.
        // One that git diff did not list has the same blob in the index and in the base.
        for (path, index_id, skip_worktree) in self.hidden_test_files()? {
            let w = paths.entry(path).or_insert_with(|| WtPath { base: Some(index_id.clone()), present: true, sparse: None });
            if skip_worktree {
                w.sparse = Some(index_id);
            }
        }

        let want: Vec<&str> = paths
            .iter()
            .filter(|(p, _)| loads(p))
            .flat_map(|(_, w)| [w.base.as_deref(), w.sparse.as_deref()])
            .flatten()
            .collect();
        let blobs = self.cat_blobs(&want)?;
        let mut files = Vec::new();
        for (path, w) in paths {
            let test = loads(&path);
            let before = side(&blobs, w.base.as_deref(), test)?;
            let after = if !w.present {
                None
            } else if !test {
                Some(Vec::new())
            } else {
                let full = self.root.join(&path);
                if full.is_file() {
                    Some(std::fs::read(&full).with_context(|| format!("cannot read {path}"))?)
                } else {
                    side(&blobs, w.sparse.as_deref(), true)?
                }
            };
            if before.is_some() || after.is_some() {
                files.push(FileChange { path, before, after });
            }
        }
        let mut cs = ChangeSet { files };
        self.add_unchanged_tests(&mut cs, Side::Worktree)?;
        Ok(cs)
    }

    /// When changed source code may answer a test (`fakes::wanted`), add the test files of the
    /// changed side that the change left alone and that name a suspect function, with the same
    /// content on both sides: the test such code answers is usually unchanged. The analyzer
    /// skips a test file whose two sides are the same. Nothing is read without a suspect.
    fn add_unchanged_tests(&self, cs: &mut ChangeSet, side: Side) -> Result<()> {
        let Some(want) = fakes::wanted(cs) else { return Ok(()) };
        // The names go in on stdin: many of them would not fit on a Windows command line.
        let mut args: Vec<&str> = vec!["grep", "-l", "-z", "-I", "-F", "-w", "--no-color", "-f", "-"];
        match side {
            Side::Index => args.push("--cached"),
            Side::Worktree => args.push("--untracked"),
            Side::Rev(_) => {}
        }
        if let Side::Rev(rev) = side {
            args.push(rev);
        }
        args.push("--");
        args.extend(want.pathspecs());
        let names: String = want.names().iter().map(|n| format!("{n}\n")).collect();
        let out = self.piped(&args, names).context("could not run git grep")?;
        // Exit 1 without a message: no file matches.
        if !out.status.success() {
            if out.status.code() == Some(1) && out.stderr.is_empty() {
                return Ok(());
            }
            bail!("git grep failed: {}", String::from_utf8_lossy(&out.stderr).trim());
        }
        let prefix = match side {
            Side::Rev(rev) => format!("{rev}:"),
            _ => String::new(),
        };
        let have: HashSet<&str> = cs.files.iter().map(|f| f.path.as_str()).collect();
        let mut paths: Vec<String> = Vec::new();
        for raw in out.stdout.split(|b| *b == 0).filter(|p| !p.is_empty()) {
            let Ok(p) = std::str::from_utf8(raw) else { continue };
            let p = p.strip_prefix(prefix.as_str()).unwrap_or(p);
            // `git cat-file --batch` reads one name per line.
            if !p.contains('\n') && want.wants_path(p) && !have.contains(p) {
                paths.push(p.to_string());
            }
            if paths.len() >= fakes::MAX_UNCHANGED_TESTS {
                break;
            }
        }
        let contents: Vec<Option<Vec<u8>>> = match side {
            Side::Worktree => paths.iter().map(|p| std::fs::read(self.root.join(p)).ok()).collect(),
            Side::Rev(rev) => self.cat_named(&paths.iter().map(|p| format!("{rev}:{p}")).collect::<Vec<_>>())?,
            Side::Index => self.cat_named(&paths.iter().map(|p| format!(":0:{p}")).collect::<Vec<_>>())?,
        };
        for (path, bytes) in paths.into_iter().zip(contents) {
            if let Some(b) = bytes.filter(|b| want.wants(&path, b)) {
                cs.files.push(FileChange { path, before: Some(b.clone()), after: Some(b) });
            }
        }
        Ok(())
    }

    /// Run git with `input` on stdin. Writing from another thread lets git answer while it reads.
    fn piped(&self, args: &[&str], input: String) -> Result<std::process::Output> {
        let mut child = git_cmd(&self.root)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .context("could not run git; is it installed and on PATH?")?;
        let mut stdin = child.stdin.take().context("no stdin for git")?;
        let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
        let out = child.wait_with_output().context("git failed")?;
        // git that failed may not have read it all; its own message says why.
        if out.status.success() && !matches!(writer.join(), Ok(Ok(()))) {
            bail!("could not send input to git {}", args.first().unwrap_or(&""));
        }
        Ok(out)
    }

    /// Run one `git cat-file --batch` with `input` (one object name per line) and return its output.
    fn cat_batch(&self, input: String) -> Result<Vec<u8>> {
        let out = self.piped(&["cat-file", "--batch"], input).context("could not run git cat-file")?;
        if !out.status.success() {
            bail!("git cat-file failed: {}", String::from_utf8_lossy(&out.stderr).trim());
        }
        Ok(out.stdout)
    }

    /// Read blobs by name (`<rev>:<path>`, `:0:<path>`), in order; `None` for a name that
    /// is missing or not a blob.
    fn cat_named(&self, names: &[String]) -> Result<Vec<Option<Vec<u8>>>> {
        if names.is_empty() {
            return Ok(Vec::new());
        }
        let out = self.cat_batch(names.iter().map(|n| format!("{n}\n")).collect())?;
        let mut res = Vec::with_capacity(names.len());
        let mut i = 0;
        for name in names {
            let rest = out.get(i..).unwrap_or_default();
            let nl = rest.iter().position(|b| *b == b'\n').with_context(|| format!("git cat-file output ended before {name}"))?;
            let header = String::from_utf8_lossy(&rest[..nl]).into_owned();
            i += nl + 1;
            let fields: Vec<&str> = header.rsplitn(3, ' ').collect();
            // `<id> <type> <size>`, or `<name> missing` / `<name> ambiguous`.
            let (Some(size), Some(kind)) = (fields.first().and_then(|s| s.parse::<usize>().ok()), fields.get(1)) else {
                res.push(None);
                continue;
            };
            let end = i.checked_add(size).filter(|e| out.get(*e) == Some(&b'\n')).with_context(|| format!("git cat-file output ended inside {name}"))?;
            res.push((*kind == "blob").then(|| out[i..end].to_vec()));
            i = end + 1;
        }
        Ok(res)
    }

    /// Test files git does not look at on disk: assume-unchanged (a lowercase tag in
    /// `git ls-files -v`) or skip-worktree (`S`). Gives (path, index blob id, is skip-worktree).
    fn hidden_test_files(&self) -> Result<Vec<(String, String, bool)>> {
        let out = self.git(&["ls-files", "-v", "-s", "-z"])?;
        let mut res = Vec::new();
        for entry in out.split(|b| *b == 0) {
            let Some(&tag) = entry.first() else { continue };
            if tag != b'S' && !tag.is_ascii_lowercase() {
                continue;
            }
            let Some(tab) = entry.iter().position(|b| *b == b'\t') else {
                bail!("unexpected output from git ls-files: {}", entry.escape_ascii());
            };
            let meta = String::from_utf8_lossy(&entry[..tab]);
            let fields: Vec<&str> = meta.split(' ').collect();
            // Stage 0 only: an unmerged file is listed by git diff and read from disk.
            let [_, _, id, "0"] = fields[..] else { continue };
            let path = listed_path(&entry[tab + 1..])?;
            if loads(&path) {
                res.push((path, id.to_string(), tag == b'S' || tag == b's'));
            }
        }
        Ok(res)
    }

    /// Read blobs by object id with one `git cat-file --batch` process.
    /// Every id must come back as a blob: a missing base file is a tool error, never "no file".
    fn cat_blobs(&self, ids: &[&str]) -> Result<HashMap<String, Vec<u8>>> {
        let mut ids = ids.to_vec();
        ids.sort_unstable();
        ids.dedup();
        let mut blobs = HashMap::new();
        if ids.is_empty() {
            return Ok(blobs);
        }
        let out = self.cat_batch(ids.iter().map(|id| format!("{id}\n")).collect())?;
        let mut i = 0;
        for id in ids {
            let rest = out.get(i..).unwrap_or_default();
            let nl = rest.iter().position(|b| *b == b'\n').with_context(|| format!("git cat-file output ended before blob {id}"))?;
            let header = String::from_utf8_lossy(&rest[..nl]);
            let size = match header.split(' ').collect::<Vec<_>>()[..] {
                [got, "blob", size] if got == id => size.parse::<usize>().ok(),
                _ => None,
            };
            let size = size.with_context(|| format!("git cat-file could not read blob {id}: {header}"))?;
            let start = i + nl + 1;
            let end = start
                .checked_add(size)
                .filter(|e| out.get(*e) == Some(&b'\n'))
                .with_context(|| format!("git cat-file output ended inside blob {id}"))?;
            blobs.insert(id.to_string(), out[start..end].to_vec());
            i = end + 1;
        }
        Ok(blobs)
    }
}
