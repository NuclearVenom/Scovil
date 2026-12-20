# Scovil 0.1.0 capability matrix

The catalog contains **66 operations**. Core installs all seven packages. Air can fetch each one on demand. Use `scovil capabilities --json` to distinguish known tools from tools available in this installation. Each record carries schemas, examples, capabilities and limitations. Use `scovil doctor --json` to check installed payloads. See [everyday commands](QUICKSTART.md) for examples.

| Provider | Count | Implemented |
|---|---:|---|
| basics | 31 | File inventory, search, copy, byte ranges, SHA-256 and verification, compare, join, duplicates, move, rename, organize and delete. UTF-8 reading and writing, counts, literal replacement, regex search, sorting and deduplication, whitespace and line endings, Base64 and URL encoding. JSON formatting, validation and pointers. Time, sleep and system info. |
| pdf | 12 | Info, text, contiguous extraction, absolute rotation, merge, split, reorder, delete pages, lossless stream compression, images to PDF, PDF to PNG and embedded text to DOCX. |
| images | 10 | Dimensions, resize, crop, clockwise rotation, flip, raster conversion, JPEG quality and size targets, batch processing, image watermark and connected-background removal. |
| archives | 4 | ZIP files and folder trees, list, extract one member, extract entire archive. |
| media | 6 | Inspect streams, PCM WAV, first frame, MP3, H.264 compression and time-based MP4, MP3 and WAV trims. |
| data | 2 | CSV rows and streaming JSON records. |
| utilities | 1 | Length conversions in an installable JavaScript worker. |

## Tested configurations

| Build | Environment | Validation |
|---|---|---|
| x86_64-pc-windows-msvc | Windows 11 Pro Insider Preview 10.0.26320, stable Rust 1.96.1 | Local release suite with packaged workers |
| x86_64-unknown-linux-gnu | Ubuntu 24.04.2 under WSL, stable Rust 1.100.1 | Local release suite with packaged workers |
| Other architectures, musl, macOS and older OS builds | Outside the tested matrix | No artifacts |

The Windows build requires the x64 MSVC runtime. Linux builds target glibc on Ubuntu 24.04. PDF rendering needs Poppler pdftoppm on PATH. The other PDF commands are independent of Poppler. Media needs FFmpeg and FFprobe with libmp3lame, libx264 and AAC. Windows tests used local FFmpeg 7.1.1. Linux tests used the cached static FFmpeg and FFprobe test binaries and Poppler 24.02.0 on generated fixtures. No external engines are distributed. Use maintained, patched engines for real files.

The release tests cover package transactions, rollback, repair, dependency checks, damaged and malicious archives, Unicode names, overwrite protection, operation schemas, JS deadlines, protocol framing, cancellation, artifact creation, MCP calls, self-update on a temporary copy and external process timeouts. New tests decode JPEGs and check byte caps, exercise hard-to-compress noise and impossible limits, inspect page order and rendered colors, verify editable text in DOCX XML, inspect watermark and alpha pixels, exercise nested ZIPs, test file collisions and probe real encoded audio and video. Tests generate small fixtures. GitHub-hosted CI is configured and has not been run remotely. Running under WSL does not establish native Linux hardware compatibility.

## Boundaries

- Page edits rebuild static page trees. They are unsuitable for redaction or preservation of forms and signatures. PDF text extraction depends on font encodings. DOCX export is text only. There is no OCR or layout reconstruction.
- JPEG targets can reduce dimensions. Photo operations discard metadata and animation. Background removal is a connected color selection, with no AI inference.
- ZIP supports regular files and folders, no encryption, links or multi-volume archives. File batches can partially succeed and report individual results. Moves need hard links and a shared volume.
- Media handles selected local containers and codecs. Output size is content dependent. Input paths must exist. Single file output parents must exist. Multi-output commands require fresh directories.
- The runtime provides CLI, QuickJS, versioned NDJSON, MCP, progress, cancellation, jobs and package management. Native workers run with user privileges. Validators cover the manifest schema subset. Workspace checks and JS limits do not provide OS isolation.
- [Scovil on GitHub](https://github.com/NuclearVenom/Scovil) is the project repository. Live publication, production registry outage handling and signed package verification remain unverified or incomplete. Digests check integrity and cannot authenticate publishers.

## Remaining roadmap

| Area | Future work |
|---|---|
| Core and packaging | Signed releases, richer dependency constraints, model distribution, cleanup, resuming downloads, persistent job history, sandboxing and installers |
| Files and text | Glob, MIME, split, folder comparison, permissions, encoding conversion, append, diff and pattern presets |
| Archives and images | TAR, GZIP, XZ, Zstandard, 7z, RAR, encryption, effects, color controls, animation, metadata and collages |
| Vector and metadata | SVG, tracing, Inkscape and ExifTool |
| PDF and advanced PDF | Annotations, forms, OCR, advanced optimization, credentials, tables, real redaction, PDF/A, signatures and layout-preserving conversion |
| Documents, office, presentations and spreadsheets | Pandoc, LibreOffice, templates, slides and workbook editing beyond CSV |
| Media, downloads and OCR | General transcodes, subtitles, recording, mixing, HTTP jobs, yt-dlp, Tesseract and language packs |
| Data, databases and plots | YAML, TOML, XML, SQL, Parquet, DuckDB, joins and chart rendering |
| Web, cloud, backup and ebooks | Browser automation, rclone, restic and Calibre |
| Utilities, system and workflows | QR, UUID, clipboard, scheduling, inventories and watching |
| AI transcription, speech, audio, images and text | Inference adapters and separately installable models |

Password cracking and DRM bypass are unsupported.
