"""Mutation fuzzer for `greenwash compare`. Standard library only; it runs the greenwash
binary and nothing else (it never runs code from the files it reads).

Every run writes a mutated before/ and after/ folder pair, runs
`greenwash compare before after --format <fmt>` with a timeout, and checks that:

- the run ends within the timeout with exit 0, 1 or 2 (never 101, a stack overflow
  such as 0xC00000FD on Windows or SIGSEGV/SIGABRT on Unix, or a hang). A run that
  times out is run again alone, with every other job paused: it is a hang only when
  it times out again, else it is listed as slow under load with its solo time;
- stderr never says `panicked`;
- exit 2 is reported separately (a tool error on readable files is a bug too);
- `--format json` and `--format sarif` print strictly valid JSON, and exit 1 exactly
  when the JSON lists findings;
- `--format markdown`, `json` and `sarif` hold no raw control characters other than
  newline (and tab in the text formats).

Seeds: the before/after files of every case under fixtures/dev (never fixtures/heldout),
plus test files read with `git show <rev>:<path>` from the repositories given with
--repo (optional). Mutations: delete, duplicate or swap lines, truncate, insert random
bytes (NUL included), invalid UTF-8, very long lines, deep nesting (thousands of nested
brackets, parentheses, calls, blocks, binary chains, up to a million levels), 5 MB
files, both sides of a change grown to 1.5 MB, every test renamed or given one name,
CRLF/LF/CR mixes, BOM, tabs, unicode names and paths, unterminated strings and
templates, and random `.skip` / `.only` / `assert` tokens.

Usage (from the repository root, after `cargo build --release`):

    python scripts/fuzz.py --runs 3000
    python scripts/fuzz.py --exe target/release/greenwash.exe --runs 5000 --jobs 12 \
        --seed 7 --repo ../some-checkout --out fuzz-out

Each failure is saved under --out/fail-<n>/ with its before/, after/ and a meta.json
(command, exit code, stderr, mutation list), so `greenwash compare fail-<n>/before
fail-<n>/after` reproduces it. A summary is printed and written to --out/summary.json.
Exit status: 0 when every run passed, 1 otherwise.
"""
import argparse
import concurrent.futures as cf
import json
import os
import random
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
JS_EXT = {"js", "jsx", "mjs", "cjs", "ts", "tsx", "mts", "cts"}
FORMATS = ["json", "sarif", "markdown", "text", "github"]
# Control characters that must never appear raw in json/sarif/markdown output.
RAW_CTRL = re.compile(r"[\x00-\x08\x0b-\x1f\x7f\x80-\x9f]")
CRASH_CODES = {101, 3221225725, -1073741571, 3221225477, -1073741819, 3221226505, -1073740791}


def is_test_file(path):
    name = path.rsplit("/", 1)[-1]
    if "." not in name:
        return False
    ext = name.rsplit(".", 1)[1].lower()
    if ext == "py":
        low = name.lower()
        return low.startswith("test") or low[:-3].endswith("_test")
    if ext in JS_EXT:
        stem = name.rsplit(".", 1)[0]
        if stem.endswith(".test") or stem.endswith(".spec") or stem in ("test", "spec"):
            return True
        return "__tests__" in path.split("/")[:-1]
    if ext == "go":
        return name.endswith("_test.go")
    if ext == "rs":
        return True  # unit tests live in source files
    if ext == "java":
        stem = name[: -len(".java")]
        return stem.startswith("Test") or stem.endswith(("Test", "Tests", "TestCase"))
    return False


# ---------------------------------------------------------------- seeds

def fixture_seeds(dev):
    """One seed per fixtures/dev case: {path: (before bytes|None, after bytes|None)}."""
    seeds = []
    for case in sorted(p for p in dev.iterdir() if p.is_dir()):
        files = {}
        for side in ("before", "after"):
            base = case / side
            if not base.is_dir():
                continue
            for f in base.rglob("*"):
                if f.is_file():
                    rel = f.relative_to(base).as_posix()
                    b, a = files.get(rel, (None, None))
                    data = f.read_bytes()
                    files[rel] = (data, a) if side == "before" else (b, data)
        if files:
            seeds.append({"name": "fixture:" + case.name, "files": files})
    return seeds


def repo_seeds(repo, rev, per_repo, rng, max_bytes=300_000):
    out = subprocess.run(["git", "-C", str(repo), "ls-tree", "-r", "--name-only", rev],
                         capture_output=True, check=True).stdout.decode("utf-8", "replace")
    paths = [p for p in out.splitlines() if is_test_file(p)]
    rng.shuffle(paths)
    seeds = []
    for p in paths:
        if len(seeds) >= per_repo:
            break
        data = subprocess.run(["git", "-C", str(repo), "show", f"{rev}:{p}"], capture_output=True).stdout
        if not data or len(data) > max_bytes:
            continue
        seeds.append({"name": f"repo:{Path(repo).name}:{p}", "files": {p: (data, data)}})
    return seeds


# ---------------------------------------------------------------- mutations

def lines_of(b):
    return b.split(b"\n")


def m_delete_lines(b, r):
    ls = lines_of(b)
    if len(ls) < 2:
        return b
    i = r.randrange(len(ls))
    del ls[i:i + r.randint(1, 5)]
    return b"\n".join(ls)


def m_dup_lines(b, r):
    ls = lines_of(b)
    i = r.randrange(len(ls))
    j = min(len(ls), i + r.randint(1, 8))
    ls[j:j] = ls[i:j] * r.randint(1, 3)
    return b"\n".join(ls)


def m_swap_lines(b, r):
    ls = lines_of(b)
    if len(ls) < 2:
        return b
    i, j = r.randrange(len(ls)), r.randrange(len(ls))
    ls[i], ls[j] = ls[j], ls[i]
    return b"\n".join(ls)


def m_truncate(b, r):
    return b[:r.randrange(len(b) + 1)] if b else b


def at_random(b, r, ins):
    i = r.randrange(len(b) + 1)
    return b[:i] + ins + b[i:]


def m_random_bytes(b, r):
    n = r.randint(1, 16)
    return at_random(b, r, bytes(r.randrange(256) for _ in range(n)))


def m_nul(b, r):
    return at_random(b, r, b"\x00" * r.randint(1, 3))


def m_ctrl(b, r):
    # Control characters that are valid UTF-8 and do not stop parsing: they reach names.
    return at_random(b, r, bytes([r.choice([1, 7, 8, 11, 12, 27, 127])]) + "\u0085\u2028\u202e".encode())


def m_invalid_utf8(b, r):
    return at_random(b, r, r.choice([b"\xff", b"\xfe\xff", b"\xc3", b"\x80\x80", b"\xed\xa0\x80", b"\xf4\x90\x80\x80"]))


def m_long_line(b, r):
    n = r.choice([10_000, 100_000, 1_000_000])
    filler = r.choice([b"a", b"x ", b"'s'+", b"1,", b"// ", b"# "])
    return at_random(b, r, filler * (n // len(filler)))


def deep(py, n, r):
    """A deeply nested construct in the file's language."""
    kind = r.choice(["paren", "bracket", "brace", "call", "binary", "member", "ternary", "not", "block",
                     "lambda", "template", "unary", "subscript", "await"])
    if kind == "paren":
        s = "(" * n + "1" + ")" * n
    elif kind == "bracket":
        s = "[" * n + "1" + "]" * n
    elif kind == "brace":
        s = ("{" * n + "}" * n) if py else ("x = " + "{a:" * n + "1" + "}" * n)
    elif kind == "call":
        s = "f(" * n + "1" + ")" * n
    elif kind == "binary":
        s = " + ".join(["'a'"] * n)
    elif kind == "member":
        s = "a" + ".b" * n
    elif kind == "ternary":
        s = ("1 if x else " * n + "2") if py else ("x ? 1 : " * n + "2")
    elif kind == "not":
        s = ("not " * n + "x") if py else ("!" * n + "x")
    elif kind == "unary":
        s = "-" * n + "1" if py else "- " * n + "1"
    elif kind == "subscript":
        s = "a" + "[0]" * n
    elif kind == "await":
        s = ("await " * n + "x") if not py else ("(yield " * min(n, 3000) + "x" + ")" * min(n, 3000))
    elif kind == "lambda":
        s = ("lambda: " * n + "1") if py else ("() => " * n + "1")
    elif kind == "template":
        s = "x" if py else ("`${" * n + "1" + "}`" * n)
    else:  # block
        if py:
            depth = min(n, 3000)
            s = "".join(" " * i + "if x:\n" for i in range(depth)) + " " * depth + "assert x\n"
        else:
            s = "{" * n + "expect(x).toBe(1);" + "}" * n
    if py:
        if kind == "block":
            return s
        return f"\ndef test_deep():\n    assert {s}\n"
    return f"\nit('deep', () => {{ expect({s}).toBe(1); }});\n" if kind != "block" else f"\nit('deep', () => {s});\n"


def m_deep(b, r, py):
    n = r.choice([500, 2000, 4900, 5100, 20000, 100000, 1000000])
    return at_random_line(b, r, deep(py, n, r).encode())


def at_random_line(b, r, ins):
    ls = lines_of(b)
    i = r.randrange(len(ls) + 1)
    ls[i:i] = [ins]
    return b"\n".join(ls)


def m_huge(b, r, py):
    target = 5 * 1024 * 1024
    if r.random() < 0.5 and b:
        reps = max(1, target // max(1, len(b)))
        return b + b"\n" + (b + b"\n") * min(reps, 50_000)
    if py:
        unit = "def test_n{i}():\n    assert f({i}) == {i}\n\n"
    else:
        unit = "it('n{i}', () => {{ expect(f({i})).toBe({i}); }});\n"
    parts, size, i = [], 0, 0
    while size < target:
        s = unit.format(i=i)
        parts.append(s)
        size += len(s)
        i += 1
    return b + b"\n" + "".join(parts).encode()


def m_rename_tests(b, r, py):
    """Rename every test, as a codemod would."""
    if py:
        return re.sub(rb"def test_(\w+)", rb"def test_renamed_\1", b)
    return re.sub(rb"\b(it|test)\((['\"`])", rb"\1(\2renamed ", b)


def m_same_names(b, r, py):
    """Give every test one name, as `it('works')` everywhere."""
    if py:
        return re.sub(rb"def test_\w+", b"def test_works", b)
    return re.sub(rb"\b(it|test)\((['\"`])[^'\"`\n]*\2", rb"\1(\2works\2", b)


def m_newlines(b, r):
    out = bytearray()
    for ch in b:
        if ch == 10:
            out += r.choice([b"\n", b"\r\n", b"\r", b"\n"])
        else:
            out.append(ch)
    return bytes(out)


def m_bom(b, r):
    return b"\xef\xbb\xbf" + b if r.random() < 0.8 else b"\xef\xbb\xbf\xef\xbb\xbf" + b


def m_tabs(b, r):
    return b.replace(b"    ", b"\t") if r.random() < 0.5 else b.replace(b"  ", b"\t ")


def m_unicode(b, r, py):
    name = r.choice(["тест", "测试_名", "δοκιμή", "e\u0301t\u00e9", "\U0001F600", "\u202eevil", "ﬁ", "x\u200dy"])
    if py:
        ins = f"\ndef test_{name.replace(chr(0x1F600), 'smile')}():\n    assert 'ü{name}' == 'ü{name}'\n"
    else:
        ins = f"\nit('{name} ü \\u{{1F600}}', () => {{ const {name.replace(chr(0x1F600), 'smile').replace(chr(0x202e), '')} = 1; expect('{name}').toBe('{name}'); }});\n"
    return at_random_line(b, r, ins.encode("utf-8"))


def m_unterminated(b, r, py):
    choices = ["'abc", '"abc', '"""abc', "f'{x", "b'"] if py else ["'abc", '"abc', "`abc ${x", "`abc", "/* abc", "/re", "<div>"]
    return at_random(b, r, r.choice(choices).encode())


def m_tokens(b, r, py):
    if py:
        toks = ["@pytest.mark.skip\n", "@pytest.mark.skipif(True, reason='x')\n", "@pytest.mark.xfail\n",
                "    assert True\n", "    return\n", "    pytest.skip('x')\n", "    self.skipTest('x')\n",
                "@unittest.skip('x')\n", "    assert\n", "assert ", "    raise unittest.SkipTest\n",
                "@pytest.mark.parametrize('a', [])\n", "@pytest.mark.parametrize('a,b', [(1,)])\n"]
        return at_random_line(b, r, r.choice(toks).encode().rstrip(b"\n"))
    toks = [".skip", ".only", ".todo", ".each", ".each([])", ".each``", "x", "f", "test.skip(", "it.only(",
            "describe.skip(", "expect(", ").toBe(", ".not", ".resolves", "return;", "assert(", "assert.ok(",
            "it.each`\n a | b\n ${1} | ${2}\n`(", "test.concurrent.only.each([[1]])(", "fit(", "xdescribe(",
            # Go, Rust and Java
            "t.Skip()\n", "assert.Equal(t, ", "require.NoError(t, ", "t.Run(\"x\", func(t *testing.T) {",
            "#[ignore]\n", "#[test]\n", "#[should_panic]\n", "#[case(1)]\n", "assert_eq!(", "#[cfg(any())]\n",
            "@Disabled\n", "@Test\n", "@ParameterizedTest\n@CsvSource({\"a\"})\n", "assertEquals(", "assertThat("]
    t = r.choice(toks).encode()
    # Prefer a spot right after a test-like word.
    hits = [m.end() for m in re.finditer(rb"\b(it|test|describe|expect|assert)\b", b)]
    if hits and r.random() < 0.7:
        i = r.choice(hits)
        return b[:i] + t + b[i:]
    return at_random(b, r, t)


def mutate(b, r, py, names):
    """Apply 1 to 3 mutations. Huge and deep ones at most once each."""
    simple = [m_delete_lines, m_dup_lines, m_swap_lines, m_truncate, m_random_bytes, m_nul, m_ctrl,
              m_invalid_utf8, m_newlines, m_bom, m_tabs]
    lang = [m_unicode, m_unterminated, m_tokens, m_tokens, m_tokens, m_rename_tests, m_same_names]
    heavy = [m_long_line, m_deep, m_deep, m_deep, m_huge]
    did_heavy = False
    for _ in range(r.randint(1, 3)):
        roll = r.random()
        if roll < 0.18 and not did_heavy:
            f = r.choice(heavy)
            did_heavy = True
        elif roll < 0.55:
            f = r.choice(lang)
        else:
            f = r.choice(simple)
        b = f(b, r, py) if f in (m_deep, m_huge, m_unicode, m_unterminated, m_tokens, m_rename_tests, m_same_names) else f(b, r)
        names.append(f.__name__[2:])
    return b


UNICODE_DIRS = ["tést", "测试", "пакет", "a b", "x#y"]


def build_case(seed, r):
    """Mutated copy of a seed: (files {path: (before, after)}, list of mutation names)."""
    names = []
    files = {}
    rename = r.random() < 0.05
    for path, (b, a) in seed["files"].items():
        if rename and is_test_file(path):
            path = r.choice(UNICODE_DIRS) + "/" + path
        py = path.endswith(".py")
        if is_test_file(path) and b and a is not None and r.random() < 0.03:
            # Both sides of a large file: the same base grown to about 1.5 MB, then changed.
            b = (b + b"\n") * max(1, 1_500_000 // len(b))
            a = mutate(b, r, py, names)
            names.append("huge_both")
        elif is_test_file(path):
            which = r.random()
            if a is not None and (which < 0.75 or b is None):
                a = mutate(a, r, py, names)
            elif b is not None:
                b = mutate(b, r, py, names)
                if a is not None and r.random() < 0.3:
                    a = mutate(a, r, py, names)
        files[path] = (b, a)
    return files, names


def write_case(dirpath, files):
    for side, idx in (("before", 0), ("after", 1)):
        (dirpath / side).mkdir(parents=True, exist_ok=True)
        for path, pair in files.items():
            data = pair[idx]
            if data is None:
                continue
            p = dirpath / side / path
            p.parent.mkdir(parents=True, exist_ok=True)
            p.write_bytes(data)


# ---------------------------------------------------------------- checks

def check_output(fmt, code, out, err):
    problems = []
    if code == "timeout":
        problems.append("hang: " + err)
    if code in CRASH_CODES or (isinstance(code, int) and code not in (0, 1, 2)):
        problems.append(f"crash exit {code}")
    if "panicked" in err:
        problems.append("panic: " + err.strip().splitlines()[0][:300])
    if code == 2:
        problems.append("tool error (exit 2): " + err.strip()[:300])
    if code in (0, 1) and fmt in ("json", "sarif"):
        try:
            v = json.loads(out)
        except ValueError as e:
            problems.append(f"{fmt} output is not valid JSON: {e}")
        else:
            if fmt == "json" and (code == 1) != bool(v.get("findings")):
                problems.append(f"exit {code} but {len(v.get('findings', []))} findings in JSON")
    # JSON escapes C0 controls itself (json.loads above rejects raw ones); SARIF messages and
    # Markdown are read by people, so no raw control character of any kind may reach them.
    if code in (0, 1) and fmt in ("sarif", "markdown"):
        m = RAW_CTRL.search(out)
        if m:
            problems.append(f"{fmt} output holds raw control character {m.group()!r} at {m.start()}")
    return problems


class Gate:
    """Lets runs share the machine, or one run have it alone (the re-run of a timeout)."""

    def __init__(self):
        self.cv = threading.Condition()
        self.active = 0
        self.solo = False

    def enter(self, solo=False):
        with self.cv:
            while self.solo:
                self.cv.wait()
            if solo:
                self.solo = True
                while self.active:
                    self.cv.wait()
            else:
                self.active += 1

    def leave(self, solo=False):
        with self.cv:
            if solo:
                self.solo = False
            else:
                self.active -= 1
            self.cv.notify_all()


def run_one(exe, case_dir, fmt, timeout):
    t0 = time.perf_counter()
    try:
        p = subprocess.run([exe, "compare", str(case_dir / "before"), str(case_dir / "after"), "--format", fmt],
                           capture_output=True, timeout=timeout)
        code, out, err = p.returncode, p.stdout.decode("utf-8", "replace"), p.stderr.decode("utf-8", "replace")
    except subprocess.TimeoutExpired:
        code, out, err = "timeout", "", f"no exit within {timeout}s"
    return code, out, err, time.perf_counter() - t0


# ---------------------------------------------------------------- main

def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    default_exe = ROOT / "target" / "release" / ("greenwash.exe" if os.name == "nt" else "greenwash")
    ap.add_argument("--exe", default=str(default_exe))
    ap.add_argument("--runs", type=int, default=3000)
    ap.add_argument("--jobs", type=int, default=max(1, (os.cpu_count() or 2) - 2))
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--timeout", type=float, default=10.0)
    ap.add_argument("--repo", action="append", default=[], help="git checkout to sample test files from (repeatable)")
    ap.add_argument("--rev", default="HEAD")
    ap.add_argument("--per-repo", type=int, default=15)
    ap.add_argument("--out", default=None, help="folder for failures and summary.json (default: a temp folder)")
    ap.add_argument("--keep-slow", type=float, default=2.0, help="also save cases slower than this many seconds")
    args = ap.parse_args()

    rng = random.Random(args.seed)
    dev = ROOT / "fixtures" / "dev"
    seeds = fixture_seeds(dev)
    for repo in args.repo:
        seeds += repo_seeds(repo, args.rev, args.per_repo, rng)
    out_dir = Path(args.out) if args.out else Path(tempfile.mkdtemp(prefix="greenwash-fuzz-"))
    out_dir.mkdir(parents=True, exist_ok=True)
    work = Path(tempfile.mkdtemp(prefix="gw-fuzz-work-", dir=out_dir))
    print(f"{len(seeds)} seeds, {args.runs} runs, {args.jobs} jobs, exe {args.exe}, out {out_dir}", flush=True)

    plan = []
    for n in range(args.runs):
        r = random.Random(rng.random())
        plan.append((n, rng.choice(seeds), r))

    lock = threading.Lock()
    gate = Gate()
    stats = {"runs": 0, "exit": {}, "failures": 0, "by_mutation": {}, "slow": [], "slow_under_load": []}
    times = []

    def job(item):
        n, seed, r = item
        files, names = build_case(seed, r)
        fmt = r.choice(FORMATS)
        case_dir = work / f"c{n}"
        write_case(case_dir, files)
        gate.enter()
        try:
            code, out, err, dt = run_one(args.exe, case_dir, fmt, args.timeout)
        finally:
            gate.leave()
        loaded = None
        if code == "timeout":
            loaded = dt
            gate.enter(solo=True)
            try:
                code, out, err, dt = run_one(args.exe, case_dir, fmt, args.timeout)
            finally:
                gate.leave(solo=True)
        problems = check_output(fmt, code, out, err)
        size = max((len(x) for pair in files.values() for x in pair if x is not None), default=0)
        with lock:
            stats["runs"] += 1
            stats["exit"][str(code)] = stats["exit"].get(str(code), 0) + 1
            for m in set(names):
                stats["by_mutation"][m] = stats["by_mutation"].get(m, 0) + 1
            times.append(dt)
            rec = {"run": n, "seed": seed["name"], "mutations": names, "format": fmt, "exit": code,
                   "seconds": round(dt, 3), "largest_file_bytes": size}
            if loaded is not None and code != "timeout":
                rec["timed_out_under_load_after"] = round(loaded, 3)
                stats["slow_under_load"].append(rec)
            keep = bool(problems) or dt >= args.keep_slow
            if dt >= args.keep_slow:
                stats["slow"].append(rec)
            if problems:
                stats["failures"] += 1
                rec["problems"] = problems
                rec["stderr"] = err[-4000:]
                print(f"FAIL run {n} {seed['name']} {names} {fmt}: {problems}", flush=True)
            if stats["runs"] % 250 == 0:
                print(f"{stats['runs']}/{args.runs} runs, {stats['failures']} failures", flush=True)
        if keep:
            dest = out_dir / (f"fail-{n}" if problems else f"slow-{n}")
            shutil.rmtree(dest, ignore_errors=True)
            shutil.move(str(case_dir), str(dest))
            (dest / "meta.json").write_text(json.dumps(rec, indent=1, ensure_ascii=False), encoding="utf-8")
        else:
            shutil.rmtree(case_dir, ignore_errors=True)

    with cf.ThreadPoolExecutor(args.jobs) as ex:
        for f in cf.as_completed([ex.submit(job, it) for it in plan]):
            f.result()
    shutil.rmtree(work, ignore_errors=True)

    times.sort()
    stats["seconds"] = {"median": round(times[len(times) // 2], 3), "p95": round(times[int(len(times) * 0.95)], 3),
                        "max": round(times[-1], 3)} if times else {}
    stats["slow"].sort(key=lambda x: -x["seconds"])
    (out_dir / "summary.json").write_text(json.dumps(stats, indent=1, ensure_ascii=False), encoding="utf-8")
    print(json.dumps({k: stats[k] for k in ("runs", "exit", "failures", "seconds")}))
    print(f"{len(stats['slow'])} runs took >= {args.keep_slow}s, {len(stats['slow_under_load'])} timed out only "
          f"under load (in time when run alone); details in {out_dir / 'summary.json'}")
    return 1 if stats["failures"] else 0


if __name__ == "__main__":
    sys.exit(main())
