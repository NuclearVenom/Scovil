param([string]$Bin="target/release/scovil", [string]$Index="target/release-registry/index.json", [int]$Runs=5)
$ErrorActionPreference = "Stop"
if ($IsWindows -and !$Bin.EndsWith(".exe")) { $Bin += ".exe" }
$exe = (Resolve-Path -LiteralPath $Bin).Path
$registry = (Resolve-Path -LiteralPath $Index).Path
$work = [IO.Directory]::CreateTempSubdirectory("scovil-perf-").FullName
$prior = $env:SCOVIL_HOME
$env:SCOVIL_HOME = Join-Path $work "home"
$metrics = [ordered]@{ runs=$Runs; binaryBytes=(Get-Item $exe).Length; fixtureDirectory=$work }
function Measure-Scovil([string]$Key,[string[]]$Parameters) {
    $samples = foreach ($i in 1..$Runs) {
        $watch = [Diagnostics.Stopwatch]::StartNew()
        $null = & $exe @Parameters
        if ($LASTEXITCODE) { throw "Benchmark failed for $Key" }
        $watch.Elapsed.TotalMilliseconds
    }
    $metrics[$Key] = [Math]::Round(($samples | Sort-Object)[[Math]::Floor($Runs/2)],3)
}
Push-Location -LiteralPath $work
try {
    Measure-Scovil startupMs @("--version")
    Measure-Scovil evalMs @("eval","1+1")
    $null = & $exe registry add local $registry
    if ($LASTEXITCODE) { throw "registry add failed" }
    $null = & $exe package install basics images media pdf
    if ($LASTEXITCODE) { throw "installation failed" }
    Measure-Scovil packageDiscoveryMs @("package","search","image")
    [IO.File]::WriteAllBytes((Join-Path $work "bytes.bin"),[byte[]]::new(1048576))
    ffmpeg -v error -f lavfi -i "color=c=blue:size=1024x768" -frames:v 1 "fixture.png"
    if ($LASTEXITCODE) { throw "PNG fixture failed" }
    ffmpeg -v error -f lavfi -i "sine=duration=1" "fixture.flac"
    if ($LASTEXITCODE) { throw "FLAC fixture failed" }
    $pdf = "%PDF-1.4`n"
    $xref = "xref`n0 4`n0000000000 65535 f `n"
    $id = 0
    foreach ($dict in "/Type /Catalog /Pages 2 0 R","/Type /Pages /Kids [3 0 R] /Count 1","/Type /Page /Parent 2 0 R /MediaBox [0 0 100 100]") {
        $xref += "{0:D10} 00000 n `n" -f $pdf.Length
        $id++
        $pdf += "$id 0 obj`n<< $dict >>`nendobj`n"
    }
    $pdf += "$xref`ntrailer`n<< /Root 1 0 R /Size 4 >>`nstartxref`n$($pdf.Length)`n%%EOF`n"
    [IO.File]::WriteAllText((Join-Path $work "fixture.pdf"),$pdf,[Text.Encoding]::ASCII)
    Measure-Scovil sha256Ms @("fs.sha256",'{"input":"bytes.bin"}')
    Measure-Scovil resizeMs @("image.resize",'{"input":"fixture.png","width":256,"output":"thumb.png","overwrite":true}')
    Measure-Scovil pdfRotateMs @("pdf.rotate",'{"input":"fixture.pdf","degrees":90,"output":"rotated.pdf","overwrite":true}')
    Measure-Scovil audioMs @("media.wav",'{"input":"fixture.flac","output":"tone.wav","overwrite":true}')
    $start = [Diagnostics.ProcessStartInfo]::new($exe,"serve --stdio")
    $start.UseShellExecute = $false
    $start.WorkingDirectory = $work
    $start.RedirectStandardInput = $true
    $start.RedirectStandardOutput = $true
    $p = [Diagnostics.Process]::Start($start)
    try {
        $p.StandardInput.WriteLine('{"id":0,"method":"hello","params":{"version":1}}')
        $null = $p.StandardOutput.ReadLine()
        $watch = [Diagnostics.Stopwatch]::StartNew()
        foreach ($i in 1..100) {
            $p.StandardInput.WriteLine('{"id":1,"method":"invoke","params":{"operation":"text.count","input":{"text":"hello world"}}}')
            if (!$p.StandardOutput.ReadLine().Contains('"words":2')) { throw "Unexpected reply" }
        }
        $metrics.persistentMeanMs = [Math]::Round($watch.Elapsed.TotalMilliseconds/100,3)
        $p.Refresh()
        $metrics.serverPeakWorkingSetBytes = $p.PeakWorkingSet64
    } finally {
        $p.StandardInput.Close()
        $p.WaitForExit()
        $p.Dispose()
    }
    $metrics | ConvertTo-Json
} finally {
    Pop-Location
    $env:SCOVIL_HOME=$prior
}
