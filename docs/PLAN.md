# Scovil implementation plan

1. Establish a stable Rust workspace and a shared, versioned operation catalog. Keep the core independent of image, PDF and media libraries.
2. Connect direct invocation, embedded JavaScript, persistent NDJSON and the Rust MCP SDK to one dispatcher. Apply policy, deadlines and cancellation there.
3. Build a local and HTTPS registry, verified staging and atomic package state. Exercise dependency resolution, offline installs, updates and recovery.
4. Ship optional workers and real conversion fixtures. Test on Windows here and set up Windows and Linux CI. Measure the resulting distributions.
5. Expand the catalog where a backend can be shipped and tested. Record gaps and prerequisites in the matrix.
