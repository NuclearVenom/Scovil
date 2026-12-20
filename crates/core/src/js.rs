use crate::*;
use rquickjs::{
    CatchResultExt, Context as Realm, Function, Promise, Runtime as Engine, context::EvalOptions,
};

pub fn compile(code: &str) -> Result<()> {
    let engine = Engine::new()?;
    engine.set_memory_limit(32 << 20);
    Realm::full(&engine)?.with(|ctx| {
        ctx.eval::<(), _>(format!(
            "void (async function(operation,input){{\n{code}\n}})"
        ))
        .catch(&ctx)
        .map_err(|e| anyhow!("{e}"))
    })
}
pub fn package(rt: &Runtime, code: &str, op: &str, input: Value, limit: &Limit) -> Result<Value> {
    execute(
        rt,
        code,
        "worker.js",
        json!({"operation":op,"input":input}),
        limit,
        true,
    )
}
pub fn execute(
    rt: &Runtime,
    code: &str,
    name: &str,
    args: Value,
    limit: &Limit,
    package: bool,
) -> Result<Value> {
    limit.check()?;
    ensure!(code.len() < 4 << 20, "script size limit");
    let engine = Engine::new()?;
    engine.set_memory_limit(rt.memory);
    engine.set_max_stack_size(512 * 1024);
    let timer = limit.clone();
    engine.set_interrupt_handler(Some(Box::new(move || timer.check().is_err())));
    let tools = if package { vec![] } else { rt.tools()? };
    let runtime = rt.clone();
    let timer = limit.clone();
    let realm = Realm::full(&engine)?;
    let run = || {
        realm.with(|ctx| -> Result<Value> {
            let globals = ctx.globals();
            globals.set(
                "__log",
                Function::new(ctx.clone(), |line: String| eprintln!("{line}"))?,
            )?;
            globals.set("__args", args.to_string())?;
            globals.set("__tools", serde_json::to_string(&tools)?)?;
            if !package {
                globals.set(
                    "__call",
                    Function::new(ctx.clone(), move |id: String, input: String| {
                        let run = || -> Result<Value> {
                            runtime.invoke(&id, serde_json::from_str(&input)?, &timer)
                        };
                        match run() {
                            Ok(v) => json!({"result":v}),
                            Err(e) => json!({"error":error(e)}),
                        }
                        .to_string()
                    })?,
                )?;
                globals.set(
                    "__join",
                    Function::new(ctx.clone(), |parts: Vec<String>| {
                        parts
                            .iter()
                            .collect::<PathBuf>()
                            .to_string_lossy()
                            .into_owned()
                    })?,
                )?;
            }
            ctx.eval::<(), _>(include_str!("bindings.js"))
                .catch(&ctx)
                .map_err(|e| anyhow!("{e}"))?;
            let mut opts = EvalOptions::default();
            opts.filename = Some(name.into());
            let wrap = |body: &str| {
                let open = "(async ({operation,input})=>{";
                let close = "})(JSON.parse(__args)).then(x=>JSON.stringify(x??null))";
                format!("{open}\n{body}\n{close}")
            };
            let source = if name == "eval" || name == "repl" {
                let expr = wrap(&format!("return ({});", code.trim_end_matches(';')));
                let check = format!(
                    "void (async()=>{{return ({});}})",
                    code.trim_end_matches(';')
                );
                if ctx.eval::<(), _>(check).catch(&ctx).is_ok() {
                    expr
                } else {
                    wrap(code)
                }
            } else {
                wrap(code)
            };
            let result = ctx
                .eval_with_options::<Promise, _>(source, opts)
                .and_then(|promise| promise.finish::<String>())
                .catch(&ctx)
                .map_err(|e| anyhow!("{name}: {e}"))?;
            Ok(serde_json::from_str(&result)?)
        })
    };
    let out = if package {
        run()
    } else {
        rt.with_prefetch(code, limit, run)
    };
    limit.check()?;
    out
}
