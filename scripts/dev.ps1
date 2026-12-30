$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')

$script:devArgs = @($args)
$sourceExecutable = [System.IO.Path]::GetFullPath((Join-Path (Get-Location) 'target/debug/filide-fluctus-cursor.exe'))
$runDirectory = [System.IO.Path]::GetFullPath((Join-Path (Get-Location) 'target/debug/.dev-run'))
$runExecutable = [System.IO.Path]::GetFullPath((Join-Path $runDirectory 'filide-fluctus-cursor.exe'))
$script:devAppProcess = $null

function Get-DevConfigDir {
    for ($i = 0; $i -lt $script:devArgs.Count; $i++) {
        if ($script:devArgs[$i] -eq '--config' -and ($i + 1) -lt $script:devArgs.Count) {
            $parent = Split-Path -Parent $script:devArgs[$i + 1]
            if ([string]::IsNullOrWhiteSpace($parent)) {
                return (Get-Location).Path
            }
            return [System.IO.Path]::GetFullPath($parent)
        }
    }
    if (-not [string]::IsNullOrWhiteSpace($env:LOCALAPPDATA)) {
        return (Join-Path $env:LOCALAPPDATA 'FilideFluctusCursor')
    }
    return (Join-Path ([System.IO.Path]::GetTempPath()) 'FilideFluctusCursor')
}

function Get-DevSourceSnapshot {
    $files = @('Cargo.toml', 'Cargo.lock')
    $files += @(Get-ChildItem -LiteralPath 'crates', 'assets' -File -Recurse | ForEach-Object { $_.FullName })
    return (($files | ForEach-Object {
        $file = Get-Item -LiteralPath $_
        '{0} {1} {2}' -f $file.LastWriteTimeUtc.Ticks, $file.Length, $file.FullName
    } | Sort-Object) -join "`n")
}

function Get-DevProcessIds {
    $pids = New-Object 'System.Collections.Generic.HashSet[int]'
    if ($null -ne $script:devAppProcess -and -not $script:devAppProcess.HasExited) {
        [void]$pids.Add([int]$script:devAppProcess.Id)
    }
    try {
        $candidates = Get-CimInstance Win32_Process -Filter "Name='filide-fluctus-cursor.exe'" -ErrorAction Stop
        foreach ($proc in $candidates) {
            if ([string]::IsNullOrWhiteSpace($proc.ExecutablePath)) {
                continue
            }
            $exePath = [System.IO.Path]::GetFullPath($proc.ExecutablePath)
            if ($exePath.Equals($sourceExecutable, [System.StringComparison]::OrdinalIgnoreCase) -or
                $exePath.Equals($runExecutable, [System.StringComparison]::OrdinalIgnoreCase)) {
                [void]$pids.Add([int]$proc.ProcessId)
            }
        }
    } catch {
        # Best-effort fallback if CIM is unavailable.
    }
    return @($pids)
}

function Stop-DevAppProcess {
    param([int]$GracefulTimeoutMs = 3000)

    $pids = Get-DevProcessIds
    if ($pids.Count -eq 0) {
        $script:devAppProcess = $null
        return
    }

    $configDir = Get-DevConfigDir
    $signalPaths = @()
    foreach ($pidToStop in $pids) {
        try {
            New-Item -ItemType Directory -Path $configDir -Force | Out-Null
            $signalPath = Join-Path $configDir "update-quit-$pidToStop.signal"
            [System.IO.File]::WriteAllText($signalPath, '')
            $signalPaths += $signalPath
        } catch {
            # If the signal cannot be written, we will fall back to force kill below.
        }
    }

    $deadline = [DateTime]::UtcNow.AddMilliseconds($GracefulTimeoutMs)
    while ([DateTime]::UtcNow -lt $deadline) {
        $alive = @($pids | Where-Object {
            $null -ne (Get-Process -Id $_ -ErrorAction SilentlyContinue)
        })
        if ($alive.Count -eq 0) {
            break
        }
        Start-Sleep -Milliseconds 100
    }

    foreach ($signalPath in $signalPaths) {
        if (Test-Path -LiteralPath $signalPath) {
            Remove-Item -LiteralPath $signalPath -Force -ErrorAction SilentlyContinue
        }
    }

    $taskkill = Get-Command taskkill.exe -ErrorAction SilentlyContinue
    foreach ($pidToStop in $pids) {
        $stillRunning = Get-Process -Id $pidToStop -ErrorAction SilentlyContinue
        if ($null -ne $stillRunning) {
            # Fall back to force-killing the process tree only if graceful shutdown timed out.
            if ($null -ne $taskkill) {
                & $taskkill.Source /PID $pidToStop /T /F | Out-Null
            } else {
                Stop-Process -Id $pidToStop -Force -ErrorAction SilentlyContinue
            }
        }
    }

    if ($null -ne $script:devAppProcess) {
        try {
            $script:devAppProcess.WaitForExit(1000) | Out-Null
        } catch {
        }
        $script:devAppProcess = $null
    }
}

function Start-DevAppProcess {
    $arguments = @('--debug') + @($script:devArgs | ForEach-Object { '"' + $_.Replace('"', '\"') + '"' })
    $script:devAppProcess = Start-Process -FilePath $runExecutable -ArgumentList ($arguments -join ' ') -PassThru -NoNewWindow
}

try {
    Stop-DevAppProcess
    Write-Host 'Building Filide Fluctus Cursor...'
    & cargo build -p filide-fluctus-cursor
    if ($LASTEXITCODE -ne 0) {
        throw "Initial build failed with exit code $LASTEXITCODE."
    }

    New-Item -ItemType Directory -Path $runDirectory -Force | Out-Null
    Copy-Item -LiteralPath $sourceExecutable -Destination $runExecutable -Force
    $env:FFC_DEBUG_MODE = '1'
    Start-DevAppProcess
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

        Write-Host 'Source changed. Stopping running dev app and building...'
        Stop-DevAppProcess
        & cargo build -p filide-fluctus-cursor
        $buildExitCode = $LASTEXITCODE
        $afterBuild = Get-DevSourceSnapshot
        if ($buildExitCode -ne 0) {
            Write-Error 'Build failed. Waiting for next change.' -ErrorAction Continue
            $baseline = $afterBuild
            continue
        }
        if ($afterBuild -ne $current) {
            $baseline = $current
            Write-Host 'More changes arrived during the build. Building again before restart.'
            continue
        }

        Copy-Item -LiteralPath $sourceExecutable -Destination $runExecutable -Force
        Start-DevAppProcess
        $baseline = $afterBuild
        Write-Host 'Debug app restarted.'
    }
}
finally {
    Stop-DevAppProcess
}
