#Requires -Version 7.0
[CmdletBinding()]
param([Parameter(Mandatory)][string]$OutputDirectory,[string]$TargetDir="$PSScriptRoot/target",
      [string]$RuntimeVersion='10.0.11')
$ErrorActionPreference='Stop'
$PSNativeCommandUseErrorActionPreference=$true
$output=$ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDirectory)
if(Test-Path -LiteralPath $output){throw "Choose a new output directory: $output"}
$TargetDir=$ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($TargetDir)
Push-Location $PSScriptRoot
$temp=[IO.Directory]::CreateTempSubdirectory('desktop-package-')
$previous = @{}
foreach ($key in 'CARGO_ENCODED_RUSTFLAGS','CARGO_PROFILE_QUICK_DEBUG','CFLAGS','CXXFLAGS','FORENSIC_BUILD_ROOTS') {
    $previous[$key] = [Environment]::GetEnvironmentVariable($key)
}
try {
    . ./release-env.ps1 -TargetDir $TargetDir
    $classic=Join-Path $temp.FullName 'classic'
    $mail=Test-Path 'apps/mail-desktop/Cargo.toml'
    $native=if($mail){'../third_party/ntfs-tracer/modules/EvidenceImage/Logical/Native'}else{'../modules/EvidenceImage/Logical/Native'}
    if(!(Test-Path "$native/NtfsTracer.libewf.dll") -or (!$mail -and !(Test-Path "$native/NtfsTracer.libewf.x86.dll"))){
        throw "Build the native DLLs first. See $native/README.md"
    }
    ./build.ps1 -TargetDir $TargetDir -Test
    if($mail){
        & ../tools/publish-mail-evidence.ps1 -Variant Both -OutputDirectory $classic -WorkerPath "$TargetDir/quick/mail-evidence-preview.exe" -FormatWorkerPath "$TargetDir/quick/mailviewer-engine.exe" -RuntimeVersion $RuntimeVersion
        foreach($variant in 'compact','standalone'){
            $bundled=($variant -eq 'standalone').ToString().ToLowerInvariant()
            dotnet publish workers/MailBridge --artifacts-path "$temp/dotnet-$variant" -c Release -r win-x64 --self-contained $bundled "-p:RuntimeFrameworkVersion=$RuntimeVersion" -p:PublishSingleFile=true -p:IncludeNativeLibrariesForSelfExtract=true "-p:EnableCompressionInSingleFile=$bundled" -p:DebugType=None -p:DebugSymbols=false -o "$classic/bridge-$variant"
        }
        $packages=((dotnet nuget locals global-packages --list) -split ': ',2)[1].Trim()
        $runtime="$packages/microsoft.netcore.app.runtime.win-x64/$RuntimeVersion"
        $null=[IO.Directory]::CreateDirectory("$classic/runtime")
        Copy-Item "$runtime/LICENSE.TXT" "$classic/runtime/dotnet-LICENSE.txt"
        Copy-Item "$runtime/THIRD-PARTY-NOTICES.TXT" "$classic/runtime/dotnet-THIRD-PARTY-NOTICES.txt"
        Copy-Item "$packages/microsoft.windowsdesktop.app.runtime.win-x64/$RuntimeVersion/LICENSE" "$classic/runtime/windowsdesktop-LICENSE.txt"
        Invoke-WebRequest "https://raw.githubusercontent.com/dotnet/wpf/v$RuntimeVersion/THIRD-PARTY-NOTICES.TXT" -OutFile "$classic/runtime/WPF-THIRD-PARTY-NOTICES.txt"
    }else{
        python -B ../scripts/package-windows.py $classic --runtime-version $RuntimeVersion
    }
    python -B bundle.py $classic "$TargetDir/quick" "$temp/release"
    Copy-Item -LiteralPath "$temp/release" -Destination $output -Recurse
} finally {
    foreach ($key in $previous.Keys) {
        [Environment]::SetEnvironmentVariable($key, $previous[$key])
    }
    Pop-Location
    if($temp.Parent.FullName.TrimEnd('\') -eq [IO.Path]::GetTempPath().TrimEnd('\') -and $temp.Name.StartsWith('desktop-package-')){
        Remove-Item -LiteralPath $temp.FullName -Recurse -Force
    }
}
