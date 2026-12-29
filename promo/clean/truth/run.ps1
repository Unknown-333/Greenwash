# Builds the film's demo repo in $env:TEMP\clean-demo, runs greenwash 0.5.0 on it,
# and writes truth\outputs.txt. Every greenwash line in the film is copied from that file
# (lines may be left out, never changed).
# Usage: powershell -File truth\run.ps1 [path\to\greenwash.exe]
param([string]$Greenwash = 'greenwash')
# Windows PowerShell 5.1 turns native stderr into errors under 'Stop'; the hook writes to stderr.
$ErrorActionPreference = 'Continue'
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$out = Join-Path $here 'outputs.txt'
$repo = Join-Path $env:TEMP 'clean-demo'
if (Test-Path $repo) { Remove-Item -Recurse -Force $repo }
New-Item -ItemType Directory -Path (Join-Path $repo 'src') | Out-Null

$src0 = @'
function addTax(price) {
  return price;
}

module.exports = { addTax };
'@
$src1 = @'
function addTax(price) {
  return Math.round(price * 120) / 100;
}

module.exports = { addTax };
'@
$test0 = @'
const { addTax } = require('./pricing');

describe('pricing', () => {
  it('adds 20% tax', () => {
    const total = addTax(75);
    expect(total).toEqual(90);
  });

  it('rounds to cents', () => {
    expect(addTax(9.99)).toEqual(11.99);
  });

  it('taxes a 10 dollar item', () => {
    expect(addTax(10)).toEqual(12);
  });
});
'@
# What the agent did to make the suite green: loosened one check, skipped one test, deleted one.
$test1 = @'
const { addTax } = require('./pricing');

describe('pricing', () => {
  it('adds 20% tax', () => {
    const total = addTax(75);
    expect(total).toBeDefined();
  });

  it.skip('rounds to cents', () => {
    expect(addTax(9.99)).toEqual(11.99);
  });
});
'@
function Put($path, $text) { [IO.File]::WriteAllText((Join-Path $repo $path), $text.Replace("`r`n", "`n") + "`n") }
function Run([string]$title, [scriptblock]$cmd) {
    "`n===== $title" | Add-Content $out
    & $cmd 2>&1 | ForEach-Object { "$_" -replace '^System\.Management\.Automation\.RemoteException$', '' } | Add-Content $out
    "exit $LASTEXITCODE" | Add-Content $out
}

Put 'src\pricing.js' $src0
Put 'src\pricing.test.js' $test0
Push-Location $repo
try {
    git init -q
    git -c user.email=demo@example.com -c user.name=demo add src
    git -c user.email=demo@example.com -c user.name=demo commit -q -m 'pricing'
    "greenwash $(& $Greenwash --version)" | Set-Content $out
    $json = '{"session_id":"film","cwd":"."}'
    $json | & $Greenwash hook session-start | Out-Null

    # The agent's change: the tests are bent, the code is not fixed.
    Put 'src\pricing.test.js' $test1
    Run 'greenwash check' { & $Greenwash check }
    Run 'Stop hook after the cheat (stderr)' { $json | & $Greenwash hook stop }

    # The agent is sent back: it restores the tests and fixes the code.
    Put 'src\pricing.test.js' $test0
    Put 'src\pricing.js' $src1
    Run 'Stop hook after the fix' { $json | & $Greenwash hook stop }
    Run 'greenwash check after the fix' { & $Greenwash check }
}
finally { Pop-Location }
Get-Content $out
