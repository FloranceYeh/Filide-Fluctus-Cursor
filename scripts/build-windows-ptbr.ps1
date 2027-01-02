#requires -Version 7.0
# Windows x64 portable build for the PT-BR fork; no installation or persistent PATH changes.
[CmdletBinding()]
param(
    [ValidateSet('Release', 'Test', 'Lint', 'Format')]
    [string]$Mode = 'Release',
    [string]$RustRoot,
    [switch]$PrepareTools,
    [switch]$Package,
    [ValidateRange(1, 16)]
    [int]$Jobs = 4
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$tools = Join-Path $repo 'target\build-tools'
$downloads = Join-Path $tools 'downloads'
$rustVersion = '1.101.0'
$rustCommit = '4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25'
$llvmVersion = '20261215'
$llvmName = "llvm-mingw-$llvmVersion-msvcrt-x86_64"
$llvmRoot = Join-Path $tools "llvm-mingw\$llvmName"
$binutils = Join-Path $tools 'msys2\mingw64\bin'

# Official distribution digests. Update versions and checksums together, after
# verifying each publisher's metadata. Downloads and extraction stay under target/.
$rustPackages = [ordered]@{
    'rustc'      = 'c6014908d7ac053a3255c2dc84b2e5ca610f025e2e2fde61ee355d207847a790'
    'rust-std'   = '5ea6ae34ad54afa4a0c1a754777b1158672b4dba4e6f903f50c8e4d4616b306d'
    'rust-mingw' = 'e7c3d3faa0fe5a80b1b8014e9b27ec1a91af83793c10e0320833164939bd989a'
    'cargo'      = 'df31a4240697a3b3adb281080b880a2077d35de599e3f8810130a07efcae01e3'
    'rustfmt'    = '06fc2dde1b28879d52dd55adeddbf12acff1ea814cfce153a56b43846ec45d3a'
    'clippy'     = '3a8695fa98001a9a008fcbc87f26e7c3e709f455132521b1dfe746fdd028dde6'
}
$msysPackages = [ordered]@{
    'mingw-w64-x86_64-binutils-2.47-6-any.pkg.tar.zst'         = 'ff59f27d0a27337e0f363258a6ccc6bc81b5d2d16c836c84457800bf80fe541c'
    'mingw-w64-x86_64-gettext-runtime-1.0-2-any.pkg.tar.zst'   = '3eedf443f19de20214241dcf82c1791ac5c962dc01538fc2c1e17a02d71d91de'
    'mingw-w64-x86_64-zlib-1.4-4-any.pkg.tar.zst'              = '57031061359aa7e9b6c5817dde7c175b42c87d16cece37569780bba192da697b'
    'mingw-w64-x86_64-zstd-1.6.0-1-any.pkg.tar.zst'            = 'a923bc374cafd840cc05d7a35cafe84b3a8623469afe47c847ebc77509f82d7d'
    'mingw-w64-x86_64-libiconv-1.19.1-1-any.pkg.tar.zst'       = '50e915aa36fdbe6c84acc8954e939275609ba051cdb4eeeff3884453c28efde0'
}
$llvmDigest = 'e390be04258b2d8b18d9c62b4cbdca0e91cc590201f4a3ecf0572a14d5c14278'

function Invoke-Native {
    param([string]$Exe, [string[]]$Arguments = @())
    & $Exe @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Exe failed (exit $LASTEXITCODE)" }
}

function Get-VerifiedArchive {
    param([string]$Url, [string]$Name, [string]$Sha256)
    New-Item -ItemType Directory -Force -Path $downloads | Out-Null
    $destination = Join-Path $downloads $Name
    if (-not (Test-Path -LiteralPath $destination -PathType Leaf)) {
        $partial = "$destination.part"
        if (Test-Path -LiteralPath $partial) {
            throw "Incomplete download exists: $partial. Inspect it before retrying."
        }
        Invoke-WebRequest -Uri $Url -OutFile $partial
        if ((Get-FileHash -LiteralPath $partial -Algorithm SHA256).Hash.ToLowerInvariant() -ne $Sha256) {
            throw "Checksum mismatch (download retained for inspection): $partial"
        }
        Move-Item -LiteralPath $partial -Destination $destination
    }
    if ((Get-FileHash -LiteralPath $destination -Algorithm SHA256).Hash.ToLowerInvariant() -ne $Sha256) {
        throw "Checksum mismatch: $destination. Do not execute or extract."
    }
    Write-Host "Verified $Name ($Sha256)"
    return $destination
}

function Get-SafeArchiveEntries {
    param([string]$Archive, [string]$Prefix)
    $entries = @(& tar.exe -tf $Archive)
    if ($LASTEXITCODE -ne 0 -or $entries.Count -eq 0) { throw "Cannot list $Archive" }
    foreach ($entry in $entries) {
        if ($entry -notmatch "^$([regex]::Escape($Prefix))(/|$)" -or
            $entry -match '(^|/)\.\.(/|$)|^[A-Za-z]:|^/|\\') {
            throw "Unexpected archive path: $entry"
        }
    }
    return $entries
}

function Copy-RustComponent {
    param([string]$Component, [string]$Destination)
    $manifest = Join-Path $Component 'manifest.in'
    if (-not (Test-Path -LiteralPath $manifest -PathType Leaf)) { throw "Missing $manifest" }
    foreach ($line in Get-Content -LiteralPath $manifest) {
        if ([string]::IsNullOrWhiteSpace($line)) { continue }
        if ($line -notmatch '^(file|dir):(.+)$') { throw "Unexpected component manifest record: $line" }
        $kind = $Matches[1]
        $relative = $Matches[2]
        if ($relative -match '(^|/)\.\.(/|$)|^[A-Za-z]:|^/|\\') { throw "Invalid component path: $relative" }
        $source = Join-Path $Component $relative
        $dest = Join-Path $Destination $relative
        if ($kind -eq 'dir') {
            New-Item -ItemType Directory -Force -Path $dest | Out-Null
            foreach ($file in Get-ChildItem -LiteralPath $source -Recurse -File) {
                $relFile = [IO.Path]::GetRelativePath($source, $file.FullName)
                $out = Join-Path $dest $relFile
                New-Item -ItemType Directory -Force -Path (Split-Path -Parent $out) | Out-Null
                Copy-Item -LiteralPath $file.FullName -Destination $out
            }
        } else {
            New-Item -ItemType Directory -Force -Path (Split-Path -Parent $dest) | Out-Null
            Copy-Item -LiteralPath $source -Destination $dest
        }
    }
}

if ($Package -and $Mode -ne 'Release') { throw '-Package requires -Mode Release' }
if ($Package -and @(git -C $repo status --porcelain --untracked-files=all).Count -ne 0) {
    throw 'Package only from a clean, committed source tree.'
}
$providedRust = -not [string]::IsNullOrWhiteSpace($RustRoot)
if (-not $providedRust) { $RustRoot = Join-Path $tools "rust-$rustVersion-x86_64-pc-windows-gnu" }

if ($PrepareTools) {
    # Existing Rust roots are never modified, including those explicitly supplied.
    if (-not (Test-Path -LiteralPath (Join-Path $RustRoot 'bin\rustc.exe'))) {
        if ($providedRust -or (Test-Path -LiteralPath $RustRoot)) {
            throw "Rust root is incomplete: $RustRoot. Use another explicit, complete toolchain or inspect the local folder."
        }
        $rustStage = Join-Path $tools "rust-components-$rustVersion"
        New-Item -ItemType Directory -Force -Path $rustStage | Out-Null
        New-Item -ItemType Directory -Path $RustRoot | Out-Null
        foreach ($component in $rustPackages.Keys) {
            $prefix = "$component-$rustVersion-x86_64-pc-windows-gnu"
            $name = "$prefix.tar.xz"
            $archive = Get-VerifiedArchive "https://static.rust-lang.org/dist/$name" $name $rustPackages[$component]
            $null = Get-SafeArchiveEntries $archive $prefix
            Invoke-Native 'tar.exe' @('-xf', $archive, '-C', $rustStage)
            $componentRoot = Join-Path $rustStage $prefix
            $components = @(Get-Content -LiteralPath (Join-Path $componentRoot 'components'))
            foreach ($sub in $components) {
                if ($sub -notmatch '^[a-zA-Z0-9_-]+$') { throw "Unexpected component name: $sub" }
                Copy-RustComponent (Join-Path $componentRoot $sub) $RustRoot
            }
        }
    }

    $msysRoot = Join-Path $tools 'msys2'
    New-Item -ItemType Directory -Force -Path $msysRoot | Out-Null
    foreach ($name in $msysPackages.Keys) {
        # Reuse the verified archives from earlier local preparation if available.
        $old = Join-Path $msysRoot $name
        if (Test-Path -LiteralPath $old -PathType Leaf) {
            if ((Get-FileHash -LiteralPath $old -Algorithm SHA256).Hash.ToLowerInvariant() -ne $msysPackages[$name]) {
                throw "Checksum mismatch: $old"
            }
            $archive = $old
        } else {
            $archive = Get-VerifiedArchive "https://mirror.msys2.org/mingw/mingw64/$name" $name $msysPackages[$name]
        }
        $entries = @(& tar.exe -tf $archive)
        if ($LASTEXITCODE -ne 0) { throw "Cannot list $archive" }
        # These packages also contain package metadata outside mingw64/; extract
        # only their verified executable/DLL entries from the expected bin folder.
        $files = @($entries | Where-Object { $_ -match '^mingw64/bin/[A-Za-z0-9_.-]+\.(exe|dll)$' })
        if ($files.Count -eq 0) { throw "No expected bin files inside $archive" }
        Invoke-Native 'tar.exe' (@('-xf', $archive, '-C', $msysRoot) + $files)
    }

    $llvmArchive = Join-Path $tools "llvm-mingw\$llvmName.zip"
    if (Test-Path -LiteralPath $llvmArchive -PathType Leaf) {
        if ((Get-FileHash -LiteralPath $llvmArchive -Algorithm SHA256).Hash.ToLowerInvariant() -ne $llvmDigest) {
            throw "Checksum mismatch: $llvmArchive"
        }
    } else {
        $llvmArchive = Get-VerifiedArchive "https://github.com/mstorsjo/llvm-mingw/releases/download/$llvmVersion/$llvmName.zip" "$llvmName.zip" $llvmDigest
    }
    $null = Get-SafeArchiveEntries $llvmArchive $llvmName
    if (-not (Test-Path -LiteralPath (Join-Path $llvmRoot 'bin\clang.exe'))) {
        if (Test-Path -LiteralPath $llvmRoot) { throw "Incomplete LLVM toolchain exists: $llvmRoot" }
        New-Item -ItemType Directory -Force -Path (Split-Path -Parent $llvmRoot) | Out-Null
        Invoke-Native 'tar.exe' @('-xf', $llvmArchive, '-C', (Split-Path -Parent $llvmRoot))
    }
}

$RustRoot = (Resolve-Path -LiteralPath $RustRoot).Path
$rustc = Join-Path $RustRoot 'bin\rustc.exe'
$cargo = Join-Path $RustRoot 'bin\cargo.exe'
$self = Join-Path $RustRoot 'lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained'
$selflib = Join-Path $RustRoot 'lib\rustlib\x86_64-pc-windows-gnu\lib\self-contained'
$linker = Join-Path $self 'x86_64-w64-mingw32-gcc.exe'
$llvmLib = Join-Path $llvmRoot 'x86_64-w64-mingw32\lib'
foreach ($file in @($rustc, $cargo, $linker, "$selflib\libgcc.a", "$binutils\dlltool.exe",
    "$binutils\as.exe", "$llvmRoot\bin\llvm-windres.exe", "$llvmRoot\bin\llvm-ar.exe",
    "$llvmRoot\bin\clang.exe", "$llvmRoot\bin\llvm-strings.exe", "$llvmLib\libdwmapi.a", "$llvmLib\libimm32.a")) {
    if (-not (Test-Path -LiteralPath $file -PathType Leaf)) {
        throw "Missing verified build tool or library: $file. Run with -PrepareTools."
    }
}

$original = @{}
$sourceSha = (& git -C $repo rev-parse HEAD).Trim()
if ($LASTEXITCODE -ne 0 -or $sourceSha -notmatch '^[0-9a-f]{40}$') { throw 'Cannot identify Git source revision' }
$envVars = @{
    'FFC_GIT_SHA' = $sourceSha.Substring(0, 8)
    'Path' = "$binutils;$RustRoot\bin;$self;$llvmRoot\bin;$env:Path"
    'CARGO_HOME' = (Join-Path $repo 'target\cargo-home')
    'CARGO_BUILD_JOBS' = "$Jobs"
    'WINDRES' = "$llvmRoot\bin\llvm-windres.exe"
    'AR' = "$llvmRoot\bin\llvm-ar.exe"
    'LIBRARY_PATH' = "$selflib;$llvmLib"
    'CC' = "$llvmRoot\bin\clang.exe"
    'CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER' = $linker
    'RUSTFLAGS' = ''
    'CARGO_ENCODED_RUSTFLAGS' = (@('-C', "dlltool=$binutils\dlltool.exe", '-C', 'link-self-contained=yes') -join [char]31)
}
Push-Location -LiteralPath $repo
try {
    foreach ($key in $envVars.Keys) {
        $original[$key] = [Environment]::GetEnvironmentVariable($key, 'Process')
        [Environment]::SetEnvironmentVariable($key, $envVars[$key], 'Process')
    }
    $versionDetails = (& $rustc -Vv) -join [Environment]::NewLine
    if ($LASTEXITCODE -ne 0 -or $versionDetails -notmatch "commit-hash: $rustCommit" -or
        $versionDetails -notmatch 'host: x86_64-pc-windows-gnu') { throw 'Unexpected Rust compiler identity' }
    Write-Host $versionDetails
    switch ($Mode) {
        'Format'  { Invoke-Native $cargo @('fmt', '--all', '--check') }
        'Lint'    { Invoke-Native $cargo @('clippy', '-p', 'cursor-core', '-p', 'cursor-gui', '--all-targets', '--locked', '--', '-D', 'warnings') }
        'Test'    { Invoke-Native $cargo @('test', '--workspace', '--locked') }
        'Release' { Invoke-Native $cargo @('build', '--release', '--locked', '-p', 'filide-fluctus-cursor') }
    }

    if ($Package) {
        $sha = (& git rev-parse HEAD).Trim()
        if ($LASTEXITCODE -ne 0 -or $sha -notmatch '^[0-9a-f]{40}$') { throw 'Cannot identify source commit' }
        if ($sha -ne $sourceSha -or @(git status --porcelain --untracked-files=all).Count -ne 0) { throw 'Source tree changed during the build' }
        $metadata = (& $cargo metadata --locked --no-deps --format-version 1 | ConvertFrom-Json)
        if ($LASTEXITCODE -ne 0) { throw 'Cannot resolve Cargo metadata' }
        $version = ($metadata.packages | Where-Object name -eq 'filide-fluctus-cursor').version
        $short = $sha.Substring(0,8)
        $name = "Filide-Fluctus-Cursor-v$version-windows-x64"
        $destination = Join-Path $repo "dist\ptbr-$short"
        if (Test-Path -LiteralPath $destination) {
            throw "Package destination already exists: $destination. Existing evidence was preserved."
        }
        $stage = Join-Path $destination $name
        New-Item -ItemType Directory -Path $stage -Force | Out-Null
        Copy-Item -LiteralPath 'target\release\Filide-Fluctus-Cursor.exe',
            'assets\default-config.json', 'README.md', 'LICENSE', 'CHANGELOG.pt-BR.md',
            'THIRD-PARTY-NOTICES-WINDOWS.txt', 'scripts\build-windows-ptbr.ps1',
            'docs\build-windows-ptbr.md' -Destination $stage
        Copy-Item -LiteralPath 'assets\fonts\LICENSE-OFL.txt' -Destination (Join-Path $stage 'LICENSE-OFL.txt')
        $exeSha = (Get-FileHash -LiteralPath (Join-Path $stage 'Filide-Fluctus-Cursor.exe') -Algorithm SHA256).Hash.ToLowerInvariant()
        $embedded = & "$llvmRoot\bin\llvm-strings.exe" (Join-Path $stage 'Filide-Fluctus-Cursor.exe') | Select-String -Pattern ([regex]::Escape($short))
        if ($LASTEXITCODE -ne 0 -or -not $embedded -or ($embedded.Line -match "$short-dirty")) { throw 'Executable diagnostic SHA does not match the clean commit' }
        @(
            'Filide Fluctus Cursor PT-BR — Windows x64'
            "Source commit: $sha"
            "Source: https://github.com/AdrianoHG/Filide-Fluctus-Cursor/tree/$sha"
            "Version: $version"
            "Executable SHA-256: $exeSha"
            "Rust compiler commit: $rustCommit"
            "LLVM-MinGW archive SHA-256: $llvmDigest"
            'Build: cargo build --release --locked -p filide-fluctus-cursor'
        ) | Set-Content -LiteralPath (Join-Path $stage 'BUILD-INFO.txt') -Encoding utf8
        $zip = Join-Path $destination "$name.zip"
        Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zip
        $digest = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash.ToLowerInvariant()
        "$digest  $name.zip" | Set-Content -LiteralPath "$zip.sha256" -Encoding ascii
        if ((Get-Item -LiteralPath $zip).Length -gt 64MB) { throw 'Archive exceeds updater size limit' }

        Add-Type -AssemblyName System.IO.Compression.FileSystem
        $archive = [IO.Compression.ZipFile]::OpenRead($zip)
        try {
            $entry = $archive.GetEntry('Filide-Fluctus-Cursor.exe')
            if ($null -eq $entry) { throw 'Missing executable in archive' }
            $stream = $entry.Open()
            try {
                $actual = (Get-FileHash -InputStream $stream -Algorithm SHA256).Hash.ToLowerInvariant()
                if ($actual -ne $exeSha) { throw 'Executable hash changed during ZIP creation' }
            } finally { $stream.Dispose() }
        } finally { $archive.Dispose() }
        Write-Host "Package ready: $zip"
        Write-Host "SHA-256: $digest"
    }
} finally {
    foreach ($key in $original.Keys) {
        [Environment]::SetEnvironmentVariable($key, $original[$key], 'Process')
    }
    Pop-Location
}
