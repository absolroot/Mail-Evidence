[CmdletBinding()]
param([Parameter(Mandatory)][string]$Destination)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$root = (Resolve-Path "$PSScriptRoot/../..").Path
$stage = [IO.Directory]::CreateDirectory($Destination).FullName
& "$root/desktop/build.ps1" -Profile quick -Capture
$bin = "$root/desktop/target/quick"
$fixtures = "$root/tests/fixtures/readme-demo"
$keys = 'FORENSIC_TEST_MARKS','FORENSIC_CAPTURE','FORENSIC_README'
$prior = @{}
foreach ($key in $keys) { $prior[$key] = [Environment]::GetEnvironmentVariable($key) }
try {
    $env:FORENSIC_TEST_MARKS = "$stage/marks"
    $env:FORENSIC_README = '1'
    foreach ($name in 'mail') {
        $env:FORENSIC_CAPTURE = "$stage/$name"
        $files = @("$fixtures/Inbox.mbox", "$fixtures/Sent.mbox")
        $arguments = $files | ForEach-Object { '"' + (Resolve-Path -LiteralPath $_).Path + '"' }
        $proc = Start-Process -WindowStyle Hidden -WorkingDirectory $bin -FilePath "$bin/$name-desktop.exe" -ArgumentList $arguments -RedirectStandardOutput "$stage/$name.log" -RedirectStandardError "$stage/$name.err" -PassThru
        if (!$proc.WaitForExit(100000)) { $proc.Kill(); throw "$name capture timed out" }
        Get-Content "$stage/$name.log"
        if ($proc.ExitCode -ne 0 -or !(Select-String -LiteralPath "$stage/$name.log" -SimpleMatch 'PASS README en-US' -Quiet)) {
            Get-Content "$stage/$name.err" -First 12
            throw "$name README capture failed ($($proc.ExitCode))"
        }
    }
} finally {
    foreach ($key in $keys) { [Environment]::SetEnvironmentVariable($key, $prior[$key]) }
}
