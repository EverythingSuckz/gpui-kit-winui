# bumps the workspace version for a release: scripts/release.ps1 0.2.0
# it only edits files; the commit, tag and push are printed for you to run
param([Parameter(Mandatory)][ValidatePattern('^\d+\.\d+\.\d+(-[0-9A-Za-z.]+)?$')][string]$Version)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$toml = Join-Path $root 'Cargo.toml'
$text = [IO.File]::ReadAllText($toml)
# [workspace.package] version, and the version the gallery depends on
$text = $text -replace '(?m)^version = "[^"]+"', "version = `"$Version`""
$text = $text -replace '(gpui-kit-winui = \{ path = "crates/winui", version = )"[^"]+"', "`$1`"$Version`""
[IO.File]::WriteAllText($toml, $text)
& (Join-Path $PSScriptRoot 'cargo.ps1') update -w -q
if ($LASTEXITCODE) { exit $LASTEXITCODE }
Write-Host "Version is now $Version. Then run:"
Write-Host "  git commit -am `"chore: release v$Version`""
Write-Host "  git tag v$Version"
Write-Host "  git push origin main v$Version"
