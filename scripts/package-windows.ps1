param([Parameter(Mandatory)][string]$Tag)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
if ($Tag -notmatch '^v\d+\.\d+\.\d+(-(alpha|beta|rc)\.\d+)?$') { throw 'Invalid version' }
$version = $Tag.Substring(1)
$compiler = Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'
$sdk = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
$rc = Get-ChildItem -Path "$sdk\10.*\x64\rc.exe" | Sort-Object FullName -Descending | Select-Object -First 1
if (!$rc -or !(Test-Path $compiler)) { throw 'Install the Windows SDK and Inno Setup 6' }
Get-Command clang-cl -ErrorAction Stop | Out-Null
magick apps/desktop/macos/Terust.png -define icon:auto-resize=256,128,64,48,32,16 dist/terust.ico
Set-Content -LiteralPath dist/terust.rc -Encoding ascii -Value '1 ICON "terust.ico"'
Push-Location dist
try { & $rc.FullName /nologo terust.rc } finally { Pop-Location }
node scripts/release-assets.mjs stage $Tag
& $compiler /Qp "/DVersion=$version" scripts/terust.iss

function Run-Installer([string]$file, [switch]$Update) {
    $options = @('/VERYSILENT','/SUPPRESSMSGBOXES','/NORESTART','/SP-')
    if ($Update) { $options += '/UPDATE=1' }
    $process = Start-Process -FilePath $file -ArgumentList $options -Wait -PassThru
    if ($process.ExitCode -ne 0) { throw "Installer exited with $($process.ExitCode)" }
}

if ($env:GITHUB_ACTIONS -eq 'true' -and $env:RUNNER_ENVIRONMENT -eq 'github-hosted') {
    $setup = (Resolve-Path "dist/native/Terust-$version-Windows-x64-Setup.exe").Path
    $app = Join-Path $env:LOCALAPPDATA 'Programs\Terust'
    $shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'Terust.lnk'
    $exe = Join-Path $app 'bin\terust.exe'
    $vault = Join-Path $env:RUNNER_TEMP 'Terust 验收'
    if ((Test-Path $app) -or (Test-Path $shortcut) -or (Test-Path $vault)) { throw 'Expected a clean runner' }
    Run-Installer $setup
    if (!(Test-Path $shortcut)) { throw 'Missing Start menu shortcut' }
    $link = (New-Object -ComObject WScript.Shell).CreateShortcut($shortcut)
    if ($link.TargetPath -ne $exe) { throw 'Incorrect shortcut' }
    foreach ($resource in 'bin\terust.exe','Resources\README.md','Resources\LICENSE','Resources\THIRD-PARTY-NOTICES.txt') {
        if ((Get-FileHash "$app\$resource").Hash -ne (Get-FileHash "dist\stage\$resource").Hash) {
            throw "Changed installed file $resource"
        }
    }
    & ./scripts/test-windows.ps1 -Executable $exe -TestVault $vault
    $before = (Get-FileHash "$vault\vault.sqlite3").Hash
    Run-Installer $setup -Update
    if ((Get-FileHash "$vault\vault.sqlite3").Hash -ne $before) { throw 'Reinstall changed vault' }
    & ./scripts/test-windows.ps1 -Executable $exe -TestVault $vault
    $before = (Get-FileHash "$vault\vault.sqlite3").Hash
    Run-Installer "$app\unins000.exe"
    if ((Test-Path $exe) -or (Test-Path $shortcut)) { throw 'Uninstall left executable or shortcut' }
    if ((Get-FileHash "$vault\vault.sqlite3").Hash -ne $before) { throw 'Uninstall changed vault' }
    Write-Output 'Setup installed, reinstalled, reopened and uninstalled with the vault intact'
}
node scripts/release-assets.mjs seal $Tag
