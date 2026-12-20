param(
    [string]$BaseUrl = "https://github.com/NuclearVenom/Scovil/releases/download/v0.1.0",
    [string]$OutputRoot = "dist/0.1.0",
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
$out = "$OutputRoot/$target"
if (Test-Path -LiteralPath $out) { throw "Choose another -OutputRoot or move $out before creating another release" }
$pack = "target/release/scovil-pack$suffix"
& $pack --notices target/THIRD-PARTY.txt --base-url $BaseUrl --out "$out/publish" --distributions $out
if ($LASTEXITCODE) { throw "Assembly failed" }
# Test the published bytes via an offline sibling index.
$index = Get-Content "$out/publish/index.json" -Raw | ConvertFrom-Json -Depth 100
Move-Item -LiteralPath "$out/publish/index.json" -Destination "$out/publish/index-$target.json"
foreach ($pkg in $index.packages) { $pkg.url = $pkg.url.Split('/')[-1] }
$index | ConvertTo-Json -Depth 100 | Set-Content "$out/publish/local.json" -Encoding utf8NoBOM
foreach ($kind in "core","air") {
    Copy-Item -LiteralPath "LICENSE","target/THIRD-PARTY.txt","docs/SCOVIL-AI.md","docs/tools.json","CITATION.cff" -Destination "$out/$kind"
    Copy-Item -LiteralPath "docs/QUICKSTART.md" -Destination "$out/$kind/README.md"
    Copy-Item -LiteralPath "examples","schemas" -Destination "$out/$kind" -Recurse
    if ($IsWindows) {
        [IO.Compression.ZipFile]::CreateFromDirectory("$out/$kind","$out/scovil-$kind-$target.zip")
    } else {
        tar -czf "$out/scovil-$kind-$target.tar.gz" -C "$out/$kind" .
        if ($LASTEXITCODE) { throw "tar failed" }
    }
}
Get-ChildItem -LiteralPath $out -File | Get-FileHash -Algorithm SHA256 | Format-Table Hash,Path
