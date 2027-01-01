# SM Craft - install or update (Windows PowerShell 5.1+ and PowerShell 7)
#   irm https://raw.githubusercontent.com/solomarch/sm-craft/main/install.ps1 | iex
# Running it again updates to the newest release. Set SOLOCRAFT_FORCE=1 to reinstall.
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
try { [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12 } catch {}

$Repo = if ($env:SOLOCRAFT_REPO) { $env:SOLOCRAFT_REPO } elseif ($env:SMCRAFT_REPO) { $env:SMCRAFT_REPO } else { "solomarch/sm-craft" }
$Headers = @{ "User-Agent" = "solocraft-installer" }

if ($args -contains "--uninstall" -or $args -contains "-Uninstall" -or $env:SOLOCRAFT_UNINSTALL -eq "1") {
    if (Get-Process -Name "smcraft-ui","solocraft-launcher" -ErrorAction SilentlyContinue) {
        throw "SM Craft is running. Close it (and any game started from it), then run uninstall again."
    }
    $clientDir = Join-Path $env:APPDATA "SoloCraft\client"
    $instDir = Join-Path $env:APPDATA "SoloCraft\instances"
    $stateDir = Join-Path $env:LOCALAPPDATA "SoloCraft-installer"
    Remove-Item "$clientDir\solocraft-client-*.jar*" -Force -ErrorAction SilentlyContinue
    if (Test-Path $instDir) {
        Get-ChildItem -Path $instDir -Directory -ErrorAction SilentlyContinue | ForEach-Object {
            Remove-Item (Join-Path $_.FullName ".minecraft\mods\solocraft-client.jar*") -Force -ErrorAction SilentlyContinue
        }
    }
    Remove-Item $stateDir -Recurse -Force -ErrorAction SilentlyContinue
    Write-Host "Removed SM Craft Client mod files and installer state." -ForegroundColor Green
    return
}

Write-Host "SM Craft - looking for the latest version ..." -ForegroundColor Cyan
try {
    $rel = Invoke-RestMethod -Uri "https://api.github.com/repos/$Repo/releases/latest" -Headers $Headers
} catch {
    throw "Could not read the latest release of $Repo. Is the repository public, and has a release been published yet? ($_)"
}
$tag = $rel.tag_name

$stateDir = Join-Path $env:LOCALAPPDATA "SoloCraft-installer"
New-Item -ItemType Directory -Force -Path $stateDir | Out-Null
$stamp = Join-Path $stateDir "version.txt"
$have = ""
if (Test-Path $stamp) { $have = (Get-Content $stamp -Raw).Trim() }

if ($have -eq $tag -and -not $env:SOLOCRAFT_FORCE) {
    Write-Host "SM Craft is already up to date ($tag)." -ForegroundColor Green
} else {
    if (Get-Process -Name "smcraft-ui","solocraft-launcher" -ErrorAction SilentlyContinue) {
        throw "SM Craft is running. Close it (and any game started from it), then run this command again."
    }
    $asset = $rel.assets | Where-Object { $_.name -like "*-setup.exe" } | Select-Object -First 1
    if (-not $asset) {
        throw "Release $tag has no Windows installer yet (its build may still be running). Try again in a few minutes."
    }
    $exe = Join-Path $env:TEMP $asset.name
    Write-Host "Downloading $($asset.name) ($tag) ..."
    Invoke-WebRequest -Uri $asset.browser_download_url -OutFile $exe -Headers $Headers -UseBasicParsing
    Write-Host "Installing ..."
    $p = Start-Process -FilePath $exe -ArgumentList "/S" -Wait -PassThru
    if ($p.ExitCode -ne 0) { throw "The installer exited with code $($p.ExitCode)." }
    Remove-Item $exe -Force -ErrorAction SilentlyContinue
    Set-Content -Path $stamp -Value $tag
    Write-Host "Installed SM Craft $tag." -ForegroundColor Green
}

# In-game menu mod: one small jar per Minecraft version, picked automatically by the launcher.
$dataRoot = Join-Path $env:APPDATA "SMCraft"
$legacyDataRoot = Join-Path $env:APPDATA "SoloCraft"
if (-not (Test-Path $dataRoot) -and (Test-Path $legacyDataRoot)) { $dataRoot = $legacyDataRoot }
$clientDir = Join-Path $dataRoot "client"
New-Item -ItemType Directory -Force -Path $clientDir | Out-Null
$jars = @($rel.assets | Where-Object { ($_.name -like "smcraft-client-*.jar" -or $_.name -like "solocraft-client-*.jar") -and $_.name -notlike "*-sources.jar" -and $_.name -notlike "*-dev.jar" })
$updated = 0
$keep = @{}
foreach ($j in $jars) {
    $keep[$j.name] = $true
    $dest = Join-Path $clientDir $j.name
    if (-not (Test-Path $dest) -or (Get-Item $dest).Length -ne $j.size) {
        Invoke-WebRequest -Uri $j.browser_download_url -OutFile "$dest.part" -Headers $Headers -UseBasicParsing
        Move-Item -Force "$dest.part" $dest
        $updated++
    }
}
if ($jars.Count -gt 0) {
    Get-ChildItem -Path $clientDir -Filter "*.jar" -ErrorAction SilentlyContinue | Where-Object { ($_.Name -like "smcraft-client-*.jar" -or $_.Name -like "solocraft-client-*.jar") -and -not $keep.ContainsKey($_.Name) } | Remove-Item -Force -ErrorAction SilentlyContinue
    $latest121 = Get-ChildItem -Path $clientDir -Filter "*-1.21.x-*.jar" -ErrorAction SilentlyContinue | Where-Object { $_.Name -like "smcraft-client-*" -or $_.Name -like "solocraft-client-*" } | Sort-Object Name -Descending | Select-Object -First 1
    $instRoot = Join-Path $dataRoot "instances"
    if (Test-Path $instRoot) {
        Get-ChildItem -Path $instRoot -Directory -ErrorAction SilentlyContinue | ForEach-Object {
            $modsDir = Join-Path $_.FullName ".minecraft\mods"
            $m = Join-Path $modsDir "smcraft-client.jar"
            $legacyM = Join-Path $modsDir "solocraft-client.jar"
            $metaPath = Join-Path $_.FullName "instance.json"
            if ((-not (Test-Path $m) -and -not (Test-Path $legacyM)) -or -not (Test-Path $metaPath)) { return }
            try {
                $meta = Get-Content $metaPath -Raw | ConvertFrom-Json
                $mcVer = if ($meta.mcVersion) { [string]$meta.mcVersion } elseif ($meta.mc_version) { [string]$meta.mc_version } else { "" }
                if (-not $mcVer) { return }
                $srcJar = if ($mcVer -like "1.21*") {
                    $latest121
                } else {
                    Get-ChildItem -Path $clientDir -Filter "*-$mcVer-*.jar" -ErrorAction SilentlyContinue | Where-Object { $_.Name -like "smcraft-client-*" -or $_.Name -like "solocraft-client-*" } | Sort-Object Name -Descending | Select-Object -First 1
                }
                if ($srcJar) {
                    Copy-Item -Path $srcJar.FullName -Destination $m -Force -ErrorAction Stop
                    if (Test-Path $legacyM) { Remove-Item -Path $legacyM -Force -ErrorAction SilentlyContinue }
                }
            } catch {}
        }
    }
    Write-Host "SM Craft Client mod files: $($jars.Count) Minecraft versions available ($updated new or updated)."
}
Write-Host "Done. Open 'SM Craft' from the Start menu." -ForegroundColor Green
