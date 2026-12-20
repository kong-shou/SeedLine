<#
.SYNOPSIS
    Uninstalls SeedLine for the current Windows user (Windows PowerShell 5.1+ compatible).
.DESCRIPTION
    Removes the installed SeedLine binaries, Start Menu & Desktop shortcuts, User PATH entry,
    Windows startup registration, and Installed Apps entry.
    By default, preserves user project logs (.project-log/) and %APPDATA%\SeedLine\registry.json.
    Pass -RemoveData to also remove %APPDATA%\SeedLine\ (never deletes user project directories).
.EXAMPLE
    .\uninstall.ps1
.EXAMPLE
    .\uninstall.ps1 -RemoveData -RemoveSkills
#>
[CmdletBinding()]
param(
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA "Programs\SeedLine"),
    [switch]$RemoveData,
    [switch]$RemoveSkills,
    [switch]$Quiet
)

$ErrorActionPreference = "Stop"

$AppName = "SeedLine"
$InstallDir = [System.IO.Path]::GetFullPath($InstallDir)
$targetExe = Join-Path $InstallDir "seedline.exe"
$dataDir = Join-Path $env:APPDATA "SeedLine"

function Write-Info {
    param([string]$Message, [string]$Color = "Gray")
    if (-not $Quiet) {
        if ($Color -eq "Gray") {
            Write-Host $Message
        } else {
            Write-Host $Message -ForegroundColor $Color
        }
    }
}

function Remove-UserPathEntry {
    param([string]$DirPath)
    $normalizedTarget = $DirPath.TrimEnd('\').ToLowerInvariant()
    $current = [Environment]::GetEnvironmentVariable("Path", "User")
    if ([string]::IsNullOrWhiteSpace($current)) {
        return $false
    }

    $kept = New-Object System.Collections.Generic.List[string]
    $removed = $false
    foreach ($part in ($current -split ';')) {
        $trimmed = $part.Trim()
        if ([string]::IsNullOrWhiteSpace($trimmed)) { continue }
        if ($trimmed.TrimEnd('\').ToLowerInvariant() -eq $normalizedTarget) {
            $removed = $true
        } else {
            $kept.Add($trimmed)
        }
    }

    if ($removed) {
        $updated = [string]::Join(';', $kept.ToArray())
        [Environment]::SetEnvironmentVariable("Path", $updated, "User")
    }
    return $removed
}

Write-Info "Uninstalling $AppName..." "Cyan"

# 1. Stop running SeedLine processes launched from InstallDir
$targetExeNorm = $targetExe.ToLowerInvariant()
Get-Process -Name "seedline" -ErrorAction SilentlyContinue | ForEach-Object {
    try {
        if ($_.Path -and $_.Path.ToLowerInvariant() -eq $targetExeNorm) {
            Stop-Process -Id $_.Id -Force -ErrorAction SilentlyContinue
            Start-Sleep -Milliseconds 300
        }
    } catch {
        # Ignore inaccessible processes
    }
}

# 2. Remove Start Menu & Desktop shortcuts
$startMenuDir = Join-Path ([Environment]::GetFolderPath("Programs")) $AppName
$startMenuLnk = Join-Path $startMenuDir "$AppName.lnk"
if (Test-Path -LiteralPath $startMenuLnk) {
    Remove-Item -LiteralPath $startMenuLnk -Force
    Write-Info "  Removed Start Menu shortcut : $startMenuLnk"
}
if (Test-Path -LiteralPath $startMenuDir) {
    $remaining = Get-ChildItem -LiteralPath $startMenuDir -Force -ErrorAction SilentlyContinue
    if (-not $remaining -or $remaining.Count -eq 0) {
        Remove-Item -LiteralPath $startMenuDir -Force -ErrorAction SilentlyContinue
    }
}

$desktopLnk = Join-Path ([Environment]::GetFolderPath("Desktop")) "$AppName.lnk"
if (Test-Path -LiteralPath $desktopLnk) {
    Remove-Item -LiteralPath $desktopLnk -Force
    Write-Info "  Removed Desktop shortcut    : $desktopLnk"
}

# 3. Remove Windows Startup (HKCU Run) entry
$runKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
if (Test-Path -LiteralPath $runKey) {
    $runProps = Get-ItemProperty -Path $runKey -Name $AppName -ErrorAction SilentlyContinue
    if ($null -ne $runProps) {
        Remove-ItemProperty -Path $runKey -Name $AppName -Force
        Write-Info "  Removed Windows startup     : $runKey\$AppName"
    }
}

# 4. Remove User PATH entry
if (Remove-UserPathEntry -DirPath $InstallDir) {
    Write-Info "  Removed User PATH entry     : $InstallDir"
}

# 5. Remove Windows Installed Apps registry key
$uninstallReg = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$AppName"
if (Test-Path -LiteralPath $uninstallReg) {
    Remove-Item -Path $uninstallReg -Recurse -Force
    Write-Info "  Removed Uninstall registry  : $uninstallReg"
}

# 6. Remove installed program files
if (Test-Path -LiteralPath $InstallDir) {
    $selfPath = $MyInvocation.MyCommand.Path
    $runningFromInstallDir = $selfPath -and $selfPath.ToLowerInvariant().StartsWith($InstallDir.TrimEnd('\').ToLowerInvariant() + "\")

    Get-ChildItem -LiteralPath $InstallDir -Force -ErrorAction SilentlyContinue | ForEach-Object {
        if ($runningFromInstallDir -and $_.FullName.ToLowerInvariant() -eq $selfPath.ToLowerInvariant()) {
            return
        }
        Remove-Item -LiteralPath $_.FullName -Recurse -Force -ErrorAction SilentlyContinue
    }

    if ($runningFromInstallDir) {
        # Schedule deferred cleanup of uninstall.ps1 and InstallDir once this script exits
        $escapedDir = $InstallDir.Replace('"', '""')
        $cmdArgs = "/c ping 127.0.0.1 -n 2 >nul & rmdir /s /q `"$escapedDir`""
        Start-Process -FilePath "cmd.exe" -ArgumentList $cmdArgs -WindowStyle Hidden | Out-Null
        Write-Info "  Scheduled cleanup of        : $InstallDir"
    } else {
        Remove-Item -LiteralPath $InstallDir -Recurse -Force -ErrorAction SilentlyContinue
        Write-Info "  Removed program directory   : $InstallDir"
    }
}

# 7. Optionally remove installed Agent Skill copies
if ($RemoveSkills) {
    $homeDir = $env:USERPROFILE
    $skillDirs = @(
        (Join-Path $homeDir ".claude\skills\seedline"),
        (Join-Path $homeDir ".codex\skills\seedline"),
        (Join-Path $homeDir ".cursor\skills\seedline"),
        (Join-Path $homeDir ".gemini\skills\seedline"),
        (Join-Path $homeDir ".gemini\antigravity\skills\seedline"),
        (Join-Path $homeDir ".agents\skills\seedline")
    )
    foreach ($dir in $skillDirs) {
        if (Test-Path -LiteralPath $dir) {
            Remove-Item -LiteralPath $dir -Recurse -Force
            Write-Info "  Removed Agent Skill         : $dir"
        }
    }
}

# 8. Preserve user registry & project logs unless -RemoveData is explicitly requested
if ($RemoveData) {
    if (Test-Path -LiteralPath $dataDir) {
        Remove-Item -LiteralPath $dataDir -Recurse -Force
        Write-Info "  Removed AppData registry    : $dataDir" "Yellow"
    }
    Write-Info "  Note: All individual project .project-log/ directories remain untouched."
} else {
    Write-Info ""
    Write-Info "Preserved user data:" "Yellow"
    Write-Info "  - Registry & preferences : $dataDir\registry.json"
    Write-Info "  - Project timelines      : <each-project>\.project-log\events.jsonl"
    Write-Info "  (Re-run with -RemoveData if you also want to delete $dataDir)"
}

Write-Info ""
Write-Info "$AppName uninstall complete." "Green"
