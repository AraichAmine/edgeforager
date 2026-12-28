@echo off
setlocal
set "EDGEFORAGER_SETUP=%~f0"
"%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe" -NoLogo -NoProfile -Command "$text=[IO.File]::ReadAllText($env:EDGEFORAGER_SETUP); & ([scriptblock]::Create(($text -split '(?m)^# Windows setup\r?$',2)[1]))"
if errorlevel 1 (
  echo EdgeForager setup stopped. Read the message above and run this installer again.
  if not defined CI pause
  exit /b 1
)
exit /b 0

# Windows setup
$ErrorActionPreference = 'Stop'
$OutputEncoding = [Text.UTF8Encoding]::new($false)
$wsl = Join-Path $env:SystemRoot 'System32\wsl.exe'
$distro = 'EdgeForager'
$folder = Split-Path -Parent $env:EDGEFORAGER_SETUP
$files = @{}
# @release-files@
$kind = 'release'
if (!$files.Count) {
    $kind = 'source'
    foreach ($file in 'deploy/windows/bootstrap.sh','deploy/windows/setup.sh','deploy/windows/start.sh','deploy/wsl.sh','policies/agent.yaml') {
        $files[$file] = [IO.File]::ReadAllText((Join-Path $folder $file))
    }
}
function Invoke-Ubuntu([string]$User, [string]$Script) {
    # Read the whole program before running it. Apt and sandbox exec must not
    # consume subsequent shell commands on stdin. Absorb the last CR in a comment.
    ("run_setup() {`n" + $Script.Replace("`r","") + "`n}`nrun_setup </dev/null`n# end") |
        & $wsl -d $distro -u $User --cd / --exec /bin/bash -se
    if ($LASTEXITCODE -ne 0) { throw "Ubuntu setup failed (exit $LASTEXITCODE)." }
}
function Test-Wsl {
    & $wsl --version *> $null
    if ($LASTEXITCODE -ne 0) { return $false }
    & $wsl --status *> $null
    return ($LASTEXITCODE -eq 0)
}

Write-Host 'EdgeForager for Windows - WSL 2, Ubuntu 24.04, Docker Engine and OpenShell'
if ([Environment]::OSVersion.Version.Build -lt 22000 -or !(Test-Path -LiteralPath $wsl)) {
    throw 'Use Windows 11 with the Windows Subsystem for Linux available.'
}
if (!(Test-Wsl)) {
    Write-Host 'Approve the Windows prompt to enable WSL 2.'
    $process = Start-Process -FilePath $wsl -ArgumentList '--install','--no-distribution' -Verb RunAs -WindowStyle Hidden -Wait -PassThru
    if ($process.ExitCode -eq 3010 -or !(Test-Wsl)) {
        throw "Windows needs WSL 2. Restart Windows and reopen this file. WSL exit code $($process.ExitCode)."
    }
}
$installed = @(& $wsl --list --quiet | ForEach-Object { ($_ -replace "\x00","").Trim() })
if ($LASTEXITCODE -ne 0) { throw 'Could not list distributions. Check wsl --status and restart Windows if prompted.' }
$mode = 'existing'
if ($installed -notcontains $distro) {
    Write-Host 'Creating a dedicated Ubuntu distribution. Other distributions are left in place.'
    & $wsl --install Ubuntu-24.04 --name $distro --version 2 --no-launch
    if ($LASTEXITCODE -ne 0) { throw 'Could not create EdgeForager. Check virtualization and run wsl --update.' }
    $mode = 'new'
}
$env:EDGEFORAGER_PACKAGE_DIR = $folder
$env:WSLENV = 'EDGEFORAGER_PACKAGE_DIR/p'
Invoke-Ubuntu root ("set -- $mode $kind`n" + $files['deploy/windows/bootstrap.sh'])
& $wsl --manage $distro --set-default-user edgeforager
if ($LASTEXITCODE -ne 0) { throw 'Could not set the Ubuntu user. Run wsl --update and retry.' }

$stage = "set -eu`numask 077`ncd ~`nmkdir -p .local/share/edgeforager-wsl`ncd .local/share/edgeforager-wsl`nmkdir -p deploy policies`n"
foreach ($file in 'deploy/windows/start.sh','deploy/wsl.sh','policies/agent.yaml','install.sh') {
    if (!$files.ContainsKey($file)) { continue }
    $dest = $file.Replace('deploy/windows/', '')
    $stage += "cat > $dest <<'EF_FILE_END'`n" + $files[$file] + "`nEF_FILE_END`n"
}
Invoke-Ubuntu edgeforager ($stage + "set -- $kind`n" + $files['deploy/windows/setup.sh'])

$start = [Environment]::GetFolderPath('Programs')
$link = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path $start 'EdgeForager.lnk'))
$link.TargetPath = $wsl
$link.Arguments = '-d EdgeForager -u edgeforager --cd ~ --exec /bin/bash .local/share/edgeforager-wsl/start.sh'
$link.WorkingDirectory = $env:USERPROFILE
$link.Save()
Write-Host 'Installed. Next time open EdgeForager from the Windows Start menu.'
& $wsl -d $distro -u edgeforager --cd '~' --exec /bin/bash .local/share/edgeforager-wsl/start.sh
exit $LASTEXITCODE
