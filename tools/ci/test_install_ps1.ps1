# install.ps1 against stub toolchains in release-shaped zips, served through JAI_BASE_URL=file:///...
# (the Windows counterpart of tools/ci/test_install_sh.py). Needs no published release.
#
#   powershell -File tools/ci/test_install_ps1.ps1     # from the repository root; Windows PowerShell 5.1 or 7
$ErrorActionPreference = 'Stop'
$temp = if ($env:RUNNER_TEMP) { $env:RUNNER_TEMP } else { [IO.Path]::GetTempPath() }
$base = Join-Path $temp ('install-ps1-' + [guid]::NewGuid().ToString('N'))
$root = Join-Path $base 'release'
$script = Join-Path $PSScriptRoot '..\..\install.ps1'

function Build($version, [switch]$Server) {
  $stage = Join-Path $base "stage-$version"
  $top = Join-Path $stage 'jacket-windows-x64'
  New-Item -ItemType Directory -Force (Join-Path $top 'stdlib\prelude') | Out-Null
  foreach ($tool in 'jacket', 'jaic', 'jailsp', 'jailint', 'jaifmt') { "stub $version" | Set-Content (Join-Path $top "$tool.exe") }
  # The code generation library jaic opens from beside its executable.
  "stub $version" | Set-Content (Join-Path $top 'jaic_backend.dll')
  # A program that keeps running, standing in for the language server.
  if ($Server) { Copy-Item (Join-Path $env:SystemRoot 'System32\PING.EXE') (Join-Path $top 'jailsp.exe') -Force }
  $dir = Join-Path $root "v$version"
  New-Item -ItemType Directory -Force $dir | Out-Null
  $zip = Join-Path $dir 'jacket-windows-x64.zip'
  Compress-Archive -Path $top -DestinationPath $zip -Force
  $hash = (Get-FileHash -Algorithm SHA256 $zip).Hash.ToLowerInvariant()
  "$hash  jacket-windows-x64.zip" | Set-Content (Join-Path $dir 'SHA256SUMS')
}

Build '9.0.1'
Build '9.0.2'
$env:JAI_BASE_URL = ([Uri]$root).AbsoluteUri
$env:JAI_INSTALL_DIR = Join-Path $base 'install'
$env:JAI_VERSION = '9.0.1'
Get-Content -Raw $script | Invoke-Expression
$env:JAI_VERSION = '9.0.2'
Get-Content -Raw $script | Invoke-Expression
if (-not (Test-Path (Join-Path $env:JAI_INSTALL_DIR '9.0.2\jaic.exe'))) { throw '9.0.2 was not installed' }
if (Test-Path (Join-Path $env:JAI_INSTALL_DIR '9.0.1')) { throw '9.0.1 was not removed by the upgrade' }
if (-not (Test-Path (Join-Path $env:JAI_INSTALL_DIR 'current\jaic.exe'))) { throw 'the current junction is broken' }
if (-not (Test-Path (Join-Path $env:JAI_INSTALL_DIR 'current\jaic_backend.dll'))) { throw 'the code generation library is not beside jaic.exe' }
# A damaged download is refused.
Add-Content (Join-Path $root 'v9.0.2\jacket-windows-x64.zip') 'damaged'
$rejected = $false
try { Get-Content -Raw $script | Invoke-Expression } catch { $rejected = "$_" -match 'checksum mismatch' }
if (-not $rejected) { throw 'a damaged archive was not rejected with a checksum error' }

# Every SHA256SUMS line format in tests/installers/vectors.json is accepted or refused the same way as by
# install.sh, the VS Code extension and the Neovim plugin.
$vectors = Get-Content -Raw (Join-Path $PSScriptRoot '..\..\tests\installers\vectors.json') | ConvertFrom-Json
Build '9.0.3'
$sumsDir = Join-Path $root 'v9.0.3'
$zipPath = Join-Path $sumsDir 'jacket-windows-x64.zip'
$hash = (Get-FileHash -Algorithm SHA256 $zipPath).Hash.ToLowerInvariant()
foreach ($case in $vectors.sha256sums_lines) {
  $line = $case.line.Replace('{hash}', $hash).Replace('{HASH}', $hash.ToUpperInvariant()).Replace('{asset}', 'jacket-windows-x64.zip')
  Set-Content (Join-Path $sumsDir 'SHA256SUMS') $line
  $env:JAI_VERSION = '9.0.3'
  Remove-Item -Recurse -Force $env:JAI_INSTALL_DIR -ErrorAction SilentlyContinue
  $accepted = $true
  try { Get-Content -Raw $script | Invoke-Expression } catch { $accepted = $false }
  if ($accepted -ne $case.accepted) { throw "SHA256SUMS case '$($case.name)': accepted=$accepted, expected $($case.accepted)" }
}
# A relative install folder keeps the version it just installed and links it with an absolute path.
Set-Location $base
$env:JAI_INSTALL_DIR = 'relative'
foreach ($version in '9.0.1', '9.0.2') {
  Build $version
  $env:JAI_VERSION = $version
  Get-Content -Raw $script | Invoke-Expression
}
$relative = Join-Path $base 'relative'
if (-not (Test-Path (Join-Path $relative '9.0.2\jaic.exe'))) { throw 'a relative install folder lost the new version' }
if (-not (Test-Path (Join-Path $relative 'current\jaic.exe'))) { throw 'a relative install folder left a broken junction' }

# Installing again while jailsp runs leaves a working install, and so does upgrading past it.
Build '9.0.4' -Server
Build '9.0.5'
$env:JAI_INSTALL_DIR = Join-Path $base 'running'
$env:JAI_VERSION = '9.0.4'
Get-Content -Raw $script | Invoke-Expression
$current = Join-Path $env:JAI_INSTALL_DIR 'current'
$server = Start-Process (Join-Path $current 'jailsp.exe') -ArgumentList '-n', '600', '127.0.0.1' -WindowStyle Hidden -PassThru
try {
  foreach ($version in '9.0.4', '9.0.4', '9.0.5') {
    $env:JAI_VERSION = $version
    Get-Content -Raw $script | Invoke-Expression
    foreach ($file in 'jacket.exe', 'jaic.exe', 'jailsp.exe', 'jaic_backend.dll') {
      if (-not (Test-Path (Join-Path $current $file))) { throw "installing $version while jailsp runs left no $file" }
    }
  }
  if ($server.HasExited) { throw 'the stand-in for jailsp did not keep running, so nothing was checked' }
} finally {
  if (-not $server.HasExited) { Stop-Process -Id $server.Id -Force; $server.WaitForExit() }
}

# The user PATH keeps its %VARIABLES% and its registry type.
$environment = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $true)
$saved = $environment.GetValue('Path', $null, 'DoNotExpandEnvironmentNames')
$savedKind = if ($null -ne $saved) { $environment.GetValueKind('Path') }
try {
  $environment.SetValue('Path', '%USERPROFILE%\bin', 'ExpandString')
  $env:JAI_INSTALL_DIR = Join-Path $base 'path'
  $env:JAI_VERSION = '9.0.5'
  Get-Content -Raw $script | Invoke-Expression
  $written = $environment.GetValue('Path', '', 'DoNotExpandEnvironmentNames')
  $expected = '%USERPROFILE%\bin;' + (Join-Path $env:JAI_INSTALL_DIR 'current')
  if ($written -ne $expected) { throw "the user PATH became '$written', expected '$expected'" }
  if ($environment.GetValueKind('Path') -ne 'ExpandString') { throw 'the user PATH lost its registry type' }
} finally {
  if ($null -ne $saved) { $environment.SetValue('Path', $saved, $savedKind) } else { $environment.DeleteValue('Path', $false) }
  $environment.Close()
}
Write-Host 'install.ps1: stub install, upgrade, damaged-archive and shared SHA256SUMS checks passed'
