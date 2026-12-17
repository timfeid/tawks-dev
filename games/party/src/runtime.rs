use std::collections::HashMap;
use std::sync::Arc;

use anyhow::{Result, anyhow};
use serde_json::json;
use tawks_bot::types::UserResource;
use tawks_bot::web_client::WebClient;
use tawks_bot::{ServerActionHandler, TawksBot, full_avatar_url};
use workflow::server_action::ServerActionResult;

use crate::server::PartyServer;
use crate::workflows::{self, COVEN_JOIN_ACTION, JOIN_ACTION, LANDLORD_JOIN_ACTION};

/// Registers the join actions and the party and Coven workflows. Each action
/// hands a player the socket address and a signed pass for their lobby's room;
/// the Coven pass also names the game the room should be set to, and the
/// lobby owner's pass says so, which makes them the room's host.
pub async fn register(bot: &TawksBot, server: &PartyServer) -> Result<()> {
    let web = bot.sdk.web_client.clone();
    server.set_wardrobe_client(web.clone());
    server.set_milestone_client(web.clone());
    server.set_ranked_client(web.clone());
    server.set_feedback(crate::feedback::FeedbackLog::new(web.clone(), crate::feedback::LinearConfig::from_env()));
    let join_id = bot.register_server_action(JOIN_ACTION, join_handler(server, &web, Pick::Open)).await?;
    let coven_id = bot
        .register_server_action(COVEN_JOIN_ACTION, join_handler(server, &web, Pick::Prefer(crate::coven::KEY)))
        .await?;
    let landlord_id = bot
        .register_server_action(LANDLORD_JOIN_ACTION, join_handler(server, &web, Pick::Prefer(crate::landlord::KEY)))
        .await?;
    let classic_id = bot
        .register_server_action(crate::classic::JOIN_ACTION, join_handler(server, &web, Pick::Classic))
        .await?;
    workflows::register(bot, &join_id, &coven_id, &landlord_id, &classic_id).await
}

/// Whether `user_id` owns the lobby. A lobby that cannot be found, or the
/// API being away, leaves nobody marked as owner.
async fn owns_lobby(web: &WebClient, lobby_id: &str, user_id: &str) -> bool {
    web.query::<_, serde_json::Value>("lobby_find", &lobby_id)
        .await
        .ok()
        .and_then(|lobby| lobby.get("owner_user_id")?.as_str().map(|owner| owner == user_id))
        .unwrap_or(false)
}

/// What a join pass sets the room to.
#[derive(Clone, Copy)]
enum Pick {
    /// Whatever the room is on.
    Open,
    /// This game, while the room is between rounds.
    Prefer(&'static str),
    /// The classic the workflow is for, and nothing else while it runs.
    Classic,
}

fn join_handler(server: &PartyServer, web: &Arc<WebClient>, pick: Pick) -> ServerActionHandler {
    let server = server.clone();
    let web = web.clone();
    Arc::new(Box::new(move |ctx| {
        let server = server.clone();
        let web = web.clone();
        Box::pin(async move {
                let user: UserResource = ctx
                    .ctx_required_as("$user")
                    .map_err(|e| anyhow!(e.to_string()))?;
                let lobby_id = ctx
                    .get_input_as::<String>("lobby_id")
                    .ok()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| format!("snowdrift-party-{}", ctx.workflow.user_id));
                let name = if user.display_name.trim().is_empty() {
                    user.username.clone()
                } else {
                    user.display_name.clone()
                };
                let (game, pinned) = match pick {
                    Pick::Open => (None, false),
                    Pick::Prefer(game) => (Some(game), false),
                    Pick::Classic => {
                        let bout = crate::classic::bout_of(&ctx.workflow.workflow_id)
                            .ok_or_else(|| anyhow!("{} is not a Tawkathon classic", ctx.workflow.workflow_id))?;
                        (Some(bout), true)
                    }
                };
                let owner = if lobby_id == format!("snowdrift-party-{}", ctx.workflow.user_id) {
                    true
                } else {
                    owns_lobby(&web, &lobby_id, &ctx.workflow.user_id).await
                };
                let token = server.issue_pass(
                    &lobby_id,
                    &ctx.workflow.user_id,
                    &name,
                    &full_avatar_url(&user),
                    game,
                    pinned,
                    ctx.ctx_required_as::<bool>("$anonymous").unwrap_or(false),
                    owner,
                );
                let mut responses = HashMap::new();
                responses.insert(
                    "party".to_string(),
                    json!({ "ws_url": server.public_url(), "token": token, "match_id": lobby_id }),
                );
                Ok(ServerActionResult::UpdateResponses(responses))
            })
        }))
}
