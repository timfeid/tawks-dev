//! Native Rust server-driven Workflow UI renderer for Forma.
//! Matches production `open/sdk/workflow-model` (`workflow_model::ui` semantic blocks)
//! and legacy `libs/workflow` wire formats.

pub mod audio;
pub mod eval;
pub mod games;
pub mod look;
pub mod renderer;
pub mod schema;
pub mod tailwind;

pub use renderer::{
    mount_workflow, mount_workflow_reactive, set_chat_embed_renderer, set_custom_display_renderer,
    ChatEmbedRenderer, CustomDisplayKind,
    CustomDisplayRenderer, WorkflowActionHandler,
};
pub use schema::*;
