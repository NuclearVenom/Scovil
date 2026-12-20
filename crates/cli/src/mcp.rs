use rmcp::{ErrorData, RoleServer, ServerHandler, ServiceExt, model::*, service::RequestContext};
use scovil_core::{Limit, Runtime, error};
use serde_json::Value;
use std::sync::Arc;

struct Scovil {
    rt: Runtime,
    slots: Arc<tokio::sync::Semaphore>,
}
impl Scovil {
    fn tools(&self) -> Result<Vec<Tool>, ErrorData> {
        let items = self
            .rt
            .tools()
            .map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
        Ok(items
            .into_iter()
            .filter(|v| {
                v["available"] == true || self.rt.auto && v["missing"]["installable"] == true
            })
            .filter_map(|v| {
                let mut t = Tool::new(
                    v["id"].as_str()?.to_owned(),
                    v["description"].as_str()?.to_owned(),
                    v["inputSchema"].as_object()?.clone(),
                );
                t.output_schema = Some(Arc::new(v["outputSchema"].as_object()?.clone()));
                Some(t)
            })
            .collect())
    }
}
impl ServerHandler for Scovil {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
    }
    fn get_tool(&self, name: &str) -> Option<Tool> {
        self.tools().ok()?.into_iter().find(|t| t.name == name)
    }
    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(self.tools()?))
    }
    async fn call_tool(
        &self,
        req: CallToolRequestParams,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let slot = self
            .slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| ErrorData::internal_error("busy", None))?;
        let rt = self.rt.clone();
        let limit = Limit::new(rt.timeout);
        let cancel = limit.clone();
        struct Cancel(Limit);
        impl Drop for Cancel {
            fn drop(&mut self) {
                self.0.cancel()
            }
        }
        let _guard = Cancel(cancel);
        let job = tokio::task::spawn_blocking(move || {
            let _slot = slot;
            rt.invoke(
                &req.name,
                Value::Object(req.arguments.unwrap_or_default()),
                &limit,
            )
            .and_then(|v| rt.bounded(v))
        });
        tokio::select! {
            _=ctx.ct.cancelled()=>Err(ErrorData::internal_error("cancelled",None)),
            outcome=job=>Ok(match outcome.map_err(|_|ErrorData::internal_error("worker panic",None))?{
                Ok(v)=>CallToolResult::structured(v),
                Err(e)=>CallToolResult::structured_error(error(e))
            }.into())
        }
    }
}
#[tokio::main(worker_threads = 2)]
pub async fn run(rt: Runtime) -> anyhow::Result<()> {
    Scovil {
        rt,
        slots: Arc::new(tokio::sync::Semaphore::new(4)),
    }
    .serve(rmcp::transport::stdio())
    .await?
    .waiting()
    .await?;
    Ok(())
}
