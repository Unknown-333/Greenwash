# Install greenwash on Windows (x64).
#
#   irm https://raw.githubusercontent.com/Unknown-333/Greenwash/main/install.ps1 | iex
#
# Environment variables:
#   GREENWASH_VERSION         release tag to install, for example v0.1.1 (default: the latest release)
#   GREENWASH_INSTALL_DIR     folder for greenwash.exe (default: %LOCALAPPDATA%\Programs\greenwash)
#   GREENWASH_NO_MODIFY_PATH  set to 1 to leave your PATH unchanged
#
# Works on Windows PowerShell 5.1 and PowerShell 7. The download is checked against the
# release's .sha256 file before anything is installed.

function Get-GreenwashLatestTag {
    $repo = 'Unknown-333/Greenwash'
    try {
        $rel = Invoke-RestMethod -UseBasicParsing -Uri "https://api.github.com/repos/$repo/releases/latest"
        if ($rel.tag_name) { return [string]$rel.tag_name }
    } catch {
        # Usually the API rate limit. The releases/latest page redirects to the tag instead.
    }
    $req = [System.Net.HttpWebRequest]::Create("https://github.com/$repo/releases/latest")
    $req.AllowAutoRedirect = $false
    $req.Method = 'HEAD'
    $req.UserAgent = 'greenwash-install.ps1'
    $resp = $null
    try {
        $resp = $req.GetResponse()
        $location = $resp.Headers['Location']
    } catch [System.Net.WebException] {
        if ($_.Exception.Response) { $location = $_.Exception.Response.Headers['Location'] } else { throw }
    } finally {
        if ($resp) { $resp.Close() }
    }
    if ($location -match '/releases/tag/([^/?#]+)') { return $Matches[1] }
    throw "could not find the latest greenwash release. Set GREENWASH_VERSION, for example: `$env:GREENWASH_VERSION = 'v0.1.1'"
}

# Returns the new PATH value with $Dir appended, or $null when $Dir is already on it.
function Get-GreenwashNewPath([string]$OldPath, [string]$Dir) {
    $want = $Dir.TrimEnd('\')
    $entries = @($OldPath -split ';' | Where-Object { $_.Trim() -ne '' })
    foreach ($e in $entries) {
        $have = [Environment]::ExpandEnvironmentVariables($e.Trim()).TrimEnd('\')
        if ($have -ieq $want) { return $null }
    }
    return (@($entries) + $Dir) -join ';'
}

function Install-Greenwash {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'   # Invoke-WebRequest is very slow with the progress bar on 5.1
    # GitHub needs TLS 1.2. Windows PowerShell 5.1 on older .NET may not offer it; 0 is
    # SystemDefault, which already does, and narrowing it would turn TLS 1.3 off.
    $tls = [Net.ServicePointManager]::SecurityProtocol
    if ([int]$tls -ne 0 -and -not ($tls -band [Net.SecurityProtocolType]::Tls12)) {
        [Net.ServicePointManager]::SecurityProtocol = $tls -bor [Net.SecurityProtocolType]::Tls12
    }

    if ($PSVersionTable.PSVersion.Major -lt 5) {
        throw "greenwash's installer needs PowerShell 5.1 or newer (this is $($PSVersionTable.PSVersion))."
    }
    if (-not [Environment]::Is64BitOperatingSystem) {
        throw 'greenwash has a Windows build for 64-bit Windows only.'
    }

    $tag = $env:GREENWASH_VERSION
    if ([string]::IsNullOrWhiteSpace($tag)) {
        $tag = Get-GreenwashLatestTag
    } else {
        $tag = $tag.Trim()
        if ($tag -notmatch '^v') { $tag = "v$tag" }
    }

    $dir = $env:GREENWASH_INSTALL_DIR
    if ([string]::IsNullOrWhiteSpace($dir)) { $dir = Join-Path $env:LOCALAPPDATA 'Programs\greenwash' }
    $dir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($dir.Trim())

    $target = 'x86_64-pc-windows-msvc'
    $name = "greenwash-$tag-$target"
    $url = "https://github.com/Unknown-333/Greenwash/releases/download/$tag/$name.zip"

    $tmp = Join-Path ([IO.Path]::GetTempPath()) ('greenwash-install-' + [Guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $tmp | Out-Null
    try {
        Write-Host "greenwash: downloading $url"
        $zip = Join-Path $tmp "$name.zip"
        $sumFile = "$zip.sha256"
        try {
            Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $zip
            Invoke-WebRequest -UseBasicParsing -Uri "$url.sha256" -OutFile $sumFile
        } catch {
            throw "download failed: $($_.Exception.Message.TrimEnd('.')). Check that release $tag exists: https://github.com/Unknown-333/Greenwash/releases"
        }

        $want = ([IO.File]::ReadAllText($sumFile).Trim() -split '\s+')[0]
        $got = (Get-FileHash -Algorithm SHA256 -Path $zip).Hash
        if ($want -notmatch '^[0-9a-fA-F]{64}$' -or $got -ine $want) {
            throw "checksum mismatch for $name.zip (expected $want, got $got). Nothing was installed."
        }
        Write-Host 'greenwash: checksum OK'

        Expand-Archive -Path $zip -DestinationPath $tmp -Force
        $exe = Join-Path $tmp "$name\greenwash.exe"
        if (-not (Test-Path -LiteralPath $exe)) {
            $found = Get-ChildItem -Path $tmp -Recurse -Filter 'greenwash.exe' | Select-Object -First 1
            if (-not $found) { throw "greenwash.exe is not in $name.zip" }
            $exe = $found.FullName
        }

        New-Item -ItemType Directory -Force -Path $dir | Out-Null
        $dest = Join-Path $dir 'greenwash.exe'
        try {
            Copy-Item -LiteralPath $exe -Destination $dest -Force
        } catch {
            throw "cannot write $dest ($($_.Exception.Message)). If greenwash is running, close it and try again."
        }
    } finally {
        Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue
    }

    $version = (& $dest --version) -join ' '
    Write-Host "greenwash: installed $version to $dest"

    if ($env:GREENWASH_NO_MODIFY_PATH -eq '1') {
        Write-Host 'greenwash: GREENWASH_NO_MODIFY_PATH=1, so PATH was not changed.'
        Write-Host "greenwash: add $dir to PATH yourself, or run $dest"
    } else {
        $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $true)
        try {
            # Read the raw value so entries such as %USERPROFILE%\bin stay unexpanded.
            $old = [string]$key.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
            $new = Get-GreenwashNewPath $old $dir
            if ($null -eq $new) {
                Write-Host "greenwash: $dir is already on your user PATH."
            } else {
                $key.SetValue('Path', $new, [Microsoft.Win32.RegistryValueKind]::ExpandString)
                # Setting a user variable through .NET tells Windows the environment changed,
                # so terminals opened from now on see the new PATH.
                [Environment]::SetEnvironmentVariable('GREENWASH_INSTALL_TMP', '1', 'User')
                [Environment]::SetEnvironmentVariable('GREENWASH_INSTALL_TMP', $null, 'User')
                Write-Host "greenwash: added $dir to your user PATH. Open a new terminal to use it."
            }
        } finally {
            $key.Close()
        }
        if ($null -ne (Get-GreenwashNewPath $env:Path $dir)) { $env:Path = "$env:Path;$dir" }
    }

    $first = Get-Command greenwash -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($first -and ($first.Source -ine $dest)) {
        Write-Host "greenwash: note: 'greenwash' in this terminal runs $($first.Source), which comes earlier on PATH."
    }
}

# A script block knows the file it was written in; text run through `iex` has none.
$greenwashScriptFile = ({}).File
try {
    Install-Greenwash
} catch {
    Write-Host "greenwash: install failed: $($_.Exception.Message)" -ForegroundColor Red
    $global:LASTEXITCODE = 1
    # `exit` would close the window when the script runs through `irm ... | iex`.
    if ($greenwashScriptFile) { exit 1 }
}
