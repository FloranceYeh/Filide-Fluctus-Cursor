$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')

$sourceExecutable = Join-Path (Get-Location) 'target/debug/filide-fluctus-cursor.exe'
$runDirectory = Join-Path (Get-Location) 'target/debug/.dev-run'
$runExecutable = Join-Path $runDirectory 'filide-fluctus-cursor.exe'
$script:devAppProcess = $null

function Get-DevSourceSnapshot {
    $files = @('Cargo.toml', 'Cargo.lock')
    $files += @(Get-ChildItem -LiteralPath 'crates', 'assets' -File -Recurse | ForEach-Object { $_.FullName })
    return (($files | ForEach-Object {
        $file = Get-Item -LiteralPath $_
        '{0} {1} {2}' -f $file.LastWriteTimeUtc.Ticks, $file.Length, $file.FullName
    } | Sort-Object) -join "`n")
}

function Stop-DevAppProcess {
    if ($null -ne $script:devAppProcess) {
        $pidToStop = $script:devAppProcess.Id
        if (-not $script:devAppProcess.HasExited) {
            # Kill the full process tree so any spawned --gui child window exits with the daemon.
            $taskkill = Get-Command taskkill.exe -ErrorAction SilentlyContinue
            if ($null -ne $taskkill) {
                & $taskkill.Source /PID $pidToStop /T /F | Out-Null
            } else {
                Stop-Process -Id $pidToStop -Force -ErrorAction SilentlyContinue
            }
            $script:devAppProcess.WaitForExit()
        }
        $script:devAppProcess = $null
    }
}

function Start-DevAppProcess {
    $arguments = @('--debug') + @($args | ForEach-Object { '"' + $_.Replace('"', '\"') + '"' })
    $script:devAppProcess = Start-Process -FilePath $runExecutable -ArgumentList ($arguments -join ' ') -PassThru -NoNewWindow
}

try {
    Write-Host 'Building Filide Fluctus Cursor...'
    & cargo build -p filide-fluctus-cursor
    if ($LASTEXITCODE -ne 0) {
        throw "Initial build failed with exit code $LASTEXITCODE."
    }

    New-Item -ItemType Directory -Path $runDirectory -Force | Out-Null
    Copy-Item -LiteralPath $sourceExecutable -Destination $runExecutable -Force
    $env:FFC_DEBUG_MODE = '1'
    Start-DevAppProcess @args
    $baseline = Get-DevSourceSnapshot
    Write-Host 'Watching crates/, assets/, Cargo.toml and Cargo.lock.'

    while ($true) {
        Start-Sleep -Milliseconds 200
        $current = Get-DevSourceSnapshot
        if ($current -eq $baseline) {
            continue
        }

        while ($true) {
            Start-Sleep -Milliseconds 800
            $settled = Get-DevSourceSnapshot
            if ($settled -eq $current) {
                break
            }
            $current = $settled
        }

        Write-Host 'Source changed. Building...'
        & cargo build -p filide-fluctus-cursor
        $buildExitCode = $LASTEXITCODE
        $afterBuild = Get-DevSourceSnapshot
        if ($buildExitCode -ne 0) {
            Write-Error 'Build failed. Keeping the previous app running.' -ErrorAction Continue
            $baseline = $afterBuild
            continue
        }
        if ($afterBuild -ne $current) {
            $baseline = $current
            Write-Host 'More changes arrived during the build. Building again before restart.'
            continue
        }

        Stop-DevAppProcess
        Copy-Item -LiteralPath $sourceExecutable -Destination $runExecutable -Force
        Start-DevAppProcess @args
        $baseline = $afterBuild
        Write-Host 'Debug app restarted.'
    }
}
finally {
    Stop-DevAppProcess
}
