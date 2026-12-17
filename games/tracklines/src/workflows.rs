use anyhow::Result;
use serde_json::json;
use tawks_bot::{Activity, TawksBot};
use workflow::CreateWorkflowDefinition;
use workflow::builder::{
    Cond, WorkflowActionBuilder, WorkflowDefinitionBuilder, WorkflowDisplayBuilder,
    WorkflowNodeBuilder, WorkflowVisualBuilder,
};

use crate::TracklinesActionIds;

pub const WORKFLOW_ID: &str = "tracklines_board";

pub fn definition(actions: &TracklinesActionIds) -> CreateWorkflowDefinition {
    let action = |id: &str, target: &str| {
        WorkflowActionBuilder::new(id)
            .run_server_action()
            .target(target)
            .build()
    };
    let view_action = WorkflowActionBuilder::new("games.tracklines.view")
        .run_server_action()
        .allow_while_loading()
        .target(&actions.view)
        .build();
    let node = WorkflowNodeBuilder::new("Tracklines")
        .condition(Cond::response_exists("lobby_id"))
        .visual(
            WorkflowVisualBuilder::new("board")
                .tile(vec![
                    WorkflowDisplayBuilder::new().tracklines_canvas().build(),
                ])
                .build(),
        )
        .build();
    WorkflowDefinitionBuilder::new(WORKFLOW_ID, "Tracklines")
        .description(
            "Build rail routes across North America and connect the cities on your tickets.",
        )
        .starting_server_action(&actions.view)
        .response("game", json!(null))
        .add_actions(vec![
            view_action,
            action("games.tracklines.join", &actions.join),
            action("games.tracklines.add_ai", &actions.add_ai),
            action("games.tracklines.remove_ai", &actions.remove_ai),
            action("games.tracklines.leave", &actions.leave),
            action("games.tracklines.set_length", &actions.set_length),
            action("games.tracklines.start", &actions.start),
            action("games.tracklines.draw_card", &actions.draw_card),
            action("games.tracklines.claim_route", &actions.claim_route),
            action("games.tracklines.draw_tickets", &actions.draw_tickets),
            action("games.tracklines.keep_tickets", &actions.keep_tickets),
            action("games.tracklines.set_ai_level", &actions.set_ai_level),
            action("games.tracklines.buy_rights", &actions.buy_rights),
            action("games.tracklines.washout", &actions.washout),
            action("games.tracklines.reset", &actions.reset),
        ])
        .add_node("board", node)
        .build()
}

pub async fn register(bot: &TawksBot, actions: &TracklinesActionIds) -> Result<()> {
    let workflow_id = bot.register_workflow(definition(actions)).await?;
    bot.register_activity(
        &Activity::workflow(workflow_id, "Rails")
            .source("https://github.com/timfeid/tawks-dev/tree/main/games/tracklines")
            .description("Build rail lines across North America")
            .icon("train-front")
            .players(2, 6)
            .plays_in_channels(),
    )
    .await?;
    Ok(())
}
