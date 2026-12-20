param([string]$OutputPath = "target/THIRD-PARTY.txt")
$ErrorActionPreference = "Stop"
$all = @{}
foreach ($platform in "x86_64-pc-windows-msvc","x86_64-unknown-linux-gnu") {
    $meta = cargo metadata --format-version 1 --locked --filter-platform $platform | ConvertFrom-Json -Depth 100
    if ($LASTEXITCODE) { throw "cargo metadata failed" }
    foreach ($p in $meta.packages) { if ($p.source) { $all[$p.id] = $p } }
}
$lines = [System.Text.StringBuilder]::new()
foreach ($p in ($all.Values | Sort-Object name,version)) {
    $dir = Split-Path -LiteralPath $p.manifest_path
    [void]$lines.AppendLine("==== $($p.name) $($p.version) | $($p.license) | $($p.repository) ====")
    $documents = @(Get-ChildItem -LiteralPath $dir -File | Where-Object Name -Match "^(licen[cs]e|notice|copying|copyright|unlicense)")
    if ($p.name -in "aws-lc-sys","rquickjs-sys","ring","webpki-roots") {
        $documents += @(Get-ChildItem -LiteralPath $dir -Recurse -File | Where-Object { $_.DirectoryName -ne $dir -and $_.Name -match "^(license|notice|copying)([.-]|$)" })
    }
    foreach ($doc in $documents) {
        [void]$lines.AppendLine($doc.Name)
        [void]$lines.AppendLine([IO.File]::ReadAllText($doc.FullName))
    }
    if (!$documents -and $p.name -in "alloc-stdlib","rquickjs-core") {
        # Subcrate tarballs omit their workspace license. Use the sibling from the same upstream project.
        $sibling = if ($p.name -eq "alloc-stdlib") { "alloc-no-stdlib" } else { "rquickjs" }
        $licenseCrate = $all.Values | Where-Object name -EQ $sibling | Select-Object -First 1
        $licenseDir = Split-Path -LiteralPath $licenseCrate.manifest_path
        $licenseFile = Get-ChildItem -LiteralPath $licenseDir -File | Where-Object Name -Match "^LICENSE" | Select-Object -First 1
        [void]$lines.AppendLine([IO.File]::ReadAllText($licenseFile.FullName))
        continue
    }
    if (!$documents) { Write-Warning "Check upstream terms for $($p.name) $($p.version)" }
}
[IO.File]::WriteAllText([IO.Path]::GetFullPath($OutputPath),$lines.ToString())
