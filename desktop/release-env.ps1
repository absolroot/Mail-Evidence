# Run in the isolated package process before any Cargo or .NET build.
param([Parameter(Mandatory)][string]$TargetDir)
$source = (Resolve-Path "$PSScriptRoot/..").Path
$paths = [ordered]@{}
function Add-BuildPath([string]$directory, [string]$alias) {
    if ($directory) {
        $absolute = [IO.Path]::GetFullPath($directory).TrimEnd('\')
        if ($absolute.Length -gt 2) { $paths[$absolute] = $alias }
    }
}
Add-BuildPath $env:USERPROFILE 'profile'
Add-BuildPath $env:TEMP 'temp'
Add-BuildPath $env:RUSTUP_HOME 'toolchain'
Add-BuildPath ($env:CARGO_HOME ?? "$HOME/.cargo") 'cargo'
Add-BuildPath $source 'source'
Add-BuildPath $TargetDir 'target'
$flags = @()
if (Test-Path "$source/gui/NtfsTracer.csproj") {
    # CARGO_ENCODED_RUSTFLAGS takes precedence over .cargo/config.toml.
    $flags += '-Ctarget-feature=+crt-static'
}
foreach ($prefix in ($paths.Keys | Sort-Object Length)) {
    $flags += "--remap-path-prefix=$prefix=$($paths[$prefix])"
    $flags += "--remap-path-prefix=$($prefix.Replace('\','/'))=$($paths[$prefix])"
}
$env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]31
$env:CARGO_PROFILE_QUICK_DEBUG = '0'
# tree-sitter's C assertions can embed wide __FILE__ strings outside rustc's path mapping.
$env:CFLAGS = "$env:CFLAGS /DNDEBUG".Trim()
$env:CXXFLAGS = "$env:CXXFLAGS /DNDEBUG".Trim()
$env:FORENSIC_BUILD_ROOTS = ($paths.Keys -join ';')
