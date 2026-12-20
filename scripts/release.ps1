param(
    [string[]]$Packages = @("images","pdf","media","archives","data","utilities"),
    [string]$BaseUrl,
    [switch]$SkipBuild
)
$ErrorActionPreference = "Stop"
$target = if ($IsWindows) { "windows-x86_64" } elseif ($IsLinux) { "linux-x86_64" } else { throw "Unsupported OS" }
if ([Runtime.InteropServices.RuntimeInformation]::OSArchitecture -ne "X64") { throw "Expected x86-64" }
$suffix = if ($IsWindows) { ".exe" } else { "" }
if (!$SkipBuild) {
    cargo build --release --locked --workspace
    if ($LASTEXITCODE) { throw "Build failed" }
}
& ./scripts/notices.ps1
$out = "dist/0.1.0/$target"
if (Test-Path -LiteralPath $out) { throw "Move $out before creating another release" }
$null = New-Item -ItemType Directory -Path "$out/core","$out/portable"
Copy-Item -LiteralPath "target/release/scovil$suffix","LICENSE","target/THIRD-PARTY.txt" -Destination "$out/core"
Copy-Item -LiteralPath "docs/QUICKSTART.md" -Destination "$out/core/README.md"
Copy-Item -LiteralPath "docs/SCOVIL-AI.md","docs/tools.json","CITATION.cff" -Destination "$out/core"
Copy-Item -LiteralPath "examples","schemas" -Destination "$out/core" -Recurse
Copy-Item -Path "$out/core/*" -Destination "$out/portable" -Recurse
$null = New-Item -ItemType File -Path "$out/portable/portable.flag"
$pack = "target/release/scovil-pack$suffix"
& $pack --notices target/THIRD-PARTY.txt --out "$out/portable/registry" @Packages
if ($LASTEXITCODE) { throw "Packaging failed" }
if ($BaseUrl) {
    & $pack --notices target/THIRD-PARTY.txt --base-url $BaseUrl --out "$out/publish" @Packages
    if ($LASTEXITCODE) { throw "Publishing index failed" }
}
foreach ($kind in "core","portable") {
    if ($IsWindows) {
        Compress-Archive -Path "$out/$kind/*" -DestinationPath "$out/scovil-$kind-$target.zip"
    } else {
        tar -czf "$out/scovil-$kind-$target.tar.gz" -C "$out/$kind" .
        if ($LASTEXITCODE) { throw "tar failed" }
    }
}
Get-ChildItem -LiteralPath $out -File | Get-FileHash -Algorithm SHA256 | Format-Table Hash,Path
