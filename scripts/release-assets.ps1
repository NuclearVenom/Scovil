# Collect both platform builds in one flat GitHub Release upload directory.
param([string]$Root = "dist/0.1.0")
$ErrorActionPreference = 'Stop'
$out = Join-Path $Root 'github-release'
if (Test-Path -LiteralPath $out) { throw "Move $out before assembling another release" }
$assets = @()
$packages = @()
foreach ($target in 'windows-x86_64','linux-x86_64') {
    $dir = Join-Path $Root $target
    $ext = if ($target.StartsWith('windows')) { 'zip' } else { 'tar.gz' }
    foreach ($kind in 'air','core') {
        $assets += Get-Item -LiteralPath "$dir/scovil-$kind-$target.$ext"
    }
    $index = Get-Item -LiteralPath "$dir/publish/index-$target.json"
    $assets += $index
    $doc = Get-Content -LiteralPath $index.FullName -Raw | ConvertFrom-Json -Depth 100
    if ($doc.schema -ne 1 -or $doc.packages.Count -ne 7) { throw "Incomplete index for $target" }
    foreach ($pkg in $doc.packages) {
        $name = "$($pkg.id)-$($pkg.version)-$target.zip"
        if ($pkg.target -ne $target -or $pkg.id -notmatch '^[a-z0-9_-]+$' -or $pkg.version -ne '0.1.0' -or
            $pkg.url -cne "https://github.com/NuclearVenom/Scovil/releases/download/v0.1.0/$name") {
            throw "Unexpected asset URL or target for $name"
        }
        $zip = Get-Item -LiteralPath "$dir/publish/$name"
        if ($zip.Length -ne $pkg.downloadBytes -or (Get-FileHash -LiteralPath $zip.FullName -Algorithm SHA256).Hash -ne $pkg.sha256) {
            throw "Package does not match the release index for $name"
        }
        $assets += $zip
        $packages += $pkg
    }
}
if (($assets.Name | Sort-Object -Unique).Count -ne $assets.Count) { throw 'Duplicate release filename' }
$null = New-Item -ItemType Directory -Path $out
Copy-Item -LiteralPath $assets.FullName -Destination $out
@{ schema=1; packages=$packages } | ConvertTo-Json -Depth 100 | Set-Content "$out/index.json" -Encoding utf8NoBOM
$checksums = foreach ($item in Get-ChildItem -LiteralPath $out -File | Sort-Object Name) {
    $hash = (Get-FileHash -LiteralPath $item.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  $($item.Name)"
}
[IO.File]::WriteAllText((Join-Path (Resolve-Path -LiteralPath $out).Path 'SHA256SUMS'),($checksums -join "`n")+"`n")
Write-Host "Verified $($packages.Count) packages. Upload the files inside $out to GitHub Release v0.1.0."
