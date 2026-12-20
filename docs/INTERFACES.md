# Runtime interfaces

## JavaScript

0.1.0 also exposes camelCase aliases for hyphenated methods. For example, `scovil.pdf.fromImages({inputs:["a.jpg","b.png"],output:"photos.pdf"})` calls `pdf.from-images`. The numeric size field in `image.compress` is a byte ceiling. A command such as `scovil image compress photo.jpg --size 100kb` supplies 100000 to the same dispatcher. Batch file mutation results contain a failed count and per-file statuses. Permanent file deletion requires confirm set to true.

Scripts run as the body of an async function in an embedded QuickJS realm. Use a top-level return to produce a JSON result. Eval and the line REPL also try expressions. Each REPL line gets a new realm. Stack traces include the source name and the one-line async wrapper. There are no Node imports, browser APIs, shell, fetch, setTimeout or general module loader. Console messages use stderr.

```js
const lengths = scovil.import("utilities");
const distance = await lengths["units.convert"]({value: 42, from: "ft", to: "m"});
console.log(scovil.args);
return { distance, counts: await scovil.text.count({text: "two words"}) };
```

- `scovil.group.method(input)` and `scovil.invoke("group.method", input)` call the same dispatcher. A rejected call has an error code. Catch it for per-file reporting as in [the batch example](../examples/workflow.js).
- `scovil.describe(id)` and `scovil.import(packageName)` use a start-of-script catalog snapshot. Import returns available and on-demand operations keyed by ID. Air can prepare missing workers concurrently with local calls.
- `scovil.path.join(...parts)` follows native PathBuf semantics. `await scovil.bytes({input, offset, length})` returns a Uint8Array for up to 1 MiB. Pass large content by file path. `fs.find` returns an object containing a files array.
- Promise callbacks run in QuickJS. Host calls execute serially in that script, even inside Promise.all. Use separate jobs for concurrency. A script can issue 1000 host calls. Default --memory-mib 64 (range 8 to 1024) limits the JS heap. Default --timeout-ms 120000 applies to the workflow, including dispatched workers. Interrupts are cooperative for native code. Worker trees use Windows Job Objects or Linux process groups. Kernel I/O, health checks, uninterruptible library calls and lock acquisition can delay cancellation. There is no OS-wide memory or CPU quota.

## Custom stdio version 1

Start `scovil --workspace <directory> --offline serve --stdio`. Send one UTF-8 JSON object per line, including a newline. The first successful request must negotiate version 1. Use unique numeric or short string IDs. Replies contain the ID and either result or error. Only protocol messages go to stdout. [Example input](../examples/agent.ndjson) works with a pipe.

```jsonl
{"id":1,"method":"hello","params":{"version":1}}
{"id":2,"method":"tools.list"}
{"id":3,"method":"job.submit","params":{"operation":"time.sleep","input":{"ms":5000},"progress":true}}
{"id":4,"method":"job.cancel","params":{"job":1}}
{"id":5,"method":"job.status","params":{"job":1}}
```

Wait for the submitted job number before polling. Cancellation requests signal the worker. Poll until the state is complete, cancelled or failed. Status includes the final response. The last 64 jobs are retained in memory. EOF waits for outstanding calls. Four active calls are allowed. Busy calls return an error. Replies may arrive out of order.

| Method | Parameters |
|---|---|
| hello | version 1 |
| tools.list, package.list | none |
| tools.describe | operation |
| invoke, job.submit | operation, optional input object, timeoutMs and progress |
| job.status, job.cancel | job number |
| package.install | package ID, requires --auto-install |

With progress enabled, lifecycle events contain event "progress", id, job and state. No byte percentages are inferred. Frames are limited to 1 MiB. Results from 512 KiB are written as JSON under the storage directory's artifacts folder. The response then supplies artifact (absolute path), bytes and type. The local client manages retention. Worker responses have a separate 16 MiB limit. See [request schema](../schemas/request.json).

## MCP

The MCP server uses the [official Rust SDK](https://github.com/modelcontextprotocol/rust-sdk) with stdio transport. Configure your client's executable and arguments with absolute paths. For example, adapt this Linux configuration to the installation location.

```json
{
  "mcpServers": {
    "scovil": {
      "command": "/opt/scovil/scovil",
      "args": ["--offline", "--workspace", "/home/me/input", "mcp", "serve"]
    }
  }
}
```

On Windows use an escaped path such as `C:\\Tools\\Scovil\\scovil.exe`. MCP initialization, tools/list, tools/call and cancellation are handled through rmcp. Installed and on-demand operations use the same input and output schemas as the CLI. Large results use the artifact transport envelope. Enable --auto-install only if the client may install code from configured sources. Custom job and package methods belong to the separate NDJSON service.

## Trust boundary

Both servers are local stdio processes. They do not authenticate a remote client. Without --workspace the caller can access the user's filesystem through registered operations. With it, the root must exist. Input paths and output parents are canonicalized, then checked against the root. These checks do not prevent filesystem races, hard-link aliases, filesystem redirects inside external tools or native code bypasses. Keep storage outside the workspace. Use OS isolation and a restricted account for untrusted files or agents. The offline flag enforces host HTTP policy and declared network requirements. It is not a firewall.
