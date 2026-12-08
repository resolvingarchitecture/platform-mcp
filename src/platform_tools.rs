//! The platform's own tools: the signed-in account and the user's contexts. The folder's chosen context is the file
//! `meridian-mcp` already keeps (`contexts::Choices`); the Meridian tools read it, so choosing here is choosing for them.

use meridian_mcp::contexts::{Choices, Chosen, entries};
use reqwest::Method;
use rmcp::{
    ErrorData as McpError, ServerHandler,
    handler::server::wrapper::Parameters,
    model::{CallToolResult, ContentBlock, Implementation, ServerCapabilities, ServerConfig},
    tool, tool_handler, tool_router,
};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::PathBuf;

pub const DEFAULT_API_URL: &str = "https://resolvingarchitecture.io/apps/platform/api";

pub struct PlatformTools {
    http: reqwest::Client,
    api_url: String,
    api_key: Option<String>,
    choices: Choices,
}

#[derive(Deserialize, JsonSchema)]
pub struct ContextsParams {
    /// `list` (default) shows the user's contexts and the one this folder uses; `select` makes one this folder's context;
    /// `create` makes a new one and selects it; `rename` changes a context's name or description.
    pub action: Option<String>,
    /// For `select` and `rename`: the ID of the context.
    pub context: Option<String>,
    /// For `create` (required) and `rename`.
    pub name: Option<String>,
    pub description: Option<String>,
    /// Required (true) for `select` and `create`: the user made this choice. Never set it for them: show them the list and ask.
    pub chosen_by_user: Option<bool>,
    /// The folder of the repository the context is for, if it is not the connector's working directory.
    pub repo_path: Option<String>,
}

impl PlatformTools {
    pub fn new(api_url: impl Into<String>, api_key: Option<String>, choices: Choices) -> Self {
        Self { http: reqwest::Client::new(), api_url: api_url.into().trim_end_matches('/').to_owned(), api_key, choices }
    }

    /// Calls `{api_url}/mcp/v1{path}`: the body for non-GET, the reply as JSON, or the reason it failed.
    async fn call(&self, method: Method, path: &str, body: Option<Value>) -> Result<Value, String> {
        let key = self.api_key.as_deref().ok_or("No API key is set. Create one in your account and set it for the connector.")?;
        let url = format!("{}/mcp/v1{}", self.api_url, path);
        let mut request = self.http.request(method, &url).bearer_auth(key);
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.map_err(|e| format!("The platform could not be reached: {e}"))?;
        let status = response.status().as_u16();
        let text = response.text().await.unwrap_or_default();
        match status {
            200..=299 => Ok(serde_json::from_str(&text).unwrap_or(Value::String(text))),
            401 => Err("The API key was not accepted. Check it, or create a new one in your account.".into()),
            _ => Err(format!("The platform answered {status}: {text}")),
        }
    }

    fn folder(repo_path: Option<&str>) -> Result<PathBuf, String> {
        match repo_path {
            Some(path) => Ok(PathBuf::from(path)),
            None => std::env::current_dir().map_err(|e| format!("no repository path and no working directory: {e}")),
        }
    }

    fn choose(&self, folder: &std::path::Path, id: &str, name: Option<String>) -> Result<Chosen, String> {
        let chosen = Chosen { id: id.to_owned(), name };
        self.choices.set(folder, chosen.clone())?;
        Ok(chosen)
    }

    async fn contexts(&self, p: ContextsParams) -> Result<Value, String> {
        let folder = Self::folder(p.repo_path.as_deref())?;
        let user_chose = p.chosen_by_user == Some(true);
        match p.action.as_deref().unwrap_or("list") {
            "list" => {
                let list = self.call(Method::GET, "/contexts", None).await?;
                Ok(json!({ "contexts": list, "chosenForThisFolder": self.choices.get(&folder) }))
            }
            "select" => {
                if !user_chose {
                    return Err("Show the user their contexts and ask which to use; then call again with `chosen_by_user: true`.".into());
                }
                let id = p.context.as_deref().ok_or("`context` is required: the ID the user chose from the list.")?;
                let list = self.call(Method::GET, "/contexts", None).await?;
                let (_, name) = entries(&list).into_iter().find(|(known, _)| known == id)
                    .ok_or_else(|| format!("`{id}` is not one of the user's contexts. Call `list` and use an ID from it."))?;
                Ok(json!({ "selected": self.choose(&folder, id, name)? }))
            }
            "create" => {
                if !user_chose {
                    return Err("Ask the user for the context's name and whether they want a new one; then call again with `chosen_by_user: true`.".into());
                }
                let name = p.name.as_deref().filter(|n| !n.trim().is_empty()).ok_or("`name` is required to create a context.")?;
                let made = self.call(Method::POST, "/contexts", Some(json!({ "name": name, "description": p.description }))).await?;
                let id = made.get("contextId").and_then(Value::as_str).ok_or("The platform did not return the new context's ID.")?;
                Ok(json!({ "created": made, "selected": self.choose(&folder, id, Some(name.to_owned()))? }))
            }
            "rename" => {
                let id = p.context.as_deref().ok_or("`context` is required.")?;
                let name = p.name.as_deref().filter(|n| !n.trim().is_empty()).ok_or("`name` is required.")?;
                let renamed = self.call(Method::PUT, &format!("/contexts/{id}"), Some(json!({ "name": name, "description": p.description }))).await?;
                Ok(json!({ "renamed": renamed }))
            }
            other => Err(format!("Unknown action `{other}`. Use `list`, `select`, `create` or `rename`.")),
        }
    }
}

fn result(r: Result<Value, String>) -> Result<CallToolResult, McpError> {
    Ok(match r {
        Ok(v) => CallToolResult::success(vec![ContentBlock::text(v.to_string())]),
        Err(e) => CallToolResult::error(vec![ContentBlock::text(e)]),
    })
}

#[tool_router]
impl PlatformTools {
    #[tool(description = "The user's work is organised in contexts (a project's architecture, operations and results), and nothing else \
        runs until one is chosen for this folder. Call this first with action `list` (the default). SHOW THE LIST TO THE USER and ask \
        which to use or whether to create a new one; never choose for them. Then call it with `select` and the `context` ID, or \
        `create` with a `name`, each with `chosen_by_user: true`. The choice is remembered for this folder. Deleting a context \
        removes every app's data, so it is only done in the web app.")]
    async fn platform_contexts(&self, p: Parameters<ContextsParams>) -> Result<CallToolResult, McpError> {
        result(self.contexts(p.0).await)
    }

    #[tool(description = "Who is signed in and how many credits they have.")]
    async fn platform_account(&self) -> Result<CallToolResult, McpError> {
        result(self.call(Method::GET, "/account", None).await)
    }
}

#[tool_handler]
impl ServerHandler for PlatformTools {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("platform-tools", env!("CARGO_PKG_VERSION")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn selecting_needs_the_user_to_have_chosen() {
        let tools = PlatformTools::new("http://127.0.0.1:1", Some("k".into()), Choices::at(None));
        let p = ContextsParams { action: Some("select".into()), context: Some("c1".into()), name: None, description: None, chosen_by_user: None, repo_path: Some(".".into()) };
        assert!(tools.contexts(p).await.unwrap_err().contains("chosen_by_user"));
    }

    #[tokio::test]
    async fn without_a_key_nothing_is_called() {
        let tools = PlatformTools::new("http://127.0.0.1:1", None, Choices::at(None));
        let p = ContextsParams { action: None, context: None, name: None, description: None, chosen_by_user: None, repo_path: Some(".".into()) };
        assert!(tools.contexts(p).await.unwrap_err().contains("No API key"));
    }
}
