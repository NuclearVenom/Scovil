# Dependency and distribution notes

The exact resolved versions are in Cargo.lock. Direct dependencies were checked against crates.io metadata and built for Windows MSVC and Linux GNU. The project uses stable Rust 2024 edition. The release script collects license files and notices from the locked package sources for both targets, including nested QuickJS and AWS-LC notices. The alloc-stdlib and rquickjs-core subcrate archives use the license from their upstream workspaces. No external FFmpeg code or binaries are redistributed.

| Component | Version reviewed | License | Reason |
|---|---|---|---|
| [clap](https://crates.io/crates/clap) | 4.6.10 | MIT or Apache-2.0 | CLI parsing |
| [rquickjs](https://crates.io/crates/rquickjs) | 0.15.0 | MIT | In-process JavaScript, deadlines and memory limits |
| [rmcp](https://github.com/modelcontextprotocol/rust-sdk) | 3.16.0 | Apache-2.0 | Official MCP SDK with stdio transport |
| [Tokio](https://crates.io/crates/tokio) | 1.54.2 | MIT | MCP runtime |
| [ureq](https://crates.io/crates/ureq) | 3.6.0 | MIT or Apache-2.0 | HTTPS with bounded synchronous reads |
| [process-wrap](https://crates.io/crates/process-wrap) | 11.1.0 | MIT or Apache-2.0 | Process groups and Job Objects |
| [zip](https://crates.io/crates/zip) | 9.10.0 | MIT | Deflate package and archive support |
| [sha2](https://crates.io/crates/sha2) | 0.11.3 | MIT or Apache-2.0 | Digest verification |
| [image](https://crates.io/crates/image) | 0.25.10 | MIT or Apache-2.0 | Four selected raster codecs |
| [lopdf](https://crates.io/crates/lopdf) | 0.48.0 | MIT | Document objects, pages and text |
| [csv](https://crates.io/crates/csv) | 1.4.0 | MIT or Unlicense | Streaming CSV records |

Selection used published release history, platform features, source API inspection and local builds. The package manifest format advertises supported target combinations. The locked graph and generated THIRD-PARTY.txt should be reviewed again before public distribution, especially after dependency updates. A comprehensive third-party license and vulnerability audit has not been performed.
