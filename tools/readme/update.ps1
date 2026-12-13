[CmdletBinding()]
param([string]$Only, [switch]$Check, [switch]$DocsOnly, [switch]$RefreshWalkthrough)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
if (($Check -and $DocsOnly) -or (($Check -or $DocsOnly) -and ($Only -or $RefreshWalkthrough)) -or ($Only -and $RefreshWalkthrough)) {
    throw 'Choose one mode: -Check, -DocsOnly, -Only <feature>, or -RefreshWalkthrough.'
}
$root = (Resolve-Path "$PSScriptRoot/../..").Path
$config = Get-Content "$PSScriptRoot/gallery.json" -Raw -Encoding utf8 | ConvertFrom-Json
if ($Only -and $Only -cnotin $config.groups.features.id) {throw "Unknown feature: $Only"}
if ($RefreshWalkthrough -and !$config.walkthrough) {throw 'This product has no separate walkthrough.'}
$oldUtf8 = $env:PYTHONUTF8
$env:PYTHONUTF8 = '1'
$id = [guid]::NewGuid().ToString('N')
$started = [datetime]::UtcNow
$phase = 'preflight'
$result = 'failed'
$timer = [Diagnostics.Stopwatch]::StartNew()
Write-Output "README run=$id start=$($started.ToString('o')) features=$($config.groups.features.id.Count) selected=$Only check=$Check docs=$DocsOnly walkthrough=$RefreshWalkthrough"
Push-Location $root
try {
    python -B -c 'from PIL import Image;print("Pillow",Image.__version__)'
    $kit = "$PSScriptRoot/kit.py"
    if ($Check) { $phase = 'check'; python -B $kit --check }
    elseif ($DocsOnly) { $phase = 'docs'; python -B $kit }
    else {
        $phase = 'capture-and-encode'
        $build = {
            param($scratch)
            & "$PSScriptRoot/capture.ps1" -Destination $scratch
            $options = @('--frames',$scratch)
            if ($Only) { $options += @('--only',$Only) }
            if ($RefreshWalkthrough) { $options += '--walkthrough' }
            Write-Output "README run=$id phase=encode"
            python -B $kit @options
        }
        $wrapper = Join-Path (Split-Path $root) 'Invoke-TemporaryBuild.ps1'
        if (Test-Path -LiteralPath $wrapper) {
            & $wrapper $build
        } else {
            $tmp = [IO.Directory]::CreateTempSubdirectory('readme-build-')
            try { & $build $tmp.FullName }
            finally {
                $parent = (Get-Item -LiteralPath ([IO.Path]::GetTempPath())).FullName.TrimEnd('\')
                if ($tmp.Parent.FullName.TrimEnd('\') -ne $parent -or !$tmp.Name.StartsWith('readme-build-')) {
                    throw 'Unexpected temporary directory'
                }
                Remove-Item -LiteralPath $tmp.FullName -Recurse -Force
            }
        }
        $phase='check'
        python -B $kit --check
    }
    $result = 'passed'
} finally {
    $env:PYTHONUTF8 = $oldUtf8
    Pop-Location
    Write-Output "README run=$id end=$([datetime]::UtcNow.ToString('o')) phase=$phase status=$result elapsed=$($timer.ElapsedMilliseconds)ms"
}
