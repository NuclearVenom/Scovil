# Measuring Scovil 0.1.0

Use a release build with the matching registry. From the repository root in PowerShell 7 run

```powershell
cargo build --workspace --release --locked
./target/release/scovil-pack --out target/release-registry
./scripts/benchmark.ps1 -Bin target/release/scovil -Index target/release-registry/index.json -Runs 5
```

The script needs FFmpeg and FFprobe. It creates an isolated temporary directory for fixtures and package state. It prints that directory so you can inspect the results and remove it after the benchmark.

CLI timings are medians of separate child process invocations including launch overhead. The eval result includes QuickJS initialization and binding setup. The persistent measurement averages 100 sequential word counts after protocol negotiation. Peak server working set excludes workers. The fixtures cover a 1 MiB digest, PNG resize, one-page PDF rotation and one-second audio conversion. These small inputs measure basic latency, not sustained throughput.

For release sizes, inspect the archives under dist/0.1.0 after running scripts/release.ps1. Each portable registry index records compressed and expanded bytes for each package. Totals exclude external engines, retained generations, runtime state and filesystem allocation overhead. Report the OS, CPU, exact Git revision and engine versions alongside comparisons.
