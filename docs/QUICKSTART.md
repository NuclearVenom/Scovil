# Scovil 0.1.0 • Everyday commands

Developed and owned by [Ranasurya Ghosh](https://github.com/NuclearVenom). [Scovil on GitHub](https://github.com/NuclearVenom/Scovil) · MIT license.

Extract the full archive into a private folder. Core includes all seven tool packages and runs offline. Air includes only the Manager and its catalog. Air downloads missing workers for each task and removes them afterwards. Keep air.json beside the Air executable. In PowerShell 7 or Bash run

```sh
./scovil --version
./scovil status
./scovil pdf --help
./scovil image compress --help
```

In Air, keep frequently used workers with `./scovil package install basics images pdf` and remove one with `./scovil package remove pdf`. Use `./scovil primary list` and `./scovil primary install` for the primary selection, currently empty. Switch with `./scovil init --mode core` or `./scovil init --mode air`. Switching to Air keeps your existing installations.

Commands below assume the named inputs exist. Omit -o to use a sibling path such as photo-compress.jpg or files-extract. Explicit outputs are recommended. Output parents must exist. Scovil preserves files unless you explicitly supply --overwrite. Multi-file results always need a new folder. Scovil stages that folder and publishes it only after the worker succeeds.

## PDF

```sh
./scovil pdf merge a.pdf b.pdf -o book.pdf
./scovil pdf info book.pdf
./scovil pdf split book.pdf -o pages
./scovil pdf extract book.pdf --pages 2-4 -o excerpt.pdf
./scovil pdf reorder four.pdf --pages 4,1-3 -o ordered.pdf
./scovil pdf delete book.pdf --pages 1,3-4 -o shorter.pdf
./scovil pdf rotate book.pdf --degrees 90 -o turned.pdf
./scovil pdf compress book.pdf -o compact.pdf
./scovil pdf from-images front.jpg back.png -o scan.pdf
./scovil pdf render book.pdf --dpi 144 -o png-pages
./scovil pdf text book.pdf
./scovil pdf text-docx book.pdf -o editable-text.docx
```

Use unencrypted static PDFs. Pages start at 1. Reordering requires every page exactly once. Delete removes selected pages from the new document and cannot remove every page. It is unsuitable for confidential redaction. Merge and page selection rebuild the page tree. Forms, outlines, signatures, external links and document metadata may change or disappear. Rotation sets absolute orientation. From-images creates one page per raster at one PDF point per pixel.

Compression removes unused objects and deflates eligible streams without resampling images. Already compressed files can grow. Render requires Poppler's pdftoppm on PATH. text-docx writes extracted text and page breaks into an editable Word document. It cannot reconstruct layout, tables or images, and has no OCR. Image-only input with no embedded text produces an error.

## Photos

If a JPEG already fits the byte ceiling and you have not requested resizing or a specific quality, Scovil copies the original bytes, including metadata, and reports unchanged with a null quality. Re-encoding discards metadata.

```sh
./scovil image compress photo.jpg --size 100kb
./scovil image compress photo.png --quality 82 -o photo.jpg
./scovil image batch one.png two.jpg --width 1000 --size 150kb -o small
./scovil image resize photo.jpg --width 800
./scovil image convert photo.jpg -o photo.webp
./scovil image crop photo.jpg --x 20 --y 10 --width 300 --height 200 -o crop.png
./scovil image rotate photo.jpg -o rotated.jpg
./scovil image flip photo.jpg -o mirror.png
./scovil image watermark photo.jpg --overlay logo.png -o marked.jpg
./scovil image remove-background product.png --tolerance 15 -o clear.png
```

JPEG quality ranges from 1 to 100. The default ceiling is 90. A target size is an upper bound. 100kb means 100,000 bytes and 100KiB means 102,400. Scovil tries lower quality at the current dimensions, then scales down if necessary. It reports the actual dimensions, quality and bytes for a single photo. Impossible limits fail without publishing an oversized file. Transparent areas flatten onto white during JPEG compression. Metadata and animation are discarded.

Batch accepts explicit input paths. Use --format png, jpg, webp or bmp for conversion. Quality and size require JPEG. Duplicate output names abort the batch. Watermarks use the supplied image at its native size in the lower right or at --x and --y. Background removal flood-fills the connected area matching the top-left pixel within a per-channel tolerance of 0–255. Choose PNG output. This works for plain backgrounds and does not segment people or objects.

## ZIP and files

```sh
./scovil archive create photos notes.txt -o files.zip
./scovil archive list files.zip
./scovil archive extract files.zip
./scovil archive extract files.zip --entry notes.txt -o recovered.txt
./scovil files rename old.txt new.txt
./scovil files rename a.jpg b.jpg --prefix trip- --dry-run
./scovil files move a.jpg b.jpg --to photos
./scovil files organize notes.txt report.pdf --to sorted --dry-run
./scovil files delete obsolete.txt --dry-run
./scovil files delete obsolete.txt --confirm
```

ZIP preserves the selected folder names and empty directories. Keep output and Scovil state outside the input tree. Only regular files and directories are supported. No symlinks, encrypted entries or traversal. Maximum 10,000 entries and 512 MiB combined expanded size for whole archives. Single member extraction has a 256 MiB limit.

Rename, move, organize and delete accept explicit regular files. The destination folder must exist. Numbering starts at 001 and preserves extensions. Organize groups by lowercase extension. Moves use same-volume hard links followed by removal of the source name, so the filesystem must support hard links. Existing targets are never replaced. Remove --dry-run to apply a plan. File deletion permanently removes the specified files and requires --confirm. Batches can partially succeed. Inspect results for each input. Exit code 2 indicates failed items.

## Video and audio

Install FFmpeg and FFprobe on PATH with H.264, AAC and MP3 encoding support, then run

```sh
./scovil --offline package install media
./scovil media probe movie.mp4
./scovil video mp3 movie.mp4 -o track.mp3
./scovil video compress movie.mp4 --quality medium
./scovil video trim movie.mp4 --start 3.5 --duration 10 -o clip.mp4
./scovil audio trim track.mp3 --start 2 --duration 5 -o clip.wav
./scovil video frame movie.mp4 -o frame.png
```

Trim uses seconds. MP4 uses H.264 and AAC. Compression quality accepts high, medium or low. Result size depends on content. External multimedia engines are separate installations.

## Scripts and agents

```sh
./scovil eval 'await scovil.image.compress({input:"photo.jpg",output:"upload.jpg",size:100000})'
./scovil capabilities --json
./scovil --workspace . --offline serve --stdio
./scovil --workspace . --offline mcp serve
```

Dotted operation names and JSON inputs remain supported. Scripts can use scovil.pdf.fromImages or scovil.invoke("pdf.from-images", input). The NDJSON service accepts examples/agent.ndjson. Use a dedicated workspace and trusted clients. File-changing operations are real and native workers run with your OS permissions.
