<#
.SYNOPSIS
  Publishes a new DMonitor version in one go.

.DESCRIPTION
  1. Sets the version in Cargo.toml
  2. Builds the release exe
  3. Commits "Release vX.Y.Z", tags it and pushes both to GitHub
  4. Creates the GitHub release with DMonitor.exe attached

  Every DMonitor with "Check for updates automatically" on (the default) then
  offers the new version at its next start, or within a day if it keeps running.

.EXAMPLE
  .\scripts\release.ps1 0.2.0 -Notes "- New: ...`n- Fixed: ..."

.EXAMPLE
  .\scripts\release.ps1 0.2.0 -NotesFile notes.md

.EXAMPLE
  .\scripts\release.ps1 0.2.0          # release notes generated from the commits
#>
param(
    [Parameter(Mandatory = $true, Position = 0)][string]$Version,
    [string]$Notes = "",
    [string]$NotesFile = ""
)
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)

$Version = $Version.TrimStart('v', 'V')
if ($Version -notmatch '^\d+\.\d+\.\d+$') { throw "The version must look like 1.2.3" }
$tag = "v$Version"
if (git status --porcelain) { throw "Commit (or stash) your changes first." }
if (git tag -l $tag) { throw "Tag $tag already exists." }
if (-not (git remote)) { throw "No git remote. Push the repository to GitHub first." }

# 1. Version in Cargo.toml (the first `version = ` line is the [package] one)
$tomlPath = (Resolve-Path Cargo.toml).Path
$toml = [IO.File]::ReadAllText($tomlPath)
$toml = ([regex]'(?m)^version\s*=\s*"[^"]*"').Replace($toml, "version = `"$Version`"", 1)
[IO.File]::WriteAllText($tomlPath, $toml)   # UTF-8 without BOM

# 2. Build (close any DMonitor started from target\release first, or the exe is locked)
cargo build --release
if ($LASTEXITCODE -ne 0) { git checkout -- Cargo.toml Cargo.lock; throw "Build failed" }
$dist = Join-Path (Get-Location) 'target\dist'
New-Item -ItemType Directory -Force $dist | Out-Null
$exe = Join-Path $dist 'DMonitor.exe'
Copy-Item 'target\release\dmonitor.exe' $exe -Force

# 3. Commit, tag, push
git add Cargo.toml Cargo.lock
git commit -m "Release $tag"
git tag -a $tag -m "DMonitor $tag"
git push origin HEAD $tag
if ($LASTEXITCODE -ne 0) { throw "git push failed" }

# 4. GitHub release (the updater downloads the attached .exe)
$ghArgs = @('release', 'create', $tag, $exe, '--title', "DMonitor $tag")
if ($NotesFile) { $ghArgs += @('--notes-file', $NotesFile) }
elseif ($Notes) { $ghArgs += @('--notes', $Notes) }
else { $ghArgs += '--generate-notes' }
gh @ghArgs
if ($LASTEXITCODE -ne 0) { throw "gh release create failed" }

Write-Host "`nDMonitor $tag published." -ForegroundColor Green
