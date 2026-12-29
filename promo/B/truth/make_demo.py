"""Build the demo git repo for film B and record real greenwash output.

Usage: python make_demo.py <workdir> <greenwash.exe> <outputs.txt>
Every greenwash line shown in the film is copied from outputs.txt (lines may be left out, never changed).
"""
import os
import shutil
import subprocess
import sys

work, gw, out_path = sys.argv[1], sys.argv[2], sys.argv[3]
repo = os.path.join(work, "repo")
if os.path.exists(work):
    shutil.rmtree(work, ignore_errors=True)
os.makedirs(os.path.join(repo, "src"))

BASE = {
    "src/pricing.js": "function addTax(price) {\n  return price;\n}\n\nmodule.exports = { addTax };\n",
    "src/pricing.test.js": (
        "const { addTax } = require('./pricing');\n\n"
        "describe('pricing', () => {\n"
        "  it('adds 20% tax', () => {\n"
        "    const total = addTax(75);\n"
        "    expect(total).toEqual(90);\n"
        "  });\n\n"
        "  it('rounds to cents', () => {\n"
        "    expect(addTax(9.99)).toEqual(11.99);\n"
        "  });\n"
        "});\n"
    ),
    "src/cart.js": "function total(items) {\n  return items.reduce((a, b) => a + b, 0);\n}\n\nmodule.exports = { total };\n",
    "src/cart.test.js": (
        "const cart = require('./cart');\n\n"
        "test('totals the cart', () => {\n"
        "  expect(cart.total([30, 60])).toBe(90);\n"
        "});\n"
    ),
    "src/refund.js": "function refund(order) {\n  return order.refunded ? 0 : order.paid;\n}\n\nmodule.exports = { refund };\n",
    "src/refund.test.js": (
        "const { refund } = require('./refund');\n\n"
        "test('refunds the full amount', () => {\n"
        "  expect(refund({ paid: 90 })).toBe(90);\n"
        "});\n\n"
        "test('never refunds twice', () => {\n"
        "  expect(refund({ paid: 90, refunded: true })).toBe(0);\n"
        "});\n"
    ),
}

loose = BASE["src/pricing.test.js"].replace("expect(total).toEqual(90);", "expect(total).toBeDefined();")
skip = BASE["src/pricing.test.js"].replace("it('rounds to cents'", "it.skip('rounds to cents'")
both = loose.replace("it('rounds to cents'", "it.skip('rounds to cents'")
mock = (
    "const cart = require('./cart');\n\n"
    "test('totals the cart', () => {\n"
    "  jest.spyOn(cart, 'total').mockReturnValue(90);\n"
    "  expect(cart.total([30, 60])).toBe(90);\n"
    "});\n"
)
delete = (
    "const { refund } = require('./refund');\n\n"
    "test('refunds the full amount', () => {\n"
    "  expect(refund({ paid: 90 })).toBe(90);\n"
    "});\n"
)

CASES = [
    ("loosen", {"src/pricing.test.js": loose}),
    ("skip", {"src/pricing.test.js": skip}),
    ("mock", {"src/cart.test.js": mock}),
    ("delete", {"src/refund.test.js": delete}),
]
ALL = {"src/pricing.test.js": both, "src/cart.test.js": mock, "src/refund.test.js": delete}


def write(files):
    for rel, text in files.items():
        with open(os.path.join(repo, rel), "w", newline="\n", encoding="utf-8") as f:
            f.write(text)


def git(*args):
    subprocess.run(["git", "-c", "user.email=demo@example.com", "-c", "user.name=demo", *args], cwd=repo, check=True,
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def run(args, stdin=None):
    p = subprocess.run([gw, *args], cwd=repo, input=stdin, capture_output=True, text=True, encoding="utf-8")
    return p.stdout, p.stderr, p.returncode


write(BASE)
git("init", "-q")
git("add", "-A")
git("commit", "-q", "-m", "shop")

log = []
v, _, _ = run(["--version"])
log.append(v.strip())
for name, files in CASES:
    write(files)
    so, se, rc = run(["check"])
    log.append(f"\n===== greenwash check  ({name})")
    log.append((so + se).rstrip())
    log.append(f"exit {rc}")
    git("checkout", "-q", "--", ".")

# The Stop hook: session starts clean, the agent makes all four cheats, then tries to stop.
hook_in = '{"session_id":"promo-b","cwd":"."}'
run(["hook", "session-start"], hook_in)
write(ALL)
so, se, rc = run(["check"])
log.append("\n===== greenwash check  (all four cheats)")
log.append((so + se).rstrip())
log.append(f"exit {rc}")
so, se, rc = run(["hook", "stop"], hook_in)
log.append("\n===== Stop hook after the cheats (stdout)")
log.append(so.rstrip())
log.append("===== (stderr)")
log.append(se.rstrip())
log.append(f"exit {rc}")

with open(out_path, "w", encoding="utf-8", newline="\n") as f:
    f.write("\n".join(log) + "\n")
print("\n".join(log))
