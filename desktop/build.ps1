#Requires -Version 7.0
[CmdletBinding()]
param([ValidateSet('dev','quick','release')][string]$Profile='quick',
      [string]$TargetDir="$PSScriptRoot/target", [switch]$Capture, [switch]$Test)
$ErrorActionPreference='Stop'
$PSNativeCommandUseErrorActionPreference=$true
$TargetDir=$ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($TargetDir)
Push-Location $PSScriptRoot
try {
    $folder=if ($Profile -eq 'dev') {'debug'} else {$Profile}
    $out=[IO.Directory]::CreateDirectory("$TargetDir/$folder").FullName
    $mail=Test-Path 'apps/mail-desktop/Cargo.toml'
    $workers=if ($mail) { @{engine='mailviewer-engine';preview='mail-evidence-preview'} } else { @{engine='ntfstracer-cli'} }
    foreach ($key in $workers.Keys) {
        cargo build --release --locked --manifest-path "../$key/Cargo.toml" --target-dir "../$key/target"
        Copy-Item -LiteralPath "../$key/target/release/$($workers[$key]).exe" -Destination $out -Force
    }
    if ($mail) {
        if ($env:FORENSIC_BUILD_ROOTS) {
            python -B bundle.py --prepare-preview "$out/mail-evidence-preview.exe"
        }
        dotnet build workers/MailBridge -c Release --artifacts-path target/dotnet -v quiet
        Copy-Item -Path target/dotnet/bin/MailBridge/release/* -Destination $out -Recurse -Force
    }
    $options=@('--workspace','--profile',$Profile,'--locked','--target-dir',$TargetDir)
    if ($Capture) {$options+=@('--features','desktop-shell/capture')}
    cargo build @options
    if ($Test) {cargo test @options}
} finally { Pop-Location }
