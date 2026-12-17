//! Wire-compatible Rust types matching production `open/sdk/workflow-model` (main)
//! AND legacy `libs/workflow` definitions in Postgres (`workflow_definition_versions.definition_json`).

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

/// A persisted Tawks workflow definition (`workflow_definition_versions.definition_json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowDefinition {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub owner_id: Option<String>,
    #[serde(default)]
    pub nodes: HashMap<String, WorkflowNode>,
    #[serde(default)]
    pub responses: HashMap<String, Value>,
    #[serde(default)]
    pub context: HashMap<String, Value>,
}

/// A single node inside a `WorkflowDefinition`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowNode {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub layout: Option<String>,
    #[serde(default)]
    pub visuals: Vec<WorkflowVisual>,
    #[serde(default)]
    pub condition: Option<NodeCondition>,
    #[serde(default)]
    pub parent_id: Option<String>,
}

impl WorkflowDefinition {
    /// Materialize a `WorkflowResource` snapshot for `node_id` (merging default responses with live instance responses).
    pub fn into_resource(
        &self,
        instance_id: impl Into<String>,
        workflow_id: impl Into<String>,
        node_id: &str,
        live_responses: &HashMap<String, Value>,
    ) -> WorkflowResource {
        let mut inputs = self.responses.clone();
        for (k, v) in live_responses {
            inputs.insert(k.clone(), v.clone());
        }

        let visuals = self
            .nodes
            .get(node_id)
            .or_else(|| self.nodes.values().next())
            .map(|n| n.visuals.clone())
            .unwrap_or_default();

        WorkflowResource {
            instance_id: instance_id.into(),
            workflow_id: workflow_id.into(),
            user_id: "dazed".into(),
            status: "active".into(),
            waiting: false,
            updated_at: String::new(),
            visuals,
            inputs,
            host_title: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowResource {
    pub instance_id: String,
    #[serde(default)]
    pub workflow_id: String,
    #[serde(default)]
    pub user_id: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub waiting: bool,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub visuals: Vec<WorkflowVisual>,
    #[serde(default, alias = "responses")]
    pub inputs: HashMap<String, Value>,
    #[serde(default)]
    pub host_title: Option<(String, String)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowVisual {
    #[serde(default)]
    pub id: String,
    #[serde(deserialize_with = "deserialize_visual_tolerant")]
    pub display: VisualDisplay,
}

fn deserialize_visual_tolerant<'de, D>(de: D) -> Result<VisualDisplay, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let val = Value::deserialize(de)?;
    Ok(serde_json::from_value(val).unwrap_or(VisualDisplay::Other))
}

fn deserialize_display_type_tolerant<'de, D>(de: D) -> Result<DisplayType, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let val = Value::deserialize(de)?;
    Ok(serde_json::from_value(val).unwrap_or(DisplayType::CustomUnsupported))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PageWidth {
    Narrow,
    #[default]
    Normal,
    Wide,
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum BackdropTone {
    #[default]
    Default,
    Dark,
    Black,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum NotificationVariant {
    #[default]
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum VisualDisplay {
    Page {
        #[serde(default)]
        width: PageWidth,
        #[serde(default)]
        content: Vec<WorkflowDisplay>,
        #[serde(default)]
        center: bool,
        #[serde(default)]
        backdrop: BackdropTone,
        #[serde(default)]
        typeface: Option<String>,
        #[serde(default)]
        accent: Option<String>,
    },
    Block {
        #[serde(default)]
        class: String,
        #[serde(default)]
        content: Vec<WorkflowDisplay>,
    },
    Tile {
        #[serde(default)]
        content: Vec<WorkflowDisplay>,
    },
    Display(WorkflowDisplay),
    Sticky {
        #[serde(default)]
        position: StickyPosition,
        #[serde(default)]
        content: Vec<WorkflowDisplay>,
    },
    Notification {
        #[serde(default)]
        variant: NotificationVariant,
        #[serde(default)]
        content: Vec<WorkflowDisplay>,
    },
    Modal {
        #[serde(default)]
        title: Option<String>,
        #[serde(default)]
        content: Vec<WorkflowDisplay>,
    },
    Chat {
        #[serde(default)]
        chat_id: String,
    },
    Redirect {
        #[serde(default)]
        url_key: String,
    },
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum StickyPosition {
    #[default]
    #[serde(alias = "top")]
    Top,
    #[serde(alias = "bottom")]
    Bottom,
    #[serde(alias = "toolbar")]
    Toolbar,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowDisplay {
    #[serde(default)]
    pub class: String,
    #[serde(default)]
    pub mark: Option<String>,
    #[serde(deserialize_with = "deserialize_display_type_tolerant")]
    pub r#type: DisplayType,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum FlexDirection {
    #[default]
    Col,
    Row,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Gap {
    None,
    Tight,
    #[default]
    Normal,
    Loose,
    Section,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Align {
    #[default]
    Stretch,
    Start,
    Center,
    End,
    Baseline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Justify {
    #[default]
    Start,
    Center,
    End,
    Between,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TextRole {
    Display,
    Title,
    Heading,
    Subheading,
    Headline,
    Lead,
    #[default]
    Body,
    Fine,
    Eyebrow,
    Code,
    Stat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum LinkStyle {
    #[default]
    Plain,
    Inline,
    Primary,
    Secondary,
    Card,
    Entry,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum IconSize {
    #[default]
    Inherit,
    Small,
    Medium,
    Large,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum UiSize {
    #[default]
    Medium,
    ExtraSmall,
    Small,
    Large,
    ExtraLarge,
    Fill,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Aspect {
    #[default]
    Auto,
    Square,
    Video,
    Poster,
    Portrait,
    Card,
    Wide,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Shape {
    #[default]
    Rounded,
    Round,
    Square,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Fit {
    #[default]
    Cover,
    Contain,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum CaptionPlacement {
    #[default]
    Over,
    Below,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TabStyle {
    #[default]
    Underline,
    Bottom,
    Segmented,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ActionLook {
    #[default]
    Primary,
    Secondary,
    Ghost,
    Danger,
    Icon,
    Link,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TextAlign {
    #[default]
    Start,
    Center,
    End,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextStyle {
    #[serde(default)]
    pub numeric: bool,
    #[serde(default)]
    pub clamp: u8,
    #[serde(default)]
    pub reserve: bool,
    #[serde(default)]
    pub align: TextAlign,
    #[serde(default)]
    pub struck: bool,
    #[serde(default)]
    pub lines: bool,
    #[serde(default)]
    pub themed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Act {
    pub action: String,
    #[serde(default)]
    pub inputs: Option<HashMap<String, Value>>,
    #[serde(default)]
    pub disabled: Option<NodeCondition>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tab {
    pub label: String,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default = "default_always")]
    pub active: NodeCondition,
    #[serde(default)]
    pub act: Option<Act>,
    #[serde(default)]
    pub href: Option<String>,
}

fn default_always() -> NodeCondition {
    NodeCondition::Always
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupButton {
    pub label: String,
    pub act: Act,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ItemsLayout {
    Stack {
        #[serde(default)]
        gap: Gap,
    },
    Row {
        #[serde(default)]
        gap: Gap,
    },
    Grid {
        #[serde(default = "default_cols")]
        columns: u8,
        #[serde(default)]
        gap: Gap,
        #[serde(default)]
        fixed: bool,
    },
    Divided,
    Scroll {
        #[serde(default)]
        gap: Gap,
        #[serde(default = "default_scroll_rows")]
        rows: u8,
    },
}

fn default_cols() -> u8 {
    2
}
fn default_scroll_rows() -> u8 {
    6
}

impl Default for ItemsLayout {
    fn default() -> Self {
        ItemsLayout::Stack { gap: Gap::Normal }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub enum IconLibrary {
    #[default]
    #[serde(alias = "lucide")]
    Lucide,
    #[serde(alias = "url")]
    Url,
    #[serde(alias = "emoji")]
    Emoji,
    #[serde(other)]
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ButtonType {
    Submit,
    #[default]
    Button,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub enum CardLayout {
    #[default]
    Vertical,
    Horizontal,
    Image {
        #[serde(default)]
        image_key: String,
    },
    ActionImage {
        #[serde(default)]
        image_key: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TableHeader {
    #[serde(default)]
    pub key: Option<String>,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub width: Option<String>,
    #[serde(default)]
    pub align: Option<String>,
    #[serde(default)]
    pub numeric: bool,
    #[serde(default)]
    pub wide_only: bool,
    #[serde(default)]
    pub image: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum CardsLook {
    #[default]
    Cards,
    List,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CardStat {
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TableCards {
    #[serde(default)]
    pub look: CardsLook,
    #[serde(default)]
    pub photo: Option<String>,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub subtitle: Option<String>,
    #[serde(default)]
    pub image: Option<String>,
    #[serde(default)]
    pub rank: Option<String>,
    #[serde(default)]
    pub stats: Vec<CardStat>,
    #[serde(default)]
    pub link: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChartType {
    #[default]
    Bar,
    Line,
    Area,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChartXFormat {
    #[default]
    Auto,
    Text,
    Number,
    Date,
    DateTime,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChartYFormat {
    #[default]
    Number,
    Compact,
    Percent,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChartSeries {
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub label: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChartConfig {
    #[serde(default)]
    pub x_label: Option<String>,
    #[serde(default)]
    pub y_label: Option<String>,
    #[serde(default)]
    pub x_format: ChartXFormat,
    #[serde(default)]
    pub y_format: ChartYFormat,
    #[serde(default)]
    pub series: Vec<ChartSeries>,
    #[serde(default)]
    pub split_by: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum NodeCondition {
    Always,
    ResponseExists(String),
    ResponseEquals {
        field: String,
        value: Value,
    },
    ContextEquals {
        field: String,
        value: Value,
    },
    ResponseListEmpty(String),
    Gte {
        field: String,
        value: Value,
    },
    SomeInList {
        list: String,
        r#as: String,
        condition: Box<NodeCondition>,
    },
    Equals {
        key: String,
        value: Value,
    },
    NotEquals {
        key: String,
        value: Value,
    },
    Truthy {
        key: String,
    },
    Falsy {
        key: String,
    },
    And(Vec<NodeCondition>),
    Or(Vec<NodeCondition>),
    Not(Box<NodeCondition>),
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum DisplayType {
    // ── Semantic production building blocks (`workflow_model::ui`) ──
    Typography {
        #[serde(default)]
        text: String,
        #[serde(default)]
        role: TextRole,
        #[serde(default)]
        tone: String,
        #[serde(default)]
        style: TextStyle,
    },
    Stack {
        #[serde(default)]
        direction: FlexDirection,
        #[serde(default)]
        gap: Gap,
        #[serde(default)]
        align: Align,
        #[serde(default)]
        justify: Justify,
        #[serde(default)]
        wrap: bool,
        #[serde(default)]
        content: Vec<WorkflowDisplay>,
    },
    Grid {
        #[serde(default = "default_cols")]
        columns: u8,
        #[serde(default)]
        gap: Gap,
        #[serde(default)]
        content: Vec<WorkflowDisplay>,
        #[serde(default)]
        fixed: bool,
    },
    Panel {
        #[serde(default)]
        tone: String,
        #[serde(default)]
        content: Vec<WorkflowDisplay>,
    },
    Hero {
        #[serde(default)]
        eyebrow: Option<String>,
        #[serde(default)]
        title: String,
        #[serde(default)]
        lead: Option<String>,
        #[serde(default)]
        aside: Vec<WorkflowDisplay>,
        #[serde(default)]
        actions: Vec<WorkflowDisplay>,
    },
    Section {
        #[serde(default)]
        eyebrow: Option<String>,
        #[serde(default)]
        title: String,
        #[serde(default)]
        lead: Option<String>,
        #[serde(default)]
        aside: Vec<WorkflowDisplay>,
        #[serde(default)]
        content: Vec<WorkflowDisplay>,
        #[serde(default)]
        open: bool,
        #[serde(default)]
        info: Vec<WorkflowDisplay>,
    },
    Feature {
        #[serde(default)]
        icon: Option<String>,
        #[serde(default)]
        title: String,
        #[serde(default)]
        body: String,
        #[serde(default)]
        href: Option<String>,
    },
    Chip {
        #[serde(default)]
        icon: Option<String>,
        #[serde(default)]
        text: String,
        #[serde(default)]
        act: Option<Act>,
        #[serde(default)]
        state: Option<String>,
    },
    Notice {
        #[serde(default)]
        tone: String,
        #[serde(default)]
        icon: Option<String>,
        #[serde(default)]
        title: Option<String>,
        #[serde(default)]
        body: String,
        #[serde(default)]
        actions: Vec<WorkflowDisplay>,
    },
    TabBar {
        #[serde(default)]
        style: TabStyle,
        #[serde(default)]
        tabs: Vec<Tab>,
    },
    ButtonGroup {
        #[serde(default)]
        buttons: Vec<GroupButton>,
    },
    Stepper {
        #[serde(default)]
        title: String,
        #[serde(default)]
        subtitle: Option<String>,
        #[serde(default)]
        previous: Option<Act>,
        #[serde(default)]
        next: Option<Act>,
    },
    Row {
        #[serde(default)]
        lead: Vec<WorkflowDisplay>,
        #[serde(default)]
        title: String,
        #[serde(default)]
        meta: Option<String>,
        #[serde(default)]
        trail: Vec<WorkflowDisplay>,
        #[serde(default)]
        state: String,
        #[serde(default)]
        href: Option<String>,
        #[serde(default)]
        act: Option<Act>,
        #[serde(default)]
        accent: Option<String>,
    },
    Choice {
        #[serde(default)]
        content: Vec<WorkflowDisplay>,
        #[serde(default)]
        state: String,
        act: Act,
        #[serde(default)]
        direction: FlexDirection,
    },
    Stat {
        #[serde(default)]
        value: String,
        #[serde(default)]
        label: String,
        #[serde(default)]
        tone: String,
    },
    Meter {
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        value: Option<String>,
        #[serde(default)]
        percent: String,
        #[serde(default)]
        tone: String,
        #[serde(default)]
        ranked: bool,
    },
    Segments {
        items_key: String,
        r#as: String,
        #[serde(default)]
        state: String,
        #[serde(default)]
        label: Option<String>,
    },
    Empty {
        #[serde(default)]
        icon: Option<String>,
        #[serde(default)]
        title: String,
        #[serde(default)]
        body: Option<String>,
        #[serde(default)]
        loading: bool,
        #[serde(default)]
        actions: Vec<WorkflowDisplay>,
    },
    Person {
        #[serde(default)]
        avatar: String,
        #[serde(default)]
        name: String,
        #[serde(default)]
        meta: Option<String>,
        #[serde(default)]
        size: UiSize,
        #[serde(default)]
        user: Option<String>,
    },
    Member {
        #[serde(default)]
        member: String,
        #[serde(default)]
        size: UiSize,
    },
    AvatarStack {
        items_key: String,
        r#as: String,
        #[serde(default)]
        avatar: String,
        #[serde(default)]
        name: String,
        #[serde(default = "default_avatar_max")]
        max: u8,
    },
    Divider {
        #[serde(default)]
        label: Option<String>,
    },
    Log {
        #[serde(default)]
        text: String,
    },
    Split {
        #[serde(default)]
        media: Vec<WorkflowDisplay>,
        #[serde(default)]
        content: Vec<WorkflowDisplay>,
        #[serde(default)]
        rail: Option<bool>,
    },
    ActionBar {
        #[serde(default)]
        content: Vec<WorkflowDisplay>,
    },
    Media {
        #[serde(default)]
        src: String,
        #[serde(default)]
        alt: String,
        #[serde(default)]
        aspect: Aspect,
        #[serde(default)]
        size: UiSize,
        #[serde(default)]
        shape: Shape,
        #[serde(default)]
        fit: Fit,
        #[serde(default)]
        badge: Vec<WorkflowDisplay>,
        #[serde(default)]
        caption: Vec<WorkflowDisplay>,
        #[serde(default)]
        tint: String,
        #[serde(default)]
        caption_placement: CaptionPlacement,
    },
    Backdrop {
        #[serde(default)]
        color: String,
        #[serde(default)]
        image: String,
        #[serde(default)]
        content: Vec<WorkflowDisplay>,
        #[serde(default)]
        photo: String,
        #[serde(default)]
        credit: String,
    },
    Items {
        items_key: String,
        r#as: String,
        #[serde(default)]
        layout: ItemsLayout,
        #[serde(default)]
        content: Vec<WorkflowDisplay>,
    },
    Action {
        #[serde(default)]
        label: String,
        #[serde(default)]
        icon: Option<String>,
        #[serde(default)]
        look: ActionLook,
        act: Act,
        #[serde(default)]
        full_width: bool,
        #[serde(default)]
        submit: bool,
        #[serde(default)]
        scroll_to: Option<String>,
    },
    Dialog {
        #[serde(default)]
        label: String,
        #[serde(default)]
        icon: Option<String>,
        #[serde(default = "default_dialog_look")]
        look: ActionLook,
        #[serde(default)]
        title: String,
        #[serde(default)]
        description: Option<String>,
        #[serde(default)]
        content: Vec<WorkflowDisplay>,
    },
    Overlay {
        #[serde(default)]
        content: Vec<WorkflowDisplay>,
    },
    Discussion {
        #[serde(default)]
        chat: String,
        #[serde(default)]
        message: String,
        #[serde(default)]
        reactions: String,
        #[serde(default)]
        comments: String,
        #[serde(default)]
        start: Option<Act>,
        #[serde(default)]
        inline: bool,
        #[serde(default)]
        title: Option<String>,
    },
    PlayGame {
        #[serde(default)]
        game: String,
        #[serde(default)]
        label: String,
        #[serde(default)]
        fallback_url: String,
    },
    Form {
        #[serde(default)]
        server_action_id: String,
        #[serde(default)]
        content: Vec<WorkflowDisplay>,
    },
    Countdown {
        #[serde(default)]
        until: String,
        #[serde(default)]
        r#as: String,
        #[serde(default)]
        text: String,
        #[serde(default)]
        role: TextRole,
        #[serde(default)]
        tone: String,
    },
    Carousel {
        items_key: String,
        r#as: String,
        #[serde(default)]
        content: Vec<WorkflowDisplay>,
        #[serde(default)]
        on_select_action: Option<String>,
        #[serde(default)]
        input_map: Option<HashMap<String, Value>>,
        #[serde(default)]
        active_key: Option<String>,
    },
    Chart {
        #[serde(default)]
        r#type: ChartType,
        #[serde(default)]
        chart_data_key: String,
        #[serde(default)]
        config: ChartConfig,
        #[serde(default)]
        x: String,
        #[serde(default)]
        y: String,
        #[serde(default)]
        axis: Option<String>,
    },

    // ── Classic & shared workflow displays ──
    Div {
        #[serde(default)]
        content: Vec<WorkflowDisplay>,
    },
    Card {
        #[serde(default)]
        content: Vec<WorkflowDisplay>,
        #[serde(default)]
        layout: CardLayout,
    },
    Text {
        #[serde(default)]
        text: String,
    },
    Badge {
        #[serde(default)]
        variant: String,
        #[serde(default)]
        text: String,
        #[serde(default)]
        tone: String,
        #[serde(default)]
        icon: Option<String>,
    },
    Icon {
        #[serde(default)]
        lib: IconLibrary,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        aria_label: Option<String>,
        #[serde(default)]
        url: Option<String>,
        #[serde(default)]
        size: IconSize,
        #[serde(default)]
        tone: String,
    },
    Image {
        #[serde(default)]
        src: String,
        #[serde(default)]
        alt_text: Option<String>,
    },
    UserAvatar {
        key: String,
    },
    Button {
        #[serde(default)]
        content: Vec<WorkflowDisplay>,
        #[serde(default)]
        input_map: Option<HashMap<String, Value>>,
        #[serde(default)]
        action_id: Option<String>,
        #[serde(default)]
        variant: Option<String>,
        #[serde(default)]
        size: Option<String>,
        #[serde(default)]
        r#type: ButtonType,
    },
    List {
        items_key: String,
        r#as: String,
        #[serde(default)]
        content: Vec<WorkflowDisplay>,
    },
    Table {
        items_key: String,
        r#as: String,
        #[serde(default)]
        headers: Vec<TableHeader>,
        #[serde(default)]
        row: Vec<WorkflowDisplay>,
        #[serde(default)]
        row_state: Option<String>,
        #[serde(default)]
        row_accent: Option<String>,
        #[serde(default)]
        section_key: Option<String>,
        #[serde(default)]
        section: Vec<WorkflowDisplay>,
        #[serde(default)]
        cards: Option<TableCards>,
        #[serde(default)]
        row_link: Option<String>,
    },
    Progress {
        progress_percentage_key: String,
        #[serde(default)]
        percentage_class: String,
        #[serde(default)]
        tone: String,
    },
    Condition {
        condition: NodeCondition,
        #[serde(default)]
        content: Vec<WorkflowDisplay>,
    },
    Link {
        #[serde(default)]
        href: String,
        #[serde(default)]
        content: Vec<WorkflowDisplay>,
        #[serde(default)]
        style: LinkStyle,
        #[serde(default)]
        thumb: Option<String>,
    },
    Input {
        id: String,
        #[serde(default)]
        input: Value,
    },
    ScoreTicker {
        value_key: String,
        icon: Box<WorkflowDisplay>,
    },
    Time {
        key: String,
        #[serde(default)]
        opts: Option<Value>,
        #[serde(default)]
        role: TextRole,
        #[serde(default)]
        tone: String,
    },
    Wysiwyg {
        content_key: String,
    },
    ShareResult {
        #[serde(default)]
        label: String,
        #[serde(default)]
        value: String,
        #[serde(default)]
        celebrate: bool,
    },
    Activity {
        #[serde(default)]
        state: String,
        #[serde(default)]
        action: String,
    },
    Video {
        #[serde(default)]
        src: String,
        #[serde(default)]
        poster_src: Option<String>,
    },
    AudioClip {
        #[serde(default)]
        src: String,
        #[serde(default)]
        seconds: String,
        #[serde(default)]
        marks: Vec<f64>,
    },
    DotsBoard {
        #[serde(default)]
        board: String,
        #[serde(default)]
        action: String,
    },
    WordWheel {
        #[serde(default)]
        puzzle: String,
        #[serde(default)]
        action: String,
    },
    SnakeRun {
        #[serde(default)]
        level: String,
        #[serde(default)]
        action: String,
    },
    RailyardBoard {
        #[serde(default)]
        board: String,
        #[serde(default)]
        action: String,
        #[serde(default)]
        save_action: String,
    },
    MadeArcade,
    MadeCanvas,
    PartyCanvas,
    RemotePlayCanvas,
    LobbyPredictions,
    TracklinesCanvas,
    BattlefieldCanvas,
    NhlStreams,
    GameInvite,
    MultimediaLobby,
    CommandPalette {
        #[serde(default)]
        key: String,
    },
    Tile {
        #[serde(default)]
        workflow: String,
    },
    Popover {
        #[serde(default)]
        trigger: Vec<WorkflowDisplay>,
        #[serde(default)]
        content: Vec<WorkflowVisual>,
        #[serde(default)]
        opened_server_action_id: Option<String>,
        #[serde(default)]
        closed_server_action_id: Option<String>,
        #[serde(default)]
        width: UiSize,
    },
    Tooltip {
        #[serde(default)]
        tooltip_html: String,
        #[serde(default)]
        view_display: Vec<WorkflowDisplay>,
    },
    TooltipButton {
        #[serde(default)]
        tooltip_content: Vec<WorkflowDisplay>,
        #[serde(default)]
        content: Vec<WorkflowDisplay>,
        #[serde(default)]
        input_map: Option<HashMap<String, String>>,
        #[serde(default)]
        action_id: String,
        #[serde(default)]
        variant: String,
        #[serde(default)]
        size: String,
    },
    Calendar {
        #[serde(default)]
        items_key: String,
        #[serde(default)]
        accent: Option<String>,
        #[serde(default)]
        legend_key: String,
    },
    Searchable {
        #[serde(default)]
        data_url: String,
        #[serde(default)]
        target_key: String,
        #[serde(default, rename = "as")]
        r#as: String,
        #[serde(default)]
        placeholder: Option<String>,
        #[serde(default)]
        list_content: Vec<WorkflowDisplay>,
        #[serde(default)]
        input_key: String,
    },
    SelectCards {
        #[serde(default)]
        card_id_keys: Vec<String>,
    },
    RevealCards {
        #[serde(default)]
        reveal_card_keys: Vec<String>,
    },
    PlayerCard {
        #[serde(default)]
        key: String,
    },
    CosmeticPreview {
        #[serde(default)]
        key: String,
    },
    ServerActionLoader,
    Loader,
    #[serde(other)]
    CustomUnsupported,
}

fn default_avatar_max() -> u8 {
    5
}

fn default_dialog_look() -> ActionLook {
    ActionLook::Primary
}

impl WorkflowDisplay {
    pub fn div(class: impl Into<String>, content: Vec<WorkflowDisplay>) -> Self {
        Self {
            class: class.into(),
            mark: None,
            r#type: DisplayType::Div { content },
        }
    }

    pub fn card(class: impl Into<String>, content: Vec<WorkflowDisplay>) -> Self {
        Self {
            class: class.into(),
            mark: None,
            r#type: DisplayType::Card {
                content,
                layout: CardLayout::Vertical,
            },
        }
    }

    pub fn text(class: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            class: class.into(),
            mark: None,
            r#type: DisplayType::Text { text: text.into() },
        }
    }

    pub fn badge(
        class: impl Into<String>,
        variant: impl Into<String>,
        text: impl Into<String>,
    ) -> Self {
        Self {
            class: class.into(),
            mark: None,
            r#type: DisplayType::Badge {
                variant: variant.into(),
                text: text.into(),
                tone: String::new(),
                icon: None,
            },
        }
    }

    pub fn lucide_icon(class: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            class: class.into(),
            mark: None,
            r#type: DisplayType::Icon {
                lib: IconLibrary::Lucide,
                name: Some(name.into()),
                aria_label: None,
                url: None,
                size: IconSize::Inherit,
                tone: String::new(),
            },
        }
    }

    pub fn image(class: impl Into<String>, src: impl Into<String>) -> Self {
        Self {
            class: class.into(),
            mark: None,
            r#type: DisplayType::Image {
                src: src.into(),
                alt_text: None,
            },
        }
    }

    pub fn avatar(class: impl Into<String>, key: impl Into<String>) -> Self {
        Self {
            class: class.into(),
            mark: None,
            r#type: DisplayType::UserAvatar { key: key.into() },
        }
    }

    pub fn button(
        class: impl Into<String>,
        action_id: impl Into<String>,
        input_map: Option<HashMap<String, Value>>,
        content: Vec<WorkflowDisplay>,
    ) -> Self {
        Self {
            class: class.into(),
            mark: None,
            r#type: DisplayType::Button {
                content,
                input_map,
                action_id: Some(action_id.into()),
                variant: Some("ghost".into()),
                size: None,
                r#type: ButtonType::Button,
            },
        }
    }

    pub fn list(
        class: impl Into<String>,
        items_key: impl Into<String>,
        as_name: impl Into<String>,
        content: Vec<WorkflowDisplay>,
    ) -> Self {
        Self {
            class: class.into(),
            mark: None,
            r#type: DisplayType::List {
                items_key: items_key.into(),
                r#as: as_name.into(),
                content,
            },
        }
    }

    pub fn condition(condition: NodeCondition, content: Vec<WorkflowDisplay>) -> Self {
        Self {
            class: String::new(),
            mark: None,
            r#type: DisplayType::Condition { condition, content },
        }
    }
}

/// Recursively count any `CustomUnsupported` displays inside a deserialized `WorkflowResource`
/// (used by E2E tests to assert 100% schema coverage across live production workflows).
pub fn count_unsupported_displays(res: &WorkflowResource) -> usize {
    fn walk_list(items: &[WorkflowDisplay]) -> usize {
        items.iter().map(walk_disp).sum()
    }
    fn walk_disp(d: &WorkflowDisplay) -> usize {
        match &d.r#type {
            DisplayType::CustomUnsupported => 1,
            DisplayType::Stack { content, .. }
            | DisplayType::Grid { content, .. }
            | DisplayType::Panel { content, .. }
            | DisplayType::Items { content, .. }
            | DisplayType::Div { content, .. }
            | DisplayType::Card { content, .. }
            | DisplayType::List { content, .. }
            | DisplayType::Condition { content, .. }
            | DisplayType::Link { content, .. }
            | DisplayType::Button { content, .. }
            | DisplayType::Choice { content, .. }
            | DisplayType::ActionBar { content, .. }
            | DisplayType::Dialog { content, .. }
            | DisplayType::Overlay { content, .. }
            | DisplayType::Form { content, .. }
            | DisplayType::Carousel { content, .. }
            | DisplayType::Backdrop { content, .. } => walk_list(content),
            DisplayType::Hero { aside, actions, .. } => walk_list(aside) + walk_list(actions),
            DisplayType::Section {
                aside,
                content,
                info,
                ..
            } => walk_list(aside) + walk_list(content) + walk_list(info),
            DisplayType::Notice { actions, .. } | DisplayType::Empty { actions, .. } => {
                walk_list(actions)
            }
            DisplayType::Row { lead, trail, .. } => walk_list(lead) + walk_list(trail),
            DisplayType::Split { media, content, .. } => walk_list(media) + walk_list(content),
            DisplayType::Media { badge, caption, .. } => walk_list(badge) + walk_list(caption),
            DisplayType::Table { row, section, .. } => walk_list(row) + walk_list(section),
            DisplayType::ScoreTicker { icon, .. } => walk_disp(icon),
            DisplayType::Tooltip { view_display, .. } => walk_list(view_display),
            DisplayType::TooltipButton {
                tooltip_content,
                content,
                ..
            } => walk_list(tooltip_content) + walk_list(content),
            DisplayType::Searchable { list_content, .. } => walk_list(list_content),
            DisplayType::Popover {
                trigger, content, ..
            } => {
                walk_list(trigger)
                    + content
                        .iter()
                        .map(|v| match &v.display {
                            VisualDisplay::Page { content, .. }
                            | VisualDisplay::Block { content, .. }
                            | VisualDisplay::Tile { content, .. }
                            | VisualDisplay::Sticky { content, .. }
                            | VisualDisplay::Notification { content, .. }
                            | VisualDisplay::Modal { content, .. } => walk_list(content),
                            VisualDisplay::Display(d) => walk_disp(d),
                            _ => 0,
                        })
                        .sum::<usize>()
            }
            _ => 0,
        }
    }
    res.visuals
        .iter()
        .map(|v| match &v.display {
            VisualDisplay::Page { content, .. }
            | VisualDisplay::Block { content, .. }
            | VisualDisplay::Tile { content, .. }
            | VisualDisplay::Sticky { content, .. }
            | VisualDisplay::Notification { content, .. }
            | VisualDisplay::Modal { content, .. } => walk_list(content),
            VisualDisplay::Display(d) => walk_disp(d),
            VisualDisplay::Chat { .. }
            | VisualDisplay::Redirect { .. }
            | VisualDisplay::Other => 0,
        })
        .sum()
}
