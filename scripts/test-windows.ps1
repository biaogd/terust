# Run from the checkout root after cargo build --locked -p terust.
param([string]$Executable = 'target/debug/terust.exe', [string]$TestVault)
$ErrorActionPreference = 'Stop'
$exe = (Resolve-Path -LiteralPath $Executable).Path
$scratch = New-Item -ItemType Directory -Path (Join-Path ([IO.Path]::GetTempPath()) ([guid]::NewGuid()))
$previous = $env:TERUST_DATA_DIR
if (-not ('TerustFrameCheck' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class TerustFrameCheck {
    [StructLayout(LayoutKind.Sequential)]
    struct Rect { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr window, out Rect rect);
    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr window, out Rect rect);
    public static int CaptionHeight(IntPtr window) {
        Rect frame, client;
        if (!GetWindowRect(window, out frame) || !GetClientRect(window, out client))
            throw new InvalidOperationException("Cannot measure the desktop frame");
        return (frame.Bottom - frame.Top - client.Bottom) - (frame.Right - frame.Left - client.Right);
    }
}
'@
}
function Wait-TerustHosts([System.Diagnostics.Process]$process) {
    $deadline = [DateTime]::UtcNow.AddSeconds(45)
    do {
        Start-Sleep -Milliseconds 250
        $process.Refresh()
        if ($process.HasExited) { throw "Desktop exited with code $($process.ExitCode)" }
        if ($process.MainWindowTitle -eq 'Terust - Hosts' -and $process.Responding) {
            $caption = [TerustFrameCheck]::CaptionHeight($process.MainWindowHandle)
            if ($caption -le 0) { throw "The native title bar is missing ($caption)" }
            Write-Output "Windows desktop native title bar height $caption"
            $db = Get-Item (Join-Path $env:TERUST_DATA_DIR 'vault.sqlite3')
            if ($db.Length -le 0) { throw 'Empty vault' }
            return
        }
        if ([DateTime]::UtcNow -gt $deadline) { throw 'No responsive Hosts window' }
    } while ($true)
}

$process = $null
$second = $null
$stderr = Join-Path $scratch.FullName 'startup.log'
try {
    $env:TERUST_DATA_DIR = Join-Path $scratch.FullName 'Terust 测试'
    if ($TestVault) { $env:TERUST_DATA_DIR = $TestVault }
    $process = Start-Process -FilePath $exe -PassThru -RedirectStandardError $stderr
    Wait-TerustHosts $process
    Write-Output 'Windows desktop opened Hosts and initialized the isolated vault'

    $lockLog = Join-Path $scratch.FullName 'lock.log'
    $second = Start-Process -FilePath $exe -PassThru -RedirectStandardError $lockLog
    if (!$second.WaitForExit(10000) -or $second.ExitCode -eq 0) {
        throw 'A second desktop was able to open the same vault'
    }
    if (!(Select-String -LiteralPath $lockLog -Quiet -SimpleMatch 'Another Terust desktop')) {
        throw 'The second process failed for an unexpected reason'
    }
    if (!$process.CloseMainWindow() -or !$process.WaitForExit(15000) -or $process.ExitCode -ne 0) {
        throw 'Desktop did not exit cleanly'
    }
    $stderr = Join-Path $scratch.FullName 'reopen.log'
    $process = Start-Process -FilePath $exe -PassThru -RedirectStandardError $stderr
    Wait-TerustHosts $process
    Write-Output 'Windows desktop rejected a duplicate instance and reopened the vault after closing'
} catch {
    if (Test-Path $stderr) { Get-Content $stderr -Tail 30 }
    throw
} finally {
    if ($second -and !$second.HasExited) { $second.Kill($true); $second.WaitForExit() }
    if ($process -and !$process.HasExited) {
        $null = $process.CloseMainWindow()
        if (!$process.WaitForExit(5000)) { $process.Kill($true); $process.WaitForExit() }
    }
    $env:TERUST_DATA_DIR = $previous
    Remove-Item -LiteralPath $scratch.FullName -Recurse -Force
}
