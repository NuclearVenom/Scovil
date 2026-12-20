(() => {
  const log = (...args) => __log(args.map(x => typeof x === "string" ? x : JSON.stringify(x)).join(" "));
  globalThis.console = { log, info: log, error: log, warn: log };
  if (typeof __call !== "function") return;
  const tools = JSON.parse(__tools);
  const invoke = async (id, input = {}) => {
    const reply = JSON.parse(__call(id, JSON.stringify(input)));
    if (reply.error) throw Object.assign(new Error(reply.error.message || reply.error.code), reply.error);
    return reply.result;
  };
  const api = Object.create(null);
  api.args = JSON.parse(__args);
  api.path = { join: (...parts) => __join(parts) };
  api.invoke = invoke;
  api.describe = id => tools.find(t => t.id === id);
  api.import = name => {
    const exports = Object.create(null);
    for (const tool of tools.filter(t => t.package === name && (t.available || t.onDemand))) {
      exports[tool.id] = input => invoke(tool.id, input);
    }
    if (!Object.keys(exports).length) throw Error("No installed operations for " + name);
    return exports;
  };
  api.bytes = async input => {
    const { hex } = await invoke("fs.range", input);
    return Uint8Array.from(hex.match(/../g) || [], x => parseInt(x, 16));
  };
  for (const { id } of tools) {
    const [group, method] = id.split(".");
    const scope = api[group] ??= Object.create(null);
    if (typeof scope === "object" && !(method in scope)) scope[method] = input => invoke(id, input);
    const alias = method.replace(/-([a-z])/g, (_, c) => c.toUpperCase());
    if (typeof scope === "object" && !(alias in scope)) scope[alias] = input => invoke(id, input);
  }
  globalThis.scovil = api;
})();
