//! The server the agent connects to. It holds each app's tools as a `ServerHandler` and routes by the tool-name prefix:
//! `platform_*`, `meridian_*` and `rickover_*`. Meridian's own `meridian_contexts` is not offered: choosing a context
//! is `platform_contexts`, and the choice is the file Meridian's tools already read.

use crate::platform_tools::PlatformTools;
use meridian_mcp::tools::MeridianTools;
use rickover_mcp::RickoverTools;
use rmcp::{
    ErrorData as McpError, ServerHandler,
    model::{
        CallToolRequestParams, CallToolResponse, Implementation, ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig,
        Tool,
    },
    service::{RequestContext, RoleServer},
};

pub struct Host {
    pub platform: PlatformTools,
    pub meridian: MeridianTools,
    pub rickover: RickoverTools,
}

/// Meridian's tool for choosing a context is replaced by the platform's, so wherever Meridian's text points at it, point at the
/// platform's instead.
const HIDDEN: &str = "meridian_contexts";
const REPLACEMENT: &str = "platform_contexts";

fn reword<T: serde::Serialize + serde::de::DeserializeOwned>(value: T) -> T {
    let text = serde_json::to_string(&value).unwrap_or_default().replace(HIDDEN, REPLACEMENT);
    serde_json::from_str(&text).unwrap_or(value)
}

pub fn owner(name: &str) -> Option<&'static str> {
    if name == HIDDEN {
        None
    } else if name.starts_with("platform_") {
        Some("platform")
    } else if name.starts_with("meridian_") {
        Some("meridian")
    } else if name.starts_with("rickover_") {
        Some("rickover")
    } else {
        None
    }
}

impl ServerHandler for Host {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("vitruvai-mcp", env!("CARGO_PKG_VERSION")))
            .with_instructions(format!(
                "One connector for the whole product line. Start with `platform_contexts`: the user chooses a context, or creates one, \
                 before anything else runs. Then use the app's tools: `meridian_*` captures and reviews the architecture, \
                 `rickover_*` shows what is wrong now and who is on call. {}",
                self.meridian.get_info().instructions.unwrap_or_default().replace(HIDDEN, REPLACEMENT)
            ))
    }

    async fn list_tools(&self, request: Option<PaginatedRequestParams>, context: RequestContext<RoleServer>) -> Result<ListToolsResult, McpError> {
        let mut all = ServerHandler::list_tools(&self.platform, request.clone(), context.clone()).await?;
        let meridian = ServerHandler::list_tools(&self.meridian, request.clone(), context.clone()).await?;
        let rickover = ServerHandler::list_tools(&self.rickover, request, context).await?;
        all.tools.extend(meridian.tools.into_iter().filter(|t| t.name != HIDDEN));
        all.tools.extend(rickover.tools);
        all.tools = all.tools.into_iter().map(reword::<Tool>).collect();
        Ok(all)
    }

    async fn call_tool(&self, request: CallToolRequestParams, context: RequestContext<RoleServer>) -> Result<CallToolResponse, McpError> {
        let response = match owner(&request.name) {
            Some("platform") => ServerHandler::call_tool(&self.platform, request, context).await?,
            Some("meridian") => ServerHandler::call_tool(&self.meridian, request, context).await?,
            Some("rickover") => ServerHandler::call_tool(&self.rickover, request, context).await?,
            _ => return Err(McpError::invalid_params(format!("unknown tool `{}`", request.name), None)),
        };
        Ok(match response {
            CallToolResponse::Complete(result) => CallToolResponse::Complete(reword(result)),
            other => other,
        })
    }

    fn get_tool(&self, name: &str) -> Option<Tool> {
        match owner(name)? {
            "platform" => self.platform.get_tool(name),
            "meridian" => self.meridian.get_tool(name),
            _ => self.rickover.get_tool(name),
        }
        .map(reword)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tool_goes_to_the_app_its_name_starts_with() {
        assert_eq!(owner("platform_contexts"), Some("platform"));
        assert_eq!(owner("meridian_next"), Some("meridian"));
        assert_eq!(owner("rickover_alerts"), Some("rickover"));
        assert_eq!(owner("other"), None);
    }

    #[test]
    fn meridians_own_context_tool_is_not_offered() {
        assert_eq!(owner("meridian_contexts"), None);
    }
}
