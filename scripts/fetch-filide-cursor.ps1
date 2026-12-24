param(
    [string]$TargetDir = "assets/packs/Filide-Cursor",
    [string]$RepoUrl = "https://github.com/FloranceYeh/Filide-Cursor.git"
)

$ErrorActionPreference = "Stop"

if (Test-Path (Join-Path $TargetDir ".git")) {
    Write-Host "Updating existing Filide-Cursor pack at $TargetDir..."
    git -C $TargetDir pull --ff-only
} else {
    $parent = Split-Path -Parent $TargetDir
    if ($parent -and -not (Test-Path $parent)) {
        New-Item -ItemType Directory -Force -Path $parent | Out-Null
    }
    Write-Host "Cloning $RepoUrl into $TargetDir..."
    git clone --depth 1 $RepoUrl $TargetDir
}

Write-Host "Filide-Cursor pack ready at $TargetDir."
