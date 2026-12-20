# Contributing to Scovil

Scovil is developed and owned by Ranasurya Ghosh. Read the [code of conduct](CODE_OF_CONDUCT.md) and [capability matrix](docs/CAPABILITIES.md) before proposing a change.

## Reproduce and discuss

Search [issues](https://github.com/NuclearVenom/Scovil/issues) first. Include your OS, CPU architecture, Scovil version, package versions, minimal command, expected behavior and actual output. Redact private paths, tokens and document contents. For a vulnerability, follow [SECURITY.md](SECURITY.md).

## Build and test

Fork [Scovil](https://github.com/NuclearVenom/Scovil), branch from main and follow the [build instructions](README.md#build-from-source). Use stable Rust, a platform C/C++ toolchain and a fresh SCOVIL_HOME. Full tests require pdftoppm, FFmpeg and FFprobe on PATH. Run these checks from the repository root.

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo build --locked --workspace
cargo test --locked --workspace
```

Run the packed-worker tests in the README too. The default suite skips tests requiring release artifacts. Use generated fixtures or small redistributable samples. Test success, malformed inputs, file collisions and cancellation where applicable.

## Adding an operation

1. Define its stable ID, schemas, examples and limitations in the provider's manifest. Keep worker-only dependencies out of core.
2. Implement it behind the shared dispatcher. Route paths through workspace checks and use staged outputs. Keep worker stdout protocol-only.
3. Exercise the backend with real inputs. Verify file content and schema parity. Update the quick start, capability matrix and relevant interface notes.
4. Run `pwsh ./scripts/agent-reference.ps1` after updating the release build. Commit both generated AI files with the source changes.

Open a focused pull request explaining the user-visible change, tests run and any untested platforms. Include dependency and licensing changes. Keep local builds and credentials out of Git. Contributions are distributed under the project's [MIT license](LICENSE).
