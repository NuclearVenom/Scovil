# Run from the repository root after cargo build --release --locked.
param([string]$Binary = "target/release/scovil", [switch]$Check)
$ErrorActionPreference = "Stop"
$version = (Get-Content packages/basics/manifest.json -Raw | ConvertFrom-Json).version
if ($IsWindows -and !$Binary.EndsWith('.exe')) { $Binary += '.exe' }
$Binary = (Resolve-Path -LiteralPath $Binary).Path
if ((& $Binary --version) -ne "scovil $version") { throw "Rebuild the release executable first" }
$old = $env:SCOVIL_HOME
try {
    $env:SCOVIL_HOME = [IO.Directory]::CreateTempSubdirectory('scovil-catalog-').FullName
    $live = & $Binary --offline capabilities --json | ConvertFrom-Json -Depth 100
    if ($LASTEXITCODE) { throw 'Discovery failed' }
} finally { $env:SCOVIL_HOME = $old }
$items = @($live.operations | Sort-Object id)
function Normalize-Json($value) {
    if ($value -is [PSCustomObject]) {
        $map = [ordered]@{}
        foreach ($k in ($value.PSObject.Properties.Name | Sort-Object)) { $map[$k] = Normalize-Json $value.$k }
        return $map
    }
    if ($value -is [array]) { return ,@($value | ForEach-Object { Normalize-Json $_ }) }
    return $value
}
$seen = @{}
foreach ($file in Get-ChildItem packages/*/manifest.json) {
    $pkg = Get-Content -LiteralPath $file.FullName -Raw | ConvertFrom-Json -Depth 100
    if ($pkg.version -ne $version) { throw "Package version mismatch in $file" }
    foreach ($spec in $pkg.operations) {
        $op = @($items | Where-Object id -eq $spec.id)
        if ($op.Count -ne 1 -or $op[0].package -ne $pkg.id -or $seen.ContainsKey($spec.id)) { throw "Provider mismatch for $($spec.id)" }
        foreach ($key in 'inputSchema','outputSchema','examples','limitations','description') {
            # Compare with the source fields in the same key order as the Rust JSON map.
            $left = ConvertTo-Json -InputObject (Normalize-Json $op[0].$key) -Depth 100 -Compress
            $right = ConvertTo-Json -InputObject (Normalize-Json $spec.$key) -Depth 100 -Compress
            if ($left -cne $right) { throw "Rebuild for changed $key of $($spec.id)" }
        }
        $seen[$spec.id]=$true
    }
}
if ($items.Count -ne $seen.Count) { throw "Unexpected catalog size" }
$lines = [Collections.Generic.List[string]]::new()
$lines.Add("# Scovil $version agent handbook")
$lines.Add((Get-Content docs/AGENT-GUIDE.md -Raw).Trim())
foreach ($f in 'MANAGER','QUICKSTART','INTERFACES','PACKAGES') {
    $lines.Add((Get-Content "docs/$f.md" -Raw).Trim())
}
foreach ($example in 'workflow.js','agent.ndjson') {
    $lines.Add("## examples/$example")
    $lines.Add('~~~' + $example.Split('.')[1] + "`n" + (Get-Content "examples/$example" -Raw).Trim() + "`n~~~")
}
$lines.Add("# Complete operation catalog ($($items.Count) tools)")
foreach ($op in $items) {
    foreach ($key in 'available','missing','reason','onDemand') { $op.PSObject.Properties.Remove($key) }
    $lines.Add("## $($op.id) ($($op.package))")
    $lines.Add("$($op.description). $($op.limitations)")
    $example = ConvertTo-Json -InputObject $op.examples[0] -Compress -Depth 100
    $lines.Add('~~~sh' + "`nscovil --json invoke $($op.id) '$example'`n" + '~~~')
    $lines.Add('~~~js' + "`nawait scovil.invoke(`"$($op.id)`", $example)`n" + '~~~')
    $lines.Add('~~~json' + "`n" + ($op | ConvertTo-Json -Depth 100 -Compress) + "`n~~~")
}
$data = [ordered]@{name='Scovil'; version=$version; owner='Ranasurya Ghosh'; repository='https://github.com/NuclearVenom/Scovil'; protocol=1; discovery='scovil capabilities --json'; operations=$items}
function Write-Reference($file,$content) {
    $content=$content.Replace("`r`n","`n").TrimEnd()+"`n"
    if ($Check) {
        if ([IO.File]::ReadAllText($file).Replace("`r`n","`n") -cne $content) { throw "Stale reference $file" }
    } else { [IO.File]::WriteAllText($file,$content) }
}
Write-Reference 'docs/SCOVIL-AI.md' ($lines -join "`n`n")
Write-Reference 'docs/tools.json' ($data | ConvertTo-Json -Depth 100)
Write-Host "Verified $($items.Count) operations against Scovil $version"
