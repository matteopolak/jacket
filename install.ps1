# Installs Jacket, the Jai toolchain (jacket, jaic, jailsp, jailint, jaifmt) from a GitHub release of
# https://github.com/matteopolak/jacket, verified against the release's SHA256SUMS:
#
#   irm https://jacket.matteopolak.com/install.ps1 | iex
#
# Environment:
#   JAI_VERSION      release to install, e.g. 0.4.0 or v0.4.0 (default: the latest release)
#   JAI_INSTALL_DIR  where releases are unpacked (default: %LOCALAPPDATA%\Programs\jai)
#   JAI_BASE_URL     where release assets are fetched from, as <base>/v<version>/<asset> (default:
#                    https://github.com/matteopolak/jacket/releases/download). For mirrors and for
#                    testing against local archives with a file:// URL; needs JAI_VERSION.
#
# Each version is unpacked into <dir>\<version>; <dir>\current is a directory junction to the
# installed one and is the folder added to the user PATH. Running it again installs the
# requested (or latest) version, moves the junction and removes the versions it installed before.
# See docs/tools/install.md.

& {
    $ErrorActionPreference = 'Stop'
    # Windows PowerShell 5.1: the progress bar slows downloads down a lot, and TLS 1.2 is opt-in.
    $ProgressPreference = 'SilentlyContinue'
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    $repo = 'matteopolak/jacket'

    $arch = $null
    try { $arch = [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString() } catch { }
    if (-not $arch) { $arch = $env:PROCESSOR_ARCHITECTURE }
    switch -regex ($arch) {
        '^(X64|AMD64)$' { $platform = 'windows-x64' }
        '^ARM64$' { $platform = 'windows-arm64' }
        default { throw "There is no prebuilt Jai toolchain for Windows on $arch; see https://github.com/$repo/blob/main/docs/tools/install.md" }
    }

    $version = "$env:JAI_VERSION".Trim()
    if ($version.StartsWith('v')) { $version = $version.Substring(1) }
    $defaultBase = "https://github.com/$repo/releases/download"
    $baseUrl = if ($env:JAI_BASE_URL) { "$env:JAI_BASE_URL".TrimEnd('/') } else { $defaultBase }
    if (-not $version -or $version -eq 'latest') {
        if ($baseUrl -ne $defaultBase) { throw 'JAI_BASE_URL needs JAI_VERSION' }
        # The /releases/latest page redirects to /releases/tag/v<version>; unlike the API, no
        # rate limit applies.
        $request = [Net.WebRequest]::Create("https://github.com/$repo/releases/latest")
        $request.Method = 'HEAD'
        $request.AllowAutoRedirect = $false
        $request.UserAgent = 'jai-install.ps1'
        $response = $request.GetResponse()
        $location = "$($response.Headers['Location'])"
        $response.Close()
        if ($location -notmatch '/releases/tag/v?([^/]+)$') { throw "Could not find the latest release of $repo (got '$location'); set JAI_VERSION" }
        $version = $Matches[1]
    }
    if ($version -notmatch '^[0-9A-Za-z.-]+$') { throw "JAI_VERSION '$version' is not a version like 0.4.0" }

    $installDir = if ($env:JAI_INSTALL_DIR) { $env:JAI_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA 'Programs\jai' }
    # Absolute, for the junction, the user PATH and the comparisons below.
    $installDir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($installDir)
    $root = "jacket-$platform"
    $archive = "$root.zip"
    $base = "$baseUrl/v$version"
    $tmp = Join-Path ([IO.Path]::GetTempPath()) ("jai-install-" + [Guid]::NewGuid())
    New-Item -ItemType Directory -Force $tmp | Out-Null
    try {
        Write-Host "Downloading jai $version ($archive)"
        foreach ($asset in @('SHA256SUMS', $archive)) {
            if ($base.StartsWith('file://')) { # only reachable through JAI_BASE_URL
                Copy-Item ([Uri]"$base/$asset").LocalPath (Join-Path $tmp $asset)
            } else {
                Invoke-WebRequest -UseBasicParsing "$base/$asset" -OutFile (Join-Path $tmp $asset)
            }
        }
        $expected = $null
        foreach ($line in Get-Content (Join-Path $tmp 'SHA256SUMS')) {
            $fields = $line -split '\s+', 2
            if ($fields.Count -eq 2 -and $fields[1].TrimStart('*') -eq $archive) { $expected = $fields[0].ToLowerInvariant() }
        }
        if (-not $expected) { throw "SHA256SUMS of $version has no entry for $archive" }
        $actual = (Get-FileHash -Algorithm SHA256 (Join-Path $tmp $archive)).Hash.ToLowerInvariant()
        if ($actual -ne $expected) { throw "checksum mismatch for ${archive}: expected $expected, got $actual" }
        Write-Host "Verified SHA-256 $actual"

        Add-Type -AssemblyName System.IO.Compression.FileSystem
        $unpack = Join-Path $tmp 'unpack'
        [IO.Compression.ZipFile]::ExtractToDirectory((Join-Path $tmp $archive), $unpack)
        $unpacked = Join-Path $unpack $root
        foreach ($tool in 'jacket', 'jaic', 'jailsp', 'jailint', 'jaifmt') {
            if (-not (Test-Path (Join-Path $unpacked "$tool.exe"))) { throw "jai $version has no $tool; install a newer release" }
        }

        New-Item -ItemType Directory -Force $installDir | Out-Null
        $target = Join-Path $installDir $version
        $current = Join-Path $installDir 'current'
        # The new toolchain goes beside the old one first, and nothing is deleted before `current`
        # points at it: a running jailsp keeps its folder from being moved or deleted.
        $staged = "$target.new"
        # A name of its own: an earlier one may still hold a running program.
        $old = "$target.$([Guid]::NewGuid().ToString('N')).old"
        if (Test-Path $staged) { Remove-Item -Recurse -Force $staged }
        Move-Item $unpacked $staged
        if (Test-Path $target) {
            try { [IO.Directory]::Move($target, $old) }
            catch {
                Remove-Item -Recurse -Force $staged
                throw "could not replace $target, so nothing was changed; close the editors and programs running from it and run this again ($_)"
            }
        }
        try {
            [IO.Directory]::Move($staged, $target)
            # Removing a junction never touches the folder it points to.
            if (Test-Path $current) { (Get-Item $current -Force).Delete() }
            New-Item -ItemType Junction -Path $current -Target $target | Out-Null
        } catch {
            if (Test-Path $old) {
                if (Test-Path $target) { [IO.Directory]::Move($target, $staged) }
                [IO.Directory]::Move($old, $target)
                if (-not (Test-Path $current)) { New-Item -ItemType Junction -Path $current -Target $target | Out-Null }
            }
            throw
        }
        # Versions installed by earlier runs. One with a program still running stays for the next run.
        Get-ChildItem -Directory $installDir | Where-Object {
            $_.Name -match '^[0-9]' -and $_.FullName -ne $target -and
            ($_.Name -match '\.(old|new)$' -or (Test-Path (Join-Path $_.FullName 'jaic.exe')))
        } | ForEach-Object {
            $previous = $_.FullName
            try {
                # Moving is all or nothing, where deleting in place would leave half a toolchain.
                $doomed = if ($previous -match '\.old$') { $previous } else { "$previous.$([Guid]::NewGuid().ToString('N')).old" }
                if ($doomed -ne $previous) { [IO.Directory]::Move($previous, $doomed) }
                Remove-Item -Recurse -Force $doomed
                Write-Host "Removed the previous version in $previous"
            } catch {
                Write-Host "Left $previous in place while a program in it is running; the next install removes it."
            }
        }
    } finally {
        Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
    }

    Write-Host "Installed jai $version into $target"
    # Read and written through the registry, unexpanded and with its type, so that entries such as
    # %USERPROFILE%\bin stay as they are.
    $environment = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $true)
    $userPath = [string]$environment.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
    $kind = if ($environment.GetValueNames() -contains 'Path') { $environment.GetValueKind('Path') } else { [Microsoft.Win32.RegistryValueKind]::ExpandString }
    $entries = @($userPath -split ';' | Where-Object { $_ })
    if (@($entries | ForEach-Object { [Environment]::ExpandEnvironmentVariables($_) }) -notcontains $current) {
        $environment.SetValue('Path', (($entries + $current) -join ';'), $kind)
        # A registry write tells no one; setting and removing a variable makes Explorer read the environment again.
        [Environment]::SetEnvironmentVariable('JAI_PATH_CHANGED', '1', 'User')
        [Environment]::SetEnvironmentVariable('JAI_PATH_CHANGED', $null, 'User')
        Write-Host "Added $current to your user PATH; open a new terminal to use jacket, jaic, jailsp, jailint and jaifmt."
    }
    $environment.Close()
    if (($env:Path -split ';') -notcontains $current) { $env:Path = "$env:Path;$current" }
    Write-Host 'Try it: jaic hello.jai -interp'
    Write-Host 'Generating C bindings also needs libclang, LLVM 21 or newer: winget install LLVM.LLVM'
}
