# Scovil 0.1.0

**Developer and owner** · [Ranasurya Ghosh](https://github.com/NuclearVenom) · [GitHub repository](https://github.com/NuclearVenom/Scovil) · [MIT license](LICENSE)

**For AI agents** — Give the model [the self-contained handbook](docs/SCOVIL-AI.md) for CLI syntax, scripts, protocols and every operation. Use [tools.json](docs/tools.json) for machine-readable schemas and examples. Check live availability with `scovil capabilities --json`.

[Contributing](CONTRIBUTING.md) · [Code of conduct](CODE_OF_CONDUCT.md) · [Security](SECURITY.md) · [Citation](CITATION.cff)

Scovil runs 66 operations through a local Manager. Use the same commands from a terminal, QuickJS, NDJSON or MCP. No model, Node.js, Python or account is required. See the [everyday commands](docs/QUICKSTART.md) and [capability matrix](docs/CAPABILITIES.md).

## Choose your installation

| Distribution | Fresh installation | During a task |
|---|---|---|
| **Core** | Manager and all seven packages | Calls installed workers directly, without checking for missing tools or downloading replacements. |
| **Air** | Manager and a catalog of release URLs and checksums, zero tool packages | Uses local workers first. Downloads missing packages for the task, then deletes the temporary copies. |

Both process documents on your device. Air requests package archives over HTTPS. Keep the trusted `air.json` beside the executable. Core includes its own portable `.scovil` directory. Keep it and `portable.flag` with the executable. Media needs FFmpeg and FFprobe on PATH. PDF rendering needs Poppler pdftoppm. These external engines are separate from the seven Scovil packages.

## Start with the executable

Extract one archive into a fresh folder. In PowerShell 7 or Bash run

```sh
./scovil status
./scovil capabilities --json
./scovil pdf --help
./scovil text count "one two three"
./scovil image compress photo.jpg --size 100kb
./scovil pdf merge a.pdf b.pdf -o merged.pdf
./scovil eval 'await scovil.text.count({text:"one two"})'
```

Air can keep selected packages between tasks. The primary list starts empty. You can also install the full set and switch modes.

```sh
./scovil primary list
./scovil primary install
./scovil package install basics pdf images
./scovil package list
./scovil package remove images
./scovil init --mode core
./scovil init --mode air
```

Switching to Air preserves installed packages. Remove any you no longer want. A fresh Air installation uses the release catalog once its ZIPs are published. For local development use the registry below. Read [Manager behavior and trust](docs/MANAGER.md) before enabling Air for an agent.

Input files must exist. Output parents must already exist. Existing outputs are preserved unless you pass `"overwrite":true` in the input. Run `scovil invoke OPERATION JSON` for explicit dispatch. Prefer global flags before the operation identifier. All successful CLI results are JSON. `--json` selects compact output. Failures go to stderr with a nonzero exit code.

The global `--offline` flag disables HTTP registry and artifact retrieval. Local ZIPs work offline. `--portable` or a sibling `portable.flag` selects the executable's .scovil directory. Otherwise SCOVIL_HOME overrides %LOCALAPPDATA%/Scovil or $XDG_DATA_HOME/scovil (default ~/.local/share/scovil). Keep that directory private and writable. No administrator privileges are needed.

## Build from source

Use stable Rust with Cargo, Git and a C/C++ toolchain. Windows builds use MSVC x64 Build Tools with the Windows SDK. Linux builds use GCC, G++, Make and glibc. Have CMake available for native dependencies. Media requires both ffmpeg and ffprobe on PATH. Use a currently maintained build of those engines. Test fixtures are generated locally.

```powershell
cargo build --locked --release --workspace
./target/release/scovil-pack --out target/release-registry
$env:SCOVIL_TEST_REGISTRY = (Resolve-Path target/release-registry/index.json).Path
cargo test --locked --release --workspace -- --include-ignored
./target/release/scovil registry add dev target/release-registry/index.json
./target/release/scovil package install basics images
./target/release/scovil run examples/workflow.js ./input ./output
```

```bash
cargo build --locked --release --workspace
./target/release/scovil-pack --out target/release-registry
SCOVIL_TEST_REGISTRY="$PWD/target/release-registry/index.json" cargo test --locked --release --workspace -- --include-ignored
```

`cargo build --release --locked` alone builds the Manager. The repository's small [sample index](registry/index.json) provides only the utilities JavaScript package. The packer generates an index for all seven packages from a workspace build. Use a separate SCOVIL_HOME to experiment with different registries that publish the same IDs.

## Scripts and agents

```powershell
./scovil run workflow.js arg1 arg2
./scovil repl
./scovil --workspace . --offline serve --stdio
./scovil --workspace . --offline mcp serve
```

Only run trusted scripts and workers. A workspace checks host paths. It cannot contain a native executable. See [JavaScript and agent interfaces](docs/INTERFACES.md) for the execution model, MCP client configuration and job lifecycle.

## Distribution and registry

Run `pwsh ./scripts/release.ps1` on each target. This creates Core and Air archives, seven worker ZIPs and a platform index under `dist/0.1.0/<target>`. Test with `publish/local.json`. With both target folders in place, run `pwsh ./scripts/release-assets.ps1`. It verifies the fourteen package ZIPs and creates a combined index and SHA256SUMS. Attach all files inside `dist/0.1.0/github-release` to GitHub Release `v0.1.0`. Keep the original filenames. The scripts never publish or push.

See [package format, trust and recovery](docs/PACKAGES.md). Every Air distribution pins the hashes of the exact ZIPs produced alongside it.

## Repository

| Location | Responsibility |
|---|---|
| crates/core | Shared catalog, policy and dispatch, Manager, package transactions, QuickJS and worker supervision |
| crates/cli | Clap entry point, custom stdio service and official Rust MCP SDK adapter |
| crates/worker and crates/bundles | Worker protocol and individually linked executables |
| crates/pack | Registry and ZIP generator |
| packages, schemas, examples | Versioned manifests, format definitions and runnable examples |
| crates/cli/tests | Black-box process, protocol, package and real conversion tests |
| scripts and .github/workflows | Distribution, licensing, benchmark and CI automation |

The core keeps tightly coupled dispatch, script and installer code in separate modules in one crate. This keeps one policy implementation and avoids circular dependencies. Only worker builds pull in the image, PDF and CSV libraries. Packages communicate through versioned JSON over pipes. The runtime never loads a Rust dynamic library.

See [implementation plan](docs/PLAN.md), [measurement notes](docs/PERFORMANCE.md) and [MIT license](LICENSE).
