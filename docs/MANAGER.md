# Scovil Manager

The Manager is the `scovil` executable. It contains the CLI, QuickJS, MCP and NDJSON servers, operation schemas, path and output checks, package installer and process supervisor. The seven tool packages are `basics`, `images`, `pdf`, `archives`, `media`, `data` and `utilities`. Use package IDs for installation and removal. For example, `image.compress` belongs to `images`. The 31 file, text, JSON, time and system operations live in `basics`.

## Mode selection

- `scovil status` reports the active mode, state directory, installed packages, primary list and whether normal dispatch is offline.
- **Core** comes fully installed. `scovil init --mode core` installs all missing catalog entries and requires all seven standard packages. A failed installation leaves the previous mode active. During execution Core trusts its installed paths and calls workers directly. A removed or damaged file can cause a task to fail. Use `scovil doctor` to verify the state and `scovil package repair NAME` to restore a worker explicitly. Administrative operations such as repair and update can contact a registry. Use `--offline` to block HTTP for those too.
- **Air** starts empty in a new home. `scovil init --mode air` preserves installed packages in an existing home. Install a permanent selection with `scovil package install pdf images` or remove it with `scovil package remove pdf images`. A subsequent PDF task can still fetch PDF temporarily. Switch to Air before removing anything from Core.
- `scovil primary list` shows the curated package IDs. `scovil primary install` installs the entire list in Air. Both work without a registry while the list is empty. The list is defined by PRIMARY in crates/core/src/manager.rs.
- The selection is stored in state.json. A home created before modes existed defaults to Air. Use a fresh home or configure a complete matching catalog when upgrading older releases. The Air release uses the per-user home by default. Core uses a portable home beside its executable. `--portable` selects that layout for Air too.

## Task lifecycle

One CLI command, script, eval, REPL line, NDJSON invocation or MCP call is one task. Air checks installed payloads against recorded SHA-256 values on first use in a task. A missing or damaged installed worker is fetched temporarily from its recorded source. Repair it explicitly to restore the permanent copy. An uninstalled worker comes from the selected catalog. Air resolves dependencies, verifies ZIP hashes, validates manifests and checks worker startup before use. Downloads and execution respect the task deadline. No document data is sent to the registry.

Scripts can run local steps while up to four background threads prepare recognizable `scovil.group.method(...)` and literal `scovil.invoke("group.method", ...)` calls. This is a best-effort scan. A branch that never runs may still cause a download. A dynamic call or imported function resolves at invocation. Calls sharing a package wait for the same result. Script execution order stays intact. Failure of an unused prefetch does not abort a script. Use independent agent jobs for concurrent execution of independent operations.

Temporary workers live in a private task folder below the home’s air directory. Normal completion, failure and cooperative cancellation release it. The next temporary fetch reclaims abandoned folders after a crash. The Manager uses file locks to skip other live tasks. Only manually installed tools, or tools explicitly requested with the legacy `--auto-install` flag, persist. That flag selects persistent installation at invocation in Air and authorizes the NDJSON package.install method. Omit it for temporary execution.

Discovery has two relevant booleans. `available` means installed and locally usable in Air, or assumed installed in Core. `onDemand` means Air can attempt a fetch under the current policy. Sources can still be unreachable. Neither field downloads a package. MCP and scovil.import expose both categories. Use `--offline` to restrict Air to installed files and local registries. The Manager enforces declared network policy and cannot sandbox arbitrary native code.

## Distribution trust

Extract a trusted distribution into a private directory. Keep its configuration, catalog and worker files protected from untrusted writes. Air ships a platform-specific air.json containing versioned GitHub Releases URLs and SHA-256 pins. Both the Manager and this catalog must come from a trusted source. No independent publisher signature is verified. Air can execute code automatically. Only configure registries that may supply executable code to your account.

On first use a release reads air.json if there is no saved state. A source build has schemas only. Use `scovil registry add local /path/to/index.json` with a packed registry. Adding a registry selects the explicitly configured registries in place of the release catalog. Removing the last one leaves an empty catalog. Existing installations keep their recorded sources for repair. A release catalog is fixed to one build. An updated catalog requires a new release or an explicitly trusted registry.

The Manager handles Scovil packages. Media requires FFmpeg and FFprobe and PDF rendering requires Poppler pdftoppm. Provision these separately on PATH before going offline. Other PDF operations are independent of Poppler.
