<#
.SYNOPSIS
    Installs SeedLine v1.0.0 for the current Windows user (Windows PowerShell 5.1+ compatible).
.DESCRIPTION
    Copies seedline.exe into %LOCALAPPDATA%\Programs\SeedLine\, creates a Start Menu shortcut,
    registers a per-user Windows Uninstall entry, and optionally adds a Desktop shortcut,
    Windows startup registration, user PATH entry, and local AI Agent Skill installation.
.EXAMPLE
    .\install.ps1
.EXAMPLE
    .\install.ps1 -DesktopShortcut -Autostart -AddToPath -InstallSkill
#>
[CmdletBinding()]
param(
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA "Programs\SeedLine"),
    [string]$SourceExe = "",
    [switch]$DesktopShortcut,
    [switch]$Autostart,
    [switch]$AddToPath,
    [switch]$InstallSkill,
    [switch]$NoStartMenu,
    [switch]$Launch
)

$ErrorActionPreference = "Stop"

$AppName = "SeedLine"
$AppVersion = "1.0.0"
$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$RepoRoot = Split-Path -Parent $ScriptDir

function Resolve-SourceExe {
    param([string]$Explicit)
    if (-not [string]::IsNullOrWhiteSpace($Explicit)) {
        if (-not (Test-Path -LiteralPath $Explicit -PathType Leaf)) {
            throw "Specified -SourceExe not found: $Explicit"
        }
        return (Resolve-Path -LiteralPath $Explicit).Path
    }

    $candidates = @(
        (Join-Path $ScriptDir "seedline.exe"),
        (Join-Path $RepoRoot "target\release\seedline.exe"),
        (Join-Path $RepoRoot ("dist\SeedLine-v" + $AppVersion + "-windows-x64.exe"))
    )
    foreach ($candidate in $candidates) {
        if (Test-Path -LiteralPath $candidate -PathType Leaf) {
            return (Resolve-Path -LiteralPath $candidate).Path
        }
    }
    throw "Could not locate seedline.exe. Run 'cargo build --release' or pass -SourceExe <path>."
}

function Resolve-OptionalAsset {
    param([string]$RelativePath)
    $candidates = @(
        (Join-Path $ScriptDir $RelativePath),
        (Join-Path $RepoRoot $RelativePath)
    )
    foreach ($candidate in $candidates) {
        if (Test-Path -LiteralPath $candidate) {
            return (Resolve-Path -LiteralPath $candidate).Path
        }
    }
    return $null
}

function New-ShortcutFile {
    param(
        [string]$ShortcutPath,
        [string]$TargetPath,
        [string]$WorkingDirectory,
        [string]$Description,
        [string]$Arguments = ""
    )
    $parent = Split-Path -Parent $ShortcutPath
    if (-not (Test-Path -LiteralPath $parent)) {
        New-Item -ItemType Directory -Path $parent -Force | Out-Null
    }
    $shell = New-Object -ComObject WScript.Shell
    $shortcut = $shell.CreateShortcut($ShortcutPath)
    $shortcut.TargetPath = $TargetPath
    $shortcut.WorkingDirectory = $WorkingDirectory
    $shortcut.Description = $Description
    $shortcut.IconLocation = "$TargetPath,0"
    if (-not [string]::IsNullOrWhiteSpace($Arguments)) {
        $shortcut.Arguments = $Arguments
    }
    $shortcut.Save()
}

function Add-UserPathEntry {
    param([string]$DirPath)
    $normalizedTarget = $DirPath.TrimEnd('\').ToLowerInvariant()
    $current = [Environment]::GetEnvironmentVariable("Path", "User")
    $entries = New-Object System.Collections.Generic.List[string]
    $exists = $false

    if (-not [string]::IsNullOrWhiteSpace($current)) {
        foreach ($part in ($current -split ';')) {
            $trimmed = $part.Trim()
            if ([string]::IsNullOrWhiteSpace($trimmed)) { continue }
            if ($trimmed.TrimEnd('\').ToLowerInvariant() -eq $normalizedTarget) {
                $exists = $true
            }
            $entries.Add($trimmed)
        }
    }

    if (-not $exists) {
        $entries.Add($DirPath)
        $updated = [string]::Join(';', $entries.ToArray())
        [Environment]::SetEnvironmentVariable("Path", $updated, "User")
        return $true
    }
    return $false
}

function Broadcast-EnvironmentChange {
    try {
        Add-Type -Namespace SeedLineNative -Name EnvNotify -MemberDefinition @"
[System.Runtime.InteropServices.DllImport("user32.dll", SetLastError=true, CharSet=System.Runtime.InteropServices.CharSet.Auto)]
public static extern System.IntPtr SendMessageTimeout(
    System.IntPtr hWnd, uint Msg, System.UIntPtr wParam, string lParam,
    uint fuFlags, uint uTimeout, out System.UIntPtr lpdwResult);
"@ -ErrorAction SilentlyContinue | Out-Null
        $result = [System.UIntPtr]::Zero
        [SeedLineNative.EnvNotify]::SendMessageTimeout(
            [System.IntPtr](-1), 0x001A, [System.UIntPtr]::Zero, "Environment", 0x0002, 1000, [ref]$result
        ) | Out-Null
    } catch {
        # Non-fatal: new terminals pick up User PATH automatically
    }
}

Write-Host "Installing $AppName v$AppVersion..." -ForegroundColor Green

$exeSource = Resolve-SourceExe -Explicit $SourceExe
$InstallDir = [System.IO.Path]::GetFullPath($InstallDir)
$targetExe = Join-Path $InstallDir "seedline.exe"

if (-not (Test-Path -LiteralPath $InstallDir)) {
    New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
}

# Stop existing SeedLine processes running from the target install directory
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

# Copy executable (rotate aside if locked by an active MCP host)
if ((Test-Path -LiteralPath $targetExe) -and ($exeSource.ToLowerInvariant() -ne $targetExeNorm)) {
    try {
        Copy-Item -LiteralPath $exeSource -Destination $targetExe -Force
    } catch {
        $backupExe = Join-Path $InstallDir ("seedline.prev." + (Get-Date -Format "yyyyMMddHHmmss") + ".exe")
        Move-Item -LiteralPath $targetExe -Destination $backupExe -Force
        Copy-Item -LiteralPath $exeSource -Destination $targetExe -Force
        Write-Host "  Note: Previous running binary rotated to $backupExe" -ForegroundColor Yellow
    }
} elseif ($exeSource.ToLowerInvariant() -ne $targetExeNorm) {
    Copy-Item -LiteralPath $exeSource -Destination $targetExe -Force
}

# Copy companion uninstaller, docs, and bundled skill files
$uninstallSrc = Join-Path $ScriptDir "uninstall.ps1"
$uninstallDst = Join-Path $InstallDir "uninstall.ps1"
if ((Test-Path -LiteralPath $uninstallSrc) -and ($uninstallSrc.ToLowerInvariant() -ne $uninstallDst.ToLowerInvariant())) {
    Copy-Item -LiteralPath $uninstallSrc -Destination $uninstallDst -Force
}

foreach ($docName in @("README.md", "CHANGELOG.md")) {
    $docSrc = Resolve-OptionalAsset -RelativePath $docName
    if ($docSrc) {
        $docDst = Join-Path $InstallDir $docName
        if ($docSrc.ToLowerInvariant() -ne $docDst.ToLowerInvariant()) {
            Copy-Item -LiteralPath $docSrc -Destination $docDst -Force
        }
    }
}

$skillSrc = Resolve-OptionalAsset -RelativePath "skills\seedline"
if ($skillSrc) {
    $bundledSkillDst = Join-Path $InstallDir "skills\seedline"
    if ($skillSrc.ToLowerInvariant() -ne $bundledSkillDst.ToLowerInvariant()) {
        if (-not (Test-Path -LiteralPath $bundledSkillDst)) {
            New-Item -ItemType Directory -Path $bundledSkillDst -Force | Out-Null
        }
        Copy-Item -Path (Join-Path $skillSrc "*") -Destination $bundledSkillDst -Recurse -Force
    }
}

Write-Host "  Installed binary : $targetExe"

# Start Menu shortcut
if (-not $NoStartMenu) {
    $startMenuDir = Join-Path ([Environment]::GetFolderPath("Programs")) $AppName
    $startMenuLnk = Join-Path $startMenuDir "$AppName.lnk"
    New-ShortcutFile `
        -ShortcutPath $startMenuLnk `
        -TargetPath $targetExe `
        -WorkingDirectory $InstallDir `
        -Description "SeedLine - Ultra-lightweight project timeline & multi-harness agent tracker"
    Write-Host "  Start Menu link  : $startMenuLnk"
}

# Optional Desktop shortcut
if ($DesktopShortcut) {
    $desktopLnk = Join-Path ([Environment]::GetFolderPath("Desktop")) "$AppName.lnk"
    New-ShortcutFile `
        -ShortcutPath $desktopLnk `
        -TargetPath $targetExe `
        -WorkingDirectory $InstallDir `
        -Description "SeedLine - Ultra-lightweight project timeline & multi-harness agent tracker"
    Write-Host "  Desktop shortcut : $desktopLnk"
}

# Optional Windows Startup (HKCU Run, matching SeedLine's built-in autostart key)
if ($Autostart) {
    $runKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
    if (-not (Test-Path -LiteralPath $runKey)) {
        New-Item -Path $runKey -Force | Out-Null
    }
    Set-ItemProperty -Path $runKey -Name $AppName -Value "`"$targetExe`""
    Write-Host "  Windows startup  : Enabled ($runKey\$AppName)"
}

# Optional User PATH entry
if ($AddToPath) {
    $added = Add-UserPathEntry -DirPath $InstallDir
    if ($added) {
        Broadcast-EnvironmentChange
        Write-Host "  User PATH        : Added $InstallDir (restart open terminals to use 'seedline')"
    } else {
        Write-Host "  User PATH        : Already contains $InstallDir"
    }
}

# Optional local AI Agent Skill installation
if ($InstallSkill) {
    $effectiveSkillSrc = if ($skillSrc) { $skillSrc } else { Join-Path $InstallDir "skills\seedline" }
    if (Test-Path -LiteralPath $effectiveSkillSrc) {
        $homeDir = $env:USERPROFILE
        $agentRoots = @(
            (Join-Path $homeDir ".claude"),
            (Join-Path $homeDir ".codex"),
            (Join-Path $homeDir ".cursor"),
            (Join-Path $homeDir ".gemini"),
            (Join-Path $homeDir ".gemini\antigravity"),
            (Join-Path $homeDir ".agents")
        )
        $installedTargets = New-Object System.Collections.Generic.List[string]
        foreach ($agentRoot in $agentRoots) {
            if (Test-Path -LiteralPath $agentRoot -PathType Container) {
                $dest = Join-Path $agentRoot "skills\seedline"
                New-Item -ItemType Directory -Path $dest -Force | Out-Null
                Copy-Item -Path (Join-Path $effectiveSkillSrc "*") -Destination $dest -Recurse -Force
                $installedTargets.Add($dest)
            }
        }
        if ($installedTargets.Count -eq 0) {
            $fallback = Join-Path $homeDir ".agents\skills\seedline"
            New-Item -ItemType Directory -Path $fallback -Force | Out-Null
            Copy-Item -Path (Join-Path $effectiveSkillSrc "*") -Destination $fallback -Recurse -Force
            $installedTargets.Add($fallback)
        }
        foreach ($t in $installedTargets) {
            Write-Host "  Agent Skill      : Installed to $t"
        }
    } else {
        Write-Host "  Agent Skill      : Skipped (skills\seedline not found next to installer)" -ForegroundColor Yellow
    }
}

# Register per-user Uninstall entry in Windows Installed Apps
$uninstallReg = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$AppName"
New-Item -Path $uninstallReg -Force | Out-Null
$exeSizeKb = [int][Math]::Ceiling((Get-Item -LiteralPath $targetExe).Length / 1KB)
Set-ItemProperty -Path $uninstallReg -Name "DisplayName" -Value $AppName
Set-ItemProperty -Path $uninstallReg -Name "DisplayVersion" -Value $AppVersion
Set-ItemProperty -Path $uninstallReg -Name "Publisher" -Value "SeedLine Contributors"
Set-ItemProperty -Path $uninstallReg -Name "InstallLocation" -Value $InstallDir
Set-ItemProperty -Path $uninstallReg -Name "DisplayIcon" -Value $targetExe
Set-ItemProperty -Path $uninstallReg -Name "EstimatedSize" -Type DWord -Value $exeSizeKb
Set-ItemProperty -Path $uninstallReg -Name "NoModify" -Type DWord -Value 1
Set-ItemProperty -Path $uninstallReg -Name "NoRepair" -Type DWord -Value 1
Set-ItemProperty -Path $uninstallReg -Name "UninstallString" -Value "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$uninstallDst`""

Write-Host ""
Write-Host "$AppName v$AppVersion installed successfully." -ForegroundColor Green
Write-Host "  Registry data    : $(Join-Path $env:APPDATA 'SeedLine\registry.json')"
Write-Host "  Uninstall script : $uninstallDst"

if ($Launch) {
    Start-Process -FilePath $targetExe -WorkingDirectory $InstallDir
    Write-Host "  Launched $AppName."
}
