# Packages and trust

For 0.1.0, use the new matching packages and index. The default release script places builds under dist/0.1.0. PDF rendering probes pdftoppm separately from the PDF worker so other PDF features remain usable without Poppler.

## Install and recover

```powershell
scovil registry add sample ./registry/index.json
scovil registry list
scovil package install utilities
scovil eval 'await scovil.units.convert({value:5,from:"m",to:"ft"})'
scovil package info utilities
scovil package list
scovil package export-lock > scovil.lock.json
scovil package doctor
scovil package repair utilities
scovil package rollback
scovil package remove utilities
scovil package install --lock scovil.lock.json
scovil registry refresh
scovil package update --all
scovil registry remove sample
```

These examples assume scovil is on PATH and the shell writes UTF-8. Use `scovil package install --from <zip-path>` to approve an individual local artifact. Install its dependencies first or configure a registry. Lockfiles record requested IDs and artifact hashes, including automatic dependencies. Restoration requires matching registry assets. A lockfile cannot supply an unavailable asset. Repair uses the recorded URL and checksum.

Profiles are selections from the catalog. `scovil init --interactive` prompts for a profile or comma-separated list. `scovil init --profile media` previews sizes. Add --yes to install. Sizes sum the selected archives and payloads before filesystem overhead. External engines are excluded.

| Profile | Selected packages |
|---|---|
| minimal | no new packages |
| documents | pdf, images |
| media | images, media |
| office | data, pdf |
| developer | archives, data |
| agent | utilities |
| full | all IDs in the configured catalog |

Profile names are shortcuts. The office profile does not include a LibreOffice conversion backend.

## Sources and future GitHub releases

Use one JSON index URL per source. Adding a source explicitly approves its operators, downloads its catalog and permits later installation of executable code. Choose trusted sources only. Registry changes are CLI-only. Names must be unique and conflicting package or operation IDs fail. Removing a source leaves installed packages intact. Updates refresh catalogs, require the same source name and a higher semantic version for changed bytes. Do not reuse a trusted name for a different publisher.

Run `pwsh ./scripts/release.ps1` on each platform. Use a fresh output directory or set -OutputRoot. The default asset base is `https://github.com/NuclearVenom/Scovil/releases/download/v0.1.0`. Override -BaseUrl before assembly for another trusted HTTPS host. Upload the two archives per platform and the publish folder’s ZIPs and index-<target>.json files to the matching GitHub Release. Leave local.json on disk for offline testing. The Air catalog points directly to those ZIPs. Source builds can register an index explicitly, for example

```text
scovil registry add official https://github.com/NuclearVenom/Scovil/releases/download/v0.1.0/index-windows-x86_64.json
scovil registry refresh
scovil package install images
```

Ordinary public HTTPS asset URLs and sibling filenames work too. Scovil consumes an index directly. It does not enumerate the GitHub Releases API. An optional next field references another index page. There is a limit of 32 pages of 8 MiB each, five redirects and three attempts for interrupted transfers. A 403 or 429 stops the request. Retry later. No authenticated API, tokens, signed query strings or resumable ranges are supported. Do not embed credentials. The local [example index](../registry/index.json) and [JSON schemas](../schemas/) describe the format.

HTTPS authenticates the transport endpoint. SHA-256 checks integrity against a trusted index. A compromised index could replace both the bytes and the digest. Signature metadata is reserved. This version does not authenticate signatures or provide an independent publisher identity. Local ZIP installation trusts the file supplied by the user and records its hash. Verify its provenance independently.

## Worker contract

The package ZIP is flat. It contains manifest.json, LICENSE, normally THIRD-PARTY.txt, and exactly the worker needed by this platform (worker.exe, worker or worker.js). A registry record extends the manifest with target, url, downloadBytes, installedBytes, sha256 and optional signature metadata. Check [the manifests](../packages/) for examples. The stable v1 subset uses schema objects with required keys, primitive types and optional typed arrays. This runtime does not enforce arbitrary JSON Schema keywords. Engine lists name external commands. Native package library versions are pinned by Cargo.lock. Dependency names refer to a single shared installed generation. Version constraints on package dependencies, bundled models, language archives and automatic external engine installation remain future work.

A native worker receives one JSON object on stdin, then EOF. It writes one response and exits. Health must return healthy true. Business failures use an error field. Scovil supplies canonical inputs and a staged output filename. It fills in output and bytes after success. JS packages contain an async function body with operation and input variables and no host API. Native engines receive argument arrays.

```jsonl
{"protocol":1,"operation":"health","input":{}}
{"protocol":1,"result":{"healthy":true}}
{"protocol":1,"operation":"image.info","input":{"input":"photo.jpg"}}
{"protocol":1,"result":{"width":640,"height":480}}
```

Installation holds an exclusive writer lock, downloads into temporary files, checks the hash, allows only expected flat ZIP entries, caps compressed and expanded sizes at 512 MiB, verifies the manifest and runs health checks. State changes activate together by replacing state.json. Existing readers can keep using previous generations. Air uninstall removes the active directory and clears rollback history. Dependencies still required by another package block removal. Rollback switches to the previous package set after health checks. Historical update directories and output artifacts can remain on disk. Temporary Air packages have a separate task lifetime.

## Manager update

For a separately verified binary use `scovil self update --from <file-or-HTTPS-URL> --sha256 <trusted-hex-digest>`. The binary is staged beside the application. The running executable is renamed to scovil.previous before replacement. This works with the tested Windows executable lock. The updater attempts to restore the old name if placement fails. Keep the previous file until the new build has been checked. Move it aside before a later update. This two-rename sequence is not crash atomic. The caller must verify target, version and checksum provenance.
