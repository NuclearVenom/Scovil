# Scovil 0.1.0

**Developer and owner** · [Ranasurya Ghosh](https://github.com/NuclearVenom) · [GitHub repository](https://github.com/NuclearVenom/Scovil) · [MIT license](LICENSE)

**For AI agents** — Give the model [the self-contained handbook](docs/SCOVIL-AI.md) for CLI syntax, scripts, protocols and every operation. Use [tools.json](docs/tools.json) for machine-readable schemas and examples. Check live availability with `scovil capabilities --json`.

[Contributing](CONTRIBUTING.md) · [Code of conduct](CODE_OF_CONDUCT.md) · [Security](SECURITY.md) · [Citation](CITATION.cff)

Start with [everyday commands](docs/QUICKSTART.md) for PDFs, size-limited JPEGs, batch images, ZIP folders, file management and media. Download or build the matching 0.1.0 packages.

Scovil runs local file and text operations, QuickJS scripts, and separately installed tools. The executable is `scovil`. No model, Node.js, Python or account is required. This is a development release. Check [the capability matrix](docs/CAPABILITIES.md) before choosing a package.

For PDF rendering install Poppler (pdftoppm). Media requires FFmpeg and FFprobe. These external engines must be on PATH. The other everyday operations work offline without those engines.

## Start with the executable

Unpack the core or portable release. Run the following from its directory with PowerShell 7 on Windows. On Linux use `./scovil` as well. The portable archive includes an offline registry. The core archive has no packages.

```powershell
./scovil --version
./scovil init
./scovil text.count '{"text":"one two three"}'
./scovil pdf --help
./scovil tools describe text.write --json
./scovil eval 'await scovil.text.count({text:"one two"})'
./scovil capabilities --json
```

In the portable distribution, install only what you need.

```powershell
./scovil registry add local ./registry/index.json
./scovil package search image
./scovil init --profile documents
./scovil package install images pdf
./scovil image compress photo.jpg --size 100kb
./scovil pdf merge a.pdf b.pdf -o merged.pdf
./scovil image.resize '{"input":"photo.jpg","output":"small.png","width":800}'
./scovil pdf.info '{"input":"book.pdf"}'
./scovil doctor --json
```

Input files must exist. Output parents must already exist. Existing outputs are preserved unless you pass `"overwrite":true` in the input. Run `scovil invoke OPERATION JSON` for explicit dispatch. Prefer global flags before the operation identifier. All successful CLI results are JSON. `--json` selects compact output and suppresses installation prompts. Failures go to stderr with a nonzero exit code.

The global `--offline` flag disables HTTP registry and artifact retrieval. Local ZIPs work offline. `--portable` or a sibling `portable.flag` selects the executable's .scovil directory. Otherwise SCOVIL_HOME overrides %LOCALAPPDATA%/Scovil or $XDG_DATA_HOME/scovil (default ~/.local/share/scovil). Keep that directory private and writable. No administrator privileges are needed.

## Build from source

Use stable Rust with Cargo, Git and a C/C++ toolchain. Windows builds use MSVC x64 Build Tools with the Windows SDK. Linux builds use GCC, G++, Make and glibc. Have CMake available for native dependencies. Media requires both ffmpeg and ffprobe on PATH. Use a currently maintained build of those engines. Test fixtures are generated locally.

```powershell
cargo build --locked --release --workspace
./target/release/scovil-pack --out target/release-registry
$env:SCOVIL_TEST_REGISTRY = (Resolve-Path target/release-registry/index.json).Path
cargo test --locked --release --workspace -- --include-ignored
./target/release/scovil registry add dev target/release-registry/index.json
./target/release/scovil package install images
./target/release/scovil run examples/workflow.js ./input ./output
```

```bash
cargo build --locked --release --workspace
./target/release/scovil-pack --out target/release-registry
SCOVIL_TEST_REGISTRY="$PWD/target/release-registry/index.json" cargo test --locked --release --workspace -- --include-ignored
```

`cargo build --release --locked` alone builds the CLI and core. The repository's small [sample index](registry/index.json) provides only the utilities JavaScript package. The packer generates an index for all six optional packages from a workspace build. Use a separate SCOVIL_HOME to experiment with different registries that publish the same IDs.

## Scripts and agents

```powershell
./scovil run workflow.js arg1 arg2
./scovil repl
./scovil --workspace . --offline serve --stdio
./scovil --workspace . --offline mcp serve
```

Only run trusted scripts and workers. A workspace checks host paths. It cannot contain a native executable. See [JavaScript and agent interfaces](docs/INTERFACES.md) for the execution model, MCP client configuration and job lifecycle.

## Distribution and registry

Version 0.1.0 builds go into `dist/0.1.0/windows-x86_64` or `dist/0.1.0/linux-x86_64`. The portable build contains a matching registry and can be used without publishing anything. The bundled Quick Start covers installation and every new command.

`pwsh ./scripts/release.ps1` from the project root produces a core archive, a portable archive and individually installable ZIPs under dist. To assemble a selected offline bundle from a PowerShell session run `./scripts/release.ps1 -Packages images,pdf,utilities`. Start with a fresh output directory. The optional `-BaseUrl` builds an additional index pointing to remote assets. The script assembles local files only.

Once a release includes the combined index, use `scovil registry add official https://github.com/NuclearVenom/Scovil/releases/latest/download/index.json`. Pushing source alone does not publish a registry. Review [package format, registry trust, updates and rollback](docs/PACKAGES.md) first.

## Repository

| Location | Responsibility |
|---|---|
| crates/core | Shared catalog, policy and dispatch, package transactions, native operations, QuickJS and worker supervision |
| crates/cli | Clap entry point, custom stdio service and official Rust MCP SDK adapter |
| crates/worker and crates/bundles | Worker protocol and individually linked executables |
| crates/pack | Registry and ZIP generator |
| packages, schemas, examples | Versioned manifests, format definitions and runnable examples |
| crates/cli/tests | Black-box process, protocol, package and real conversion tests |
| scripts and .github/workflows | Distribution, licensing, benchmark and CI automation |

The core keeps tightly coupled dispatch, script and installer code in separate modules in one crate. This keeps one policy implementation and avoids circular dependencies. Only worker builds pull in the image, PDF and CSV libraries. Packages communicate through versioned JSON over pipes. The runtime never loads a Rust dynamic library.

See [implementation plan](docs/PLAN.md), [measurement notes](docs/PERFORMANCE.md) and [MIT license](LICENSE).
