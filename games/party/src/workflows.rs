use anyhow::Result;
use serde_json::json;
use tawks_bot::{Activity, TawksBot};
use workflow::CreateWorkflowDefinition;
use workflow::builder::{
    Cond, WorkflowActionBuilder, WorkflowDefinitionBuilder, WorkflowDisplayBuilder,
    WorkflowNodeBuilder, WorkflowVisualBuilder,
};

use crate::bout::BoutSpec;

pub const WORKFLOW_ID: &str = "party";
pub const JOIN_ACTION: &str = "games.party.join";
/// The card game gets its own lobby entry; it opens the same room with the
/// table already chosen.
pub const COVEN_WORKFLOW_ID: &str = "coven";
pub const COVEN_JOIN_ACTION: &str = "games.coven.join";
pub const LANDLORD_WORKFLOW_ID: &str = "landlord";
pub const LANDLORD_JOIN_ACTION: &str = "games.landlord.join";

pub fn definition(join_action_id: &str) -> CreateWorkflowDefinition {
    table(WORKFLOW_ID, "Snowdrift", "A board game with a bout after every round, played in the lobby.", JOIN_ACTION, join_action_id)
}

pub fn landlord_definition(join_action_id: &str) -> CreateWorkflowDefinition {
    table(LANDLORD_WORKFLOW_ID, "Landlord", "Deal, rent and steal your way to three districts.", LANDLORD_JOIN_ACTION, join_action_id)
}

/// A Tawkathon classic, which the lobby picks in Minigames rather than its game menu.
pub fn classic_definition(spec: &BoutSpec, join_action_id: &str) -> CreateWorkflowDefinition {
    table(&crate::classic::workflow_key(spec.key), spec.name, spec.rules, crate::classic::JOIN_ACTION, join_action_id)
}

pub fn coven_definition(join_action_id: &str) -> CreateWorkflowDefinition {
    table(COVEN_WORKFLOW_ID, "Coven", "A hidden-role card game for four to twelve at one table.", COVEN_JOIN_ACTION, join_action_id)
}

fn table(id: &str, title: &str, description: &str, action: &str, join_action_id: &str) -> CreateWorkflowDefinition {
    let join = WorkflowActionBuilder::new(action)
        .run_server_action()
        .allow_while_loading()
        .target(join_action_id)
        .build();
    let node = WorkflowNodeBuilder::new(title)
        .condition(Cond::response_exists("lobby_id"))
        .visual(
            WorkflowVisualBuilder::new("stage")
                .tile(vec![
                    WorkflowDisplayBuilder::new().party_canvas().build(),
                ])
                .build(),
        )
        .build();
    WorkflowDefinitionBuilder::new(id, title)
        .description(description)
        .starting_server_action(join_action_id)
        .response("party", json!(null))
        .add_actions(vec![join])
        .add_node("stage", node)
        .build()
}

pub async fn register(
    bot: &TawksBot,
    join_action_id: &str,
    coven_join_action_id: &str,
    landlord_join_action_id: &str,
    classic_join_action_id: &str,
) -> Result<()> {
    let games = [
        (definition(join_action_id), "party-popper", (2, crate::room::MAX_SEATS as i32), false),
        (coven_definition(coven_join_action_id), "cat", (4, 12), true),
        (landlord_definition(landlord_join_action_id), "building-2", (2, 5), true),
    ];
    for (workflow, icon, (min, max), in_channels) in games {
        let (name, description) = (workflow.name.clone(), workflow.description.clone());
        let workflow_id = bot.register_workflow(workflow).await?;
        if name == "Snowdrift" {
            for item in crate::roster::cosmetics().iter().filter(|item| item.for_sale()) {
                bot.register_product(&tawks_bot::store::Product::new(format!("tawkathon-{}",item.id),&item.name,item.price,&workflow_id)
                    .description(if item.id.starts_with("model-") { "A permanent Tawkathon character. Cosmetic only." } else { "A permanent accessory for your Tawkathon character. Cosmetic only." })
                    .product_type("tawkathon-cosmetic").icon(&item.icon)).await?;
            }
            for reaction in crate::roster::reactions() {
                bot.register_product(&tawks_bot::store::Product::new(format!("tawkathon-{}",reaction.id),&reaction.name,reaction.price,&workflow_id)
                    .description(&reaction.description).product_type("tawkathon-cosmetic").icon(&reaction.icon)).await?;
            }
            for i in 0..crate::pet_arena::CHAMPIONS.len() {
                if !crate::pet_arena::is_starter_champion(i) {
                    bot.register_product(
                        &tawks_bot::store::Product::new(
                            format!("tawkathon-champ-{}", crate::pet_arena::champion_slug(i)),
                            crate::pet_arena::CHAMPIONS[i],
                            crate::pet_arena::CHAMPION_UNLOCK_TICKETS as i32,
                            &workflow_id,
                        )
                        .description(format!(
                            "Permanently unlock {} ({}) in Snowdrift.",
                            crate::pet_arena::CHAMPIONS[i],
                            crate::pet_arena::ROLES[i]
                        ))
                        .product_type("tawkathon-cosmetic")
                        .icon("snowflake"),
                    )
                    .await?;
                    for legacy in crate::pet_arena::champion_legacy_slugs(i) {
                        bot.register_product(
                            &tawks_bot::store::Product::new(
                                format!("tawkathon-champ-{legacy}"),
                                crate::pet_arena::CHAMPIONS[i],
                                crate::pet_arena::CHAMPION_UNLOCK_TICKETS as i32,
                                &workflow_id,
                            )
                            .description("Retired legacy champion product.")
                            .product_type("tawkathon-cosmetic")
                            .icon("snowflake")
                            .active(false),
                        )
                        .await?;
                    }
                }
            }
            for skin in crate::pet_arena::all_skins() {
                bot.register_product(
                    &tawks_bot::store::Product::new(
                        &skin.product_id,
                        &skin.name,
                        skin.price as i32,
                        &workflow_id,
                    )
                    .description(&skin.description)
                    .product_type("tawkathon-cosmetic")
                    .icon(&skin.icon),
                )
                .await?;
                for legacy in crate::pet_arena::champion_legacy_slugs(skin.champion_index) {
                    let legacy_pid = format!("tawkathon-skin-{legacy}-{}", skin.slug);
                    if legacy_pid == skin.product_id {
                        continue;
                    }
                    bot.register_product(
                        &tawks_bot::store::Product::new(
                            legacy_pid,
                            &skin.name,
                            skin.price as i32,
                            &workflow_id,
                        )
                        .description("Retired legacy skin product.")
                        .product_type("tawkathon-cosmetic")
                        .icon(&skin.icon)
                        .active(false),
                    )
                    .await?;
                }
            }
        }

        let mut game = Activity::workflow(workflow_id, name).icon(icon).players(min, max);
        if in_channels {
            game = game.plays_in_channels();
        }
        if let Some(description) = description {
            game = game.description(description.trim_end_matches('.'));
        }
        bot.register_activity(&game).await?;
    }
    for spec in crate::classic::specs() {
        let workflow_id = bot.register_workflow(classic_definition(spec, classic_join_action_id)).await?;
        let game = Activity::workflow(workflow_id, spec.name)
            .icon(crate::classic::icon(spec))
            .description(spec.rules.trim_end_matches('.'))
            .players(1, spec.max_players.min(crate::room::MAX_SEATS) as i32);
        bot.register_activity(&game).await?;
    }
    Ok(())
}
