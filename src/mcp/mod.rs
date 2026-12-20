//! Harbinger's Model Context Protocol surface.
//!
//! MCP is not a fifth listener: it is one endpoint on Harbinger's own web
//! surface (`/mcp` on the web/admin port), next to the admin API. The Plex,
//! Audiobookshelf, and Immich listeners are compatibility shims for other
//! products' APIs and never serve MCP routes (`@rules.protocol_isolation`).
//!
//! The catalog is small on purpose. MCP is a navigation aid for an agent, not
//! a second API: every tool here answers something the agent cannot do on its
//! own (see inside a running server), and everything else stays in the web API.

pub(crate) mod auth;
pub(crate) mod traces;
pub(crate) mod tools;
pub(crate) mod uerrors;
pub(crate) mod web;

#[cfg(test)]
#[path = "../../tests/unit/mcp_tools.rs"]
mod tests;

use crate::harbinger::AppState;
use axum::{Router, middleware};
use rmcp::{
    ServerHandler,
    model::{CallToolResult, ServerConfig},
    schemars,
    service::RequestContext,
    tool, tool_handler, tool_router,
    transport::streamable_http_server::{
        StreamableHttpService, StreamableHttpServerConfig,
        session::local::LocalSessionManager,
    },
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

/// Build the MCP route tree. Mounted on the web listener only.
pub(crate) fn router(state: AppState) -> Router {
    let service_state = state.clone();
    let service = StreamableHttpService::new(
        move || Ok(HarbingerMcp { state: service_state.clone() }),
        Arc::new(LocalSessionManager::default()),
        streamable_config(&state),
    );
    Router::new()
        .route_service("/mcp", service)
        .layer(middleware::from_fn_with_state(state, auth::require_credentials))
}

/// Stateless Streamable HTTP with JSON responses.
///
/// Harbinger serves one request per call: there is no server-initiated
/// notification to stream, so a session adds state and an open SSE stream
/// without adding anything. JSON responses also mean a client (and a test)
/// gets its answer back and the connection closes.
///
/// `rmcp` rejects non-loopback `Host` headers by default to stop DNS
/// rebinding. Harbinger is reached by hostname or LAN address, so the
/// configured bind address is allowed alongside loopback.
fn streamable_config(state: &AppState) -> StreamableHttpServerConfig {
    let mut config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(true);
    let mut hosts = vec![
        "localhost".to_owned(),
        "127.0.0.1".to_owned(),
        "::1".to_owned(),
    ];
    if let Ok(bind) = state.config.lock() {
        if let Some(host) = bind.bind.split(':').next() {
            let host = host.trim();
            if !host.is_empty() && host != "0.0.0.0" && !hosts.iter().any(|known| known == host) {
                hosts.push(host.to_owned());
            }
        }
        // A server reached by its own name, or through a reverse proxy, is not
        // loopback: the operator lists those hosts instead of the SDK dropping
        // every request with 403.
        for host in &bind.mcp_allowed_hosts {
            let host = host.trim();
            if !host.is_empty() && !hosts.iter().any(|known| known == host) {
                hosts.push(host.to_owned());
            }
        }
    }
    config.allowed_hosts = hosts;
    config
}

/// One MCP handler instance per session, built from the shared application
/// state. Tools call the same Harbinger code the web surface calls.
#[derive(Clone)]
pub(crate) struct HarbingerMcp {
    state: AppState,
}

impl HarbingerMcp {
    /// Run a tool, record the outcome, and turn a failed value into a
    /// tool-level error the caller can read.
    fn finish(
        &self,
        context: &RequestContext<rmcp::RoleServer>,
        tool: &str,
        arguments: &Value,
        summary: &str,
        value: Value,
    ) -> CallToolResult {
        if let Some(error) = value.get("error").and_then(Value::as_str) {
            tools::audit(&self.state, context, tool, arguments, false, error);
            return tools::failed(error);
        }
        tools::audit(&self.state, context, tool, arguments, true, "ok");
        tools::ok(summary, &value)
    }
}

#[derive(Deserialize, schemars::JsonSchema)]
struct FindMediaParams {
    /// Text to search across every library. Omit to browse a library page.
    #[serde(default)]
    query: Option<String>,
    /// Library index from server_status, when browsing instead of searching.
    #[serde(default)]
    library: Option<usize>,
    /// Sort key: title, added, size, author, watched, or published.
    #[serde(default)]
    sort: Option<String>,
    /// Page offset from the previous response's next offset.
    #[serde(default)]
    offset: Option<usize>,
    /// Folder path within the library.
    #[serde(default)]
    path: Option<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct DiagnoseParams {
    /// The item MID (7-character media id), never an internal or filesystem id.
    id: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct LibraryParams {
    /// Library index from server_status.
    library: usize,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct LogsParams {
    /// Substring a log line must contain.
    #[serde(default)]
    contains: Option<String>,
    /// Levels to keep: info, warn, error, debug, trace.
    #[serde(default)]
    levels: Option<Vec<String>>,
    /// Only traces whose path starts with this prefix.
    #[serde(default)]
    path_prefix: Option<String>,
    /// Only traces on this surface: hb, plex, abs, immich, or opds.
    #[serde(default)]
    surface: Option<String>,
    /// Only traces at or above this status.
    #[serde(default)]
    min_status: Option<u16>,
    /// Only responses at or above this duration, in milliseconds.
    #[serde(default)]
    min_duration_ms: Option<u64>,
    /// Narrow to one request id from a previous result.
    #[serde(default)]
    request_id: Option<u64>,
    /// Maximum lines or traces to return (bounded).
    #[serde(default)]
    limit: Option<usize>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct ScanParams {
    /// Library index, or omit to scan every library.
    #[serde(default)]
    library: Option<usize>,
    /// What to scan: inventory, metadata, assets, or all.
    #[serde(default)]
    mode: Option<String>,
    /// Ignore cached state and rescan.
    #[serde(default)]
    force: Option<bool>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct UpdateItemParams {
    /// The item MID.
    id: String,
    /// watched, unwatched, or remove_from_continue. Omit to set progress.
    #[serde(default)]
    action: Option<String>,
    /// show or season, for video items.
    #[serde(default)]
    scope: Option<String>,
    /// Playback position in milliseconds.
    #[serde(default)]
    position_ms: Option<i64>,
    /// Known duration in milliseconds.
    #[serde(default)]
    duration_ms: Option<i64>,
    /// Mark the item finished.
    #[serde(default)]
    watched: Option<bool>,
    /// An approved confirmation token, required for lossy actions.
    #[serde(default)]
    confirm_token: Option<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct LogLevelParams {
    /// trace, debug, info, warn, or error.
    level: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct InstallUpdateParams {
    /// An approved confirmation token. Omit to ask the operator for approval.
    #[serde(default)]
    confirm_token: Option<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
struct SubtitleParams {
    /// The item MID (7-character media id).
    id: String,
    /// Source language code (two letters). Defaults to the primary subtitle language in Settings.
    #[serde(default)]
    first_language: Option<String>,
    /// Translation language code (two letters). Defaults to the secondary subtitle language in Settings.
    #[serde(default)]
    second_language: Option<String>,
    /// Source subtitle stream id. Omit to prefer an embedded track, then an external sidecar.
    #[serde(default)]
    stream_id: Option<u64>,
    /// Keep the source language too (bilingual pair). Set false for a target-language-only subtitle. Defaults to true.
    #[serde(default)]
    bilingual: Option<bool>,
}

#[tool_router]
impl HarbingerMcp {
    #[tool(description = "What this server is and what it is doing: identity, libraries, scans in progress, recent warnings.")]
    async fn server_status(&self, ctx: RequestContext<rmcp::RoleServer>) -> CallToolResult {
        let arguments = json!({});
        if let Err(denied) = tools::require(&ctx, auth::McpScope::Read) {
            return denied;
        }
        let value = tools::observe::server_status(&self.state).await;
        self.finish(&ctx, "server_status", &arguments, "Harbinger status:", value)
    }

    #[tool(description = "Search every library, or read one bounded page of a library.")]
    async fn find_media(
        &self,
        ctx: RequestContext<rmcp::RoleServer>,
        rmcp::handler::server::wrapper::Parameters(params): rmcp::handler::server::wrapper::Parameters<FindMediaParams>,
    ) -> CallToolResult {
        let arguments = json!({ "query": params.query, "library": params.library });
        if let Err(denied) = tools::require(&ctx, auth::McpScope::Read) {
            return denied;
        }
        let value = tools::observe::find_media(
            &self.state,
            params.query.as_deref(),
            params.library,
            params.sort.as_deref(),
            params.offset,
            params.path.as_deref(),
        )
        .await;
        self.finish(&ctx, "find_media", &arguments, "Results:", value)
    }

    #[tool(description = "Everything known about one item: files, cross-references, recent requests, and log lines.")]
    async fn diagnose_item(
        &self,
        ctx: RequestContext<rmcp::RoleServer>,
        rmcp::handler::server::wrapper::Parameters(params): rmcp::handler::server::wrapper::Parameters<DiagnoseParams>,
    ) -> CallToolResult {
        let arguments = json!({ "id": params.id });
        if let Err(denied) = tools::require(&ctx, auth::McpScope::Read) {
            return denied;
        }
        let value = tools::debug::diagnose_item(&self.state, &params.id).await;
        self.finish(&ctx, "diagnose_item", &arguments, "Diagnosis:", value)
    }

    #[tool(description = "Library health: counts, failed requests, and warning lines.")]
    async fn diagnose_library(
        &self,
        ctx: RequestContext<rmcp::RoleServer>,
        rmcp::handler::server::wrapper::Parameters(params): rmcp::handler::server::wrapper::Parameters<LibraryParams>,
    ) -> CallToolResult {
        let arguments = json!({ "library": params.library });
        if let Err(denied) = tools::require(&ctx, auth::McpScope::Read) {
            return denied;
        }
        let value = tools::debug::diagnose_library(&self.state, params.library).await;
        self.finish(&ctx, "diagnose_library", &arguments, "Library diagnosis:", value)
    }

    #[tool(description = "Logs and HTTP request traces in one query, or one request by id. States the window it searched.")]
    async fn server_logs(
        &self,
        ctx: RequestContext<rmcp::RoleServer>,
        rmcp::handler::server::wrapper::Parameters(params): rmcp::handler::server::wrapper::Parameters<LogsParams>,
    ) -> CallToolResult {
        let arguments = json!({
            "contains": params.contains,
            "levels": params.levels,
            "path_prefix": params.path_prefix,
            "surface": params.surface,
            "min_status": params.min_status,
            "min_duration_ms": params.min_duration_ms,
            "request_id": params.request_id,
            "limit": params.limit,
        });
        if let Err(denied) = tools::require(&ctx, auth::McpScope::Read) {
            return denied;
        }
        let value = tools::debug::server_logs(
            &self.state,
            params.contains.as_deref(),
            params.levels.as_deref().unwrap_or(&[]),
            params.path_prefix.as_deref(),
            params.surface.as_deref(),
            params.min_status,
            params.min_duration_ms.map(u128::from),
            params.request_id,
            params.limit.unwrap_or(50),
        )
        .await;
        self.finish(&ctx, "server_logs", &arguments, "Logs and traces:", value)
    }

    #[tool(description = "Scan a library, or all of them. Returns immediately; server_status reports progress.")]
    async fn scan_library(
        &self,
        ctx: RequestContext<rmcp::RoleServer>,
        rmcp::handler::server::wrapper::Parameters(params): rmcp::handler::server::wrapper::Parameters<ScanParams>,
    ) -> CallToolResult {
        let arguments = json!({
            "library": params.library,
            "mode": params.mode,
            "force": params.force,
        });
        if let Err(denied) = tools::require(&ctx, auth::McpScope::Manage) {
            return denied;
        }
        let value = tools::manage::scan_library(
            &self.state,
            params.library,
            params.mode.as_deref().unwrap_or("all"),
            params.force.unwrap_or(false),
        )
        .await;
        self.finish(&ctx, "scan_library", &arguments, "Scan scheduled:", value)
    }

    #[tool(description = "Set an item's watch state or playback position. Lossy actions need an operator-approved confirmation token.")]
    async fn update_item(
        &self,
        ctx: RequestContext<rmcp::RoleServer>,
        rmcp::handler::server::wrapper::Parameters(params): rmcp::handler::server::wrapper::Parameters<UpdateItemParams>,
    ) -> CallToolResult {
        let arguments = json!({
            "id": params.id,
            "action": params.action,
            "scope": params.scope,
            "position_ms": params.position_ms,
            "watched": params.watched,
        });
        let credentials = match tools::require(&ctx, auth::McpScope::Manage) {
            Ok(credentials) => credentials,
            Err(denied) => return denied,
        };
        let destructive = params
            .action
            .as_deref()
            .is_some_and(tools::manage::is_destructive);
        if destructive {
            let summary = format!(
                "Set '{}' on item {} — this discards saved progress for that item.",
                params.action.as_deref().unwrap_or_default(),
                params.id
            );
            match params.confirm_token.as_deref() {
                Some(token) => match auth::consume_confirmation(&self.state, token) {
                    Ok(Some(_)) => {}
                    Ok(None) => {
                        return tools::failed(
                            "That confirmation is not approved or has expired. Ask the operator to approve it in Settings → Integrations.",
                        );
                    }
                    Err(error) => return tools::failed(&error),
                },
                None => match auth::request_confirmation(
                    &self.state,
                    credentials.as_ref(),
                    "update_item",
                    &arguments,
                    &summary,
                ) {
                    Ok(confirmation) => {
                        return tools::failed(&format!(
                            "Confirmation required. Show this to the operator, who can approve it in Settings → Integrations, then call update_item again with confirmToken.\n{}",
                            serde_json::to_string_pretty(&json!({
                                "confirmToken": confirmation.id,
                                "summary": confirmation.summary,
                                "expiresAt": confirmation.expires_at,
                            }))
                            .unwrap_or_default()
                        ));
                    }
                    Err(error) => return tools::failed(&error),
                },
            }
        }
        let value = tools::manage::update_item(
            &self.state,
            &params.id,
            params.action.as_deref(),
            params.scope.as_deref(),
            params.position_ms,
            params.duration_ms,
            params.watched,
        )
        .await;
        self.finish(&ctx, "update_item", &arguments, "Updated:", value)
    }

    #[tool(description = "Start a subtitle translation for one video item from its subtitle track. Prefers an embedded track; external sidecars are the fallback. Defaults to the Settings language pair as a bilingual sidecar; set bilingual=false for the target language only. Returns immediately; bilingual_subtitle_status reports progress.")]
    async fn generate_bilingual_subtitle(
        &self,
        ctx: RequestContext<rmcp::RoleServer>,
        rmcp::handler::server::wrapper::Parameters(params): rmcp::handler::server::wrapper::Parameters<SubtitleParams>,
    ) -> CallToolResult {
        let single_language = !params.bilingual.unwrap_or(true);
        let arguments = json!({
            "id": params.id,
            "first_language": params.first_language,
            "second_language": params.second_language,
            "stream_id": params.stream_id,
            "bilingual": params.bilingual,
        });
        if let Err(denied) = tools::require(&ctx, auth::McpScope::Manage) {
            return denied;
        }
        let value = tools::subtitles::generate(
            &self.state,
            &params.id,
            params.first_language,
            params.second_language,
            params.stream_id,
            single_language,
        )
        .await;
        self.finish(
            &ctx,
            "generate_bilingual_subtitle",
            &arguments,
            "Subtitle translation:",
            value,
        )
    }

    #[tool(description = "Subtitle translation progress for one item: completed and total cues, percent, and whether the finished sidecar exists. Pass the same bilingual flag used to start it.")]
    async fn bilingual_subtitle_status(
        &self,
        ctx: RequestContext<rmcp::RoleServer>,
        rmcp::handler::server::wrapper::Parameters(params): rmcp::handler::server::wrapper::Parameters<SubtitleParams>,
    ) -> CallToolResult {
        let single_language = !params.bilingual.unwrap_or(true);
        let arguments = json!({
            "id": params.id,
            "first_language": params.first_language,
            "second_language": params.second_language,
            "stream_id": params.stream_id,
            "bilingual": params.bilingual,
        });
        if let Err(denied) = tools::require(&ctx, auth::McpScope::Read) {
            return denied;
        }
        let value = tools::subtitles::status(
            &self.state,
            &params.id,
            params.first_language,
            params.second_language,
            params.stream_id,
            single_language,
        )
        .await;
        self.finish(
            &ctx,
            "bilingual_subtitle_status",
            &arguments,
            "Subtitle translation progress:",
            value,
        )
    }

    #[tool(description = "Check GitHub for a newer Harbinger release and report update/install state. Throttled; safe to call again.")]
    async fn check_for_updates(&self, ctx: RequestContext<rmcp::RoleServer>) -> CallToolResult {
        if let Err(denied) = tools::require(&ctx, auth::McpScope::Read) {
            return denied;
        }
        let value = tools::observe::check_for_updates(&self.state).await;
        self.finish(&ctx, "check_for_updates", &json!({}), "Update status:", value)
    }

    #[tool(description = "Download and install the newest Harbinger release, then restart the server in place. Needs an operator-approved confirmation token; omit it to request approval.")]
    async fn install_update(
        &self,
        ctx: RequestContext<rmcp::RoleServer>,
        rmcp::handler::server::wrapper::Parameters(params): rmcp::handler::server::wrapper::Parameters<InstallUpdateParams>,
    ) -> CallToolResult {
        let arguments = json!({});
        let credentials = match tools::require(&ctx, auth::McpScope::Admin) {
            Ok(credentials) => credentials,
            Err(denied) => return denied,
        };
        match params.confirm_token.as_deref() {
            Some(token) => match auth::consume_confirmation(&self.state, token) {
                Ok(Some(_)) => {}
                Ok(None) => {
                    return tools::failed(
                        "That confirmation is not approved or has expired. Ask the operator to approve it in Settings → Integrations.",
                    );
                }
                Err(error) => return tools::failed(&error),
            },
            None => {
                // The summary must name a real version, so a stale cache gets
                // one throttled refresh before asking the operator. Platform
                // support is reported by check_for_updates and enforced by
                // the installer when the approved token is presented.
                crate::harbinger::update::check_throttled(&self.state).await;
                let status = crate::harbinger::update::status_value(&self.state);
                if status["available"] != json!(true) {
                    return tools::failed("No newer Harbinger release is available.");
                }
                let version = status["latestVersion"]
                    .as_str()
                    .unwrap_or("the latest release");
                let summary = format!(
                    "Download Harbinger {version}, verify its checksum, replace the installed binary, and restart the server. Active playback is interrupted."
                );
                match auth::request_confirmation(
                    &self.state,
                    credentials.as_ref(),
                    "install_update",
                    &arguments,
                    &summary,
                ) {
                    Ok(confirmation) => {
                        return tools::failed(&format!(
                            "Confirmation required. Ask the operator to approve it in Settings → Integrations, then call install_update again with confirmToken.\n{}",
                            serde_json::to_string_pretty(&json!({
                                "confirmToken": confirmation.id,
                                "summary": confirmation.summary,
                                "expiresAt": confirmation.expires_at,
                            }))
                            .unwrap_or_default()
                        ));
                    }
                    Err(error) => return tools::failed(&error),
                }
            }
        }
        let value = tools::manage::install_update(&self.state);
        self.finish(&ctx, "install_update", &arguments, "Update:", value)
    }

    #[tool(description = "Change the server log level, for example to capture a debug trace.")]
    async fn set_log_level(
        &self,
        ctx: RequestContext<rmcp::RoleServer>,
        rmcp::handler::server::wrapper::Parameters(params): rmcp::handler::server::wrapper::Parameters<LogLevelParams>,
    ) -> CallToolResult {
        let arguments = json!({ "level": params.level });
        if let Err(denied) = tools::require(&ctx, auth::McpScope::Admin) {
            return denied;
        }
        let value = tools::manage::set_log_level(&self.state, &params.level).await;
        self.finish(&ctx, "set_log_level", &arguments, "Log level:", value)
    }
}

#[tool_handler(
    name = "harbinger",
    instructions = "Harbinger media server. Start with server_status, then find_media, diagnose_item, and server_logs when something is wrong. Lossy actions need an operator-approved confirmation token."
)]
impl ServerHandler for HarbingerMcp {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(
            rmcp::model::ServerCapabilities::builder()
                .enable_tools()
                .build(),
        )
        .with_server_info(rmcp::model::Implementation::new(
            "harbinger",
            env!("CARGO_PKG_VERSION"),
        ))
    }
}
