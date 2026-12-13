# Install a rendered Scoop manifest with a fresh Scoop, for ci.yml and release.yml (Windows only):
#
#   check_scoop_manifest.ps1 -Manifest jacket.json [-UpgradeDefers]
#
# installs Scoop when it is missing, installs the manifest from its file, runs the tools outside the
# checkout, and uninstalls it. With -UpgradeDefers it also checks that `jacket upgrade` leaves the
# install to Scoop, which releases before Scoop support do not know to do. The manifest's URLs must exist: a
# release's, not a dry run's.
param([Parameter(Mandatory)][string]$Manifest, [switch]$UpgradeDefers)
$ErrorActionPreference = 'Stop'

$Manifest = (Resolve-Path $Manifest).Path
if (-not (Get-Command scoop -ErrorAction SilentlyContinue)) {
    # GitHub's Windows runners run as an administrator, which Scoop's installer refuses without -RunAsAdmin.
    $installer = Join-Path $env:RUNNER_TEMP 'install-scoop.ps1'
    Invoke-RestMethod https://get.scoop.sh -OutFile $installer
    & $installer -RunAsAdmin
    $env:Path = "$env:USERPROFILE\scoop\shims;$env:Path"
}
scoop --version
scoop install $Manifest
if ($LASTEXITCODE -ne 0) { throw "scoop install $Manifest failed" }
try {
    $work = Join-Path $env:RUNNER_TEMP 'scoop-check'
    New-Item -ItemType Directory -Force $work | Out-Null
    Set-Location $work
    "#import `"Basic`";`n`nmain :: () {`n    print(`"hello from scoop\n`");`n}`n" | Set-Content -NoNewline hello.jai
    $out = jaic hello.jai -interp
    if ($LASTEXITCODE -ne 0 -or $out -ne 'hello from scoop') { throw "jaic -interp printed '$out'" }
    jailint hello.jai
    if ($LASTEXITCODE -ne 0) { throw 'jailint failed' }
    $formatted = 'main::(){x:=1;}' | jaifmt --stdin
    if ($LASTEXITCODE -ne 0 -or ($formatted -join "`n") -ne "main :: () {`n    x := 1;`n}") { throw "jaifmt printed '$formatted'" }
    jailsp --version
    if ($LASTEXITCODE -ne 0) { throw 'jailsp --version failed' }
    if ($UpgradeDefers) {
        # The install is Scoop's: `jacket upgrade` refuses and names Scoop's command.
        $upgrade = (jacket upgrade --yes 2>&1) -join "`n"
        if ($LASTEXITCODE -eq 0 -or $upgrade -notmatch 'scoop update jacket') { throw "jacket upgrade said: $upgrade" }
        Write-Host "jacket upgrade defers to Scoop: $upgrade"
    }
} finally {
    Set-Location $env:RUNNER_TEMP
    scoop uninstall jacket
}
