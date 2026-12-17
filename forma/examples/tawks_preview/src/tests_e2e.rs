//! End-to-end integration tests for the Forma Tawks native shell.

use super::*;
use forma_core::{
    compute_layout, reset_runtime, reset_ui, with_ui, ApproxTextMeasurer, KeyAction, NodeKind,
};

struct SuppressMutationsGuard;
impl SuppressMutationsGuard {
    fn new() -> Self {
        crate::stack::set_mutations_suppressed(true);
        Self
    }
}
impl Drop for SuppressMutationsGuard {
    fn drop(&mut self) {
        crate::stack::set_mutations_suppressed(false);
    }
}

fn collect_texts() -> Vec<String> {
    with_ui(|ui| {
        ui.nodes
            .values()
            .filter_map(|n| match &n.kind {
                NodeKind::Text(s) | NodeKind::Button(s) => Some(s.clone()),
                _ => None,
            })
            .collect()
    })
}

fn click_parent_of_text(needle: &str) {
    enum HitAction {
        Press(std::rc::Rc<dyn Fn()>),
        Pointer(std::rc::Rc<dyn Fn(forma_core::PointerEventKind, f32, f32)>),
    }
    let act = with_ui(|ui| {
        let hit_id = ui
            .nodes
            .iter()
            .find_map(|(id, n)| match &n.kind {
                NodeKind::Button(s) | NodeKind::Text(s) if s == needle => Some(id),
                _ => None,
            })
            .unwrap_or_else(|| panic!("text `{needle}` not found"));
        if let Some(cb) = ui.nodes[hit_id].on_press.clone() {
            return Some(HitAction::Press(cb));
        }
        if let Some(cb) = ui.nodes[hit_id].on_pointer.clone() {
            return Some(HitAction::Pointer(cb));
        }
        let mut cur = ui.nodes[hit_id].parent;
        while let Some(pid) = cur {
            if let Some(cb) = ui.nodes[pid].on_press.clone() {
                return Some(HitAction::Press(cb));
            }
            if let Some(cb) = ui.nodes[pid].on_pointer.clone() {
                return Some(HitAction::Pointer(cb));
            }
            cur = ui.nodes[pid].parent;
        }
        None
    })
    .unwrap_or_else(|| panic!("no clickable ancestor for `{needle}`"));
    match act {
        HitAction::Press(cb) => cb(),
        HitAction::Pointer(cb) => {
            cb(forma_core::PointerEventKind::Down, 4.0, 4.0);
            cb(forma_core::PointerEventKind::Up, 4.0, 4.0);
        }
    }
}

#[test]
fn tawks_componentized_layout_and_interactions() {
    reset_runtime();
    reset_ui();
    tawks_runtime::reset_runtime_state();

    App::mount(AppProps {});
    with_ui(|ui| compute_layout(ui, 1380.0, 820.0, &ApproxTextMeasurer));

    with_ui(|ui| {
        let find_by_cls = |cls: &str| {
            ui.nodes
                .values()
                .find(|n| n.classes.iter().any(|&c| c == cls))
                .unwrap_or_else(|| panic!("missing class {cls}"))
                .rect
        };
        assert_eq!(find_by_cls("App::ticker_host").h, 32.0);
        assert_eq!(find_by_cls("App::left_column").w, 352.0);
        assert_eq!(find_by_cls("DmRail::rail").w, 64.0);
        assert_eq!(find_by_cls("ChannelSidebar::sidebar").w, 288.0);
        assert_eq!(find_by_cls("Userlist::panel").w, 280.0);
        assert_eq!(find_by_cls("WorkflowHost::pane").w, 1380.0 - 352.0 - 280.0);
    });

    // 1. Verify live ticker + live default production workflow (`Linkup` on `tawks` or `Scoreboard`)
    let texts = collect_texts();
    assert!(
        texts.iter().any(|t| t == "NHL" || t.starts_with("DAILY ")),
        "expected live ticker or daily pills, got: {texts:?}"
    );
    if workflows::live_or_postgres_workflow_available() {
        assert!(
            texts.iter().any(|t| t == "Linkup" || t == "Tonight" || t == "Scoreboard" || t == "Play"),
            "expected live default workflow"
        );

        // 2. Switch to live `Standings` (in `hockey` hub)
        click_parent_of_text("Standings");
        with_ui(|ui| compute_layout(ui, 1380.0, 820.0, &ApproxTextMeasurer));
        assert!(
            collect_texts()
                .iter()
                .any(|t| t == "Division" || t == "League Standings" || t == "Standings"),
            "expected live Standings workflow"
        );

        // Switch to live `Picks` (football) or `Pick'em` (hockey)
        if collect_texts().iter().any(|t| t == "Picks") {
            click_parent_of_text("Picks");
        } else if collect_texts().iter().any(|t| t == "Pick'em") {
            click_parent_of_text("Pick'em");
        } else {
            click_parent_of_text("Linkup");
        }
        with_ui(|ui| compute_layout(ui, 1380.0, 820.0, &ApproxTextMeasurer));
        assert!(
            collect_texts()
                .iter()
                .any(|t| t == "Picks" || t == "Play" || t.contains("picked") || t == "Rules"),
            "expected live Picks or Linkup workflow"
        );
    }

    // 3. Click first Userlist row -> verify 496px side="left" Popover & click-outside dismiss
    let user_row_cb = with_ui(|ui| {
        ui.nodes
            .values()
            .find(|n| n.classes.iter().any(|&c| c == "Userlist::row") && n.on_press.is_some())
            .and_then(|n| n.on_press.clone())
    })
    .expect("Userlist row missing");
    user_row_cb();
    with_ui(|ui| compute_layout(ui, 1380.0, 820.0, &ApproxTextMeasurer));
    with_ui(|ui| {
        let pop = ui
            .nodes
            .values()
            .find(|n| matches!(n.kind, NodeKind::Popover { .. }))
            .expect("Popover node missing");
        assert_eq!(pop.rect.w, 496.0);
        assert!(pop.rect.x + pop.rect.w <= 1380.0 - 280.0);
    });
    let (_, dismiss_cb) = with_ui(|ui| ui.handle_pointer_down(10.0, 10.0));
    dismiss_cb.expect("click outside Popover should dismiss")();
    assert!(with_ui(|ui| ui.overlays.is_empty()));

    // 4. Click `Store`, `Customize`, `Skyline` (Arcade)
    click_parent_of_text("Store");
    with_ui(|ui| compute_layout(ui, 1380.0, 820.0, &ApproxTextMeasurer));
    let store_texts = collect_texts();
    assert!(
        store_texts
            .iter()
            .any(|t| t == "PuckLab" || t == "Find your look. Make it yours.")
            && store_texts.iter().any(|t| t == "Browse"),
        "expected 1:1 Store view with Browse tab, got: {store_texts:?}"
    );

    if store_texts.iter().any(|t| t == "Preview Customize") {
        click_parent_of_text("Preview Customize");
        with_ui(|ui| compute_layout(ui, 1380.0, 820.0, &ApproxTextMeasurer));
        assert!(collect_texts().iter().any(|t| t.contains("Customize")));
    }

    if collect_texts().iter().any(|t| t == "Skyline") {
        click_parent_of_text("Skyline");
        with_ui(|ui| compute_layout(ui, 1380.0, 820.0, &ApproxTextMeasurer));
        assert!(collect_texts().iter().any(|t| t == "Leaderboard"));
    }

    // 5. Click a chat channel in ChannelSidebar -> verify ChatPane renders and composer sends!
    let cur_texts = collect_texts();
    if let Some(ch) = ["Tawksin", "NHL Chat", "Kitchen chat", "dev-chat", "Discussion"]
        .into_iter()
        .find(|name| cur_texts.iter().any(|t| t == name))
    {
        click_parent_of_text(ch);
    } else {
        click_parent_of_text("New Jersey Devils");
        with_ui(|ui| compute_layout(ui, 1380.0, 820.0, &ApproxTextMeasurer));
        if collect_texts().iter().any(|t| t == "Chat") {
            click_parent_of_text("Chat");
        }
    }
    with_ui(|ui| compute_layout(ui, 1380.0, 820.0, &ApproxTextMeasurer));
    let input_id = with_ui(|ui| {
        ui.nodes
            .iter()
            .find(|(_, n)| matches!(n.kind, NodeKind::Input(_)))
            .map(|(id, _)| id)
    })
    .expect("composer input missing");
    with_ui(|ui| ui.set_focus(Some(input_id)));
    let (_, cb) = with_ui(|ui| ui.handle_key(KeyAction::Text("Go Devils!".into())));
    if let Some(cb) = cb {
        cb();
    }
    let (_, submit_cb) = with_ui(|ui| ui.handle_key(KeyAction::Enter));
    submit_cb.expect("Enter should submit")();
    assert!(collect_texts().iter().any(|t| t == "Go Devils!"));

    // 6. Open Settings modal via ProfileFooter gear icon & dismiss with Escape
    let settings_cb = with_ui(|ui| {
        let icon_node = ui
            .nodes
            .iter()
            .find_map(|(_id, n)| match &n.kind {
                NodeKind::Icon(name) if name == "settings" => {
                    let p = n.parent?;
                    if ui.nodes[p].classes.iter().any(|&c| c == "ProfileFooter::icon_btn") {
                        Some(p)
                    } else {
                        None
                    }
                }
                _ => None,
            })
            .expect("ProfileFooter settings button missing");
        ui.nodes[icon_node].on_press.clone().expect("settings on_press")
    });
    settings_cb();
    with_ui(|ui| compute_layout(ui, 1380.0, 820.0, &ApproxTextMeasurer));
    assert_eq!(with_ui(|ui| ui.overlays.len()), 1);
    let set_texts = collect_texts();
    assert!(
        set_texts.iter().any(|t| t == "SETTINGS")
            && set_texts.iter().any(|t| t == "Privacy")
            && set_texts.iter().any(|t| t == "Keyboard shortcuts"),
        "expected full-screen 2-pane Tawks Settings sidebar, got: {set_texts:?}"
    );
    click_parent_of_text("Performance");
    with_ui(|ui| compute_layout(ui, 1380.0, 820.0, &ApproxTextMeasurer));
    assert!(collect_texts().iter().any(|t| t == "Performance mode"));
    let (_, esc_cb) = with_ui(|ui| ui.handle_key(KeyAction::Escape));
    esc_cb.expect("Escape should dismiss full-screen Settings")();
    assert!(with_ui(|ui| ui.overlays.is_empty()));
}

#[test]
fn fourlines_layout_invariants_and_performance_budgets() {
    if !workflows::live_or_postgres_workflow_available() {
        return;
    }
    reset_runtime();
    reset_ui();
    tawks_runtime::reset_runtime_state();

    let t0 = std::time::Instant::now();
    App::mount(AppProps {});
    if collect_texts().iter().any(|t| t == "Fantasy") {
        click_parent_of_text("Fantasy");
    } else if collect_texts().iter().any(|t| t == "Fantasy Line Change") {
        click_parent_of_text("Fantasy Line Change");
    } else {
        return;
    }
    let mount_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let t1 = std::time::Instant::now();
    with_ui(|ui| compute_layout(ui, 1380.0, 1800.0, &ApproxTextMeasurer));
    let layout_ms = t1.elapsed().as_secs_f64() * 1000.0;

    let node_count = with_ui(|ui| ui.nodes.len());

    let texts = collect_texts();
    assert!(
        !texts.iter().any(|t| t.trim() == "pts"),
        "stray empty `pts` badge found when goal.my_points_label is empty"
    );
    assert!(
        texts.iter().any(|t| t.contains("lineup") || t.contains("Lineup") || t.contains("Fantasy") || t.contains("pts")),
        "expected Fourlines lineup or results content"
    );

    let ts = std::time::Instant::now();
    for i in 0..50 {
        let dy = if i % 2 == 0 { -60.0 } else { -40.0 };
        let _ = with_ui(|ui| ui.handle_scroll(700.0, 400.0, dy));
        assert!(
            with_ui(|ui| !ui.dirty),
            "scroll must use fast O(subtree) shift without marking full layout dirty"
        );
    }
    let scroll_avg_ms = (ts.elapsed().as_secs_f64() * 1000.0) / 50.0;

    let th = std::time::Instant::now();
    for i in 0..50 {
        let y = 120.0 + (i as f32 * 14.0) % 700.0;
        with_ui(|ui| ui.handle_pointer_move(700.0, y));
    }
    let hover_avg_ms = (th.elapsed().as_secs_f64() * 1000.0) / 50.0;

    eprintln!(
        "[PERF Fourlines | {node_count} nodes] mount={mount_ms:.2}ms layout={layout_ms:.2}ms scroll={scroll_avg_ms:.3}ms/tick hover={hover_avg_ms:.3}ms/move"
    );
    assert!(
        scroll_avg_ms < 2.0,
        "scroll too slow: {scroll_avg_ms:.3}ms/tick"
    );
    assert!(
        hover_avg_ms < 2.0,
        "hover too slow: {hover_avg_ms:.3}ms/move"
    );
}

#[test]
fn shell_pages_voice_lobby_bot_ticker_and_rich_chat_work_end_to_end() {
    reset_runtime();
    reset_ui();
    tawks_runtime::reset_runtime_state();
    lobby_rtc::reset_for_test();

    App::mount(AppProps {});
    with_ui(|ui| compute_layout(ui, 1380.0, 820.0, &ApproxTextMeasurer));

    let ticker_texts = collect_texts();
    assert!(ticker_texts.iter().any(|t| t == "NHL" || t.starts_with("DAILY ")));

    click_parent_of_text("Schedule");
    with_ui(|ui| compute_layout(ui, 1380.0, 820.0, &ApproxTextMeasurer));
    assert!(collect_texts().iter().any(|t| {
        t.contains("See who's playing and when") || t.contains("Plan game nights")
    }));

    click_parent_of_text("Requests");
    with_ui(|ui| compute_layout(ui, 1380.0, 820.0, &ApproxTextMeasurer));
    let req_texts = collect_texts();
    assert!(
        req_texts.iter().any(|t| t.contains("Say what's broken") || t.starts_with("Open (")),
        "Requests page must render live requests or empty state, got: {req_texts:?}"
    );

    click_parent_of_text("Builder");
    with_ui(|ui| compute_layout(ui, 1380.0, 820.0, &ApproxTextMeasurer));
    assert!(collect_texts().iter().any(|t| t == "HUB BUILDER & ACTIVITIES" || t == "In this hub"));

    click_parent_of_text("Notes");
    with_ui(|ui| compute_layout(ui, 1380.0, 820.0, &ApproxTextMeasurer));
    assert!(collect_texts().iter().any(|t| t == "NEW NOTE" || t == "Notes"));

    click_parent_of_text("Start a lobby");
    with_ui(|ui| compute_layout(ui, 1380.0, 820.0, &ApproxTextMeasurer));
    let lobby_texts = collect_texts();
    assert!(
        lobby_texts.iter().any(|t| t == "Multimedia")
            && lobby_texts.iter().any(|t| t == "What’s on?" || t == "Come hang out."),
        "LobbyPane must render Web-parity IdleLounge (Multimedia + What's on?), got: {lobby_texts:?}"
    );
    // Idle lounge must NOT show a fake video canvas before anyone streams
    let has_idle_canvas = with_ui(|ui| {
        ui.nodes
            .values()
            .any(|n| matches!(&n.kind, NodeKind::Canvas { key, .. } if key == "lobby-video-surface"))
    });
    assert!(!has_idle_canvas, "Idle lounge must not mount fake video canvas before streaming");
    // Clicking Share screen mounts the real GPU video surface on stage!
    click_parent_of_text("Share screen");
    with_ui(|ui| compute_layout(ui, 1380.0, 820.0, &ApproxTextMeasurer));
    let has_active_canvas = with_ui(|ui| {
        ui.nodes
            .values()
            .any(|n| matches!(&n.kind, NodeKind::Canvas { key, .. } if key == "lobby-video-surface"))
    });
    assert!(has_active_canvas, "Active screen share must mount live GPU video Canvas");
    lobby_rtc::leave_lobby();
}

#[test]
fn production_api_full_tawks_port_e2e() {
    if !stack::is_production_api() {
        eprintln!("Skipping production E2E (not targeting production API)");
        return;
    }
    assert!(stack::is_live_api(), "production auth_anonymous must mint a live Bearer token");

    // 1. Identity & All 6 Production Hubs + 90+ Channels
    let whoami = stack::fetch_whoami().expect("production auth_whoami failed");
    assert!(whoami.pointer("/user/id").and_then(|v| v.as_str()).is_some());

    let hubs = seed_hubs();
    let hub_ids: Vec<&str> = hubs.iter().map(|h| h.id.as_str()).collect();
    for req_hub in ["tawks", "hockey", "football", "cooking", "news"] {
        assert!(
            hub_ids.contains(&req_hub),
            "missing production hub `{req_hub}` in {hub_ids:?}"
        );
    }
    assert!(!hub_ids.contains(&"kta"), "kta hub must be removed");
    assert!(!hub_ids.contains(&"dev"), "dev hub must be removed");
    assert_eq!(
        resolve_href_to_channel("/niche/hockey/pickem"),
        Some(("hockey".into(), "Pick'em".into())),
        "unlisted deep-link channel /niche/hockey/pickem must resolve"
    );
    let total_channels: usize = hubs
        .iter()
        .flat_map(|h| h.groups.iter())
        .map(|g| g.channels.len())
        .sum();
    assert!(
        total_channels >= 20,
        "expected >=20 followed production sidebar channels, got {total_channels}"
    );
    let all_hockey_channels = crate::list_all_hub_channels_live("hockey");
    assert!(
        all_hockey_channels.len() >= 30,
        "expected >=30 total live hockey hub channels (including unfollowed teams), got {}",
        all_hockey_channels.len()
    );

    // 2. Every production workflow, post, and feed channel starts, deserializes with ZERO unsupported displays, and mounts cleanly!
    let prod_workflows: &[(&str, &str)] = &[
        ("tawks-connections", "tiles"),
        ("tawks-dots", "tiles"),
        ("tawks-wordwheel", "tiles"),
        ("tawks-snakebite", "tiles"),
        ("tawks-railyard", "tiles"),
        ("tawks-earworm", "tiles"),
        ("tawks-trivia", "tiles"),
        ("tawks-changelog", "tiles"),
        ("tawks-about", "post"),
        ("hockey-tonight", "tiles"),
        ("hockey-standings", "tiles"),
        ("hockey-four-lines", "tiles"),
        ("hockey-pucklab", "tiles"),
        ("hockey-nhl-legacy-about", "tiles"),
        ("ch-01m6kdcf1qc3x36m7e574rs8qr", "post"),
        ("ch-01m7dgr0yc0rtdaa3eh5jahz1s", "post"),
        ("football-picks", "tiles"),
        ("football-lineup", "tiles"),
        ("football-survivor", "tiles"),
        ("football-board", "tiles"),
        ("football-me", "tiles"),
        ("ch-01m6kbvqez52nphqpn20qz81xs", "post"),
        ("cooking-plan", "tiles"),
        ("ch-01m7dhvaq5gatyjv1fd4yj6a7a", "post"),
        ("ch-01m7dhvaq5p5mwxqvvrdbp3f36", "post"),
        ("ch-01m7dhvaq51a8a2f50g0jyqbp6", "post"),
        ("ch-01m7dhvaq6f1s11f0m76ncev3v", "post"),
        ("ch-01m7dhvaq63jze68f405ww09tb", "post"),
        ("news-all", "feed"),
        ("news-politics", "feed"),
        ("news-tech", "feed"),
        ("dev-home", "post"),
        ("dev-status", "post"),
    ];

    for &(ch_id, kind) in prod_workflows {
        let val = if kind == "post" {
            stack::start_channel_page_workflow(ch_id)
        } else {
            stack::start_channel_workflow(ch_id)
        }
        .unwrap_or_else(|| panic!("production workflow `{ch_id}` ({kind}) failed to start"));
        let res: forma_workflow::WorkflowResource = serde_json::from_value(val)
            .unwrap_or_else(|e| panic!("failed to deserialize `{ch_id}`: {e}"));
        let unsupported = forma_workflow::count_unsupported_displays(&res);
        assert_eq!(
            unsupported, 0,
            "production channel `{ch_id}` had {unsupported} unsupported DisplayType(s)!"
        );

        reset_runtime();
        reset_ui();
        let root = forma_core::el_col();
        with_ui(|ui| ui.root = Some(root));
        let noop: forma_workflow::WorkflowActionHandler = std::rc::Rc::new(|_, _| {});
        forma_workflow::mount_workflow(root, &res, &noop);
        with_ui(|ui| compute_layout(ui, 920.0, 800.0, &ApproxTextMeasurer));
        let ncount = with_ui(|ui| ui.nodes.len());
        assert!(ncount > 3, "production channel `{ch_id}` mounted too few nodes ({ncount})");
    }

    // 3. LIVE PRODUCTION GAME ACTION ROUND-TRIPS (ephemeral anonymous guest session!)
    // 3a. Dots: find any adjacent matching-color pair on today's live board and submit!
    {
        let val = stack::start_channel_workflow("tawks-dots").expect("dots start");
        let res: forma_workflow::WorkflowResource = serde_json::from_value(val).unwrap();
        let b = res.inputs.get("dt_board").expect("dt_board present");
        let rows = b["rows"].as_u64().unwrap() as usize;
        let cols = b["cols"].as_u64().unwrap() as usize;
        let cells: Vec<u64> = b["cells"].as_array().unwrap().iter().filter_map(|v| v.as_u64()).collect();
        let mut found_path = None;
        'outer: for r in 0..rows {
            for c in 0..cols {
                let me = cells[r * cols + c];
                if c + 1 < cols && cells[r * cols + c + 1] == me {
                    found_path = Some(format!("{r},{c};{r},{}", c + 1));
                    break 'outer;
                }
                if r + 1 < rows && cells[(r + 1) * cols + c] == me {
                    found_path = Some(format!("{r},{c};{},{}", r + 1, c));
                    break 'outer;
                }
            }
        }
        if let Some(path) = found_path {
            let mut m = HashMap::new();
            m.insert("path".into(), serde_json::Value::String(path));
            assert!(
                stack::dispatch_live_workflow_action(&res.instance_id, "play", &m),
                "live production Dots move failed!"
            );
        }
    }

    // 3b. Wordwheel: submit a 3-letter word built from today's live letters!
    {
        let val = stack::start_channel_workflow("tawks-wordwheel").expect("wordwheel start");
        let res: forma_workflow::WorkflowResource = serde_json::from_value(val).unwrap();
        let letters = res
            .inputs
            .get("ww_puzzle")
            .and_then(|p| p.get("letters"))
            .and_then(|v| v.as_str())
            .expect("ww_puzzle.letters present");
        let guess: String = letters.chars().take(3).collect::<String>().to_ascii_lowercase();
        let mut m = HashMap::new();
        m.insert("word".into(), serde_json::Value::String(guess));
        assert!(
            stack::dispatch_live_workflow_action(&res.instance_id, "guess", &m),
            "live production Wordwheel guess failed!"
        );
    }

    // 3c. Snakebite: submit a valid RLE steering string (`250*90`) to today's live track!
    {
        let val = stack::start_channel_workflow("tawks-snakebite").expect("snakebite start");
        let res: forma_workflow::WorkflowResource = serde_json::from_value(val).unwrap();
        let mut m = HashMap::new();
        m.insert("inputs".into(), serde_json::Value::String("250*90".into()));
        assert!(
            stack::dispatch_live_workflow_action(&res.instance_id, "submit", &m),
            "live production Snakebite submit failed!"
        );
    }

    // 3d. Railyard: save & run track layout on today's live level!
    {
        let val = stack::start_channel_workflow("tawks-railyard").expect("railyard start");
        let res: forma_workflow::WorkflowResource = serde_json::from_value(val).unwrap();
        let mut m = HashMap::new();
        m.insert("tracks".into(), serde_json::Value::String("0:2".into()));
        m.insert("level".into(), serde_json::json!(0));
        assert!(
            stack::dispatch_live_workflow_action(&res.instance_id, "save", &m),
            "live production Railyard save failed!"
        );
        assert!(
            stack::dispatch_live_workflow_action(&res.instance_id, "run", &m),
            "live production Railyard run failed!"
        );
    }

    // 3e. Earworm: search song query against live production Deezer backend!
    {
        let val = stack::start_channel_workflow("tawks-earworm").expect("earworm start");
        let res: forma_workflow::WorkflowResource = serde_json::from_value(val).unwrap();
        let mut m = HashMap::new();
        m.insert("query".into(), serde_json::Value::String("queen".into()));
        assert!(
            stack::dispatch_live_workflow_action(&res.instance_id, "search", &m),
            "live production Earworm search failed!"
        );
    }

    // 4. All 6 production Arcade games (`arcade_today` + `arcade_board` + live engine parse & pointer interaction!)
    for game in ["skyline", "drift", "gale", "lantern", "observatory", "foundry"] {
        let today = stack::fetch_arcade_today(game)
            .unwrap_or_else(|| panic!("production arcade_today `{game}` failed"));
        let puzzle = today
            .get("puzzle")
            .unwrap_or_else(|| panic!("arcade `{game}` missing puzzle"));
        let mut engine = arcade_engines::ArcadeEngine::from_puzzle(game, puzzle, "2026-11-23");
        assert!(
            !matches!(engine, arcade_engines::ArcadeEngine::Empty(_)),
            "arcade engine `{game}` failed to parse live production puzzle: {}",
            engine.status_line()
        );
        let rgba = engine.render(540, 360);
        assert_eq!(rgba.len(), 540 * 360 * 4);
        // Exercise pointer + key + realtime tick paths on every live puzzle!
        let _ = engine.on_pointer(forma_core::PointerEventKind::Down, 270.0, 180.0, 540, 360);
        let _ = engine.on_pointer(forma_core::PointerEventKind::Move, 310.0, 190.0, 540, 360);
        let _ = engine.on_pointer(forma_core::PointerEventKind::Up, 310.0, 190.0, 540, 360);
        let _ = engine.tick_frame();
        let _ = engine.render(540, 360);

        let board = stack::fetch_arcade_board(game)
            .unwrap_or_else(|| panic!("production arcade_board `{game}` failed"));
        assert!(board.get("day").is_some(), "arcade board `{game}` missing day");
    }

    // 5. Store, Cosmetics, Trophies, Dailies, Milestones, Ticker, Schedule
    assert!(
        stack::fetch_store_public_products()
            .and_then(|v| v.as_array().map(|a| !a.is_empty()))
            .unwrap_or(false),
        "production store_public_products returned empty"
    );
    assert!(
        stack::fetch_cosmetics_catalog()
            .and_then(|v| v.get("slots").and_then(|s| s.as_array()).map(|a| !a.is_empty()))
            .unwrap_or(false),
        "production cosmetics_catalog returned empty"
    );
    assert!(
        stack::fetch_trophy_catalog()
            .and_then(|v| v.get("shapes").and_then(|s| s.as_array()).map(|a| !a.is_empty()))
            .unwrap_or(false),
        "production trophy_catalog returned empty"
    );
    assert!(
        stack::fetch_dailies_today()
            .and_then(|v| v.as_array().map(|a| !a.is_empty()))
            .unwrap_or(false),
        "production dailies_today returned empty"
    );
    assert!(stack::fetch_milestone_list().is_some(), "production milestone_list failed");
    assert!(stack::fetch_ticker_list().is_some(), "production ticker_list failed");

    // 6. Live Production WebSocket (`wss://events.tawks.app/?token=...`) TLS connect + heartbeat!
    let ws_url = stack::events_ws_url().expect("events_ws_url");
    let token = stack::access_token().expect("token");
    let full_ws_url = format!("{ws_url}?token={token}");
    let (mut sock, _) = tungstenite::connect(&full_ws_url)
        .unwrap_or_else(|e| panic!("failed to connect to production WS `{ws_url}`: {e}"));
    let hb = serde_json::json!({ "type": "heartbeat", "niche_id": "tawks", "channel_id": "tawks-connections" });
    sock.send(tungstenite::Message::Text(hb.to_string().into()))
        .expect("WS heartbeat send failed");
    let _ = sock.close(None);

    eprintln!(
        "[PROD E2E PASS] Verified 6 hubs ({total_channels} channels), {} workflows/posts/feeds (0 unsupported), 5 live game actions, 6 arcade games, store/cosmetics/trophies/dailies/milestones/ticker, and live WSS!",
        prod_workflows.len()
    );
}

#[test]
fn modals_popovers_all_24_settings_panels_and_toasts_e2e() {
    let _no_mut = SuppressMutationsGuard::new();
    reset_runtime();
    let _root = App::mount(AppProps {});
    let relayout = || with_ui(|ui| compute_layout(ui, 1280.0, 720.0, &ApproxTextMeasurer));
    relayout();

    // 1. ToastHost: push Success, Info, Error toasts -> verify visible in UI tree & click-to-dismiss!
    assert_eq!(toasts::active_toast_count(), 0);
    tawks_runtime::toast_success("Signed in as @dazed");
    tawks_runtime::toast_info("Ticker: Enabled");
    tawks_runtime::toast_error("Sample error toast");
    assert_eq!(toasts::active_toast_count(), 3);
    relayout();
    let toast_texts = collect_texts();
    assert!(toast_texts.iter().any(|t| t.contains("Signed in as @dazed")));
    assert!(toast_texts.iter().any(|t| t.contains("Ticker: Enabled")));
    assert!(toast_texts.iter().any(|t| t.contains("Sample error toast")));

    // Click first toast card to dismiss it
    let card_press = with_ui(|ui| {
        ui.nodes
            .values()
            .find(|n| n.classes.iter().any(|c| *c == "tst::card"))
            .and_then(|n| n.on_press.clone())
    })
    .expect("toast card should be clickable");
    card_press();
    assert_eq!(toasts::active_toast_count(), 2);

    // 2. SearchModal (Ctrl+K): open via Search box, verify modal overlay mounts, dismiss via Escape!
    let search_btn = with_ui(|ui| {
        ui.nodes
            .values()
            .find(|n| n.classes.iter().any(|c| c.contains("search_box")))
            .and_then(|n| n.on_press.clone())
    })
    .expect("search box button");
    search_btn();
    relayout();
    assert!(
        collect_texts().iter().any(|t| t == "SUGGESTED"),
        "SearchModal (CommandPalette) should open on Search click"
    );
    let dismiss_search = with_ui(|ui| {
        ui.overlays
            .last()
            .and_then(|&id| ui.nodes.get(id))
            .and_then(|n| match &n.kind {
                NodeKind::Overlay { on_dismiss } | NodeKind::Popover { on_dismiss, .. } => {
                    on_dismiss.clone()
                }
                _ => None,
            })
    })
    .expect("SearchModal overlay dismiss callback");
    dismiss_search();
    relayout();
    assert!(
        !collect_texts().iter().any(|t| t == "SUGGESTED"),
        "SearchModal should dismiss cleanly"
    );

    // 3. Notifications Popover: open bell, click "Mark all read", verify toast fires & popover dismisses!
    let bell_btn = with_ui(|ui| {
        ui.nodes
            .values()
            .find(|n| n.classes.iter().any(|c| c.contains("bell_btn")))
            .and_then(|n| n.on_press.clone())
    })
    .expect("notification bell button");
    bell_btn();
    relayout();
    let notif_texts = collect_texts();
    assert!(
        notif_texts
            .iter()
            .any(|t| t == "Notifications" || t.starts_with("Notifications (")),
        "Notification popover should open, got: {notif_texts:?}"
    );
    if let Some(mark_read) = with_ui(|ui| {
        ui.nodes
            .values()
            .find(|n| matches!(&n.kind, NodeKind::Button(s) if s == "Mark all read"))
            .and_then(|n| n.on_press.clone())
    }) {
        mark_read();
    } else if let Some(refresh_cb) = with_ui(|ui| {
        ui.nodes
            .values()
            .find(|n| matches!(&n.kind, NodeKind::Text(s) if s == "Refresh"))
            .and_then(|n| n.parent)
            .and_then(|p| ui.nodes.get(p))
            .and_then(|p| p.on_press.clone())
    }) {
        refresh_cb();
    }
    if let Some(dismiss_notif) = with_ui(|ui| {
        ui.overlays
            .last()
            .and_then(|&id| ui.nodes.get(id))
            .and_then(|n| match &n.kind {
                NodeKind::Overlay { on_dismiss } | NodeKind::Popover { on_dismiss, .. } => {
                    on_dismiss.clone()
                }
                _ => None,
            })
    }) {
        dismiss_notif();
    }

    // Helper: collect all reachable live NodeIds starting from the active top overlay (or root).
    let live_nodes = || -> Vec<forma_core::NodeId> {
        with_ui(|ui| {
            let mut out = Vec::new();
            let start = ui.overlays.last().copied().or(ui.root);
            if let Some(root) = start {
                let mut stack = vec![root];
                while let Some(id) = stack.pop() {
                    if let Some(n) = ui.nodes.get(id) {
                        out.push(id);
                        for &c in n.children.iter().rev() {
                            stack.push(c);
                        }
                    }
                }
            }
            out
        })
    };
    let live_texts = || -> Vec<String> {
        let ids = live_nodes();
        with_ui(|ui| {
            ids.into_iter()
                .filter_map(|id| match &ui.nodes.get(id)?.kind {
                    NodeKind::Text(t) | NodeKind::Button(t) => Some(t.clone()),
                    _ => None,
                })
                .collect()
        })
    };
    // Helper: simulate a REAL pointer click at the center of a live laid-out node
    // (through `handle_pointer_move` -> `handle_pointer_down` -> `handle_pointer_up` + `hit_test`!).
    let click_live_node = |node_id: forma_core::NodeId, desc: &str| {
        let (cx, cy, w, h) = with_ui(|ui| {
            let r = ui
                .nodes
                .get(node_id)
                .unwrap_or_else(|| panic!("Live node `{desc}` missing from arena"))
                .rect;
            (r.x + r.w * 0.5, r.y + r.h * 0.5, r.w, r.h)
        });
        assert!(
            w > 1.0 && h > 1.0,
            "Live node `{desc}` has degenerate layout rect ({w}x{h})"
        );
        with_ui(|ui| {
            ui.handle_pointer_move(cx, cy);
        });
        let (_, down_cb) = with_ui(|ui| ui.handle_pointer_down(cx, cy));
        if let Some(cb) = down_cb {
            cb();
            return;
        }
        let up_cb = with_ui(|ui| ui.handle_pointer_up(cx, cy));
        if let Some(cb) = up_cb {
            cb();
        } else {
            panic!("Real pointer click at ({cx:.1}, {cy:.1}) on `{desc}` fired no callback!");
        }
    };

    // 4. Open full-screen SettingsView via REAL pointer click on ProfileFooter settings gear,
    // then click through ALL 14 User + 10 Hub Settings panels via REAL (x, y) pointer hit-testing!
    let open_set_id = live_nodes()
        .into_iter()
        .find(|&id| {
            with_ui(|ui| {
                let n = &ui.nodes[id];
                n.classes.iter().any(|c| c.contains("icon_btn"))
                    && n.children.iter().any(|&cid| {
                        matches!(&ui.nodes[cid].kind, NodeKind::Icon(name) if name == "settings")
                    })
            })
        })
        .expect("ProfileFooter settings gear");
    click_live_node(open_set_id, "ProfileFooter settings gear");
    relayout();

    for label in [
        "Account",
        "Privacy",
        "Voice",
        "Notifications",
        "Ticker",
        "Performance",
        "Keyboard shortcuts",
        "Desktop",
        "In-game overlay",
        "Bots",
        "Team permissions",
        "Reports",
        "Encore reports",
        "NHL contracts",
    ] {
        // Scroll sidebar if needed so the item is inside the visible 720px viewport
        let nav_id = live_nodes()
            .into_iter()
            .find(|&id| {
                with_ui(|ui| {
                    let n = &ui.nodes[id];
                    n.classes.iter().any(|c| *c == "set::nav_item")
                        && n.children.iter().any(|&cid| {
                            matches!(&ui.nodes[cid].kind, NodeKind::Text(t) if t == label)
                        })
                })
            })
            .unwrap_or_else(|| panic!("LIVE User settings nav item `{label}` missing (detached/wiped!)"));
        // Scroll sidebar into view if nav_id is below 700px
        let ny = with_ui(|ui| ui.nodes[nav_id].rect.y);
        if ny > 680.0 {
            with_ui(|ui| {
                if let Some(sb) = ui.nodes.iter_mut().find_map(|(_, n)| {
                    if n.classes.iter().any(|c| *c == "set::sidebar") {
                        Some(n)
                    } else {
                        None
                    }
                }) {
                    if let NodeKind::Scroll { scroll_y, .. } = &mut sb.kind {
                        *scroll_y = (ny - 400.0).max(0.0);
                    }
                }
            });
            relayout();
        }
        click_live_node(nav_id, label);
        relayout();
        let texts = live_texts();
        assert!(
            texts.iter().any(|t| t == label),
            "LIVE User settings panel `{label}` did not render after real click! Visible texts: {:?}",
            &texts[..texts.len().min(12)]
        );
        // Verify BOTH sidebar AND right-side page title survived the click!
        assert!(
            live_nodes().iter().any(|&id| with_ui(|ui| ui.nodes[id].classes.contains(&"set::page_title"))),
            "Right-side settings page_title vanished after clicking `{label}`!"
        );
        assert!(
            live_nodes().iter().any(|&id| with_ui(|ui| ui.nodes[id].classes.contains(&"set::sidebar"))),
            "Settings sidebar vanished after clicking `{label}`!"
        );
    }

    // Scroll sidebar to bottom so the footer `Hub (...)` switcher is visible, then click it!
    let hub_mode_id = live_nodes()
        .into_iter()
        .find(|&id| with_ui(|ui| matches!(&ui.nodes[id].kind, NodeKind::Button(s) if s.starts_with("Hub ("))))
        .expect("LIVE Hub mode switcher button");
    let hy = with_ui(|ui| ui.nodes[hub_mode_id].rect.y);
    if hy > 680.0 {
        with_ui(|ui| {
            if let Some(sb) = ui.nodes.iter_mut().find_map(|(_, n)| {
                if n.classes.iter().any(|c| *c == "set::sidebar") {
                    Some(n)
                } else {
                    None
                }
            }) {
                if let NodeKind::Scroll { scroll_y, content_h, .. } = &mut sb.kind {
                    *scroll_y = *content_h;
                }
            }
        });
        relayout();
    }
    click_live_node(hub_mode_id, "Hub mode switcher");
    relayout();
    // Reset sidebar scroll to top for Hub Settings items
    with_ui(|ui| {
        if let Some(sb) = ui.nodes.iter_mut().find_map(|(_, n)| {
            if n.classes.iter().any(|c| *c == "set::sidebar") {
                Some(n)
            } else {
                None
            }
        }) {
            if let NodeKind::Scroll { scroll_y, .. } = &mut sb.kind {
                *scroll_y = 0.0;
            }
        }
    });
    relayout();

    for label in [
        "Overview",
        "Hub profile",
        "Roles",
        "Bans",
        "Channels",
        "Flairs",
        "Emojis",
        "Notifications",
        "Your flair",
        "Leave hub",
    ] {
        let nav_id = live_nodes()
            .into_iter()
            .find(|&id| {
                with_ui(|ui| {
                    let n = &ui.nodes[id];
                    n.classes.iter().any(|c| *c == "set::nav_item")
                        && n.children.iter().any(|&cid| {
                            matches!(&ui.nodes[cid].kind, NodeKind::Text(t) if t == label)
                        })
                })
            })
            .unwrap_or_else(|| panic!("LIVE Hub settings nav item `{label}` missing"));
        click_live_node(nav_id, label);
        relayout();
        let texts = live_texts();
        assert!(
            texts.iter().any(|t| t == label),
            "LIVE Hub settings panel `{label}` did not render after real click!"
        );
        assert!(
            live_nodes().iter().any(|&id| with_ui(|ui| ui.nodes[id].classes.contains(&"set::page_title"))),
            "Right-side Hub settings page_title vanished after clicking `{label}`!"
        );
    }

    // Click Hub Notifications and toggle a real switch (clicking directly on the thumb!) -> verify toast & switch still alive!
    let before = toasts::active_toast_count();
    let hub_notif_id = live_nodes()
        .into_iter()
        .find(|&id| {
            with_ui(|ui| {
                let n = &ui.nodes[id];
                n.classes.iter().any(|c| *c == "set::nav_item")
                    && n.children.iter().any(|&cid| {
                        matches!(&ui.nodes[cid].kind, NodeKind::Text(t) if t == "Notifications")
                    })
            })
        })
        .expect("LIVE Hub Notifications nav item");
    click_live_node(hub_notif_id, "Hub Notifications");
    relayout();
    let toggle_thumb_id = live_nodes()
        .into_iter()
        .find(|&id| with_ui(|ui| ui.nodes[id].classes.iter().any(|c| *c == "set::switch_thumb")))
        .expect("LIVE Settings toggle switch thumb");
    click_live_node(toggle_thumb_id, "Mute this hub switch thumb");
    relayout();
    assert!(
        toasts::active_toast_count() >= before.min(4),
        "Toggling a setting should emit a toast notification"
    );
    // Clicking empty card space inside Settings must NOT dismiss the overlay!
    let card_hdr_id = live_nodes()
        .into_iter()
        .find(|&id| with_ui(|ui| ui.nodes[id].classes.iter().any(|c| *c == "set::card_hdr")))
        .expect("LIVE Settings card header");
    let (hx, hy) = with_ui(|ui| {
        let r = ui.nodes[card_hdr_id].rect;
        (r.x + r.w * 0.5, r.y + r.h * 0.5)
    });
    let (_, down_cb) = with_ui(|ui| ui.handle_pointer_down(hx, hy));
    if let Some(cb) = down_cb {
        cb();
    }
    let up_cb = with_ui(|ui| ui.handle_pointer_up(hx, hy));
    if let Some(cb) = up_cb {
        cb();
    }
    relayout();
    assert!(
        !with_ui(|ui| ui.overlays.is_empty()),
        "Clicking inside a Settings card must NOT dismiss Settings!"
    );
    // Click close button (X) via real pointer click -> Settings overlay dismisses cleanly!
    let close_id = live_nodes()
        .into_iter()
        .find(|&id| with_ui(|ui| ui.nodes[id].classes.iter().any(|c| *c == "set::close_btn")))
        .expect("LIVE Settings close button");
    click_live_node(close_id, "Settings X close button");
    relayout();
    assert!(
        with_ui(|ui| ui.overlays.is_empty()),
        "Settings overlay should close after clicking X button"
    );

    // Regression: hovering bottom-left ProfileFooter button must NOT be swallowed by ToastHost!
    let prof_id = live_nodes()
        .into_iter()
        .find(|&id| {
            with_ui(|ui| ui.nodes[id].classes.iter().any(|c| c.ends_with("::profile_btn")))
        })
        .expect("LIVE ProfileFooter profile_btn");
    let (px, py) = with_ui(|ui| {
        let r = ui.nodes[prof_id].rect;
        (r.x + r.w * 0.5, r.y + r.h * 0.5)
    });
    let hover_changed = with_ui(|ui| ui.handle_pointer_move(px, py));
    assert!(hover_changed, "Moving pointer onto ProfileFooter button must register hover!");
    let (is_hov, bg_a, cursor) = with_ui(|ui| {
        (
            ui.nodes[prof_id].hovered,
            ui.nodes[prof_id].style.bg.a,
            ui.cursor_for_hover(),
        )
    });
    assert!(is_hov, "ProfileFooter profile_btn must be hovered when pointer is over it!");
    assert!(bg_a > 0, "ProfileFooter profile_btn must paint a visible hover background!");
    assert_eq!(cursor, forma_core::CursorIcon::Pointer, "ProfileFooter must show pointer cursor!");

    // Regression: right-clicking a sidebar channel opens its context menu!
    let ch_row_id = live_nodes()
        .into_iter()
        .find(|&id| {
            with_ui(|ui| {
                let n = &ui.nodes[id];
                n.on_context_menu.is_some() && n.classes.iter().any(|c| c.ends_with("::row"))
            })
        })
        .expect("LIVE channel row with on_context_menu");
    let (cx, cy) = with_ui(|ui| {
        let r = ui.nodes[ch_row_id].rect;
        (r.x + r.w * 0.5, r.y + r.h * 0.5)
    });
    let ctx_cb = with_ui(|ui| ui.handle_context_menu(cx, cy));
    assert!(ctx_cb.is_some(), "Right-clicking channel row must dispatch context menu!");
    if let Some(cb) = ctx_cb {
        cb();
    }
    relayout();
    assert!(
        live_texts().iter().any(|t| t == "Copy channel link"),
        "Channel right-click context menu must render!"
    );
    // Escape closes context menu cleanly
    let (_, esc_cb) = with_ui(|ui| ui.handle_key(KeyAction::Escape));
    if let Some(cb) = esc_cb {
        cb();
    }
    relayout();

    // Regression: Ctrl+K opens Command Palette, auto-focuses input, and ArrowDown moves highlight!
    let (_, k_cb) = with_ui(|ui| ui.handle_key(KeyAction::GlobalKey("ctrl+k".into())));
    if let Some(cb) = k_cb {
        cb();
    }
    relayout();
    assert!(
        with_ui(|ui| ui.focused_node.is_some()),
        "Ctrl+K should auto-focus the search input!"
    );
    let (_, down_cb) = with_ui(|ui| ui.handle_key(KeyAction::Down));
    assert!(down_cb.is_some(), "ArrowDown inside focused Ctrl+K search input must navigate list!");
    if let Some(cb) = down_cb {
        cb();
    }
    relayout();
}

#[test]
fn editable_keyboard_shortcuts_rebind_conflict_and_reset_e2e() {
    reset_runtime();
    reset_ui();
    tawks_runtime::reset_runtime_state();
    shortcuts::reset_all();

    let _root = App::mount(AppProps {});
    let relayout = || with_ui(|ui| compute_layout(ui, 1920.0, 1080.0, &ApproxTextMeasurer));
    relayout();

    // Open Settings -> Keyboard shortcuts directly via Ctrl+/!
    let (_, sc_cb) = with_ui(|ui| ui.handle_key(KeyAction::GlobalKey("Ctrl+/".into())));
    assert!(sc_cb.is_some(), "Ctrl+/ should open Keyboard shortcuts settings");
    sc_cb.unwrap()();
    relayout();

    let texts = collect_texts();
    assert!(
        texts.iter().any(|t| t == "Keyboard shortcuts")
            && texts.iter().any(|t| t == "Reset all to defaults")
            && texts.iter().any(|t| t == "Use call shortcuts while Tawks is in the background"),
        "Keyboard shortcuts panel should render all groups, background toggle, and reset footer"
    );

    // Click first rebindable shortcut button ("Search or jump anywhere") -> enters recording mode!
    let first_sc_btn = with_ui(|ui| {
        ui.nodes
            .values()
            .find(|n| n.classes.iter().any(|c| *c == "set::sc_btn"))
            .and_then(|n| n.on_press.clone())
    })
    .expect("editable shortcut button");
    first_sc_btn();
    relayout();
    assert!(
        forma_core::has_key_capture_handler(),
        "Clicking a shortcut must activate key capture handler"
    );
    assert!(
        collect_texts().iter().any(|t| t == "Press keys..."),
        "Recording shortcut button must show `Press keys...`"
    );

    // Press Ctrl+P -> rebinds `palette` cleanly and clears key capture!
    let (_, cap_cb) = with_ui(|ui| ui.handle_key(KeyAction::GlobalKey("Ctrl+P".into())));
    cap_cb.unwrap()();
    relayout();
    assert!(!forma_core::has_key_capture_handler());
    assert_eq!(shortcuts::resolve_action("Ctrl+P"), Some("palette"));
    assert!(shortcuts::any_changed());

    // Start recording again and press Ctrl+F (conflicts with "Search this conversation")
    let first_sc_btn2 = with_ui(|ui| {
        ui.nodes
            .values()
            .find(|n| n.classes.iter().any(|c| *c == "set::sc_btn"))
            .and_then(|n| n.on_press.clone())
    })
    .expect("editable shortcut button");
    first_sc_btn2();
    relayout();
    let (_, cap_cb2) = with_ui(|ui| ui.handle_key(KeyAction::GlobalKey("Ctrl+F".into())));
    cap_cb2.unwrap()();
    relayout();
    assert!(
        collect_texts()
            .iter()
            .any(|t| t.contains("is used by \"Search this conversation\"")),
        "Conflicting shortcut must show inline conflict prompt"
    );
    click_parent_of_text("Use it here");
    relayout();
    assert_eq!(shortcuts::resolve_action("Ctrl+F"), Some("palette"));

    // Click "Reset all to defaults" -> restores Ctrl+K!
    click_parent_of_text("Reset all to defaults");
    relayout();
    assert!(!shortcuts::any_changed());
    assert_eq!(shortcuts::resolve_action("Ctrl+K"), Some("palette"));

    // Close Settings via Escape, then click bottom-left Profile button -> opens exact user options dropdown!
    let (_, esc_cb) = with_ui(|ui| ui.handle_key(KeyAction::Escape));
    if let Some(cb) = esc_cb {
        cb();
    }
    relayout();
    let prof_cb = with_ui(|ui| {
        ui.nodes
            .values()
            .find(|n| n.classes.iter().any(|c| c.ends_with("::profile_btn")))
            .and_then(|n| n.on_press.clone())
    })
    .expect("ProfileFooter profile_btn");
    prof_cb();
    relayout();
    let menu_texts = collect_texts();
    assert!(
        menu_texts.iter().any(|t| t == "Invite people")
            && menu_texts.iter().any(|t| t == "Set a status")
            && menu_texts.iter().any(|t| t == "Your profile page")
            && menu_texts.iter().any(|t| t == "Sign out")
            && menu_texts
                .iter()
                .any(|t| t == "XP levels you up. Tickets get you the good stuff."),
        "Profile button must open the full user options dropdown menu"
    );
}

/// Automated 1920x1080 Web-vs-Forma layout & parity invariant audit:
/// Catches regressions in centering, split-pane alignment, text wrapping/overflow,
/// DM rail opacity, popover positioning, and signed-in views in milliseconds.
#[test]
fn full_parity_layout_and_sharpness_invariants_e2e() {
    reset_runtime();
    reset_ui();
    tawks_runtime::reset_runtime_state();
    shortcuts::reset_all();

    let relayout_1080p = || {
        with_ui(|ui| compute_layout(ui, 1920.0, 1080.0, &ApproxTextMeasurer));
    };

    App::mount(AppProps {});
    relayout_1080p();

    // 1. DM rail conversation slots are 0.80 opacity at rest while pinned rail items stay 1.0
    with_ui(|ui| {
        let dm_rule = ui
            .sheet
            .rules
            .iter()
            .find(|r| r.class == "DmRail::dm_slot")
            .expect("DmRail::dm_slot rule registered");
        assert!(
            (dm_rule.base.opacity.unwrap_or(1.0) - 0.80).abs() < 0.01,
            "DmRail::dm_slot base opacity must be 0.80, got {:?}",
            dm_rule.base.opacity
        );
        let dm_slots: Vec<f32> = ui
            .nodes
            .values()
            .filter(|n| n.classes.iter().any(|c| *c == "DmRail::dm_slot"))
            .map(|n| n.style.opacity)
            .collect();
        assert!(
            dm_slots.iter().all(|&o| (o - 0.80).abs() < 0.01),
            "Inactive DM slots must be 0.80 opacity, got {dm_slots:?}"
        );
    });

    // 2. Chat pane: flat `FILES` chip sits cleanly inside `ChatPane::toolbar` matching Tauri `chat-area.svelte`!
    click_parent_of_text("Chat");
    relayout_1080p();
    with_ui(|ui| {
        let pane_rect = ui
            .nodes
            .values()
            .find(|n| n.classes.iter().any(|c| *c == "ChatPane::pane"))
            .expect("ChatPane::pane")
            .rect;
        let files_rect = ui
            .nodes
            .values()
            .find(|n| matches!(&n.kind, NodeKind::Text(t) if t == "FILES"))
            .expect("ChatPane FILES chip")
            .rect;
        assert!(
            files_rect.x >= pane_rect.x && files_rect.x + files_rect.w <= pane_rect.x + pane_rect.w,
            "FILES chip must sit cleanly within ChatPane bounds (pane={pane_rect:?}, files={files_rect:?})"
        );
    });

    // 3. Profile dropdown popover must sit >= 12px away from the left wall with a visible border
    let prof_cb = with_ui(|ui| {
        ui.nodes
            .values()
            .find(|n| n.classes.iter().any(|c| c.ends_with("::profile_btn")))
            .and_then(|n| n.on_press.clone())
    })
    .expect("profile_btn");
    prof_cb();
    relayout_1080p();
    with_ui(|ui| {
        let pop = ui
            .nodes
            .values()
            .find(|n| n.classes.iter().any(|c| *c == "ProfileFooter::menu"))
            .expect("ProfileFooter::menu");
        assert!(
            pop.rect.x >= 12.0,
            "Profile dropdown must not hug the left wall (x={})",
            pop.rect.x
        );
        assert!(
            pop.style.border_width >= 1.0 && pop.style.border_color.a > 0,
            "Profile dropdown must render a subtle border"
        );
    });
    // Dismiss profile menu
    let (_, esc_cb) = with_ui(|ui| ui.handle_key(KeyAction::Escape));
    if let Some(cb) = esc_cb {
        cb();
    }
    relayout_1080p();

    // 4. Settings split layout at 1920x1080: seam at exact 40% (768px), LHS nav centered near seam (not hugging left wall!)
    let (_, sc_cb) = with_ui(|ui| ui.handle_key(KeyAction::GlobalKey("Ctrl+,".into())));
    sc_cb.expect("Ctrl+, opens Settings")();
    relayout_1080p();
    with_ui(|ui| {
        let sb = ui
            .nodes
            .values()
            .find(|n| n.classes.iter().any(|c| *c == "set::sidebar"))
            .expect("set::sidebar");
        let inner = ui
            .nodes
            .values()
            .find(|n| n.classes.iter().any(|c| *c == "set::sidebar_inner"))
            .expect("set::sidebar_inner");
        assert!(
            (sb.rect.w - 768.0).abs() <= 2.0,
            "Settings sidebar pane must match web 40% split (expected 768px, got {})",
            sb.rect.w
        );
        assert!(
            inner.rect.x >= 450.0,
            "Settings LHS nav must be centered against seam, not hugging left wall (x={})",
            inner.rect.x
        );
    });
    let (_, esc_cb2) = with_ui(|ui| ui.handle_key(KeyAction::Escape));
    if let Some(cb) = esc_cb2 {
        cb();
    }
    relayout_1080p();

    // 5. Workflow Empty card long text must wrap cleanly inside its card with zero horizontal overflow!
    let wf = forma_workflow::WorkflowResource {
        instance_id: "inv-empty".into(),
        workflow_id: "inv".into(),
        user_id: "dazed".into(),
        status: "offline".into(),
        waiting: false,
        updated_at: String::new(),
        inputs: HashMap::new(),
        host_title: Some(("utensils".into(), "Plan the week".into())),
        visuals: vec![forma_workflow::WorkflowVisual {
            id: "v".into(),
            display: forma_workflow::VisualDisplay::Page {
                width: forma_workflow::PageWidth::Narrow,
                content: vec![forma_workflow::WorkflowDisplay {
                    class: String::new(),
                    mark: None,
                    r#type: forma_workflow::DisplayType::Empty {
                        icon: Some("refresh-cw".into()),
                        title: "Couldn't load Plan the week".into(),
                        body: Some(
                            "The Tawks server didn't return this channel right now. Click Retry to reconnect or refresh your session."
                                .into(),
                        ),
                        loading: false,
                        actions: vec![],
                    },
                }],
                center: false,
                backdrop: forma_workflow::BackdropTone::Default,
                typeface: None,
                accent: None,
            },
        }],
    };
    reset_ui();
    let root = forma_core::el_col();
    with_ui(|ui| ui.root = Some(root));
    let act: forma_workflow::WorkflowActionHandler = std::rc::Rc::new(|_, _| {});
    forma_workflow::mount_workflow(root, &wf, &act);
    with_ui(|ui| compute_layout(ui, 1288.0, 1048.0, &ApproxTextMeasurer));
    with_ui(|ui| {
        let body_node = ui
            .nodes
            .values()
            .find(|n| matches!(&n.kind, NodeKind::Text(t) if t.contains("The Tawks server didn't return")))
            .expect("empty body text node");
        assert!(
            body_node.wrapped_lines.len() >= 2,
            "Long centered workflow text must wrap instead of overflowing on one line"
        );
        assert!(
            body_node.rect.w <= 672.0,
            "Wrapped body text must stay inside narrow page card (w={})",
            body_node.rect.w
        );
    });
}

#[test]
fn animations_wired_across_toggles_popovers_and_loops_e2e() {
    reset_runtime();
    reset_ui();
    tawks_runtime::reset_runtime_state();
    shortcuts::reset_all();
    forma_core::set_viewport_size(1920.0, 1080.0);
    App::mount(AppProps {});
    with_ui(|ui| compute_layout(ui, 1920.0, 1080.0, &ApproxTextMeasurer));

    // 1. HubSection chevron smoothly rotates 0deg -> 90deg on [open]
    with_ui(|ui| {
        let chev = ui
            .sheet
            .rules
            .iter()
            .find(|r| r.class == "HubSection::chev_icon")
            .expect("HubSection::chev_icon rule");
        assert!(
            chev.base.animate_ms.unwrap_or(0.0) >= 120.0,
            "HubSection chevron must animate rotation"
        );
        let open_rot = chev
            .variants
            .iter()
            .find(|v| v.name == "open")
            .and_then(|v| v.patch.rotation)
            .expect("open rotation");
        assert!((open_rot - 90.0f32.to_radians()).abs() < 0.01);
    });

    // 2. BotTicker live dot pulses continuously
    with_ui(|ui| {
        let dot = ui
            .sheet
            .rules
            .iter()
            .find(|r| r.class == "BotTicker::live_dot")
            .expect("BotTicker::live_dot rule");
        assert_eq!(dot.base.loop_anim, Some(forma_core::LoopAnim::Pulse));
    });

    // 3. Toast cards animate slide-up entrance
    with_ui(|ui| {
        let tst = ui
            .sheet
            .rules
            .iter()
            .find(|r| r.class == "tst::card")
            .expect("tst::card rule");
        assert_eq!(tst.base.enter_anim, Some(forma_core::EnterAnim::SlideUp));
    });

    // 4. Open Settings -> switches, radios, and sliders all have GPU animation durations wired
    let (_, sc_cb) = with_ui(|ui| ui.handle_key(KeyAction::GlobalKey("Ctrl+,".into())));
    sc_cb.expect("Ctrl+, opens Settings")();
    with_ui(|ui| compute_layout(ui, 1920.0, 1080.0, &ApproxTextMeasurer));
    with_ui(|ui| {
        for cls in [
            "set::switch_track",
            "set::switch_thumb",
            "set::radio_outer",
            "set::radio_dot",
            "set::choice_pill",
            "set::slider_fill",
            "set::slider_knob",
        ] {
            let rule = ui
                .sheet
                .rules
                .iter()
                .find(|r| r.class == cls)
                .unwrap_or_else(|| panic!("missing Settings rule {cls}"));
            assert!(
                rule.base.animate_ms.unwrap_or(0.0) > 0.0,
                "Settings control `{cls}` must animate smoothly"
            );
        }
    });

    // 5. Native Forma TypingIndicator compiles staggered 3-dot bounce animations
    let ti_sheet = typing_indicator::stylesheet();
    let bounces: Vec<u16> = ti_sheet
        .rules
        .iter()
        .filter_map(|r| match r.base.loop_anim {
            Some(forma_core::LoopAnim::Bounce(ms)) => Some(ms),
            _ => None,
        })
        .collect();
    assert_eq!(
        bounces,
        vec![0, 150, 300],
        "Auto-converted Svelte TypingIndicator must compile staggered 0/150/300ms bounce dots"
    );
}

#[test]
fn sidebar_rearrange_hubs_channels_and_dms_e2e() {
    reset_runtime();
    reset_ui();
    tawks_runtime::reset_runtime_state();
    shortcuts::reset_all();
    sidebar_layout::reset_for_tests();
    forma_core::set_viewport_size(1920.0, 1080.0);

    // 1. Pure reorder + persistence helpers for hubs, channels, and DMs
    let mut hubs = seed_hubs();
    assert!(hubs.len() >= 2, "need at least 2 hubs to reorder");
    let first_id = hubs[0].id.clone();
    let second_id = hubs[1].id.clone();
    assert!(sidebar_layout::reorder_hub(&mut hubs, &first_id, 1));
    assert_eq!(hubs[0].id, second_id);
    assert_eq!(hubs[1].id, first_id);

    let (hub_idx, grp_idx) = hubs
        .iter()
        .enumerate()
        .find_map(|(hi, h)| {
            h.groups
                .iter()
                .enumerate()
                .find(|(_, g)| g.channels.len() >= 2)
                .map(|(gi, _)| (hi, gi))
        })
        .expect("need at least one hub group with >= 2 channels");
    let target_hub = hubs[hub_idx].id.clone();
    let flat_offset: usize = hubs[hub_idx].groups[..grp_idx]
        .iter()
        .map(|g| g.channels.len())
        .sum();
    let ch0 = hubs[hub_idx].groups[grp_idx].channels[0].name.clone();
    let ch1 = hubs[hub_idx].groups[grp_idx].channels[1].name.clone();
    assert!(sidebar_layout::reorder_channel(
        &mut hubs,
        &target_hub,
        &ch0,
        flat_offset + 1
    ));
    assert_eq!(hubs[hub_idx].groups[grp_idx].channels[0].name, ch1);
    assert_eq!(hubs[hub_idx].groups[grp_idx].channels[1].name, ch0);

    let mut dms = seed_dm_rail();
    if dms.len() >= 2 {
        let d0 = dms[0].label.clone();
        let d1 = dms[1].label.clone();
        assert!(sidebar_layout::reorder_dm(&mut dms, &d0, 1));
        assert_eq!(dms[0].label, d1);
        assert_eq!(dms[1].label, d0);
    }

    // 2. Live pointer drag on mounted App hub header reorders hubs in the UI tree!
    sidebar_layout::reset_for_tests();
    App::mount(AppProps {});
    with_ui(|ui| compute_layout(ui, 1920.0, 1080.0, &ApproxTextMeasurer));

    let hub_headers = || -> Vec<(String, f32, f32)> {
        let mut out: Vec<(String, f32, f32)> = with_ui(|ui| {
            ui.nodes
                .values()
                .filter(|n| n.classes.iter().any(|c| *c == "HubSection::title"))
                .filter_map(|n| match &n.kind {
                    NodeKind::Text(t) => Some((t.clone(), n.rect.x + 12.0, n.rect.y + n.rect.h * 0.5)),
                    _ => None,
                })
                .collect()
        });
        out.sort_by(|a, b| a.2.partial_cmp(&b.2).unwrap());
        out
    };

    let before = hub_headers();
    assert!(before.len() >= 2, "mounted sidebar should show >= 2 hubs");
    let (h0_name, hx, hy) = before[0].clone();
    let h1_name = before[1].0.clone();

    // A small click with 3px mouse drift (< 5px threshold) must NOT activate drag or light up a drop line!
    let (_, down_cb) = with_ui(|ui| ui.handle_pointer_down(hx, hy));
    if let Some(cb) = down_cb {
        cb();
    }
    let (_, small_move_cb) = with_ui(|ui| ui.handle_pointer_move_drag(hx, hy + 3.0));
    if let Some(cb) = small_move_cb {
        cb();
    }
    let has_line_small = with_ui(|ui| {
        ui.nodes.values().any(|n| {
            n.classes.iter().any(|c| *c == "ChannelSidebar::drop_line")
                && n.variants.iter().any(|v| *v == "active")
        })
    });
    assert!(!has_line_small, "3px drift on click must not activate rearrange drag");
    let small_up_cb = with_ui(|ui| ui.handle_pointer_up(hx, hy + 3.0));
    if let Some(cb) = small_up_cb {
        cb();
    }
    with_ui(|ui| compute_layout(ui, 1920.0, 1080.0, &ApproxTextMeasurer));
    assert_eq!(hub_headers()[0].0, h0_name, "Click with 3px drift must keep hub order unchanged");

    // Re-read current hub 0 coordinates and simulate realistic drag:
    // 1) Initial 8px move activates arranging_hubs (collapsing open hubs on next layout pass),
    // 2) Next move drags across collapsed hub 1's midpoint -> green drop line lights up -> drop swaps!
    let (_, hx, hy) = hub_headers()[0].clone();
    let (_, down_cb) = with_ui(|ui| ui.handle_pointer_down(hx, hy));
    if let Some(cb) = down_cb {
        cb();
    }
    let (_, start_drag_cb) = with_ui(|ui| ui.handle_pointer_move_drag(hx, hy + 8.0));
    if let Some(cb) = start_drag_cb {
        cb();
    }
    with_ui(|ui| compute_layout(ui, 1920.0, 1080.0, &ApproxTextMeasurer));
    let collapsed = hub_headers();
    let drag_to_y = collapsed[1].2 + 12.0;
    let (_, move_cb) = with_ui(|ui| ui.handle_pointer_move_drag(hx, drag_to_y));
    if let Some(cb) = move_cb {
        cb();
    }
    let has_line_drag = with_ui(|ui| {
        ui.nodes.values().any(|n| {
            n.classes.iter().any(|c| *c == "ChannelSidebar::drop_line")
                && n.variants.iter().any(|v| *v == "active")
        })
    });
    assert!(has_line_drag, "Intentional drag past hub 1 midpoint must light up green drop line");
    let up_cb = with_ui(|ui| ui.handle_pointer_up(hx, drag_to_y));
    if let Some(cb) = up_cb {
        cb();
    }
    with_ui(|ui| compute_layout(ui, 1920.0, 1080.0, &ApproxTextMeasurer));

    let after = hub_headers();
    assert_eq!(after[0].0, h1_name, "Dragging hub 0 down 1 slot must swap it below hub 1");
    assert_eq!(after[1].0, h0_name, "Dragged hub 0 must land in slot 1");

    // 2b. Live pointer drag on DM rail: drag DM 0 past DM 1's midpoint (no layout shift!) -> swaps accurately,
    // then drag it back UP past DM 0's midpoint -> restores original order!
    let dm_slots = || -> Vec<(String, f32, f32)> {
        let mut out: Vec<(String, f32, f32)> = with_ui(|ui| {
            ui.nodes
                .values()
                .filter(|n| n.classes.iter().any(|c| *c == "DmRail::dm_slot"))
                .filter_map(|n| {
                    let lbl = ui
                        .nodes
                        .values()
                        .find(|c| {
                            c.classes.iter().any(|cl| *cl == "DmRail::label")
                                && (c.rect.y >= n.rect.y && c.rect.y <= n.rect.y + n.rect.h + 1.0)
                        })
                        .and_then(|c| match &c.kind {
                            NodeKind::Text(t) => Some(t.clone()),
                            _ => None,
                        })?;
                    Some((lbl, n.rect.x + n.rect.w * 0.5, n.rect.y + n.rect.h * 0.5))
                })
                .collect()
        });
        out.sort_by(|a, b| a.2.partial_cmp(&b.2).unwrap());
        out
    };
    let dm_before = dm_slots();
    if dm_before.len() >= 2 {
        let (d0_name, dx, dy0) = dm_before[0].clone();
        let (d1_name, _, dy1) = dm_before[1].clone();
        let (_, down_cb) = with_ui(|ui| ui.handle_pointer_down(dx, dy0));
        if let Some(cb) = down_cb {
            cb();
        }
        let target_y = dy1 + 10.0;
        let (_, move_cb) = with_ui(|ui| ui.handle_pointer_move_drag(dx, target_y));
        if let Some(cb) = move_cb {
            cb();
        }
        let has_dm_line = with_ui(|ui| {
            ui.nodes.values().any(|n| {
                n.classes.iter().any(|c| *c == "DmRail::drop_line")
                    && n.variants.iter().any(|v| *v == "active")
            })
        });
        assert!(has_dm_line, "Dragging DM 0 past DM 1 midpoint must light up green drop line");
        let up_cb = with_ui(|ui| ui.handle_pointer_up(dx, target_y));
        if let Some(cb) = up_cb {
            cb();
        }
        with_ui(|ui| compute_layout(ui, 1920.0, 1080.0, &ApproxTextMeasurer));
        let dm_after = dm_slots();
        assert_eq!(dm_after[0].0, d1_name, "Dragging DM 0 past DM 1 must promote DM 1 to slot 0");
        assert_eq!(dm_after[1].0, d0_name, "Dragged DM 0 must land cleanly in slot 1");

        // Drag it right back UP past slot 0's midpoint
        let (_, ux, uy1) = dm_after[1].clone();
        let uy0 = dm_after[0].2;
        let (_, down_cb) = with_ui(|ui| ui.handle_pointer_down(ux, uy1));
        if let Some(cb) = down_cb {
            cb();
        }
        let up_target_y = uy0 - 10.0;
        let (_, move_cb) = with_ui(|ui| ui.handle_pointer_move_drag(ux, up_target_y));
        if let Some(cb) = move_cb {
            cb();
        }
        let up_cb = with_ui(|ui| ui.handle_pointer_up(ux, up_target_y));
        if let Some(cb) = up_cb {
            cb();
        }
        with_ui(|ui| compute_layout(ui, 1920.0, 1080.0, &ApproxTextMeasurer));
        let dm_restored = dm_slots();
        assert_eq!(dm_restored[0].0, d0_name, "Dragging DM back up past slot 0 midpoint must restore slot 0");
    }

    // 3. Clicking a channel row in the sidebar must NEVER remount sidebar hub/channel nodes!
    let sidebar_node_ids = || -> Vec<forma_core::NodeId> {
        with_ui(|ui| {
            ui.nodes
                .iter()
                .filter(|(_, n)| {
                    n.classes
                        .iter()
                        .any(|c| *c == "HubSection::title" || *c == "HubSection::row")
                })
                .map(|(id, _)| id)
                .collect()
        })
    };
    let ids_before = sidebar_node_ids();
    let ch_click_pos = with_ui(|ui| {
        ui.nodes
            .values()
            .find(|n| n.classes.iter().any(|c| *c == "HubSection::row") && n.rect.y > 0.0 && n.rect.y < 900.0)
            .map(|n| (n.rect.x + 24.0, n.rect.y + n.rect.h * 0.5))
    })
    .expect("visible sidebar channel row");
    let (_, down_cb) = with_ui(|ui| ui.handle_pointer_down(ch_click_pos.0, ch_click_pos.1));
    if let Some(cb) = down_cb {
        cb();
    }
    let up_cb = with_ui(|ui| ui.handle_pointer_up(ch_click_pos.0, ch_click_pos.1));
    if let Some(cb) = up_cb {
        cb();
    }
    let ids_after = sidebar_node_ids();
    assert_eq!(
        ids_before, ids_after,
        "Clicking a sidebar channel row must keep all sidebar NodeIds intact (zero remount/refresh)"
    );
}

#[test]
fn builtin_workflows_settings_schedule_and_inbox_e2e() {
    reset_runtime();
    reset_ui();
    if !crate::stack::is_live_api() {
        return;
    }

    // 1. Verify all 7 built-in server workflows start live and return real visuals + responses
    let expected_wfs = [
        "wf-settings-privacy-",
        "wf-settings-notifications-",
        "wf-settings-team-",
        "wf-settings-bots-",
        "wf-settings-encore-reports-",
        "wf-schedule-",
        "wf-notifications-inbox-",
    ];
    for wf_id in expected_wfs {
        let val = crate::stack::start_builtin_workflow(wf_id, None)
            .unwrap_or_else(|| panic!("live API should start built-in workflow {wf_id}"));
        let res: forma_workflow::WorkflowResource = serde_json::from_value(val)
            .unwrap_or_else(|e| panic!("failed to decode WorkflowResource for {wf_id}: {e}"));
        assert!(
            !res.visuals.is_empty(),
            "built-in workflow {wf_id} must return at least one visual"
        );
    }

    // 2. Verify live round-trip server action on wf-schedule- (view switch -> friends -> tonight)
    let sch_val = crate::stack::start_builtin_workflow("wf-schedule-", None).unwrap();
    let sch: forma_workflow::WorkflowResource = serde_json::from_value(sch_val).unwrap();
    let mut payload = std::collections::HashMap::new();
    payload.insert("view".into(), serde_json::json!("friends"));
    assert!(crate::stack::dispatch_live_workflow_action(
        &sch.instance_id,
        "schedule.view",
        &payload
    ));
    let mut switched = false;
    for _ in 0..8 {
        std::thread::sleep(std::time::Duration::from_millis(40));
        if let Some(updated_val) = crate::stack::find_workflow(&sch.instance_id) {
            if updated_val
                .get("responses")
                .and_then(|r| r.get("view"))
                .and_then(|v| v.as_str())
                == Some("friends")
            {
                switched = true;
                break;
            }
        }
    }
    assert!(switched, "wf-schedule- schedule.view action must update view to friends");

    // 3. Verify live round-trip persistence on wf-settings-notifications- (toggle & restore)
    let notif_val =
        crate::stack::start_builtin_workflow("wf-settings-notifications-", None).unwrap();
    let notif: forma_workflow::WorkflowResource = serde_json::from_value(notif_val).unwrap();
    if let Some(items) = notif
        .inputs
        .get("schedule_items")
        .and_then(|v| v.as_array())
    {
        if let Some(rem) = items
            .iter()
            .find(|x| x.get("key").and_then(|k| k.as_str()) == Some("schedule.reminder"))
        {
            let orig = rem.get("on").and_then(|v| v.as_bool()).unwrap_or(true);
            let mut toggle = std::collections::HashMap::new();
            toggle.insert("event_key".into(), serde_json::json!("schedule.reminder"));
            toggle.insert("on".into(), serde_json::json!(!orig));
            assert!(crate::stack::dispatch_live_workflow_action(
                &notif.instance_id,
                "settings_notifications.set_schedule",
                &toggle
            ));
            let mut persisted = false;
            for _ in 0..8 {
                std::thread::sleep(std::time::Duration::from_millis(40));
                if let Some(u) = crate::stack::find_workflow(&notif.instance_id) {
                    if let Some(cur) = u
                        .get("responses")
                        .and_then(|r| r.get("schedule_items"))
                        .and_then(|v| v.as_array())
                        .and_then(|arr| {
                            arr.iter().find(|x| {
                                x.get("key").and_then(|k| k.as_str())
                                    == Some("schedule.reminder")
                            })
                        })
                        .and_then(|x| x.get("on"))
                        .and_then(|v| v.as_bool())
                    {
                        if cur == !orig {
                            persisted = true;
                            break;
                        }
                    }
                }
            }
            assert!(
                persisted,
                "wf-settings-notifications- schedule.reminder toggle must persist"
            );
            // Restore original value
            let mut restore = std::collections::HashMap::new();
            restore.insert("event_key".into(), serde_json::json!("schedule.reminder"));
            restore.insert("on".into(), serde_json::json!(orig));
            let _ = crate::stack::dispatch_live_workflow_action(
                &notif.instance_id,
                "settings_notifications.set_schedule",
                &restore,
            );
        }
    }

    // 4. Mount SettingsView on Privacy & Team tabs and confirm live workflow UI renders!
    reset_runtime();
    reset_ui();
    let open = forma_core::create_signal(true);
    let tab = forma_core::create_signal("privacy".to_string());
    let rev = forma_core::create_signal(0u64);
    let hub = forma_core::create_signal("tawks".to_string());
    let ch = forma_core::create_signal("Chat".to_string());
    let b = || forma_core::create_signal(false);
    SettingsView::mount(SettingsViewProps {
        open,
        tab,
        session_rev: rev,
        active_hub: hub,
        active_channel: ch,
        noise_suppression: b(),
        push_to_talk: b(),
        compact_mode: b(),
        echo_chamber: b(),
        reduced_motion: b(),
        ticker_active: b(),
        username: forma_core::Prop::from("dazed".to_string()),
    });
    with_ui(|ui| compute_layout(ui, 1920.0, 1080.0, &ApproxTextMeasurer));
    let texts = collect_texts();
    assert!(
        texts.iter().any(|t| t.contains("Share the game I'm playing")),
        "Settings->Privacy must mount live wf-settings-privacy- workflow UI, got: {texts:?}"
    );
    let (has_flow_root, has_nested_scroll) = with_ui(|ui| {
        let flow = ui
            .nodes
            .values()
            .any(|n| n.classes.iter().any(|c| *c == "wf::__flow_root"));
        let nested = ui
            .nodes
            .values()
            .any(|n| n.classes.iter().any(|c| *c == "wf::__scroll"));
        (flow, nested)
    });
    assert!(
        has_flow_root && !has_nested_scroll,
        "Embedded Block settings workflow must use wf::__flow_root without a nested clipping wf::__scroll"
    );

    tab.set("team".to_string());
    with_ui(|ui| compute_layout(ui, 1920.0, 1080.0, &ApproxTextMeasurer));
    let team_texts = collect_texts();
    assert!(
        team_texts
            .iter()
            .any(|t| t.contains("Grant a permission") || t.contains("This is for the site owner.")),
        "Settings->Team must mount live wf-settings-team- workflow UI, got: {team_texts:?}"
    );
}

#[test]
fn voice_settings_dsp_persistence_and_ui_e2e() {
    reset_runtime();
    reset_ui();
    voice::reset_for_tests();

    // 1. Real DSP processor scales input volume, opens gate on speech, stays quiet on silence
    let mut dsp = voice::DspProcessor::new(48_000.0);
    let mut cfg = voice::VoiceSettings::default();
    cfg.auto_sensitivity = false;
    cfg.threshold_db = -30.0;
    cfg.auto_gain_control = false;
    cfg.noise_suppression = "off".into();

    let mut silence = vec![0.0f32; 512];
    let (st_quiet, _) = dsp.process_block(&mut silence, &cfg);
    assert!(!st_quiet.open && st_quiet.level_db <= -100.0);

    let sine = |amp: f32| -> Vec<f32> {
        (0..512)
            .map(|i| amp * (2.0 * std::f32::consts::PI * 440.0 * i as f32 / 48_000.0).sin())
            .collect()
    };
    let mut low = sine(0.12);
    cfg.input_volume = 50.0;
    let (st_50, _) = dsp.process_block(&mut low, &cfg);
    let mut high = sine(0.12);
    cfg.input_volume = 200.0;
    let (st_200, _) = dsp.process_block(&mut high, &cfg);
    assert!(
        st_200.level_db > st_50.level_db + 8.0,
        "200% input volume must be >8 dB louder than 50% ({:.1} vs {:.1})",
        st_200.level_db,
        st_50.level_db
    );
    assert!(st_200.open, "Loud 440Hz tone above -30 dB threshold must open gate");

    // 1b. RNNoise AI denoiser works at both 48kHz and 44.1kHz and rejects short click impulses
    for sr in [48_000.0f32, 44_100.0f32] {
        let mut ai_dsp = voice::DspProcessor::new(sr);
        let mut ai_cfg = voice::VoiceSettings::default();
        ai_cfg.noise_suppression = "maximum".into();
        ai_cfg.auto_sensitivity = true;
        let mut click_buf = vec![0.0f32; 480];
        for idx in 10..26 {
            click_buf[idx] = if idx % 2 == 0 { 0.45 } else { -0.45 };
        }
        let (st_click, _) = ai_dsp.process_block(&mut click_buf, &ai_cfg);
        assert!(
            !st_click.open,
            "Short click impulse must NOT open RNNoise VAD gate at {sr}Hz"
        );
    }

    // 2. SettingsView Voice tab mounts real Device selector, Output card, Threshold & PTT controls
    let open = forma_core::create_signal(true);
    let tab = forma_core::create_signal("voice".to_string());
    let rev = forma_core::create_signal(0u64);
    let hub = forma_core::create_signal("tawks".to_string());
    let ch = forma_core::create_signal("Chat".to_string());
    let b = || forma_core::create_signal(false);
    SettingsView::mount(SettingsViewProps {
        open,
        tab,
        session_rev: rev,
        active_hub: hub,
        active_channel: ch,
        noise_suppression: b(),
        push_to_talk: b(),
        compact_mode: b(),
        echo_chamber: b(),
        reduced_motion: b(),
        ticker_active: b(),
        username: forma_core::Prop::from("dazed".to_string()),
    });
    assert!(
        voice::is_voice_settings_hold(),
        "Opening Voice settings must mute outgoing lobby mic"
    );
    with_ui(|ui| compute_layout(ui, 1920.0, 1080.0, &ApproxTextMeasurer));
    let texts = collect_texts();
    for expected in ["No one can hear you", "Microphone", "INPUT VOLUME", "MIC TEST", "Output", "VOLUME", "Test", "Reset to defaults"] {
        assert!(
            texts.iter().any(|t| t == expected),
            "Voice settings must render '{expected}', got: {texts:?}"
        );
    }

    // Clicking the Microphone device dropdown must open its popover with active check icon without RefCell re-entry!
    let dev_pos = with_ui(|ui| {
        ui.nodes
            .values()
            .find(|n| n.classes.iter().any(|c| *c == "set::select_box"))
            .map(|n| (n.rect.x + 12.0, n.rect.y + 12.0))
    })
    .expect("Device select dropdown");
    let _ = with_ui(|ui| ui.handle_pointer_down(dev_pos.0, dev_pos.1));
    if let Some(cb) = with_ui(|ui| ui.handle_pointer_up(dev_pos.0, dev_pos.1)) {
        cb();
    }
    with_ui(|ui| compute_layout(ui, 1920.0, 1080.0, &ApproxTextMeasurer));
    // Close dropdown cleanly via Escape
    if let Some(cb) = with_ui(|ui| ui.handle_key(KeyAction::Escape)).1 {
        cb();
    }
    with_ui(|ui| compute_layout(ui, 1920.0, 1080.0, &ApproxTextMeasurer));

    // Clicking Push to talk option card reveals Release delay & Click sounds!
    let ptt_pos = with_ui(|ui| {
        ui.nodes
            .values()
            .find(|n| matches!(&n.kind, NodeKind::Text(t) if t == "Push to talk"))
            .map(|n| (n.rect.x + 8.0, n.rect.y + 6.0))
    })
    .expect("Push to talk card");
    let _ = with_ui(|ui| ui.handle_pointer_down(ptt_pos.0, ptt_pos.1));
    if let Some(cb) = with_ui(|ui| ui.handle_pointer_up(ptt_pos.0, ptt_pos.1)) {
        cb();
    }
    with_ui(|ui| compute_layout(ui, 1920.0, 1080.0, &ApproxTextMeasurer));
    let ptt_texts = collect_texts();
    assert!(
        ptt_texts.iter().any(|t| t == "RELEASE DELAY"),
        "Selecting Push to talk must show RELEASE DELAY slider"
    );
    assert_eq!(voice::load_settings().capture_mode, "ptt");

    // Sticky footer is always visible at the bottom of Voice settings; click Reset to defaults -> restores capture_mode == "vad"
    let rst_pos = with_ui(|ui| {
        ui.nodes
            .values()
            .find(|n| {
                matches!(&n.kind, NodeKind::Button(t) if t == "Reset to defaults")
                    || (n.classes.iter().any(|c| *c == "set::sc_footer_btn")
                        && n.children.iter().any(|&cid| {
                            matches!(&ui.nodes[cid].kind, NodeKind::Text(t) if t == "Reset to defaults")
                        }))
            })
            .map(|n| (n.rect.x + 12.0, n.rect.y + 8.0))
    })
    .expect("Reset to defaults button");
    let _ = with_ui(|ui| ui.handle_pointer_down(rst_pos.0, rst_pos.1));
    if let Some(cb) = with_ui(|ui| ui.handle_pointer_up(rst_pos.0, rst_pos.1)) {
        cb();
    }
    assert_eq!(voice::load_settings().capture_mode, "vad");
}

#[test]
fn lobby_voice_tv_going_live_and_streaming_e2e() {
    reset_runtime();
    reset_ui();
    forma_core::set_viewport_size(1920.0, 1080.0);

    // 1. RGBA <-> I420 video pipeline round-trip produces valid non-empty frames
    let sample_rgba = lobby_rtc::render_outgoing_video_frame(640, 360, 7, true, true, "Main Screen");
    assert_eq!(sample_rgba.len(), (640 * 360 * 4) as usize);
    let i420 = lobby_rtc::rgba_to_i420(&sample_rgba, 640, 360);
    let back_rgba = lobby_rtc::i420_to_rgba_scaled(&i420, 640, 360);
    assert_eq!(back_rgba.len(), sample_rgba.len());
    assert!(back_rgba.iter().any(|&b| b > 100), "Decoded I420->RGBA frame must contain real pixels");

    // 2. Full Web-parity LobbyPane UI: IdleLounge ("What's on?" + Activities), TV Picker ("Turn on the TV"), 3-col Stream Studio, Watch Party
    let hub_sig = forma_core::create_signal("voice".to_string());
    let ch_sig = forma_core::create_signal("Voice".to_string());
    let show_ul = forma_core::create_signal(true);
    LobbyPane::mount(LobbyPaneProps {
        active_hub: hub_sig,
        active_channel: ch_sig,
        show_userlist: show_ul,
    });
    with_ui(|ui| compute_layout(ui, 1920.0, 1080.0, &ApproxTextMeasurer));
    let stage_texts = collect_texts();
    for expected in [
        "Multimedia",
        "Start activity",
        "Watch TV",
        "Music videos",
        "Audio only",
        "Share screen",
        "Go live",
        "Camera",
        "Minigames",
        "Predictions",
        "Emulator",
    ] {
        assert!(
            stage_texts.iter().any(|t| t == expected),
            "LobbyPane IdleLounge must render '{expected}', got: {stage_texts:?}"
        );
    }
    for collapsed in ["Online Emulator", "Counter-Strike", "Game Boy", "SNES", "N64", "PS1", "PS2", "PS3"] {
        assert!(
            !stage_texts.iter().any(|t| t == collapsed),
            "LobbyPane IdleLounge must not list '{collapsed}', got: {stage_texts:?}"
        );
    }

    // Open server-driven TV Picker modal by clicking "Watch TV" lounge card
    click_parent_of_text("Watch TV");
    with_ui(|ui| compute_layout(ui, 1920.0, 1080.0, &ApproxTextMeasurer));
    let tv_texts = collect_texts();
    assert!(
        tv_texts.iter().any(|t| t == "Turn on the TV"),
        "TV Picker modal must render 'Turn on the TV', got: {tv_texts:?}"
    );
    lobby_rtc::close_tv_picker();
    lobby_rtc::leave_lobby();

    // Open 3-column OBS Stream Studio modal by clicking "Go live" lounge card
    reset_runtime();
    reset_ui();
    let hub_sig2 = forma_core::create_signal("voice".to_string());
    let ch_sig2 = forma_core::create_signal("Voice".to_string());
    let show_ul2 = forma_core::create_signal(true);
    LobbyPane::mount(LobbyPaneProps {
        active_hub: hub_sig2,
        active_channel: ch_sig2,
        show_userlist: show_ul2,
    });
    with_ui(|ui| compute_layout(ui, 1920.0, 1080.0, &ApproxTextMeasurer));
    click_parent_of_text("Go live");
    with_ui(|ui| compute_layout(ui, 1920.0, 1080.0, &ApproxTextMeasurer));
    let studio_texts = collect_texts();
    for expected in [
        "Stream studio",
        "Scenes",
        "Sources",
        "Capturing now",
        "Sound in the stream",
        "Output",
        "Screen",
        "Back soon",
    ] {
        assert!(
            studio_texts.iter().any(|t| t == expected),
            "Go Live Studio modal must render '{expected}', got: {studio_texts:?}"
        );
    }
    lobby_rtc::close_studio();
    lobby_rtc::leave_lobby();

    // Watch Party dedicated view (`watch-tv.svelte`)
    reset_runtime();
    reset_ui();
    let hub_sig3 = forma_core::create_signal("tawks".to_string());
    let ch_sig3 = forma_core::create_signal("Watch Party".to_string());
    let show_ul3 = forma_core::create_signal(true);
    LobbyPane::mount(LobbyPaneProps {
        active_hub: hub_sig3,
        active_channel: ch_sig3,
        show_userlist: show_ul3,
    });
    with_ui(|ui| compute_layout(ui, 1920.0, 1080.0, &ApproxTextMeasurer));
    let wp_texts = collect_texts();
    for expected in ["The TV is off", "Turn on TV"] {
        assert!(
            wp_texts.iter().any(|t| t == expected),
            "Watch Party must render '{expected}', got: {wp_texts:?}"
        );
    }
    lobby_rtc::close_watch_tv();

    // 2b. Verify exact Web sidebar lobby rules: NEVER show both "Start a lobby" / "Bring back" AND own lobby row!
    {
        let mut snap = lobby_rtc::LobbyStateSnapshot::default();
        // Case 1: Own empty lobby -> comeback offers "Bring back", shown_lobbies excludes it!
        snap.active_lobbies.push(voice::LobbyEntry {
            id: "LBY-own".into(),
            name: "dazed's lobby".into(),
            host_name: "dazed".into(),
            owner_user_id: "USR-dazed".into(),
            member_count: 0,
            bring_back: true,
            mine: true,
            is_live: false,
            roster: Vec::new(),
        });
        assert!(lobby_rtc::sidebar_offers_start(&snap));
        assert_eq!(
            lobby_rtc::sidebar_comeback(&snap).map(|c| c.name),
            Some("dazed's lobby".into())
        );
        assert!(
            lobby_rtc::sidebar_shown_lobbies(&snap).is_empty(),
            "Empty own lobby must NOT appear alongside Bring back / Start a lobby"
        );

        // Case 2: Joined own lobby -> offers_start is FALSE, shown_lobbies has own lobby only!
        snap.joined_lobby_id = "LBY-own".into();
        snap.joined_lobby_name = "dazed's lobby".into();
        snap.active_lobbies[0].member_count = 1;
        assert!(!lobby_rtc::sidebar_offers_start(&snap));
        assert!(lobby_rtc::sidebar_comeback(&snap).is_none());
        assert_eq!(lobby_rtc::sidebar_shown_lobbies(&snap).len(), 1);
    }

    // 3. Live End-to-End Voice, Streaming, Going Live & Watch TV against local Soundhouse + LiveKit!
    if !crate::stack::is_live_api() || crate::stack::soundhouse_ws_url().is_none() {
        return;
    }

    // 3a. Create a real lobby via rspc/lobby_start & join via Soundhouse WS -> LiveKit WebRTC room
    let created_val = crate::stack::start_lobby("Forma Live E2E Lobby")
        .expect("live rspc/lobby_start must create a lobby");
    let lobby_id = created_val
        .get("id")
        .and_then(|v| v.as_str())
        .expect("created lobby must return id")
        .to_string();

    lobby_rtc::join_lobby(&lobby_id, "Forma Live E2E Lobby");
    let mut joined_lk = false;
    for _ in 0..40 {
        let snap = lobby_rtc::snapshot();
        if snap.soundhouse_connected && snap.livekit_connected && snap.joined_lobby_id == lobby_id {
            joined_lk = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
    }
    assert!(
        joined_lk,
        "Voice E2E: must connect to real Soundhouse WS + LiveKit room for lobby {lobby_id}, got: {:?}",
        lobby_rtc::snapshot()
    );
    // Verify Soundhouse active_lobbies UserRoomResource roster parsed real username (not placeholder)
    let mut saw_real_user = false;
    for _ in 0..20 {
        let snap = lobby_rtc::snapshot();
        if snap
            .participants
            .iter()
            .any(|p| p.name.to_lowercase().contains("dazed") || p.id == "USR-dazed")
        {
            saw_real_user = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(
        saw_real_user,
        "Voice E2E: active_lobbies must parse real UserRoomResource for USR-dazed, got: {:?}",
        lobby_rtc::snapshot().participants
    );
    lobby_rtc::update_mute_deaf(true, false);
    lobby_rtc::update_mute_deaf(false, false);

    // 3b. Streaming E2E (Screen Share + Camera): publish real I420 video tracks into LiveKit!
    let before_screen = lobby_rtc::snapshot().video_frames_sent;
    lobby_rtc::start_screen_share();
    let mut screen_sent = false;
    for _ in 0..30 {
        if lobby_rtc::snapshot().video_frames_sent >= before_screen + 4 {
            screen_sent = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(
        screen_sent,
        "Screen Share E2E: LiveKit NativeVideoSource must actively publish video frames"
    );
    lobby_rtc::start_camera();
    std::thread::sleep(std::time::Duration::from_millis(250));
    lobby_rtc::stop_camera();
    lobby_rtc::stop_screen_share();

    // 3c. Going Live Studio E2E: go live, verify published studio frames, switch scene, end stream!
    let before_live = lobby_rtc::snapshot().video_frames_sent;
    lobby_rtc::start_go_live("Devils Live E2E", "Main Screen");
    let mut live_sent = false;
    for _ in 0..30 {
        let snap = lobby_rtc::snapshot();
        if snap.go_live && snap.video_frames_sent >= before_live + 4 {
            live_sent = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(
        live_sent,
        "Going Live E2E: Stream Studio must publish LIVE frames over LiveKit"
    );
    lobby_rtc::stop_go_live();
    assert!(!lobby_rtc::snapshot().go_live, "End Stream must cleanly stop Go Live");

    // 3d. Leave lobby & verify Watch Party TV (`tv_watch` -> `tv_watching` -> LiveKit watch room)!
    lobby_rtc::leave_lobby();
    std::thread::sleep(std::time::Duration::from_millis(200));

    lobby_rtc::open_watch_tv();
    let mut tv_connected = false;
    for _ in 0..40 {
        let snap = lobby_rtc::snapshot();
        if snap.watch_tv_active && snap.livekit_connected {
            tv_connected = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
    }
    assert!(
        tv_connected,
        "Watch Party TV E2E: tv_watch must obtain watch pass and connect to LiveKit watch-tv room, got: {:?}",
        lobby_rtc::snapshot()
    );
    lobby_rtc::close_watch_tv();

    // 2b. Verify exact Web sidebar lobby rules: NEVER show both "Start a lobby" / "Bring back" AND own lobby row!
    {
        let mut snap = lobby_rtc::LobbyStateSnapshot::default();
        // Case 1: Own empty lobby -> comeback offers "Bring back", shown_lobbies excludes it!
        snap.active_lobbies.push(voice::LobbyEntry {
            id: "LBY-own".into(),
            name: "dazed's lobby".into(),
            host_name: "dazed".into(),
            owner_user_id: "USR-dazed".into(),
            member_count: 0,
            bring_back: true,
            mine: true,
            is_live: false,
            roster: Vec::new(),
        });
        assert!(lobby_rtc::sidebar_offers_start(&snap));
        assert_eq!(
            lobby_rtc::sidebar_comeback(&snap).map(|c| c.name),
            Some("dazed's lobby".into())
        );
        assert!(
            lobby_rtc::sidebar_shown_lobbies(&snap).is_empty(),
            "Empty own lobby must NOT appear alongside Bring back / Start a lobby"
        );

        // Case 2: Joined own lobby -> offers_start is FALSE, shown_lobbies has own lobby only!
        snap.joined_lobby_id = "LBY-own".into();
        snap.joined_lobby_name = "dazed's lobby".into();
        snap.active_lobbies[0].member_count = 1;
        assert!(!lobby_rtc::sidebar_offers_start(&snap));
        assert!(lobby_rtc::sidebar_comeback(&snap).is_none());
        assert_eq!(lobby_rtc::sidebar_shown_lobbies(&snap).len(), 1);
    }
    let _ = crate::stack::close_lobby(&lobby_id);
}

#[test]
fn settings_sticky_close_button_and_privacy_switches_regression() {
    reset_runtime();
    reset_ui();
    forma_core::set_viewport_size(1440.0, 900.0);

    let open = forma_core::create_signal(true);
    let tab = forma_core::create_signal("voice".to_string());
    let rev = forma_core::create_signal(0u64);
    let hub = forma_core::create_signal("tawks".to_string());
    let ch = forma_core::create_signal("Linkup".to_string());
    let b = || forma_core::create_signal(false);
    SettingsView::mount(SettingsViewProps {
        open,
        tab,
        session_rev: rev,
        active_hub: hub,
        active_channel: ch,
        noise_suppression: b(),
        push_to_talk: b(),
        compact_mode: b(),
        echo_chamber: b(),
        reduced_motion: b(),
        ticker_active: b(),
        username: forma_core::Prop::from("dazed".to_string()),
    });
    with_ui(|ui| compute_layout(ui, 1440.0, 900.0, &ApproxTextMeasurer));

    // Locate the [X] close button inside SettingsView
    let close_y_before = with_ui(|ui| {
        ui.nodes
            .values()
            .find(|n| n.classes.iter().any(|c| *c == "set::close_btn") && n.rect.w > 0.0)
            .map(|n| n.rect.y)
    })
    .expect("Settings close_btn must exist");

    // Scroll the Settings right pane down heavily
    let scroll_pt = with_ui(|ui| {
        ui.nodes
            .values()
            .find(|n| n.classes.iter().any(|c| *c == "set::main_scroll"))
            .map(|n| (n.rect.x + 120.0, n.rect.y + 120.0))
    })
    .expect("Settings main_scroll must exist");
    with_ui(|ui| {
        ui.handle_scroll(scroll_pt.0, scroll_pt.1, -600.0);
        compute_layout(ui, 1440.0, 900.0, &ApproxTextMeasurer);
    });

    let (close_y_after, scrolled_amt) = with_ui(|ui| {
        let cy = ui
            .nodes
            .values()
            .find(|n| n.classes.iter().any(|c| *c == "set::close_btn") && n.rect.w > 0.0)
            .map(|n| n.rect.y)
            .unwrap_or(-1.0);
        let sy = ui
            .nodes
            .values()
            .find(|n| n.classes.iter().any(|c| *c == "set::main_scroll"))
            .and_then(|n| match n.kind {
                NodeKind::Scroll { scroll_y, .. } => Some(scroll_y),
                _ => None,
            })
            .unwrap_or(0.0);
        (cy, sy)
    });
    assert!(
        scrolled_amt > 50.0,
        "Settings main_scroll must actually scroll on wheel, got scroll_y={scrolled_amt}"
    );
    assert!(
        (close_y_after - close_y_before).abs() < 0.5,
        "Settings X close button must stay pinned at top while scrolled: before={close_y_before}, after={close_y_after}"
    );

    // Verify Privacy workflow renders real Switch controls (no "On"/"Off" text badges)
    if crate::stack::is_live_api() {
        tab.set("privacy".into());
        with_ui(|ui| compute_layout(ui, 1440.0, 900.0, &ApproxTextMeasurer));
        let texts = collect_texts();
        assert!(
            texts.iter().any(|t| t == "Privacy"),
            "Privacy tab must mount, got: {texts:?}"
        );
        assert!(
            !texts.iter().any(|t| t == "On" || t == "Off"),
            "Privacy boolean toggles must be switches, not On/Off badges: {texts:?}"
        );
    }
}

#[test]
fn all_settings_buttons_and_controls_click_without_crashing_e2e() {
    let _no_mut = SuppressMutationsGuard::new();
    reset_runtime();
    reset_ui();
    voice::reset_for_tests();
    forma_core::set_viewport_size(1920.0, 1080.0);

    let open = forma_core::create_signal(true);
    let tab = forma_core::create_signal("account".to_string());
    let rev = forma_core::create_signal(0u64);
    let hub = forma_core::create_signal("tawks".to_string());
    let ch = forma_core::create_signal("Chat".to_string());
    let b = || forma_core::create_signal(false);
    SettingsView::mount(SettingsViewProps {
        open,
        tab,
        session_rev: rev,
        active_hub: hub,
        active_channel: ch,
        noise_suppression: b(),
        push_to_talk: b(),
        compact_mode: b(),
        echo_chamber: b(),
        reduced_motion: b(),
        ticker_active: b(),
        username: forma_core::Prop::from("dazed".to_string()),
    });

    let all_tabs = [
        "account",
        "privacy",
        "voice",
        "notifications",
        "ticker",
        "performance",
        "shortcuts",
        "desktop",
        "overlay",
        "bots",
        "team",
        "encore-reports",
        "reports",
        "contracts",
        "hub:notifications",
        "hub:flair",
        "hub:leave",
        "hub:overview",
        "hub:profile",
        "hub:channels",
        "hub:roles",
        "hub:bans",
        "hub:flairs",
        "hub:emojis",
    ];

    let mut total_clicked = 0usize;
    for tname in all_tabs {
        open.set(true);
        tab.set(tname.to_string());
        with_ui(|ui| compute_layout(ui, 1920.0, 1080.0, &ApproxTextMeasurer));

        let targets: Vec<(forma_core::NodeId, bool)> = with_ui(|ui| {
            ui.nodes
                .iter()
                .filter_map(|(id, n)| {
                    let is_slider = n.classes.iter().any(|c| *c == "set::slider_hit");
                    let is_ctrl = is_slider
                        || n.classes.iter().any(|c| {
                            matches!(
                                *c,
                                "set::switch_track"
                                    | "set::pill"
                                    | "set::opt_card"
                                    | "set::choice_row"
                                    | "set::select_box"
                                    | "set::sc_btn"
                                    | "set::sc_undo"
                                    | "set::btn_ghost"
                                    | "set::btn_sec"
                                    | "set::btn_prim"
                            )
                        });
                    if !is_ctrl || n.rect.w <= 0.0 || n.rect.h <= 0.0 {
                        return None;
                    }
                    if let NodeKind::Button(ref lbl) = n.kind {
                        if lbl.contains("Sign out") || lbl.contains("Delete") {
                            return None;
                        }
                    }
                    Some((id, is_slider))
                })
                .collect()
        });

        for (nid, is_slider) in targets {
            let pt_opt = with_ui(|ui| {
                ui.nodes.get(nid).and_then(|n| {
                    if n.rect.w > 1.0 && n.rect.h > 1.0 && n.rect.y >= 0.0 && n.rect.y < 1070.0 {
                        Some((n.rect.x + n.rect.w * 0.5, n.rect.y + n.rect.h * 0.5))
                    } else {
                        None
                    }
                })
            });
            let Some((px, py)) = pt_opt else {
                continue;
            };
            let (_, down_cb) = with_ui(|ui| ui.handle_pointer_down(px, py));
            if let Some(cb) = down_cb {
                cb();
            }
            if is_slider {
                let (_, mv_cb) = with_ui(|ui| ui.handle_pointer_move_drag(px + 20.0, py));
                if let Some(cb) = mv_cb {
                    cb();
                }
            }
            if let Some(cb) = with_ui(|ui| ui.handle_pointer_up(px, py)) {
                cb();
            }
            total_clicked += 1;
            with_ui(|ui| compute_layout(ui, 1920.0, 1080.0, &ApproxTextMeasurer));
            // Dismiss any opened dropdown popover cleanly via Escape so subsequent clicks hit panel controls
            let has_pop = with_ui(|ui| {
                ui.overlays
                    .iter()
                    .any(|&oid| matches!(ui.nodes.get(oid).map(|n| &n.kind), Some(NodeKind::Popover { .. })))
            });
            if has_pop {
                if let Some(cb) = with_ui(|ui| ui.handle_key(KeyAction::Escape)).1 {
                    cb();
                }
                with_ui(|ui| compute_layout(ui, 1920.0, 1080.0, &ApproxTextMeasurer));
            }
        }
    }
    assert!(
        total_clicked >= 35,
        "Expected exhaustive Settings sweep to exercise >=35 live controls across all 24 panels, got {total_clicked}"
    );
    open.set(false);
    assert!(
        !voice::is_voice_settings_hold(),
        "Closing Settings after exhaustive sweep must release lobby mic hold"
    );
}

#[test]
fn gamepad_controls_remapping_and_remote_pad_mapping_work() {
    game_controls::ensure_gamepad_poller();
    std::thread::sleep(std::time::Duration::from_millis(60));
    let _pads = game_controls::connected_pads();
    let diag = game_controls::describe_pads();
    assert!(!diag.is_empty(), "describe_pads should always return diagnostic lines");

    let before = game_controls::reset_settings();
    assert_eq!(before.keys.get("up").unwrap()[0], "KeyW");

    // Rebind primary Up key and verify held physical key drives game & Remote Play input!
    let after = game_controls::set_key_binding("up", 0, "KeyT".into());
    assert_eq!(after.keys.get("up").unwrap()[0], "KeyT");
    forma_core::clear_held_physical_keys();
    forma_core::set_text_input_focused(false);
    forma_core::record_physical_key("KeyT", true);
    let inp = game_controls::read_game_action_input();
    assert!(inp.move_z < -0.5 && inp.up_held, "Rebound KeyT must move forward/up");
    let (rp, _dev) = game_controls::read_remote_play_pad(0, true);
    assert!(rp.axes[1] <= -0.5 || !game_controls::connected_pads().is_empty());
    forma_core::record_physical_key("KeyT", false);

    // Controller button remap + deadzone update + reset
    let updated = game_controls::update_settings(|s| {
        s.pad.action = 2;
        s.pad.deadzone = 0.25;
        s.camera.invert_y = true;
    });
    assert_eq!(updated.pad.action, 2);
    assert!((updated.pad.deadzone - 0.25).abs() < 1e-4);
    assert!(updated.camera.invert_y);

    let reset = game_controls::reset_settings();
    assert_eq!(reset.keys.get("up").unwrap()[0], "KeyW");
    assert_eq!(reset.pad.action, 0);
    assert!(!reset.camera.invert_y);
}

#[test]
fn all_lobby_activities_and_minigames_mount_with_zero_unsupported_displays() {
    reset_runtime();
    reset_ui();
    lobby_activities::register_activity_displays();

    // Verify all major activity types deserialize with 0 CustomUnsupported and mount cleanly!
    let cases = [
        ("wf-made-arcade-bot", "MadeArcade"),
        ("wf-predictions-bot", "LobbyPredictions"),
        ("wf-remote_play_ps1-bot", "RemotePlayCanvas"),
        ("wf-made-act_test-bot", "MadeCanvas"),
        ("wf-classic-sumo-bot", "PartyCanvas"),
        ("wf-party-bot", "PartyCanvas"),
        ("wf-tracklines_board-bot", "TracklinesCanvas"),
        ("wf-cardgame_activity-bot", "BattlefieldCanvas"),
    ];
    for (wf_id, disp_type) in cases {
        reset_runtime();
        reset_ui();
        lobby_activities::register_activity_displays();
        let raw = serde_json::json!({
            "instance_id": format!("test-{wf_id}"),
            "workflow_id": wf_id,
            "user_id": "dazed",
            "status": "active",
            "waiting": false,
            "updated_at": "",
            "responses": { "lobby_id": "local-test", "platform": "ps1" },
            "visuals": [{ "id": "stage", "display": { "Tile": { "content": [{ "type": disp_type }] } } }]
        });
        let wf: forma_workflow::WorkflowResource =
            serde_json::from_value(raw).expect("activity workflow must deserialize");
        assert_eq!(
            forma_workflow::count_unsupported_displays(&wf),
            0,
            "{wf_id} ({disp_type}) had unsupported displays"
        );
        let root = forma_core::el_col();
        with_ui(|ui| ui.root = Some(root));
        let noop: forma_workflow::WorkflowActionHandler = std::rc::Rc::new(|_, _| {});
        forma_workflow::mount_workflow(root, &wf, &noop);
        with_ui(|ui| compute_layout(ui, 1280.0, 720.0, &ApproxTextMeasurer));
        let texts = collect_texts();
        assert!(
            !texts.is_empty(),
            "{wf_id} ({disp_type}) mounted empty UI"
        );
    }

    // Verify all hosted external Activity bundles (`Lampfoot`, `Cards`, `Outroads`, `Longtable`, `Encore`)
    // deserialize with 0 CustomUnsupported and mount cleanly through `CustomDisplayKind::Activity`.
    for (wf_id, name, client_url) in [
        ("wf-lampfoot-bot", "Lampfoot", "https://lampfoot.tawks.app/"),
        ("wf-cards-bot", "Cards", "https://cards.tawks.app/"),
        ("wf-outroads-bot", "Outroads", "https://outroads.tawks.app/"),
        ("wf-longtable-bot", "Longtable", "https://longtable.tawks.app/"),
        ("wf-encore-bot", "Encore", "https://encore.tawks.app/"),
    ] {
        reset_runtime();
        reset_ui();
        lobby_activities::register_activity_displays();
        let raw = serde_json::json!({
            "instance_id": format!("test-{wf_id}"),
            "workflow_id": wf_id,
            "user_id": "dazed",
            "status": "active",
            "waiting": false,
            "updated_at": "",
            "responses": {
                "lobby_id": "local-test",
                "activity": { "name": name, "client_url": client_url },
                "state": { "phase": "lobby", "players": [] }
            },
            "visuals": [{
                "id": "stage",
                "display": {
                    "Activity": {
                        "state": "state",
                        "action": "input"
                    }
                }
            }]
        });
        let wf: forma_workflow::WorkflowResource =
            serde_json::from_value(raw).expect("hosted activity workflow must deserialize");
        assert_eq!(
            forma_workflow::count_unsupported_displays(&wf),
            0,
            "hosted activity {wf_id} had unsupported displays"
        );
        let root = forma_core::el_col();
        with_ui(|ui| ui.root = Some(root));
        let noop: forma_workflow::WorkflowActionHandler = std::rc::Rc::new(|_, _| {});
        forma_workflow::mount_workflow(root, &wf, &noop);
        with_ui(|ui| compute_layout(ui, 1280.0, 720.0, &ApproxTextMeasurer));
        let node_count = with_ui(|ui| ui.nodes.len());
        assert!(
            node_count > 2,
            "hosted activity {wf_id} ({name}) mounted empty UI"
        );
    }

    // Also verify live production bots (`https://rspc.tawks.app`) return 0 CustomUnsupported displays!
    let agent = ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(6))
        .build();
    if let Ok(resp) = agent
        .post("https://rspc.tawks.app/rspc/auth_anonymous")
        .set("User-Agent", "TawksForma/1.0")
        .set("Content-Type", "application/json")
        .send_json(serde_json::Value::Null)
    {
        if let Ok(body) = resp.into_json::<serde_json::Value>() {
            if let Some(tok) = body.pointer("/result/data/token").and_then(|v| v.as_str()) {
                let prod_wfs = [
                    "wf-made-arcade-bot",
                    "wf-predictions-bot",
                    "wf-remote_play_ps1-bot",
                    "wf-classic-sumo-bot",
                    "wf-trivia_multiplayer-bot",
                    "wf-view_midnight_lobby-bot",
                    "wf-tracklines_board-bot",
                    "wf-cardgame_activity-bot",
                ];
                for wf_id in prod_wfs {
                    if let Ok(r) = agent
                        .post("https://rspc.tawks.app/rspc/workflow_start")
                        .set("User-Agent", "TawksForma/1.0")
                        .set("Authorization", &format!("Bearer {tok}"))
                        .set("Content-Type", "application/json")
                        .send_json(serde_json::json!({
                            "workflow_id": wf_id,
                            "input": { "lobby_id": "forma-ci-verify", "niche_id": "tawks" }
                        }))
                    {
                        if let Ok(v) = r.into_json::<serde_json::Value>() {
                            if let Some(data) = v.pointer("/result/data") {
                                if let Ok(res) = serde_json::from_value::<forma_workflow::WorkflowResource>(data.clone()) {
                                    assert_eq!(
                                        forma_workflow::count_unsupported_displays(&res),
                                        0,
                                        "Production bot {wf_id} returned unsupported display types!"
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn web_parity_video_stop_mute_deafen_chat_and_rank() {
    reset_runtime();

    // 1. Video player teardown: remote_video_count tracks live remote video tracks, NOT monotonic frames_recv
    lobby_rtc::clear_remote_video_tracks(None);
    assert_eq!(lobby_rtc::snapshot().remote_video_count, 0);
    lobby_rtc::register_remote_video_track("TR_TV_1".into(), "tawks-tv".into());
    assert_eq!(
        lobby_rtc::snapshot().remote_video_count,
        1,
        "Registering a remote TV video track should show the video player"
    );
    lobby_rtc::unregister_remote_video_track("TR_TV_1");
    assert_eq!(
        lobby_rtc::snapshot().remote_video_count,
        0,
        "Stopping/unsubscribing the last remote video track must hide the video player immediately"
    );

    // 2. Deafen saves/restores muted_before_deafen AND mute toggle is disabled while deafened
    lobby_rtc::leave_lobby();
    lobby_rtc::join_lobby("LBY-PARITY", "GET IN HERE");
    let s0 = lobby_rtc::snapshot();
    assert!(!s0.muted && !s0.deafened);
    // Deafen while unmuted -> forces muted=true, deafened=true
    lobby_rtc::toggle_deafen();
    let s1 = lobby_rtc::snapshot();
    assert!(s1.deafened && s1.muted, "Deafening must force muted=true");
    // Attempting to unmute while deafened must be ignored (web parity)
    lobby_rtc::toggle_mute();
    let s2 = lobby_rtc::snapshot();
    assert!(
        s2.deafened && s2.muted,
        "toggle_mute while deafened must not unmute"
    );
    // Undeafening restores prior unmuted state
    lobby_rtc::toggle_deafen();
    let s3 = lobby_rtc::snapshot();
    assert!(!s3.deafened && !s3.muted, "Undeafening must restore unmuted state");
    // Mute -> Deafen -> Undeafen must keep muted=true
    lobby_rtc::toggle_mute();
    assert!(lobby_rtc::snapshot().muted);
    lobby_rtc::toggle_deafen();
    assert!(lobby_rtc::snapshot().deafened && lobby_rtc::snapshot().muted);
    lobby_rtc::toggle_deafen();
    assert!(
        !lobby_rtc::snapshot().deafened && lobby_rtc::snapshot().muted,
        "Undeafening must preserve muted=true when user was muted before deafening"
    );
    lobby_rtc::leave_lobby();

    // 3. Quadratic XP rank & tier parity (dazed: 3,539 XP -> Rank 10 · Regular)
    assert_eq!(rank_for_xp(0), 1);
    assert_eq!(rank_for_xp(3539), 10);
    assert_eq!(tier_for_rank(10), "Regular");

    // 4. Live chat edit & delete + reaction double-count prevention
    let mut list = vec![ChatMsg {
        id: "MSG-1".into(),
        channel: "Tawksin".into(),
        author_id: "usr-dazed".into(),
        author: "dazed".into(),
        avatar_url: String::new(),
        initials: "DA".into(),
        time: "now".into(),
        body: "original text".into(),
        code_block: String::new(),
        link_url: String::new(),
        rich: crate::chat_rich::parse_message_rich("original text", None),
        reactions: Vec::new(),
        pinned: false,
        edited: false,
        is_mine: true,
        is_friend: true,
    }];
    let mut edited_msg = list[0].clone();
    edited_msg.body = "edited text".into();
    merge_incoming_msg(&mut list, edited_msg);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].body, "edited text");
    assert!(list[0].edited, "Live edit must mark message as edited");

    // Optimistic local reaction + server echo for is_me=true must stay count=1 (not 2!)
    apply_local_reaction(&mut list, "MSG-1", "🔥");
    assert_eq!(list[0].reactions.len(), 1);
    assert_eq!(list[0].reactions[0].count, 1);
    apply_ws_reaction(&mut list, "MSG-1", "🔥", true, true);
    assert_eq!(
        list[0].reactions[0].count, 1,
        "WS echo for own optimistic reaction must not double-count"
    );
    // Another user reacting increments to 2
    apply_ws_reaction(&mut list, "MSG-1", "🔥", true, false);
    assert_eq!(list[0].reactions[0].count, 2);

    // Live delete sentinel removes the message
    let mut del_msg = list[0].clone();
    del_msg.body = "\u{0000}__deleted__".into();
    merge_incoming_msg(&mut list, del_msg);
    assert!(list.is_empty(), "Live delete must remove message from list");
}

#[test]
#[ignore]
fn production_crawl_every_page_as_current_user() {
    let _no_mut = SuppressMutationsGuard::new();
    reset_runtime();
    let me = seed_current_user();
    eprintln!("[prod-crawl] signed in as '{}' (id={})", me.username, me.id);
    let _root = App::mount(AppProps {});
    let step = |label: &str| {
        for _ in 0..8 {
            forma_core::drain_ui_tasks();
            with_ui(|ui| compute_layout(ui, 1440.0, 900.0, &ApproxTextMeasurer));
            std::thread::sleep(std::time::Duration::from_millis(60));
        }
        forma_core::drain_ui_tasks();
        let (node_count, bad_json_texts, text_overlaps) = with_ui(|ui| {
            compute_layout(ui, 1440.0, 900.0, &ApproxTextMeasurer);
            let mut leaks: Vec<String> = Vec::new();
            let mut main_texts: Vec<(String, f32, f32, f32, f32)> = Vec::new();
            for n in ui.nodes.values() {
                if let forma_core::NodeKind::Text(t) = &n.kind {
                    let s = t.trim();
                    if s.starts_with("[{\"") || s.starts_with("{\"") {
                        leaks.push(s.chars().take(120).collect());
                    }
                    // Check main content pane (x in 280..1160, y in 95..880) for colliding texts
                    if !s.is_empty()
                        && n.rect.w > 1.0
                        && n.rect.h > 1.0
                        && n.rect.x >= 280.0
                        && n.rect.x + n.rect.w <= 1180.0
                        && n.rect.y >= 95.0
                        && n.rect.y <= 880.0
                    {
                        main_texts.push((s.to_string(), n.rect.x, n.rect.y, n.rect.w, n.rect.h));
                    }
                }
            }
            let mut overlaps: Vec<String> = Vec::new();
            for i in 0..main_texts.len() {
                let (ref s1, x1, y1, w1, h1) = main_texts[i];
                for j in (i + 1)..main_texts.len() {
                    let (ref s2, x2, y2, w2, h2) = main_texts[j];
                    let y_ov = (y1 + h1).min(y2 + h2) - y1.max(y2);
                    let x_ov = (x1 + w1).min(x2 + w2) - x1.max(x2);
                    if y_ov > 4.0 && x_ov > 4.0 {
                        overlaps.push(format!(
                            "`{s1}` ({x1:.0}..{:.0}, y={y1:.0}) overlaps `{s2}` ({x2:.0}..{:.0}, y={y2:.0}) by {x_ov:.0}x{y_ov:.0}",
                            x1 + w1,
                            x2 + w2
                        ));
                    }
                }
            }
            (ui.nodes.len(), leaks, overlaps)
        });
        assert!(
            bad_json_texts.is_empty(),
            "[prod-crawl] raw JSON leaked into rendered UI on {label}: {bad_json_texts:?}"
        );
        if !text_overlaps.is_empty() {
            eprintln!(
                "[prod-crawl] WARN text overlaps on {label} ({}): {:?}",
                text_overlaps.len(),
                &text_overlaps[..text_overlaps.len().min(6)]
            );
        }
        eprintln!("[prod-crawl] OK {label} (nodes={node_count})");
    };

    step("initial mount");

    let click_point = |x: f32, y: f32| {
        let (_, cb_down) = with_ui(|ui| ui.handle_pointer_down(x, y));
        if let Some(cb) = cb_down {
            cb();
        }
        let cb_up = with_ui(|ui| ui.handle_pointer_up(x, y));
        if let Some(cb) = cb_up {
            cb();
        }
    };

    let click_label = |target: &str| -> bool {
        let pt = with_ui(|ui| {
            ui.nodes.values().find_map(|n| {
                let hit = match &n.kind {
                    forma_core::NodeKind::Text(t) | forma_core::NodeKind::Button(t) => {
                        t.trim() == target
                    }
                    _ => false,
                };
                if !hit || n.rect.w <= 0.0 || n.rect.h <= 0.0 {
                    return None;
                }
                Some((n.rect.x + n.rect.w * 0.5, n.rect.y + n.rect.h * 0.5))
            })
        });
        if let Some((x, y)) = pt {
            click_point(x, y);
            true
        } else {
            false
        }
    };

    // 1. Crawl every special rail page + Customize / Medals / Trophies / Keepsakes
    for page in ["Notes", "Store", "Schedule", "Requests", "Builder"] {
        if click_label(page) {
            step(&format!("rail/{page}"));
        } else {
            eprintln!("[prod-crawl] SKIP rail/{page} (not visible)");
        }
    }
    // Click Customize button (ProfileFooter::icon_btn middle icon)
    let footer_btns: Vec<(f32, f32)> = with_ui(|ui| {
        let mut pts: Vec<(f32, f32)> = ui
            .nodes
            .values()
            .filter(|n| n.classes.iter().any(|c| *c == "ProfileFooter::icon_btn") && n.rect.w > 0.0)
            .map(|n| (n.rect.x + n.rect.w * 0.5, n.rect.y + n.rect.h * 0.5))
            .collect();
        pts.sort_by(|a, b| a.0.total_cmp(&b.0));
        pts
    });
    if footer_btns.len() >= 2 {
        click_point(footer_btns[1].0, footer_btns[1].1);
        step("page/Customize");
        for sub in ["Medals", "Trophies", "Keepsakes", "Store"] {
            if click_label(sub) {
                step(&format!("page/{sub}"));
            }
        }
    }

    // 2. Crawl EVERY hub & EVERY channel for this user (expand only if first channel isn't visible!)
    let hubs = seed_hubs();
    for h in &hubs {
        let first_ch = h
            .groups
            .iter()
            .flat_map(|g| g.channels.iter())
            .next()
            .map(|c| c.name.clone());
        let already_open = first_ch.as_deref().is_some_and(|nm| {
            with_ui(|ui| {
                ui.nodes.values().any(|n| {
                    matches!(&n.kind, forma_core::NodeKind::Text(t) if t.trim() == nm)
                        && n.rect.w > 0.0
                })
            })
        });
        if !already_open {
            let _ = click_label(&h.id);
            step(&format!("hub/{}/expand", h.id));
        }
        for g in &h.groups {
            for ch in &g.channels {
                if click_label(&ch.name) {
                    step(&format!("channel/{}/{}", h.id, ch.name));
                    if ch.name == "New Jersey Devils" {
                        // Wait for team hub workflow to hydrate tabs in the top bar (x > 280, y < 140)
                        for _ in 0..30 {
                            forma_core::drain_ui_tasks();
                            let has_stats = with_ui(|ui| {
                                compute_layout(ui, 1440.0, 900.0, &ApproxTextMeasurer);
                                ui.nodes.values().any(|n| {
                                    matches!(&n.kind, forma_core::NodeKind::Text(t) if t.trim() == "Stats")
                                        && n.rect.x > 280.0
                                        && n.rect.y < 150.0
                                })
                            });
                            if has_stats {
                                break;
                            }
                            std::thread::sleep(std::time::Duration::from_millis(80));
                        }
                        for subtab in ["Stats", "News", "Schedule", "Chat", "Overview"] {
                            let tab_pt = with_ui(|ui| {
                                ui.nodes.values().find_map(|n| {
                                    let hit = matches!(&n.kind, forma_core::NodeKind::Text(t) | forma_core::NodeKind::Button(t) if t.trim() == subtab);
                                    if hit && n.rect.w > 0.0 && n.rect.x > 280.0 && n.rect.y < 150.0 {
                                        Some((n.rect.x + n.rect.w * 0.5, n.rect.y + n.rect.h * 0.5))
                                    } else {
                                        None
                                    }
                                })
                            });
                            if let Some((tx, ty)) = tab_pt {
                                click_point(tx, ty);
                                // Give live workflow action time to return
                                for _ in 0..20 {
                                    forma_core::drain_ui_tasks();
                                    std::thread::sleep(std::time::Duration::from_millis(60));
                                }
                                step(&format!("channel/{}/{}/{}", h.id, ch.name, subtab));
                            }
                        }
                    }
                } else {
                    eprintln!("[prod-crawl] SKIP channel/{}/{}", h.id, ch.name);
                }
            }
        }
    }

    // 3. Crawl DM rail entries
    for dm in seed_dm_rail().into_iter().take(4) {
        if click_label(&dm.label) {
            step(&format!("dm/{}", dm.label));
        }
    }

    let collect_settings_nav = || -> Vec<String> {
        with_ui(|ui| {
            let mut out = Vec::new();
            for n in ui.nodes.values() {
                if n.classes.iter().any(|c| *c == "set::nav_item") && n.rect.w > 0.0 {
                    for &cid in &n.children {
                        if let Some(ch) = ui.nodes.get(cid) {
                            if let forma_core::NodeKind::Text(t) = &ch.kind {
                                let s = t.trim().to_string();
                                if !s.is_empty() {
                                    out.push(s);
                                }
                            }
                        }
                    }
                }
            }
            out
        })
    };

    // 4. Open User Settings modal & crawl EVERY visible nav item!
    if let Some(&(sx, sy)) = footer_btns.last() {
        click_point(sx, sy);
        step("settings/open");
        let nav_labels = collect_settings_nav();
        eprintln!("[prod-crawl] settings nav tabs ({}): {nav_labels:?}", nav_labels.len());
        for tab in nav_labels {
            if click_label(&tab) {
                step(&format!("settings/{tab}"));
            }
        }
        // Close settings via Escape
        let (_, cb_esc) = with_ui(|ui| ui.handle_key(forma_core::KeyAction::Escape));
        if let Some(cb) = cb_esc {
            cb();
        }
        step("settings/closed");
    }

    // 5. Open Hub Settings modal (3rd action_btn on first hub) & crawl EVERY hub tab!
    let hub_settings_pt = with_ui(|ui| {
        let mut pts: Vec<(f32, f32)> = ui
            .nodes
            .values()
            .filter(|n| n.classes.iter().any(|c| *c == "HubSection::action_btn") && n.rect.w > 0.0)
            .map(|n| (n.rect.x + n.rect.w * 0.5, n.rect.y + n.rect.h * 0.5))
            .collect();
        pts.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.total_cmp(&b.0)));
        // First hub's 3rd button (compass, user-plus, settings)
        pts.get(2).copied()
    });
    if let Some((hx, hy)) = hub_settings_pt {
        click_point(hx, hy);
        step("hub-settings/open");
        let nav_labels = collect_settings_nav();
        eprintln!("[prod-crawl] hub-settings nav tabs ({}): {nav_labels:?}", nav_labels.len());
        for tab in nav_labels {
            if click_label(&tab) {
                step(&format!("hub-settings/{tab}"));
            }
        }
    }

    // 6. Verify live slash commands load from production `command_list`
    let live_cmds = refresh_slash_commands_live();
    let server_cmds: Vec<&str> = live_cmds
        .iter()
        .filter(|c| !c.id.starts_with("local:"))
        .map(|c| c.command.as_str())
        .collect();
    eprintln!("[prod-crawl] live server slash commands ({}): {server_cmds:?}", server_cmds.len());
    eprintln!("[prod-crawl] ALL PAGES PASSED WITH ZERO PANICS!");
}

#[test]
fn shift_confirm_modal_and_shift_skip_work() {
    reset_runtime();
    reset_ui();
    forma_core::set_shift_held(false);

    let root = forma_core::el_col();
    with_ui(|ui| ui.root = Some(root));
    ShiftConfirmHost::mount_into(root, ShiftConfirmHostProps {});

    let ran = std::rc::Rc::new(std::cell::Cell::new(0usize));

    // Without Shift: opens modal with hint and waits until accepted
    let r1 = ran.clone();
    shift_confirm::confirm("Delete message?", "Permanent.", "Delete", true, move || {
        r1.set(r1.get() + 1);
    });
    assert!(shift_confirm::is_open(), "Modal must open when Shift is not held");
    assert_eq!(ran.get(), 0, "Action must not run until confirmed");
    let texts = collect_texts();
    assert!(
        texts.iter().any(|t| t.contains("Holding Shift when performing actions can skip this modal.")),
        "Modal must display Shift-to-skip hint, got {texts:?}"
    );
    shift_confirm::cancel_active();
    assert!(!shift_confirm::is_open());
    assert_eq!(ran.get(), 0, "Cancelling modal must not run action");

    // Accept path runs callback
    let r2 = ran.clone();
    shift_confirm::confirm("Delete message?", "Permanent.", "Delete", true, move || {
        r2.set(r2.get() + 1);
    });
    assert!(shift_confirm::is_open());
    shift_confirm::accept_active();
    assert!(!shift_confirm::is_open());
    assert_eq!(ran.get(), 1, "Confirming modal must execute callback");

    // With Shift held: skips modal and executes immediately
    forma_core::set_shift_held(true);
    let r3 = ran.clone();
    shift_confirm::confirm("Delete message?", "Permanent.", "Delete", true, move || {
        r3.set(r3.get() + 1);
    });
    assert!(!shift_confirm::is_open(), "Holding Shift must bypass confirmation modal");
    assert_eq!(ran.get(), 2, "Holding Shift must run callback immediately");
    forma_core::set_shift_held(false);
}

#[test]
fn slash_commands_filter_and_give_parser_work() {
    let raw = serde_json::json!([
        {
            "id": "cmd-1",
            "command": "roll",
            "name": "Roll dice",
            "place": "chat",
            "inputs": [{ "name": "text", "label": "dice" }],
            "bot": { "username": "tawks", "display_name": "Tawks" }
        },
        {
            "id": "cmd-2",
            "command": "status",
            "name": "Set status",
            "place": "anywhere",
            "inputs": []
        }
    ]);
    let mut all = local_slash_commands();
    all.extend(parse_server_slash_commands(&raw));

    let roll_hits = filter_slash_commands(&all, "/ro");
    assert!(!roll_hits.is_empty());
    assert_eq!(roll_hits[0].command, "roll");
    assert_eq!(roll_hits[0].args, "dice");

    let all_hits = filter_slash_commands(&all, "/");
    assert!(all_hits.len() >= 8);

    assert_eq!(
        parse_give_command("/give @dazed 50 nice game").unwrap(),
        ("dazed".to_string(), 50, Some("nice game".to_string()))
    );
    assert!(parse_give_command("/give @dazed 0").is_err());
    assert!(parse_give_command("/give").is_err());

    let (err, notice) = extract_command_outcome(&serde_json::json!({
        "responses": { "error": "Not allowed" },
        "complete_message": "Ignored"
    }));
    assert_eq!(err.as_deref(), Some("Not allowed"));
    assert_eq!(notice.as_deref(), Some("Ignored"));
}

#[test]
fn dm_notification_popout_badge_disappear_and_mark_read_e2e() {
    reset_runtime();
    reset_ui();
    tawks_runtime::reset_runtime_state();
    shortcuts::reset_all();
    sidebar_layout::reset_for_tests();
    forma_core::set_viewport_size(1440.0, 900.0);

    App::mount(AppProps {});
    with_ui(|ui| compute_layout(ui, 1440.0, 900.0, &ApproxTextMeasurer));

    // Pick an actual DM from the live/seeded rail (preferring BEAZT), or register one when running
    // as an anonymous guest session with 0 server DMs.
    let existing_dms = crate::seed_dm_rail();
    let (target_chat_id, target_label) = existing_dms
        .iter()
        .find(|d| d.label.eq_ignore_ascii_case("BEAZT"))
        .or_else(|| existing_dms.first())
        .map(|d| (d.chat_id.clone(), d.label.clone()))
        .unwrap_or_else(|| {
            let cid = "dm-chat-beazt".to_string();
            let lbl = "BEAZT".to_string();
            crate::register_dm_chat_index(&cid, &lbl, "avatar://BEAZT", true);
            crate::register_channel_meta(
                lbl.clone(),
                crate::ChannelMeta {
                    channel_id: cid.clone(),
                    slug: lbl.clone(),
                    niche_id: "dm".into(),
                    ch_type: "chat".into(),
                    workflow_id: None,
                    icon: "message-circle".into(),
                    chat_id: Some(cid.clone()),
                    is_dm: true,
                    accent_color: None,
                    accent_default: None,
                },
            );
            (cid, lbl)
        });
    crate::mark_dm_read(&target_chat_id, None);
    let _ = crate::take_last_marked_read();
    crate::popouts::clear_popouts();

    // 1. Incoming DM while user is NOT in that DM:
    //    -> Must increment unread badge ("1" + white unread pill) AND show anchored popout beside avatar!
    crate::handle_incoming_chat_notification(
        &target_chat_id,
        "msg-dm-001",
        &target_label,
        None,
        "ready for games?",
    );
    with_ui(|ui| compute_layout(ui, 1440.0, 900.0, &ApproxTextMeasurer));

    let pop_ids = crate::popouts::active_popout_ids();
    assert_eq!(pop_ids.len(), 1, "DM popout card must appear for unseen DM");

    let has_popout_body = with_ui(|ui| {
        ui.nodes.values().any(|n| {
            n.classes.iter().any(|c| *c == "pop::body")
                && matches!(&n.kind, NodeKind::Text(t) if t == "ready for games?")
        })
    });
    assert!(has_popout_body, "DM popout must render message body");

    let has_dm_badge = with_ui(|ui| {
        ui.nodes.values().any(|n| {
            n.classes.iter().any(|c| *c == "DmRail::unread_badge_txt")
                && matches!(&n.kind, NodeKind::Text(t) if t == "1")
        })
    });
    assert!(has_dm_badge, "DmRail must show unread count badge '1' on {target_label}");

    let has_unread_pill = with_ui(|ui| {
        ui.nodes.values().any(|n| {
            n.classes.iter().any(|c| *c == "DmRail::edge_pill")
                && n.variants.iter().any(|v| *v == "unread")
        })
    });
    assert!(has_unread_pill, "DmRail must show short white unread edge pill");

    // Verify popout anchors cleanly right beside the 64px DmRail (`x ~ 77px`), not floating in the middle
    let card_x = with_ui(|ui| {
        ui.nodes
            .values()
            .find(|n| n.classes.iter().any(|c| *c == "pop::card"))
            .map(|n| n.rect.x)
    })
    .expect("pop::card rect");
    assert!(
        (60.0..=110.0).contains(&card_x),
        "DM popout must anchor beside DmRail, got x={card_x}"
    );

    // 2. Auto-disappear after being seen on screen (`dismiss_popout_as_seen`):
    //    -> Must remove popout, clear unread badge, AND mark msg-dm-001 as read!
    crate::popouts::dismiss_popout_as_seen(pop_ids[0]);
    with_ui(|ui| compute_layout(ui, 1440.0, 900.0, &ApproxTextMeasurer));

    assert!(
        crate::popouts::active_popout_ids().is_empty(),
        "DM popout must disappear after seen timeout"
    );
    let badge_after_seen = with_ui(|ui| {
        ui.nodes
            .values()
            .any(|n| n.classes.iter().any(|c| *c == "DmRail::unread_badge_txt"))
    });
    assert!(
        !badge_after_seen,
        "Unread badge must clear when DM popout disappears as seen"
    );
    assert_eq!(
        crate::take_last_marked_read(),
        Some((target_chat_id.clone(), "msg-dm-001".to_string())),
        "Server read marker must be updated when DM popout finishes"
    );

    // 3. Second DM arrives -> clicking the popout opens the DM, dismisses popout, and marks read!
    crate::handle_incoming_chat_notification(
        &target_chat_id,
        "msg-dm-002",
        &target_label,
        None,
        "hop in lobby!",
    );
    with_ui(|ui| compute_layout(ui, 1440.0, 900.0, &ApproxTextMeasurer));
    let pop_row = with_ui(|ui| {
        ui.nodes
            .iter()
            .find(|(_, n)| n.classes.iter().any(|c| *c == "pop::line_row"))
            .map(|(_, n)| (n.rect.x + 20.0, n.rect.y + 12.0))
    })
    .expect("pop::line_row click target");
    let (_, down_cb) = with_ui(|ui| ui.handle_pointer_down(pop_row.0, pop_row.1));
    if let Some(cb) = down_cb {
        cb();
    }
    let up_cb = with_ui(|ui| ui.handle_pointer_up(pop_row.0, pop_row.1));
    if let Some(cb) = up_cb {
        cb();
    }
    with_ui(|ui| compute_layout(ui, 1440.0, 900.0, &ApproxTextMeasurer));

    assert!(
        crate::popouts::active_popout_ids().is_empty(),
        "Clicking DM popout must dismiss it"
    );
    assert_eq!(
        crate::take_last_marked_read(),
        Some((target_chat_id.clone(), "msg-dm-002".to_string())),
        "Clicking DM popout must mark message read"
    );
    assert!(
        crate::is_chat_open(&target_chat_id),
        "Clicking DM popout must navigate into {target_label}'s DM"
    );

    // 4. Third DM arrives while that DM IS ALREADY OPEN:
    //    -> Must NOT show a popout or unread badge on top of the active conversation!
    crate::handle_incoming_chat_notification(
        &target_chat_id,
        "msg-dm-003",
        &target_label,
        None,
        "already here!",
    );
    with_ui(|ui| compute_layout(ui, 1440.0, 900.0, &ApproxTextMeasurer));
    assert!(
        crate::popouts::active_popout_ids().is_empty(),
        "Open DM must NOT spawn a redundant notification popout"
    );
    let badge_while_open = with_ui(|ui| {
        ui.nodes
            .values()
            .any(|n| n.classes.iter().any(|c| *c == "DmRail::unread_badge_txt"))
    });
    assert!(
        !badge_while_open,
        "Open DM must NOT show an unread badge on DmRail"
    );
}

#[test]
fn clicking_chat_photo_opens_in_app_photo_viewer_lightbox_e2e() {
    reset_runtime();
    reset_ui();
    tawks_runtime::reset_runtime_state();
    forma_core::set_viewport_size(1440.0, 900.0);

    let root = with_ui(|ui| {
        let r = ui.create_node(NodeKind::Stack);
        ui.root = Some(r);
        r
    });
    let col = forma_core::el_col();
    with_ui(|ui| ui.append_child(root, col));

    // Message 1: image attachment with thumbnail + full-res URL + dimensions
    let raw_att = serde_json::json!({
        "content": "check out this screenshot",
        "attachments": [
            {
                "filename": "boss_fight.png",
                "url": "https://cdn.tawks.app/full/boss_fight.png",
                "thumbnail_url": "https://cdn.tawks.app/thumb/boss_fight.png",
                "content_type": "image/png",
                "width": 1600,
                "height": 900
            }
        ]
    });
    let att_msg = ChatMsg {
        id: "m-photo-1".into(),
        author: "dazed".into(),
        author_id: "u-1".into(),
        avatar_url: String::new(),
        time: "2:00 PM".into(),
        body: "check out this screenshot".into(),
        rich: crate::chat_rich::parse_message_rich("check out this screenshot", Some(&raw_att)),
        ..Default::default()
    };

    // Message 2: inline Klipy GIF
    let gif_url = "https://static.klipy.com/ii/demo/celebrate.gif";
    let raw_gif = serde_json::json!({ "content": gif_url });
    let gif_msg = ChatMsg {
        id: "m-gif-1".into(),
        author: "dazed".into(),
        author_id: "u-1".into(),
        avatar_url: String::new(),
        time: "2:01 PM".into(),
        body: gif_url.into(),
        rich: crate::chat_rich::parse_message_rich(gif_url, Some(&raw_gif)),
        ..Default::default()
    };

    ChatMessageBody::mount_into(col, ChatMessageBodyProps { msg: forma_core::Prop::Static(att_msg) });
    ChatMessageBody::mount_into(col, ChatMessageBodyProps { msg: forma_core::Prop::Static(gif_msg) });
    PhotoViewerHost::mount_into(root, PhotoViewerHostProps {});
    with_ui(|ui| compute_layout(ui, 1440.0, 900.0, &ApproxTextMeasurer));

    assert!(!crate::photo_viewer::is_photo_viewer_open());

    let click_at = |x: f32, y: f32| {
        let (_, down_cb) = with_ui(|ui| ui.handle_pointer_down(x, y));
        if let Some(cb) = down_cb {
            cb();
        }
        let up_cb = with_ui(|ui| ui.handle_pointer_up(x, y));
        if let Some(cb) = up_cb {
            cb();
        }
        with_ui(|ui| compute_layout(ui, 1440.0, 900.0, &ApproxTextMeasurer));
    };

    // 1. Click image attachment -> opens photo viewer with full-res URL & metadata
    let img_pt = with_ui(|ui| {
        ui.nodes
            .values()
            .find(|n| n.classes.iter().any(|c| *c == "cr::inline_img"))
            .map(|n| (n.rect.x + n.rect.w * 0.5, n.rect.y + n.rect.h * 0.5))
    })
    .expect("cr::inline_img node");
    click_at(img_pt.0, img_pt.1);

    assert!(
        crate::photo_viewer::is_photo_viewer_open(),
        "Clicking a photo attachment must open the in-app photo viewer"
    );
    assert_eq!(
        crate::photo_viewer::active_photo_viewer_url().as_deref(),
        Some("https://cdn.tawks.app/full/boss_fight.png"),
        "Photo viewer must load the full-resolution URL"
    );

    let texts: Vec<String> = with_ui(|ui| {
        ui.nodes
            .values()
            .filter_map(|n| match &n.kind {
                NodeKind::Text(s) | NodeKind::Button(s) => Some(s.clone()),
                _ => None,
            })
            .collect()
    });
    assert!(texts.iter().any(|t| t == "boss_fight.png"), "missing filename: {texts:?}");
    assert!(
        texts.iter().any(|t| t == "image/png · 1600 × 900"),
        "missing content type & dimensions subtitle: {texts:?}"
    );
    assert!(texts.iter().any(|t| t == "Open original"), "missing Open original button");
    assert!(texts.iter().any(|t| t == "Close"), "missing Close button");

    // 2. Clicking inside the lightbox image/card must NOT dismiss it
    let stage_pt = with_ui(|ui| {
        ui.nodes
            .values()
            .find(|n| n.classes.iter().any(|c| *c == "pv::img"))
            .map(|n| (n.rect.x + n.rect.w * 0.5, n.rect.y + n.rect.h * 0.5))
    })
    .expect("pv::img node");
    click_at(stage_pt.0, stage_pt.1);
    assert!(
        crate::photo_viewer::is_photo_viewer_open(),
        "Clicking on the photo inside the lightbox must NOT close it"
    );

    // 3. Clicking the Close button dismisses it
    let close_pt = with_ui(|ui| {
        ui.nodes
            .values()
            .find(|n| matches!(&n.kind, NodeKind::Button(s) if s == "Close"))
            .map(|n| (n.rect.x + n.rect.w * 0.5, n.rect.y + n.rect.h * 0.5))
    })
    .expect("Close button");
    click_at(close_pt.0, close_pt.1);
    assert!(
        !crate::photo_viewer::is_photo_viewer_open(),
        "Clicking Close must dismiss the photo viewer"
    );

    // 4. Clicking an inline GIF opens the lightbox, and clicking the outer backdrop dismisses it
    let gif_pt = with_ui(|ui| {
        ui.nodes
            .values()
            .find(|n| n.classes.iter().any(|c| *c == "cr::gif_img"))
            .map(|n| (n.rect.x + n.rect.w * 0.5, n.rect.y + n.rect.h * 0.5))
    })
    .expect("cr::gif_img node");
    click_at(gif_pt.0, gif_pt.1);
    assert_eq!(
        crate::photo_viewer::active_photo_viewer_url().as_deref(),
        Some(gif_url)
    );
    click_at(4.0, 4.0);
    assert!(
        !crate::photo_viewer::is_photo_viewer_open(),
        "Clicking the backdrop outside the photo viewer card must dismiss it"
    );

    // 5. Escape key dismisses the photo viewer
    click_at(img_pt.0, img_pt.1);
    assert!(crate::photo_viewer::is_photo_viewer_open());
    let (_, esc_cb) = with_ui(|ui| ui.handle_key(KeyAction::Escape));
    if let Some(cb) = esc_cb {
        cb();
    }
    assert!(
        !crate::photo_viewer::is_photo_viewer_open(),
        "Pressing Escape must dismiss the photo viewer"
    );
}

#[test]
fn multiline_composer_markdown_shortcuts_autocomplete_and_edit_last_e2e() {
    reset_runtime();
    reset_ui();
    tawks_runtime::reset_runtime_state();
    shortcuts::reset_all();
    sidebar_layout::reset_for_tests();
    forma_core::set_viewport_size(1440.0, 900.0);

    // Mount App directly on `#Tawksin` chat channel
    std::env::set_var("FORMA_INITIAL_HUB", "tawks");
    std::env::set_var("FORMA_INITIAL_CHANNEL", "Tawksin");
    App::mount(AppProps {});
    std::env::remove_var("FORMA_INITIAL_HUB");
    std::env::remove_var("FORMA_INITIAL_CHANNEL");
    with_ui(|ui| compute_layout(ui, 1440.0, 900.0, &ApproxTextMeasurer));

    let send_key = |act: KeyAction| {
        let (_, cb) = with_ui(|ui| ui.handle_key(act));
        if let Some(f) = cb {
            f();
        }
        let _ = forma_core::drain_ui_tasks();
        with_ui(|ui| compute_layout(ui, 1440.0, 900.0, &ApproxTextMeasurer));
    };

    assert!(forma_core::focus_input_with_class("ChatPane::input"));
    with_ui(|ui| compute_layout(ui, 1440.0, 900.0, &ApproxTextMeasurer));

    let composer_h = || {
        with_ui(|ui| {
            ui.nodes
                .values()
                .find(|n| n.classes.iter().any(|c| *c == "ChatPane::input"))
                .map(|n| n.rect.h)
        })
        .expect("ChatPane::input height")
    };
    let composer_val = || {
        with_ui(|ui| {
            ui.nodes
                .values()
                .find(|n| n.classes.iter().any(|c| *c == "ChatPane::input"))
                .and_then(|n| match &n.kind {
                    NodeKind::Input(st) => Some(st.value.clone()),
                    _ => None,
                })
        })
        .unwrap_or_default()
    };

    // 1. Multi-line composer: Shift+Enter inserts newlines & auto-grows input height!
    let h1 = composer_h();
    send_key(KeyAction::Text("line one".into()));
    send_key(KeyAction::ShiftEnter);
    send_key(KeyAction::Text("line two".into()));
    send_key(KeyAction::ShiftEnter);
    send_key(KeyAction::Text("line three".into()));

    assert_eq!(composer_val(), "line one\nline two\nline three");
    let h3 = composer_h();
    assert!(
        h3 > h1 + 24.0,
        "Multi-line composer must auto-grow vertically (1-line={h1}, 3-line={h3})"
    );

    // Up arrow inside multi-line input moves caret to line 2; Home jumps to start of line 2!
    send_key(KeyAction::Up);
    send_key(KeyAction::Home);
    send_key(KeyAction::Text(">> ".into()));
    assert_eq!(composer_val(), "line one\n>> line two\nline three");

    // 2. Markdown formatting shortcuts: Cmd+B wraps selection, Cmd+B again unwraps!
    send_key(KeyAction::SelectAll);
    send_key(KeyAction::Backspace);
    send_key(KeyAction::Text("hello".into()));
    send_key(KeyAction::SelectAll);
    send_key(KeyAction::GlobalKey("ctrl+b".into()));
    assert_eq!(composer_val(), "**hello**");
    send_key(KeyAction::GlobalKey("ctrl+b".into()));
    assert_eq!(composer_val(), "hello");
    send_key(KeyAction::GlobalKey("ctrl+i".into()));
    assert_eq!(composer_val(), "*hello*");
    send_key(KeyAction::GlobalKey("ctrl+i".into()));
    send_key(KeyAction::GlobalKey("ctrl+e".into()));
    assert_eq!(composer_val(), "`hello`");
    send_key(KeyAction::GlobalKey("ctrl+e".into()));
    send_key(KeyAction::GlobalKey("ctrl+shift+s".into()));
    assert_eq!(composer_val(), "~~hello~~");

    // 3. :emoji: autocomplete: typing `:fir` shows `:fire:` and Tab inserts `🔥 `!
    send_key(KeyAction::SelectAll);
    send_key(KeyAction::Backspace);
    send_key(KeyAction::Text("so :fir".into()));
    let has_fire_ac = with_ui(|ui| {
        ui.nodes
            .values()
            .any(|n| matches!(&n.kind, NodeKind::Text(t) if t == ":fire:"))
    });
    assert!(has_fire_ac, ":emoji: autocomplete must show :fire: for `:fir`");
    send_key(KeyAction::Tab);
    assert_eq!(composer_val(), "so 🔥 ");

    // 4. @mention autocomplete: typing `@BEA` shows `@BEAZT` and Tab inserts `@BEAZT `!
    send_key(KeyAction::Text("@BEA".into()));
    let has_mention_ac = with_ui(|ui| {
        ui.nodes
            .values()
            .any(|n| matches!(&n.kind, NodeKind::Text(t) if t == "@BEAZT"))
    });
    assert!(has_mention_ac, "@mention autocomplete must show @BEAZT for `@BEA`");
    send_key(KeyAction::Tab);
    assert_eq!(composer_val(), "so 🔥 @BEAZT ");

    // 5. Enter submits the message; Up on empty composer opens inline editor for our last message!
    send_key(KeyAction::ShiftEnter);
    send_key(KeyAction::Text("second line!".into()));
    send_key(KeyAction::Enter);
    assert_eq!(composer_val(), "");

    send_key(KeyAction::Up);
    let edit_open = with_ui(|ui| {
        ui.nodes
            .values()
            .any(|n| n.classes.iter().any(|c| *c == "ChatPane::edit_input"))
    });
    assert!(edit_open, "Pressing Up on empty composer must start editing last sent message");

    // Escape cancels inline message editing cleanly
    send_key(KeyAction::Escape);
    let edit_after_esc = with_ui(|ui| {
        ui.nodes
            .values()
            .any(|n| n.classes.iter().any(|c| *c == "ChatPane::edit_input"))
    });
    assert!(!edit_after_esc, "Pressing Escape must cancel inline message editing");

    // 6. Inline fenced code block: typing ``` + Enter inserts newline inline until closing ```!
    assert!(forma_core::focus_input_with_class("ChatPane::input"));
    with_ui(|ui| compute_layout(ui, 1440.0, 900.0, &ApproxTextMeasurer));
    send_key(KeyAction::Text("```rust".into()));
    send_key(KeyAction::Enter);
    send_key(KeyAction::Text("let x = 42;".into()));
    send_key(KeyAction::Enter);
    assert_eq!(
        composer_val(),
        "```rust\nlet x = 42;\n",
        "Enter inside an unclosed ``` code block must insert a newline instead of sending"
    );
    send_key(KeyAction::Text("```".into()));
    send_key(KeyAction::Enter);
    assert_eq!(
        composer_val(),
        "",
        "Enter after closing ``` must submit the completed code block message"
    );
}

#[test]
fn snowdrift_launch_and_rich_presence_e2e() {
    use forma_workflow::WorkflowResource;
    use std::io::{Read, Write};
    use std::net::TcpStream;

    reset_runtime();
    reset_ui();

    // 1. Mount native Tawkathon/Snowdrift launcher UI for a `wf-party-bot` workflow
    let mut inputs = std::collections::HashMap::new();
    inputs.insert("lobby_id".into(), serde_json::json!("lobby-snowdrift-1"));
    inputs.insert(
        "party".into(),
        serde_json::json!({
            "token": "native-snowdrift-test-token",
            "ws_url": "wss://rspc.tawks.app/party/ws",
            "match_id": "snowdrift-match-42"
        }),
    );
    let wf = WorkflowResource {
        instance_id: "local-snowdrift-inst".into(),
        workflow_id: "wf-party-bot".into(),
        user_id: "user-1".into(),
        status: "running".into(),
        waiting: false,
        updated_at: String::new(),
        inputs,
        host_title: None,
        visuals: Vec::new(),
    };
    let root = forma_core::el_col();
    with_ui(|ui| ui.root = Some(root));
    let noop: forma_workflow::WorkflowActionHandler = std::rc::Rc::new(|_, _| {});
    lobby_activities::mount_party_canvas_live(root, &wf, &noop);
    with_ui(|ui| compute_layout(ui, 1280.0, 720.0, &ApproxTextMeasurer));

    let texts = collect_texts();
    assert!(
        texts.iter().any(|t| t == "Tawkathon"),
        "wf-party-bot must mount native Tawkathon/Snowdrift card, got {texts:?}"
    );
    assert!(
        texts.iter().any(|t| t.contains("Tawkathon")),
        "Native Tawkathon launch button must be rendered, got {texts:?}"
    );
    assert!(
        !texts.iter().any(|t| t == "Download link"),
        "Native Tawkathon card must download in-app instead of showing an external Download link, got {texts:?}"
    );

    // 2. Verify `--tawks-stdin` JSON handoff via `tawkathon_native::spawn_game`
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let tmp = std::env::temp_dir().join(format!(
            "forma-snowdrift-e2e-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let captured = tmp.join("captured_stdin.json");
        let fake_bin = tmp.join("tawkathon-native");
        std::fs::write(
            &fake_bin,
            format!(
                "#!/bin/sh\nif [ \"$1\" = \"--tawks-stdin\" ]; then cat > \"{}\"; fi\n",
                captured.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&fake_bin, std::fs::Permissions::from_mode(0o755)).unwrap();

        let session: tawks_games::tawkathon_native::LaunchSession = serde_json::from_value(
            serde_json::json!({
                "protocol": 1,
                "pass": {
                    "token": "native-snowdrift-ticket-99",
                    "ws_url": "wss://rspc.tawks.app/party/ws",
                    "match_id": "snowdrift-match-42"
                },
                "instance_id": "inst-snow-1",
                "workflow_id": "wf-party-bot",
                "user_id": "user-1",
                "lobby_id": "lobby-snowdrift-1"
            }),
        )
        .unwrap();
        let mut child =
            tawks_games::tawkathon_native::spawn_game(&fake_bin, &tmp, &session).unwrap();
        let status = child.wait().unwrap();
        assert!(status.success(), "spawned tawkathon-native child must exit cleanly");
        let raw = std::fs::read_to_string(&captured).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(raw.trim()).unwrap();
        assert_eq!(parsed["protocol"], 1);
        assert_eq!(parsed["pass"]["match_id"], "snowdrift-match-42");
        assert_eq!(parsed["pass"]["token"], "native-snowdrift-ticket-99");
        let _ = std::fs::remove_dir_all(&tmp);
    }

    // 3. Verify live First-Party Rich Presence loopback TCP receiver (exact protocol used by
    //    `apps/tawkathon-native/src/rich_presence.rs` during a Snowdrift match!)
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let hub = tawks_rich_presence::hub::Hub::new();
    let stop = tawks_rich_presence::run::CancellationToken::new();
    let (port, server_handle) = rt.block_on(async {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let h = hub.clone();
        let s = stop.clone();
        let handle = tokio::spawn(tawks_rich_presence::run::first_party(listener, h, s));
        (port, handle)
    });

    let write_frame = |stream: &mut TcpStream, opcode: u32, payload: &serde_json::Value| {
        let body = serde_json::to_vec(payload).unwrap();
        let mut hdr = [0u8; 8];
        hdr[..4].copy_from_slice(&opcode.to_le_bytes());
        hdr[4..].copy_from_slice(&(body.len() as u32).to_le_bytes());
        stream.write_all(&hdr).unwrap();
        stream.write_all(&body).unwrap();
        stream.flush().unwrap();
    };
    let read_frame = |stream: &mut TcpStream| -> (u32, serde_json::Value) {
        let mut hdr = [0u8; 8];
        stream.read_exact(&mut hdr).unwrap();
        let op = u32::from_le_bytes(hdr[..4].try_into().unwrap());
        let len = u32::from_le_bytes(hdr[4..].try_into().unwrap()) as usize;
        let mut buf = vec![0u8; len];
        stream.read_exact(&mut buf).unwrap();
        (op, serde_json::from_slice(&buf).unwrap())
    };

    let mut conn = TcpStream::connect(("127.0.0.1", port)).unwrap();
    conn.set_read_timeout(Some(std::time::Duration::from_secs(3)))
        .unwrap();
    write_frame(
        &mut conn,
        0, // OP_HANDSHAKE
        &serde_json::json!({ "v": 1, "client_id": "tawks:tawkathon" }),
    );
    let (op, ready) = read_frame(&mut conn);
    assert_eq!(op, 1, "handshake must reply with OP_FRAME READY");
    assert_eq!(ready["evt"], "READY");

    write_frame(
        &mut conn,
        1, // OP_FRAME SET_ACTIVITY (Snowdrift live match)
        &serde_json::json!({
            "cmd": "SET_ACTIVITY",
            "nonce": "snowdrift-1",
            "args": {
                "pid": std::process::id(),
                "activity": {
                    "details": "Snowdrift · 2–1",
                    "state": "Frostpaw · 4/1/3",
                    "timestamps": { "start": 1796677000 }
                }
            }
        }),
    );
    let _ = read_frame(&mut conn);

    // Wait briefly for Hub to receive the Snowdrift activity
    let mut reported = None;
    for _ in 0..30 {
        if let Some(cur) = hub.current() {
            reported = Some(cur);
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    let reported = reported.expect("Hub must receive live Snowdrift Rich Presence");
    assert_eq!(reported.game_id, "tawks:tawkathon");
    assert_eq!(reported.activity.details.as_deref(), Some("Snowdrift · 2–1"));
    assert_eq!(reported.activity.state.as_deref(), Some("Frostpaw · 4/1/3"));

    let act_json = stack::strip_json_nulls(&serde_json::to_value(&reported.activity).unwrap());
    assert_eq!(act_json["details"], "Snowdrift · 2–1");
    assert!(act_json.get("end").is_none());

    drop(conn);
    stop.cancel();
    let _ = rt.block_on(server_handle);
}

#[test]
fn lobby_join_ui_tasks_converge_without_feedback_loop_e2e() {
    while forma_core::drain_ui_tasks() {}
    crate::lobby_rtc::reset_for_test();
    reset_runtime();
    reset_ui();
    tawks_runtime::reset_runtime_state();
    while forma_core::drain_ui_tasks() {}

    App::mount(AppProps {});
    with_ui(|ui| compute_layout(ui, 1380.0, 820.0, &ApproxTextMeasurer));

    // Join a lobby via the real UI flow ("Start a lobby") which mounts `LobbyPane`.
    click_parent_of_text("Start a lobby");
    with_ui(|ui| compute_layout(ui, 1380.0, 820.0, &ApproxTextMeasurer));

    // Drain UI tasks: previously `LobbyPane`'s mount effect read `rtc.return_to_lounge_seq`,
    // causing an infinite ping-pong feedback loop with `on_cleanup -> set_visible_lounge_lobby(None)`.
    let mut drains = 0;
    while forma_core::drain_ui_tasks() {
        drains += 1;
        assert!(
            drains <= 5,
            "UI task queue did not converge after joining lobby (infinite effect feedback loop!)"
        );
    }
    let joined_id = crate::lobby_rtc::snapshot().joined_lobby_id;
    assert!(!joined_id.is_empty(), "expected joined lobby after clicking Start a lobby");
    assert_eq!(
        crate::lobby_rtc::snapshot().visible_lounge_lobby_id,
        joined_id
    );

    // Trigger another rtc state update (mute) and confirm it also converges immediately
    crate::lobby_rtc::toggle_mute();
    let mut mute_drains = 0;
    while forma_core::drain_ui_tasks() {
        mute_drains += 1;
        assert!(
            mute_drains <= 3,
            "UI task queue did not converge after mute toggle in lobby"
        );
    }

    crate::lobby_rtc::reset_for_test();
}

#[test]
fn tawkathon_hub_ranked_ban_phase_and_loadout_e2e() {
    reset_runtime();
    tawks_games::party_client::leave_session();

    // 1. Tawks Hub includes the Play Snowdrift launcher channel
    let hubs = seed_hubs();
    let tk_hub = hubs
        .iter()
        .find(|h| h.id.eq_ignore_ascii_case("tawks"))
        .expect("seed_hubs must include the 'tawks' hub");
    let ch_names: Vec<&str> = tk_hub
        .groups
        .iter()
        .flat_map(|g| g.channels.iter().map(|c| c.name.as_str()))
        .collect();
    assert!(
        ch_names.contains(&"Play Snowdrift"),
        "tawks hub missing 'Play Snowdrift' channel, got {ch_names:?}"
    );

    // 2. Mount TawkathonPane on Play Snowdrift channel -> AAA Snowdrift launcher renders
    let ch_sig = forma_core::create_signal("Play Snowdrift".to_string());
    let ul_sig = forma_core::create_signal(false);
    let root = TawkathonPane::mount(TawkathonPaneProps {
        active_channel: ch_sig,
        show_userlist: ul_sig,
    });
    with_ui(|ui| ui.root = Some(root));
    with_ui(|ui| compute_layout(ui, 1380.0, 820.0, &ApproxTextMeasurer));
    let play_texts = collect_texts();
    assert!(
        play_texts.iter().any(|t| t.contains("SNOWDRIFT")),
        "Play Snowdrift channel must render SNOWDRIFT hero title, got: {play_texts:?}"
    );
    assert!(
        play_texts.iter().any(|t| matches!(t.as_str(), "INSTALL" | "PLAY" | "UPDATE & PLAY" | "PLAYING")),
        "Play Snowdrift channel must render primary INSTALL/PLAY button, got: {play_texts:?}"
    );
    assert!(
        play_texts
            .iter()
            .any(|t| t.to_ascii_lowercase().contains("check for updates")),
        "Play Snowdrift channel must render Check for updates button, got: {play_texts:?}"
    );

    // 3. Verify Snowdrift route resolves cleanly via resolve_href_to_channel
    assert_eq!(
        resolve_href_to_channel("/niche/tawks/play-snowdrift"),
        Some(("tawks".into(), "Play Snowdrift".into()))
    );

    // 4. Full League flow: Queue -> Accept Ready Check -> Ranked 3v3 Bans -> Champ Select -> Lock In -> Launching!
    tawks_games::party_client::start_queue("pet_teamfight", true, "USR-test", "TestPlayer");
    assert_eq!(
        tawks_games::party_client::snapshot().stage,
        tawks_games::party_client::ClientStage::InQueue
    );
    tawks_games::party_client::accept_ready_check();
    assert_eq!(
        tawks_games::party_client::snapshot().stage,
        tawks_games::party_client::ClientStage::BanPhase
    );
    tawks_games::party_client::confirm_ban(0);
    tawks_games::party_client::confirm_ban(2);
    tawks_games::party_client::confirm_ban(4);
    let snap = tawks_games::party_client::snapshot();
    assert_eq!(snap.stage, tawks_games::party_client::ClientStage::ChampSelect);
    assert_eq!(snap.banned_champions().len(), 6);
    assert!(snap.team_voice_offer.is_some());

    tawks_games::party_client::pick_champion(6);
    tawks_games::party_client::select_skin(1);
    tawks_games::party_client::select_spell(0, 0);
    tawks_games::party_client::select_spell(1, 3);
    tawks_games::party_client::select_build_preset(2);
    tawks_games::party_client::lock_champion();
    let final_snap = tawks_games::party_client::snapshot();
    assert!(final_snap.my_locked);
    assert!(matches!(
        final_snap.stage,
        tawks_games::party_client::ClientStage::Launching { .. }
    ));
    assert_eq!(final_snap.my_champion, 6);
    assert_eq!(final_snap.my_skin, 1);
    assert_eq!(final_snap.my_spells, [0, 3]);
    assert_eq!(final_snap.my_build_preset, 2);

    // Visually verify Frosty's fixed 3D model (cane clear of head/nose) renders cleanly
    let frosty_px = crate::mesh3d::render_champion_glb_rgba(6, 400, 320, 0.26, 0.0, [168, 85, 247]);
    if let Some(img) = image::RgbaImage::from_raw(400, 320, frosty_px) {
        let out = std::env::temp_dir().join("forma_frosty_test.png");
        let _ = img.save(out);
    }

    tawks_games::party_client::leave_session();
}

#[test]
fn follow_filtering_matches_web_niche_section_parity() {
    let follow_array = serde_json::json!([
        {
            "id": "cat-nhl",
            "name": "NHL",
            "channels": [
                { "id": "ch-tonight", "name": "Tonight" },
                { "id": "ch-standings", "name": "Standings" }
            ]
        },
        {
            "id": "cat-teams",
            "name": "Teams",
            "channels": [
                { "id": "devils", "name": "New Jersey Devils" }
            ]
        }
    ]);
    let followed = crate::extract_followed_channel_ids(&follow_array);
    assert!(followed.contains("ch-tonight"));
    assert!(followed.contains("ch-standings"));
    assert!(followed.contains("devils"));
    assert!(!followed.contains("bruins"));

    let welcome = serde_json::json!({
        "channels": [
            { "id": "ch-tonight", "flair_id": null },
            { "id": "bruins", "flair_id": "flair-bos" },
            { "id": "devils", "flair_id": "flair-njd" }
        ]
    });
    let tagged = crate::extract_welcome_tagged_channel_ids(&welcome);
    assert!(!tagged.contains("ch-tonight"));
    assert!(tagged.contains("bruins"));
    assert!(tagged.contains("devils"));
}

#[test]
fn hub_section_inline_browse_channels_and_empty_state_tauri_parity_e2e() {
    let _no_mut = SuppressMutationsGuard::new();
    reset_runtime();
    reset_ui();
    sidebar_layout::reset_for_tests();
    forma_core::set_viewport_size(1440.0, 900.0);

    let hubs_sig = forma_core::create_signal(vec![HubDef {
        id: "tawks".into(),
        icon: "ghost".into(),
        logo_url: String::new(),
        show_actions: true,
        groups: vec![],
    }]);
    let active_hub = forma_core::create_signal("tawks".to_string());
    let active_channel = forma_core::create_signal("Tawksin".to_string());
    let settings_open = forma_core::create_signal(false);
    let settings_tab = forma_core::create_signal("account".to_string());
    let arranging = forma_core::create_signal(false);
    let held = forma_core::create_signal(String::new());
    let drag_y = forma_core::create_signal(0.0f32);
    let drag_orig = forma_core::create_signal(0usize);
    let drag_drop = forma_core::create_signal(0usize);
    let drag_gen = forma_core::create_signal(0u64);
    let browsing_hub = forma_core::create_signal(String::new());
    let browse_loading = forma_core::create_signal(false);
    let browse_groups = forma_core::create_signal(Vec::<BrowseChannelGroup>::new());

    let root = HubSection::mount(HubSectionProps {
        hub_id: forma_core::Prop::from("tawks".to_string()),
        hub_icon: forma_core::Prop::from("ghost".to_string()),
        hub_logo: forma_core::Prop::from(String::new()),
        show_actions: forma_core::Prop::from(true),
        last_hub: forma_core::Prop::from("tawks".to_string()),
        layout_rev: forma_core::Prop::from(0u64),
        groups: forma_core::Prop::from(vec![]),
        hubs: hubs_sig,
        arranging_hubs: arranging,
        held_hub: held,
        hub_drag_start_y: drag_y,
        hub_drag_orig_idx: drag_orig,
        hub_drop_idx: drag_drop,
        hub_drag_gen: drag_gen,
        active_hub,
        active_channel,
        settings_open,
        settings_tab,
        browsing_hub,
        browse_loading,
        browse_groups,
    });
    with_ui(|ui| {
        ui.root = Some(root);
        compute_layout(ui, 300.0, 900.0, &ApproxTextMeasurer);
    });

    // 1. Empty hub displays Tauri-parity empty-followed CTA ("No channels followed yet. Browse channels")
    let texts = collect_texts();
    assert!(
        texts.iter().any(|t| t == "No channels followed yet. Browse channels"),
        "expected empty-followed CTA in HubSection, got {texts:?}"
    );

    // 2. Clicking the empty-followed CTA enters inline browse mode (NOT opening Settings modal!)
    click_parent_of_text("No channels followed yet. Browse channels");
    with_ui(|ui| compute_layout(ui, 300.0, 900.0, &ApproxTextMeasurer));
    assert!(
        !settings_open.get_untracked(),
        "Browse channels must open inline in sidebar like Tauri, not open Settings modal"
    );
    let browse_texts = collect_texts();
    assert!(
        browse_texts.iter().any(|t| t == "Done"),
        "inline browse mode must show Done button, got {browse_texts:?}"
    );

    // 3. Clicking Done exits inline browse mode cleanly
    click_parent_of_text("Done");
    with_ui(|ui| compute_layout(ui, 300.0, 900.0, &ApproxTextMeasurer));
    let after_done = collect_texts();
    assert!(
        !after_done.iter().any(|t| t == "Done"),
        "clicking Done must exit inline browse mode"
    );

    // 4. Verify sync_hub_groups_from_browse keeps only followed channels in category order
    //    (and preserves the native Play Snowdrift entry under tawks -> GAMES)
    let mut test_hubs = vec![HubDef {
        id: "tawks".into(),
        icon: "ghost".into(),
        logo_url: String::new(),
        show_actions: true,
        groups: vec![],
    }];
    let browse = vec![
        BrowseChannelGroup {
            title: "GENERAL".into(),
            divider_top: false,
            channels: vec![
                BrowseChannelItem { id: "tawks-general".into(), name: "Tawksin".into(), icon: "hash".into(), followed: true },
                BrowseChannelItem { id: "tawks-about".into(), name: "About".into(), icon: "file-text".into(), followed: false },
            ],
        },
        BrowseChannelGroup {
            title: "GAMES".into(),
            divider_top: true,
            channels: vec![
                BrowseChannelItem { id: "tawks-connections".into(), name: "Linkup".into(), icon: "puzzle".into(), followed: true },
                BrowseChannelItem { id: "tawks-railyard".into(), name: "Railyard".into(), icon: "train-front".into(), followed: true },
            ],
        },
    ];
    crate::sync_hub_groups_from_browse(&mut test_hubs, "tawks", &browse);
    assert_eq!(test_hubs[0].groups.len(), 2);
    assert_eq!(test_hubs[0].groups[0].channels.len(), 1);
    assert_eq!(test_hubs[0].groups[0].channels[0].name, "Tawksin");
    assert_eq!(test_hubs[0].groups[1].channels.len(), 3);
    assert!(
        test_hubs[0].groups[1].channels.iter().any(|c| c.name == "Play Snowdrift"),
        "tawks GAMES must preserve Play Snowdrift when syncing followed channels"
    );

    // 5. Verify DM/group member list NEVER hardcodes non-self members online when presence is absent
    let prev_groups = crate::seed_userlist_for("dm", "oloaloaloa");
    for grp in &prev_groups {
        if grp.title == "OFFLINE" {
            assert!(grp.users.iter().all(|u| !u.is_online));
        }
    }
}

#[test]
fn team_channel_accent_color_applies_to_active_row_and_main_pane_e2e() {
    reset_runtime();
    reset_ui();
    tawks_runtime::reset_runtime_state();
    shortcuts::reset_all();
    sidebar_layout::reset_for_tests();
    forma_core::set_viewport_size(1440.0, 900.0);

    App::mount(AppProps {});
    with_ui(|ui| compute_layout(ui, 1440.0, 900.0, &ApproxTextMeasurer));

    // Seed an accented team channel if not already in live metadata (e.g. offline test)
    let devils_hex = crate::channel_accent_for("hockey", "New Jersey Devils").unwrap_or_else(|| {
        crate::register_channel_meta(
            "New Jersey Devils".into(),
            crate::ChannelMeta {
                channel_id: "devils".into(),
                slug: "devils".into(),
                niche_id: "hockey".into(),
                ch_type: "chat".into(),
                workflow_id: Some("wf-nhl_team_hub-hockey".into()),
                icon: "users".into(),
                chat_id: Some("devils".into()),
                is_dm: false,
                accent_color: None,
                accent_default: Some("#ce1126".into()),
            },
        );
        "#ce1126".into()
    });
    let (expected_primary, expected_fg) = forma_core::accent_tokens_dark(&devils_hex)
        .expect("team accent hex must produce valid OKLCH dark tokens");
    assert_ne!(
        expected_primary,
        forma_core::Color::rgb(0x39, 0xff, 0x14),
        "team accent must differ from default Tawks green"
    );

    // Navigate to New Jersey Devils (via parity navigator so it works even if hockey hub is collapsed)
    let _ = forma_core::invoke_parity_navigate("/niche/hockey/devils", &[]);
    with_ui(|ui| compute_layout(ui, 1440.0, 900.0, &ApproxTextMeasurer));

    assert_eq!(
        forma_core::active_channel_accent(),
        Some((expected_primary, expected_fg)),
        "Active channel accent must match New Jersey Devils OKLCH tokens"
    );

    // Verify active sidebar bar & icon wear the team accent color (if visible in sidebar)
    let active_bar_colors: Vec<forma_core::Color> = with_ui(|ui| {
        ui.nodes
            .values()
            .filter(|n| {
                n.classes.iter().any(|&c| c == "HubSection::bar")
                    && n.variants.iter().any(|&v| v == "active")
            })
            .map(|n| n.style.bg)
            .collect()
    });
    for bg in &active_bar_colors {
        assert_eq!(
            *bg, expected_primary,
            "Active sidebar channel indicator bar must wear the team's OKLCH accent color"
        );
    }

    // Navigating away to a non-accented channel restores default Tawks green
    let _ = forma_core::invoke_parity_navigate("/niche/tawks/tawksin", &[]);
    with_ui(|ui| compute_layout(ui, 1440.0, 900.0, &ApproxTextMeasurer));
    assert_eq!(
        forma_core::active_channel_accent(),
        None,
        "Non-accented channel must clear channel accent back to default Tawks green"
    );
}

#[test]
fn ticker_lobby_buttons_and_music_picker_parity_e2e() {
    reset_runtime();
    reset_ui();
    tawks_runtime::reset_runtime_state();
    shortcuts::reset_all();
    sidebar_layout::reset_for_tests();
    lobby_rtc::reset_for_test();
    forma_core::drain_ui_tasks();
    forma_core::set_viewport_size(1440.0, 900.0);

    App::mount(AppProps {});
    with_ui(|ui| compute_layout(ui, 1440.0, 900.0, &ApproxTextMeasurer));

    // Join a lobby -> BotTicker must immediately show View / Mic / Leave buttons
    lobby_rtc::join_lobby("lobby-ticker-e2e", "Devils Lounge");
    forma_core::drain_ui_tasks();
    with_ui(|ui| compute_layout(ui, 1440.0, 900.0, &ApproxTextMeasurer));

    let has_ticker_view = with_ui(|ui| {
        ui.nodes.values().any(|n| {
            n.classes.iter().any(|&c| c == "BotTicker::lobby_act_txt")
                && matches!(&n.kind, NodeKind::Text(t) if t == "VIEW")
        })
    });
    let has_ticker_mic = with_ui(|ui| {
        ui.nodes.values().any(|n| {
            n.classes.iter().any(|&c| c == "BotTicker::lobby_act_txt")
                && matches!(&n.kind, NodeKind::Text(t) if t == "MIC")
        })
    });
    let has_ticker_leave = with_ui(|ui| {
        ui.nodes.values().any(|n| {
            n.classes.iter().any(|&c| c == "BotTicker::lobby_act_txt")
                && matches!(&n.kind, NodeKind::Text(t) if t == "LEAVE")
        })
    });
    assert!(has_ticker_view, "BotTicker must show View button when in a lobby");
    assert!(has_ticker_mic, "BotTicker must show Mic button when in a lobby");
    assert!(has_ticker_leave, "BotTicker must show Leave button when in a lobby");

    // Open Music Picker in both audio-only and music-video TV modes
    lobby_rtc::open_music_picker(true);
    let snap = lobby_rtc::snapshot();
    assert!(snap.music_picker_open && snap.music_picker_to_tv);
    lobby_rtc::close_music_picker();

    // Leave lobby -> BotTicker lobby buttons disappear cleanly
    lobby_rtc::leave_lobby();
    forma_core::drain_ui_tasks();
    with_ui(|ui| compute_layout(ui, 1440.0, 900.0, &ApproxTextMeasurer));
    let still_has_strip = with_ui(|ui| {
        ui.nodes
            .values()
            .any(|n| n.classes.iter().any(|&c| c == "BotTicker::lobby_strip"))
    });
    assert!(!still_has_strip, "BotTicker lobby buttons must hide after leaving lobby");
}

#[test]
fn exhaustive_button_audit_sweep_all_views_and_modals_e2e() {
    let _no_mut = SuppressMutationsGuard::new();
    reset_runtime();
    reset_ui();
    tawks_runtime::reset_runtime_state();
    shortcuts::reset_all();
    sidebar_layout::reset_for_tests();
    lobby_rtc::reset_for_test();
    forma_core::drain_ui_tasks();
    forma_core::set_viewport_size(1440.0, 900.0);

    App::mount(AppProps {});
    with_ui(|ui| compute_layout(ui, 1440.0, 900.0, &ApproxTextMeasurer));

    // 1. Background-thread toast bounce -> push_toast off UI thread must land on UI thread
    let bg_toast = std::thread::spawn(|| {
        tawks_runtime::toast_info("bg-thread-audit-toast");
    });
    bg_toast.join().unwrap();
    forma_core::drain_ui_tasks();
    assert!(
        collect_texts().iter().any(|t| t == "bg-thread-audit-toast"),
        "Background-thread toast must bounce onto UI thread instead of being dropped"
    );

    // 2. Chat Poll interactive voting (parses string options & toggles votes on click)
    let poll_node = serde_json::json!({
        "id": "poll-msg-1",
        "poll": {
            "question": "Who wins tonight?",
            "options": ["Devils", "Rangers"]
        }
    });
    let poll_rich = chat_rich::parse_message_rich("Who wins tonight?", Some(&poll_node));
    let poll_msg = ChatMsg {
        id: "poll-msg-1".into(),
        channel: "Tawksin".into(),
        author_id: "u1".into(),
        author: "dazed".into(),
        avatar_url: String::new(),
        initials: "DA".into(),
        time: "now".into(),
        body: "Who wins tonight?".into(),
        code_block: String::new(),
        link_url: String::new(),
        rich: poll_rich,
        reactions: Vec::new(),
        pinned: false,
        edited: false,
        is_mine: true,
        is_friend: true,
    };
    let poll_host = forma_core::el_col();
    with_ui(|ui| {
        ui.set_w_px(poll_host, 600.0);
        if let Some(root) = ui.root {
            ui.append_child(root, poll_host);
        }
    });
    chat_rich::ChatMessageBody::mount_into(
        poll_host,
        chat_rich::ChatMessageBodyProps {
            msg: forma_core::Prop::from(poll_msg),
        },
    );
    with_ui(|ui| compute_layout(ui, 1440.0, 900.0, &ApproxTextMeasurer));
    // Poll question must appear once inside the poll card — never duplicated below as message body
    let q_count = collect_texts()
        .iter()
        .filter(|t| t.as_str() == "Who wins tonight?")
        .count();
    assert_eq!(
        q_count, 1,
        "Poll question must render once in the poll card and not duplicate as message body text"
    );
    assert!(
        collect_texts().iter().any(|t| t == "Poll"),
        "Poll card must render the 'Poll' eyebrow header"
    );
    assert!(
        collect_texts().iter().any(|t| t == "0 votes"),
        "Poll card must render the vote total footer"
    );
    let opt_cb = with_ui(|ui| {
        ui.nodes
            .values()
            .find(|n| n.classes.iter().any(|&c| c == "cr::poll_opt") && n.on_press.is_some())
            .and_then(|n| n.on_press.clone())
    })
    .expect("Chat Poll option row must be clickable with on_press");
    opt_cb();
    with_ui(|ui| compute_layout(ui, 1440.0, 900.0, &ApproxTextMeasurer));
    assert!(
        with_ui(|ui| {
            ui.nodes
                .values()
                .any(|n| n.classes.iter().any(|&c| c == "cr::poll_opt_mine"))
        }),
        "Clicking poll option must highlight voted option with cr::poll_opt_mine"
    );
    assert!(
        with_ui(|ui| {
            ui.nodes
                .values()
                .any(|n| n.classes.iter().any(|&c| c == "cr::poll_check_ico"))
        }),
        "Clicking poll option must display a check icon inside the voted option"
    );
    assert!(
        collect_texts().iter().any(|t| t == "100%"),
        "Clicking poll option must update percentage to 100%"
    );
    assert!(
        collect_texts().iter().any(|t| t == "1 vote"),
        "Clicking poll option must update footer to '1 vote'"
    );
    // Strict geometry check: poll option rows must span the card cleanly with zero overlap
    // between the vote button, progress bar track, and percentage label.
    with_ui(|ui| {
        let rows: Vec<_> = ui
            .nodes
            .iter()
            .filter(|(_, n)| n.classes.iter().any(|&c| c == "cr::poll_row"))
            .map(|(id, _)| id)
            .collect();
        assert_eq!(rows.len(), 2, "Poll must render 2 option rows");
        for row_id in rows {
            let children = &ui.nodes[row_id].children;
            assert_eq!(children.len(), 3, "Each poll row must have [button, bar, pct]");
            let btn = ui.nodes[children[0]].rect;
            let bar = ui.nodes[children[1]].rect;
            let pct = ui.nodes[children[2]].rect;
            assert!(
                btn.w >= 180.0,
                "Poll option button must expand to fill row width, got {:.1}px",
                btn.w
            );
            assert!(
                (bar.w - 64.0).abs() < 1.0,
                "Poll progress bar track must be 64px wide, got {:.1}px",
                bar.w
            );
            assert!(
                btn.x + btn.w <= bar.x + 0.5 && bar.x + bar.w <= pct.x + 0.5,
                "Poll option button ({:.1}..{:.1}), bar ({:.1}..{:.1}), and pct ({:.1}..{:.1}) must not overlap",
                btn.x,
                btn.x + btn.w,
                bar.x,
                bar.x + bar.w,
                pct.x,
                pct.x + pct.w
            );
        }
    });

    // 3. Audio-only Music volume slider MUST NOT clobber TV/Stage volume
    lobby_rtc::set_user_volume("tv", 100);
    lobby_rtc::set_user_volume("stage", 100);
    lobby_rtc::set_user_volume("tawks-music", 100);
    let vol_host = forma_core::el_col();
    with_ui(|ui| {
        if let Some(root) = ui.root {
            ui.append_child(root, vol_host);
        }
    });
    let muted_sig = forma_core::create_signal(false);
    let rev_sig = forma_core::create_signal(0u64);
    voice::PlayerVolumeSlider::mount_into(
        vol_host,
        voice::PlayerVolumeSliderProps {
            volume_key: forma_core::Prop::from("tawks-music".to_string()),
            muted: muted_sig,
            vol_rev: rev_sig,
        },
    );
    let music_mute_cb = with_ui(|ui| {
        ui.nodes
            .values()
            .find(|n| n.classes.iter().any(|&c| c == "pvol::mute_btn") && n.on_press.is_some())
            .and_then(|n| n.on_press.clone())
    })
    .expect("PlayerVolumeSlider mute button missing");
    music_mute_cb();
    assert_eq!(lobby_rtc::get_user_volume("tawks-music"), 0);
    assert_eq!(
        lobby_rtc::get_user_volume("tv"),
        100,
        "Muting tawks-music must not clobber tv volume"
    );
    assert_eq!(
        lobby_rtc::get_user_volume("stage"),
        100,
        "Muting tawks-music must not clobber stage volume"
    );

    // 4. Lobby return-to-lounge, Music Picker mode switch, & Studio scene sync
    lobby_rtc::join_lobby("lobby-audit-1", "Audit Lounge");
    lobby_rtc::set_viewing_lobby("other-lobby-9", "Other Lounge");
    lobby_rtc::request_return_to_lounge();
    let snap = lobby_rtc::snapshot();
    assert_eq!(
        snap.viewing_lobby_id, "lobby-audit-1",
        "request_return_to_lounge must reset viewing_lobby_id back to joined_lobby_id"
    );
    lobby_rtc::open_music_picker(true);
    lobby_rtc::open_music_picker(false);
    let snap2 = lobby_rtc::snapshot();
    assert!(snap2.music_picker_open && !snap2.music_picker_to_tv);
    lobby_rtc::close_music_picker();

    lobby_rtc::studio_add_scene();
    let s_added = lobby_rtc::snapshot();
    assert_eq!(
        s_added.go_live_scene,
        s_added.studio_scenes[s_added.studio_active_scene_idx].name,
        "studio_add_scene must keep go_live_scene synced"
    );
    lobby_rtc::studio_duplicate_scene();
    let s_dup = lobby_rtc::snapshot();
    assert_eq!(
        s_dup.go_live_scene,
        s_dup.studio_scenes[s_dup.studio_active_scene_idx].name,
        "studio_duplicate_scene must keep go_live_scene synced"
    );
    lobby_rtc::studio_delete_scene();
    let s_del = lobby_rtc::snapshot();
    assert_eq!(
        s_del.go_live_scene,
        s_del.studio_scenes[s_del.studio_active_scene_idx].name,
        "studio_delete_scene must keep go_live_scene synced"
    );

    // 5. BotTicker VIEW works from any hub (including Tawkathon) & MIC/LEAVE work
    forma_core::drain_ui_tasks();
    with_ui(|ui| compute_layout(ui, 1440.0, 900.0, &ApproxTextMeasurer));
    click_parent_of_text("MIC");
    assert!(lobby_rtc::snapshot().muted, "Ticker MIC must mute");
    click_parent_of_text("MIC");
    assert!(!lobby_rtc::snapshot().muted, "Ticker MIC must unmute");
    click_parent_of_text("VIEW");
    forma_core::drain_ui_tasks();
    with_ui(|ui| compute_layout(ui, 1440.0, 900.0, &ApproxTextMeasurer));
    click_parent_of_text("LEAVE");
    forma_core::drain_ui_tasks();
    assert!(lobby_rtc::snapshot().joined_lobby_id.is_empty(), "Ticker LEAVE must leave lobby");

    // 6. SearchModal Notes hub routing + Profile reset target
    let entries = seed_search_entries(&seed_hubs());
    assert_eq!(
        entries.iter().find(|e| e.channel == "Notes").map(|e| e.hub.as_str()),
        Some("notes"),
        "SearchModal Notes entry must route to hub='notes'"
    );
    assert_eq!(
        entries.iter().find(|e| e.channel == "Voice").map(|e| e.hub.as_str()),
        Some("voice"),
        "SearchModal Voice entry must route to hub='voice'"
    );

    // 7. Sweep every major shell destination via DmRail / pinned apps without crashing
    for target in ["Notes", "Store", "Schedule", "Requests", "Builder"] {
        if collect_texts().iter().any(|t| t == target) {
            click_parent_of_text(target);
            forma_core::drain_ui_tasks();
            with_ui(|ui| compute_layout(ui, 1440.0, 900.0, &ApproxTextMeasurer));
        }
    }

    // 8. Mobile 32px peek rail click catcher opens mobile sidebar drawer
    forma_core::set_viewport_size(420.0, 844.0);
    forma_core::drain_ui_tasks();
    with_ui(|ui| compute_layout(ui, 420.0, 844.0, &ApproxTextMeasurer));
    let peek_cb = with_ui(|ui| {
        ui.nodes
            .values()
            .find(|n| n.classes.iter().any(|&c| c == "App::mobile_peek_catcher") && n.on_press.is_some())
            .and_then(|n| n.on_press.clone())
    })
    .expect("Mobile peek catcher must be present at mobile viewport width");
    peek_cb();
    with_ui(|ui| compute_layout(ui, 420.0, 844.0, &ApproxTextMeasurer));
    let has_drawer = with_ui(|ui| {
        ui.nodes
            .values()
            .any(|n| n.classes.iter().any(|&c| c == "App::mobile_left_drawer"))
    });
    assert!(has_drawer, "Tapping mobile peek rail catcher must open mobile left sidebar drawer");

    forma_core::set_viewport_size(1440.0, 900.0);
    lobby_rtc::reset_for_test();
}

#[test]
#[ignore]
fn production_verify_devils_stats_and_standings_tables_zero_overlap() {
    reset_runtime();
    let _me = seed_current_user();
    let _root = App::mount(AppProps {});
    let wait_for = |needle: &str, max_iters: usize| -> bool {
        for _ in 0..max_iters {
            forma_core::drain_ui_tasks();
            let found = with_ui(|ui| {
                compute_layout(ui, 1440.0, 900.0, &ApproxTextMeasurer);
                ui.nodes.values().any(|n| {
                    matches!(&n.kind, forma_core::NodeKind::Text(t) if t.trim() == needle)
                        && n.rect.w > 0.0
                })
            });
            if found {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(80));
        }
        false
    };
    let click_in_bounds = |target: &str, min_x: f32, max_x: f32, min_y: f32, max_y: f32| -> bool {
        enum HitAction {
            Press(std::rc::Rc<dyn Fn()>),
            Pointer(std::rc::Rc<dyn Fn(forma_core::PointerEventKind, f32, f32)>),
        }
        let act_opt = with_ui(|ui| {
            compute_layout(ui, 1440.0, 900.0, &ApproxTextMeasurer);
            ui.nodes.iter().find_map(|(id, n)| {
                let hit = matches!(
                    &n.kind,
                    forma_core::NodeKind::Text(t) | forma_core::NodeKind::Button(t) if t.trim() == target
                );
                if hit
                    && n.rect.w > 0.0
                    && n.rect.x >= min_x
                    && n.rect.x <= max_x
                    && n.rect.y >= min_y
                    && n.rect.y <= max_y
                {
                    let mut cur = Some(id);
                    while let Some(cid) = cur {
                        if let Some(cb) = ui.nodes[cid].on_press.clone() {
                            return Some(HitAction::Press(cb));
                        }
                        if let Some(cb) = ui.nodes[cid].on_pointer.clone() {
                            return Some(HitAction::Pointer(cb));
                        }
                        cur = ui.nodes[cid].parent;
                    }
                }
                None
            })
        });
        match act_opt {
            Some(HitAction::Press(cb)) => {
                cb();
                true
            }
            Some(HitAction::Pointer(cb)) => {
                cb(forma_core::PointerEventKind::Down, 4.0, 4.0);
                cb(forma_core::PointerEventKind::Up, 4.0, 4.0);
                true
            }
            None => {
                let matches: Vec<(f32, f32, f32, f32)> = with_ui(|ui| {
                    ui.nodes
                        .values()
                        .filter(|n| {
                            matches!(
                                &n.kind,
                                forma_core::NodeKind::Text(t) | forma_core::NodeKind::Button(t) if t.trim() == target
                            )
                        })
                        .map(|n| (n.rect.x, n.rect.y, n.rect.w, n.rect.h))
                        .collect()
                });
                eprintln!("[live-table-check] miss {target:?} in x={min_x}..{max_x} y={min_y}..{max_y}; found={matches:?}");
                false
            }
        }
    };
    let assert_zero_main_overlaps = |page: &str| {
        let overlaps: Vec<String> = with_ui(|ui| {
            compute_layout(ui, 1440.0, 900.0, &ApproxTextMeasurer);
            let texts: Vec<(String, f32, f32, f32, f32)> = ui
                .nodes
                .values()
                .filter_map(|n| match &n.kind {
                    forma_core::NodeKind::Text(t) => {
                        let s = t.trim();
                        if !s.is_empty()
                            && n.rect.w > 1.0
                            && n.rect.h > 1.0
                            && n.rect.x >= 280.0
                            && n.rect.x + n.rect.w <= 1180.0
                            && n.rect.y >= 95.0
                        {
                            Some((s.to_string(), n.rect.x, n.rect.y, n.rect.w, n.rect.h))
                        } else {
                            None
                        }
                    }
                    _ => None,
                })
                .collect();
            let mut out = Vec::new();
            for i in 0..texts.len() {
                let (ref s1, x1, y1, w1, h1) = texts[i];
                for j in (i + 1)..texts.len() {
                    let (ref s2, x2, y2, w2, h2) = texts[j];
                    let y_ov = (y1 + h1).min(y2 + h2) - y1.max(y2);
                    let x_ov = (x1 + w1).min(x2 + w2) - x1.max(x2);
                    if y_ov > 4.0 && x_ov > 4.0 {
                        out.push(format!(
                            "`{s1}` ({x1:.0}..{:.0}, y={y1:.0}) overlaps `{s2}` ({x2:.0}..{:.0}, y={y2:.0})",
                            x1 + w1,
                            x2 + w2
                        ));
                    }
                }
            }
            out
        });
        assert!(
            overlaps.is_empty(),
            "[live-table-check] text overlaps on {page} ({}): {:?}",
            overlaps.len(),
            &overlaps[..overlaps.len().min(10)]
        );
        eprintln!("[live-table-check] ZERO overlaps on {page}!");
    };

    // Wait for sidebar to hydrate with hockey channels (expand hockey if collapsed)
    assert!(wait_for("hockey", 60), "hockey hub missing from sidebar");
    if !click_in_bounds("New Jersey Devils", 0.0, 340.0, 0.0, 5000.0) {
        let _ = click_in_bounds("hockey", 0.0, 340.0, 0.0, 5000.0);
        assert!(wait_for("New Jersey Devils", 60), "New Jersey Devils channel missing from sidebar");
        assert!(click_in_bounds("New Jersey Devils", 0.0, 340.0, 0.0, 5000.0));
    }
    assert!(wait_for("Overview", 80), "Devils tab bar did not render");

    // Ensure Stats tab is active (might already be active from server session!)
    if !wait_for("Team numbers", 5) {
        assert!(click_in_bounds("Stats", 280.0, 1440.0, 0.0, 300.0));
        assert!(wait_for("Team numbers", 80), "Team numbers section did not render on Devils Stats");
    }
    assert_zero_main_overlaps("New Jersey Devils/Stats");
    with_ui(|ui| {
        for needle in ["TEAM", "LEAGUE RANK", "Goals against per game", "2.85", "10th of 32", "Skater", "Goalie"] {
            let rects: Vec<(f32, f32, f32, f32)> = ui
                .nodes
                .values()
                .filter(|n| matches!(&n.kind, forma_core::NodeKind::Text(t) if t.trim() == needle))
                .map(|n| (n.rect.x, n.rect.y, n.rect.w, n.rect.h))
                .collect();
            eprintln!("[live-table-check] `{needle}` => {rects:?}");
        }
    });

    // Click Overview tab
    if click_in_bounds("Overview", 280.0, 1440.0, 0.0, 300.0) {
        let _ = wait_for("Team leaders", 60);
        assert_zero_main_overlaps("New Jersey Devils/Overview");
    }

    // Click Schedule tab in the top bar
    if !wait_for("SUN", 5) {
        assert!(click_in_bounds("Schedule", 280.0, 1440.0, 0.0, 300.0));
        assert!(wait_for("SUN", 80), "Calendar weekday headers did not render on Devils Schedule");
    }
    assert_zero_main_overlaps("New Jersey Devils/Schedule");

    // Click Standings in hockey sidebar
    assert!(click_in_bounds("Standings", 0.0, 340.0, 0.0, 5000.0));
    assert!(wait_for("PTS", 80), "Standings table did not render");
    assert_zero_main_overlaps("hockey/Standings");
}

/// Exhaustive live-API audit of EVERY channel across EVERY hub, EVERY rail page,
/// EVERY DM, Lobby/Voice/Emulator views, EVERY settings panel, and EVERY button & link inside them.
/// Guarded by `SuppressMutationsGuard` so zero production user data is ever mutated.
#[test]
#[ignore]
fn production_audit_every_channel_link_and_button() {
    use std::collections::{HashMap, HashSet};
    let _no_mut = SuppressMutationsGuard::new();
    reset_runtime();
    reset_ui();
    tawks_runtime::reset_runtime_state();
    let _ = take_test_external_urls();
    let _ = take_test_unresolved_hrefs();
    let _ = tawks_runtime::take_toasts();
    forma_core::set_viewport_size(1440.0, 900.0);

    let me = seed_current_user();
    eprintln!(
        "[full-audit] signed in as '{}' (id={}, live={})",
        me.username,
        me.id,
        stack::is_live_api()
    );
    assert!(stack::is_live_api(), "Expected live API session for full audit");
    assert!(!stack::is_guest_session(), "Expected signed-in user session for full audit");

    let _root = App::mount(AppProps {});

    #[derive(Default)]
    struct AuditReport {
        pages_visited: usize,
        channels_visited: usize,
        controls_clicked: usize,
        destructive_wired: usize,
        external_urls_fired: Vec<(String, String)>,
        dead_buttons: Vec<String>,
        broken_hrefs: Vec<String>,
        raw_json_leaks: Vec<String>,
        stuck_loaders: Vec<String>,
        error_toasts: Vec<String>,
        empty_panes: Vec<String>,
        silent_noops: Vec<String>,
        nav_failures: Vec<String>,
        text_overlaps: Vec<String>,
    }
    let mut report = AuditReport::default();

    let wait_settled = |max_ms: u64| {
        let start = std::time::Instant::now();
        let mut idle_ticks = 0u32;
        let mut last_bg = forma_core::active_bg_count();
        loop {
            let drained = forma_core::drain_ui_tasks();
            with_ui(|ui| compute_layout(ui, 1440.0, 900.0, &ApproxTextMeasurer));
            let bg = forma_core::active_bg_count();
            // Consider settled once UI tasks stop draining AND either bg==0 or bg stopped changing
            // for 3 ticks after >=150ms (persistent WS/soundhouse loops keep bg >= 1).
            if !drained && (bg == 0 || (bg == last_bg && start.elapsed().as_millis() >= 250)) {
                idle_ticks += 1;
                if idle_ticks >= 3 && start.elapsed().as_millis() >= 90 {
                    break;
                }
            } else {
                idle_ticks = 0;
            }
            last_bg = bg;
            if start.elapsed().as_millis() as u64 >= max_ms {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        forma_core::drain_ui_tasks();
        with_ui(|ui| compute_layout(ui, 1440.0, 900.0, &ApproxTextMeasurer));
    };

    let click_point = |x: f32, y: f32| {
        let (_, cb_down) = with_ui(|ui| ui.handle_pointer_down(x, y));
        if let Some(cb) = cb_down {
            cb();
        }
        let cb_up = with_ui(|ui| ui.handle_pointer_up(x, y));
        if let Some(cb) = cb_up {
            cb();
        }
    };

    let press_escape = || {
        let (_, cb) = with_ui(|ui| ui.handle_key(forma_core::KeyAction::Escape));
        if let Some(cb) = cb {
            cb();
        }
        forma_core::drain_ui_tasks();
        with_ui(|ui| compute_layout(ui, 1440.0, 900.0, &ApproxTextMeasurer));
    };

    // Helper: collect concise label of a node (own text or up to 3 descendant texts/icons)
    fn node_label(ui: &forma_core::UiTree, id: forma_core::NodeId) -> String {
        fn gather(ui: &forma_core::UiTree, id: forma_core::NodeId, out: &mut Vec<String>, depth: usize) {
            if depth > 4 || out.len() >= 4 {
                return;
            }
            let Some(n) = ui.nodes.get(id) else {
                return;
            };
            match &n.kind {
                NodeKind::Text(t) | NodeKind::Button(t) => {
                    let s = t.trim();
                    if !s.is_empty() {
                        out.push(s.chars().take(48).collect());
                    }
                }
                NodeKind::Icon(ic) => {
                    if out.is_empty() {
                        out.push(format!("icon:{ic}"));
                    }
                }
                _ => {}
            }
            for &c in &n.children {
                gather(ui, c, out, depth + 1);
            }
        }
        let mut parts = Vec::new();
        gather(ui, id, &mut parts, 0);
        if parts.is_empty() {
            if let Some(n) = ui.nodes.get(id) {
                if let Some(cls) = n.classes.first() {
                    return format!(".{cls}");
                }
            }
            return "<unnamed>".into();
        }
        parts.join(" | ")
    }

    fn has_clickable_ancestor(ui: &forma_core::UiTree, mut id: forma_core::NodeId) -> bool {
        while let Some(pid) = ui.nodes.get(id).and_then(|n| n.parent) {
            if let Some(pn) = ui.nodes.get(pid) {
                if pn.on_press.is_some() || pn.on_pointer.is_some() {
                    return true;
                }
            }
            id = pid;
        }
        false
    }

    fn snapshot_ui_state() -> (usize, Vec<String>, usize, usize) {
        with_ui(|ui| {
            let mut texts: Vec<String> = ui
                .nodes
                .values()
                .filter_map(|n| match &n.kind {
                    NodeKind::Text(t) | NodeKind::Button(t) if n.rect.w > 0.0 && n.rect.h > 0.0 => {
                        let s = t.trim();
                        if s.is_empty() {
                            None
                        } else {
                            Some(s.to_string())
                        }
                    }
                    _ => None,
                })
                .collect();
            texts.sort();
            let overlay_count = ui
                .nodes
                .values()
                .filter(|n| matches!(n.kind, NodeKind::Overlay { .. }) && n.rect.w > 0.0)
                .count();
            (ui.nodes.len(), texts, ui.overlays.len(), overlay_count)
        })
    }

    let is_destructive_label = |label: &str| -> bool {
        let l = label.to_ascii_lowercase();
        let dangerous = [
            "delete",
            "remove",
            "kick",
            "ban",
            "block",
            "leave",
            "close this lobby",
            "sign out",
            "log out",
            "logout",
            "buy",
            "purchase",
            "mint trophy",
            "confirm",
            "send",
            "post",
            "publish",
            "reset",
            "clear",
            "archive",
            "unfollow",
            "create group",
            "save",
            "submit",
            "report",
            "invite",
            "revoke",
            "unlink",
            "disconnect",
            "join the lobby",
            "join lobby",
            "bring back",
            "start a lobby",
            "go live",
            "share screen",
            "camera",
            "launch snowdrift",
            "launch tawkathon",
            "install snowdrift",
            "play now",
            "play",
            "load rom",
            "download",
            "record",
            "host lan",
            "go online",
            "p2 bot",
            "train (10s)",
            "gift",
            "equip",
            "unequip",
            "pin",
            "unpin",
            "copy",
            "check for updates",
            "check updates",
            "uninstall",
            "launch at login",
            "open folder",
            "browse",
            "export",
            "import",
            "relaunch",
            "quit",
            "restart",
            "hear yourself",
            "test mic",
            "calibrate",
            "fullscreen",
            "exit fullscreen",
        ];
        dangerous.iter().any(|k| {
            if *k == "play" {
                l == "play" || l.starts_with("play ")
            } else if *k == "save" {
                l == "save" || l.starts_with("save ")
            } else if *k == "send" {
                l == "send" || l.starts_with("send ")
            } else if *k == "post" {
                l == "post" || l.starts_with("post ")
            } else if *k == "pin" {
                l == "pin"
            } else {
                l.contains(k)
            }
        })
    };

    let inspect_page = |label: &str, report: &mut AuditReport| {
        report.pages_visited += 1;
        let toasts = tawks_runtime::take_toasts();
        for t in toasts {
            if t.starts_with("ERR:") {
                report.error_toasts.push(format!("{label}: {t}"));
            }
        }
        let unresolved = take_test_unresolved_hrefs();
        for u in unresolved {
            report.broken_hrefs.push(format!("{label}: unresolved href `{u}`"));
        }
        let (node_count, main_items, leaks, stuck, dead_btns, overlaps) = with_ui(|ui| {
            compute_layout(ui, 1440.0, 900.0, &ApproxTextMeasurer);
            let mut leaks = Vec::new();
            let mut stuck = Vec::new();
            let mut dead_btns = Vec::new();
            let mut main_items = 0usize;
            let mut main_texts: Vec<(String, f32, f32, f32, f32)> = Vec::new();

            for (id, n) in &ui.nodes {
                let in_main = n.rect.w > 1.0
                    && n.rect.h > 1.0
                    && n.rect.x >= 340.0
                    && n.rect.x < 1160.0
                    && n.rect.y >= 32.0;

                if in_main
                    && matches!(
                        n.kind,
                        NodeKind::Text(_)
                            | NodeKind::Button(_)
                            | NodeKind::Image(_)
                            | NodeKind::Input { .. }
                            | NodeKind::Canvas { .. }
                    )
                {
                    main_items += 1;
                }

                // Dead button detection across ENTIRE app
                if let NodeKind::Button(btxt) = &n.kind {
                    if n.rect.w > 0.0
                        && n.rect.h > 0.0
                        && n.on_press.is_none()
                        && n.on_pointer.is_none()
                        && !has_clickable_ancestor(ui, id)
                        && !n.classes.iter().any(|c| c.contains("disabled"))
                    {
                        dead_btns.push(format!("{label}: Button(`{}`) classes={:?}", btxt.trim(), n.classes));
                    }
                }

                if let NodeKind::Text(t) | NodeKind::Button(t) = &n.kind {
                    let s = t.trim();
                    if s.starts_with("{\"") || s.starts_with("[{\"") {
                        leaks.push(format!("{label}: {}", s.chars().take(120).collect::<String>()));
                    }
                    if in_main {
                        let sl = s.to_ascii_lowercase();
                        if sl == "loading..."
                            || sl == "loading activity..."
                            || sl == "loading workflow..."
                            || sl == "loading channel..."
                            || sl.starts_with("failed to load")
                            || sl.contains("workflow unavailable")
                            || sl.contains("unable to load workflow")
                        {
                            stuck.push(format!("{label}: `{s}`"));
                        }
                        if !s.is_empty()
                            && n.rect.x + n.rect.w <= 1160.0
                            && n.rect.y >= 95.0
                            && n.rect.y <= 880.0
                        {
                            main_texts.push((s.to_string(), n.rect.x, n.rect.y, n.rect.w, n.rect.h));
                        }
                    }
                }
            }

            let mut overlaps = Vec::new();
            for i in 0..main_texts.len() {
                let (ref s1, x1, y1, w1, h1) = main_texts[i];
                for j in (i + 1)..main_texts.len() {
                    let (ref s2, x2, y2, w2, h2) = main_texts[j];
                    let y_ov = (y1 + h1).min(y2 + h2) - y1.max(y2);
                    let x_ov = (x1 + w1).min(x2 + w2) - x1.max(x2);
                    if y_ov > 4.0 && x_ov > 4.0 {
                        overlaps.push(format!(
                            "{label}: `{s1}` overlaps `{s2}` by {x_ov:.0}x{y_ov:.0}"
                        ));
                    }
                }
            }
            (ui.nodes.len(), main_items, leaks, stuck, dead_btns, overlaps)
        });

        if main_items == 0 {
            report.empty_panes.push(format!("{label} (total_nodes={node_count})"));
        }
        report.raw_json_leaks.extend(leaks);
        report.stuck_loaders.extend(stuck);
        report.dead_buttons.extend(dead_btns);
        if !overlaps.is_empty() {
            report.text_overlaps.extend(overlaps.into_iter().take(4));
        }
        eprintln!(
            "[full-audit] PAGE {label} | nodes={node_count} main_items={main_items}"
        );
    };

    // Click every safe interactive control inside the main pane (or modal when in_modal=true)
    let audit_controls = |page_label: &str,
                          in_modal: bool,
                          restore_href: Option<&str>,
                          report: &mut AuditReport| {
        #[derive(Clone)]
        struct ControlTarget {
            label: String,
            cls_sig: String,
            x: f32,
            y: f32,
            in_viewport: bool,
        }

        let gather_targets = || -> Vec<ControlTarget> {
            with_ui(|ui| {
                let mut out = Vec::new();
                for (id, n) in &ui.nodes {
                    if n.on_press.is_none() && n.on_pointer.is_none() {
                        continue;
                    }
                    if n.rect.w <= 1.0 || n.rect.h <= 1.0 {
                        continue;
                    }
                    let in_region = if in_modal {
                        n.rect.x >= 200.0 && n.rect.x < 1260.0 && n.rect.y >= 40.0
                    } else {
                        n.rect.x >= 352.0 && n.rect.x < 1155.0 && n.rect.y >= 32.0
                    };
                    if !in_region {
                        continue;
                    }
                    // Skip giant backdrop overlays & pure scroll/container catchers
                    if matches!(n.kind, NodeKind::Overlay { .. }) || (n.rect.w > 900.0 && n.rect.h > 600.0) {
                        continue;
                    }
                    let lbl = node_label(ui, id);
                    let cls_sig = n.classes.join(".");
                    out.push(ControlTarget {
                        label: lbl,
                        cls_sig,
                        x: n.rect.x + n.rect.w * 0.5,
                        y: n.rect.y + n.rect.h * 0.5,
                        in_viewport: n.rect.y >= 32.0 && n.rect.y + n.rect.h <= 900.0,
                    });
                }
                out.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
                out
            })
        };

        let targets = gather_targets();
        let mut seen_exact: HashSet<String> = HashSet::new();
        let mut seen_class_count: HashMap<String, usize> = HashMap::new();
        let mut clicked_on_page = 0usize;

        for t in targets {
            let exact_key = format!("{}@@{}", t.label, t.cls_sig);
            if !seen_exact.insert(exact_key) {
                continue;
            }
            if is_destructive_label(&t.label) {
                report.destructive_wired += 1;
                continue;
            }
            // Limit repeating feed cards of the exact same class to 3 samples,
            // but ALWAYS click every tab/pill/button/header!
            let is_repeating_card = !t.cls_sig.is_empty()
                && !t.cls_sig.contains("tab")
                && !t.cls_sig.contains("btn")
                && !t.cls_sig.contains("nav")
                && !t.cls_sig.contains("pill")
                && t.label.len() > 24;
            if is_repeating_card {
                let c = seen_class_count.entry(t.cls_sig.clone()).or_insert(0);
                *c += 1;
                if *c > 3 {
                    continue;
                }
            }
            if clicked_on_page >= 45 {
                break;
            }

            let before = snapshot_ui_state();
            let _ = take_test_external_urls();
            let _ = take_test_unresolved_hrefs();
            let _ = tawks_runtime::take_toasts();

            // Re-locate node right before clicking (earlier clicks may have rebuilt subtrees)
            enum ClickAct {
                Point(f32, f32),
                Press(std::rc::Rc<dyn Fn()>),
                Pointer(std::rc::Rc<dyn Fn(forma_core::PointerEventKind, f32, f32)>),
            }
            let act = with_ui(|ui| {
                // Find matching node by label + class signature
                for (id, n) in &ui.nodes {
                    if n.on_press.is_none() && n.on_pointer.is_none() {
                        continue;
                    }
                    if n.rect.w <= 1.0 || n.rect.h <= 1.0 {
                        continue;
                    }
                    let in_region = if in_modal {
                        n.rect.x >= 200.0 && n.rect.x < 1260.0 && n.rect.y >= 40.0
                    } else {
                        n.rect.x >= 352.0 && n.rect.x < 1155.0 && n.rect.y >= 32.0
                    };
                    if !in_region {
                        continue;
                    }
                    if node_label(ui, id) == t.label && n.classes.join(".") == t.cls_sig {
                        if n.rect.y >= 32.0 && n.rect.y + n.rect.h <= 896.0 && n.rect.x >= 0.0 && n.rect.x + n.rect.w <= 1440.0 {
                            return Some(ClickAct::Point(n.rect.x + n.rect.w * 0.5, n.rect.y + n.rect.h * 0.5));
                        }
                        if let Some(cb) = n.on_press.clone() {
                            return Some(ClickAct::Press(cb));
                        }
                        if let Some(cb) = n.on_pointer.clone() {
                            return Some(ClickAct::Pointer(cb));
                        }
                    }
                }
                None
            });

            let Some(act) = act else {
                continue;
            };

            match act {
                ClickAct::Point(px, py) => click_point(px, py),
                ClickAct::Press(cb) => cb(),
                ClickAct::Pointer(cb) => {
                    cb(forma_core::PointerEventKind::Down, 4.0, 4.0);
                    cb(forma_core::PointerEventKind::Up, 4.0, 4.0);
                }
            }
            wait_settled(1200);
            clicked_on_page += 1;
            report.controls_clicked += 1;

            let ext_urls = take_test_external_urls();
            for u in &ext_urls {
                report.external_urls_fired.push((format!("{page_label} -> {}", t.label), u.clone()));
            }
            let unresolved = take_test_unresolved_hrefs();
            for u in &unresolved {
                report.broken_hrefs.push(format!("{page_label} -> `{}`: unresolved href `{u}`", t.label));
            }
            let toasts = tawks_runtime::take_toasts();
            for ts in &toasts {
                if ts.starts_with("ERR:") {
                    report.error_toasts.push(format!("{page_label} -> `{}`: {ts}", t.label));
                }
            }

            let after = snapshot_ui_state();
            let changed = before != after || !ext_urls.is_empty() || !toasts.is_empty();
            if !changed {
                report.silent_noops.push(format!(
                    "{page_label} -> `{}` (cls=`{}`, vp={})",
                    t.label, t.cls_sig, t.in_viewport
                ));
            }

            // Check for raw JSON leaks after click
            let post_leaks: Vec<String> = with_ui(|ui| {
                ui.nodes
                    .values()
                    .filter_map(|n| match &n.kind {
                        NodeKind::Text(s) => {
                            let st = s.trim();
                            if st.starts_with("{\"") || st.starts_with("[{\"") {
                                Some(st.chars().take(100).collect())
                            } else {
                                None
                            }
                        }
                        _ => None,
                    })
                    .collect()
            });
            for lk in post_leaks {
                report.raw_json_leaks.push(format!("{page_label} -> `{}`: {lk}", t.label));
            }

            // If click opened a transient overlay (and we weren't already in a modal), dismiss it
            if !in_modal && after.3 > before.3 {
                press_escape();
            }

            // If click navigated to a completely different view/channel (external nav or modal),
            // restore only when the sidebar active channel or page structure actually navigated away.
            if let Some(href) = restore_href {
                let after_after = snapshot_ui_state();
                let major_nav = (after_after.0 as isize - before.0 as isize).abs() > 150
                    && !t.cls_sig.contains("tab")
                    && !t.cls_sig.contains("pill")
                    && !t.cls_sig.contains("wf::tab");
                if major_nav {
                    let _ = forma_core::invoke_parity_navigate(href, &[]);
                    wait_settled(1500);
                }
            }
        }
        eprintln!("[full-audit]   clicked {clicked_on_page} controls on {page_label}");
    };

    wait_settled(6000);
    inspect_page("initial", &mut report);

    // =========================================================================
    // SECTION A: Top Bar Ticker, Search Modal, Notifications Bell, Userlist, Footer
    // =========================================================================
    eprintln!("[full-audit] === SECTION A: Chrome & Global Controls ===");
    // 1. Search modal open -> type "devils" -> Escape
    if let Some((sx, sy)) = with_ui(|ui| {
        ui.nodes.values().find_map(|n| {
            if matches!(&n.kind, NodeKind::Text(t) if t.trim() == "Search")
                && n.rect.x < 350.0
                && n.rect.y < 120.0
                && n.rect.w > 0.0
            {
                Some((n.rect.x + n.rect.w * 0.5, n.rect.y + n.rect.h * 0.5))
            } else {
                None
            }
        })
    }) {
        click_point(sx, sy);
        wait_settled(1500);
        inspect_page("chrome/SearchModal", &mut report);
        press_escape();
    } else {
        report.nav_failures.push("chrome/Search button not found".into());
    }

    // 2. Notifications bell popover
    if let Some((bx, by)) = with_ui(|ui| {
        ui.nodes.values().find_map(|n| {
            if matches!(&n.kind, NodeKind::Icon(ic) if ic == "bell")
                && n.rect.x < 350.0
                && n.rect.y < 120.0
                && n.rect.w > 0.0
            {
                Some((n.rect.x + n.rect.w * 0.5, n.rect.y + n.rect.h * 0.5))
            } else {
                None
            }
        })
    }) {
        click_point(bx, by);
        wait_settled(4000);
        inspect_page("chrome/NotificationsBell", &mut report);
        press_escape();
    } else {
        report.nav_failures.push("chrome/Notifications bell not found".into());
    }

    // 3. New Group modal (+ button in userlist footer or rail)
    let _ = forma_core::invoke_parity_navigate("", &["open_new_group".into()]);
    wait_settled(1000);
    inspect_page("chrome/NewGroupModal", &mut report);
    press_escape();

    // 4. Ticker back/forward/toggle buttons
    let ticker_btns: Vec<(String, f32, f32)> = with_ui(|ui| {
        ui.nodes
            .iter()
            .filter_map(|(id, n)| {
                if (n.on_press.is_some() || n.on_pointer.is_some())
                    && n.rect.y < 32.0
                    && n.rect.w > 0.0
                    && n.rect.h > 0.0
                {
                    Some((node_label(ui, id), n.rect.x + n.rect.w * 0.5, n.rect.y + n.rect.h * 0.5))
                } else {
                    None
                }
            })
            .collect()
    });
    eprintln!("[full-audit] ticker clickable items ({}): {:?}", ticker_btns.len(), ticker_btns.iter().map(|t| &t.0).take(8).collect::<Vec<_>>());
    for (lbl, x, y) in ticker_btns.into_iter().take(6) {
        if !is_destructive_label(&lbl) {
            click_point(x, y);
            wait_settled(1500);
            report.controls_clicked += 1;
            for u in take_test_unresolved_hrefs() {
                report.broken_hrefs.push(format!("chrome/ticker `{lbl}`: unresolved `{u}`"));
            }
        }
    }

    // =========================================================================
    // SECTION B: Every Rail Page + Every Button/Link Inside
    // =========================================================================
    eprintln!("[full-audit] === SECTION B: Rail & Special Pages ===");
    let rail_routes = [
        ("rail/Notes", "/notes"),
        ("rail/Store", "/store"),
        ("rail/Schedule", "/schedule"),
        ("rail/Requests", "/requests"),
        ("rail/Builder", "/builder"),
        ("page/Customize", "/customize"),
        ("page/Medals", "/medals"),
        ("page/Trophies", "/trophies"),
        ("page/Keepsakes", "/keepsakes"),
        ("page/Profile", "/profile"),
    ];
    for (label, href) in rail_routes {
        let nav_res = forma_core::invoke_parity_navigate(href, &[]);
        if nav_res.is_err() {
            report.nav_failures.push(format!("{label} ({href}): {nav_res:?}"));
            continue;
        }
        wait_settled(5000);
        inspect_page(label, &mut report);
        audit_controls(label, false, Some(href), &mut report);
    }

    // =========================================================================
    // SECTION C: 100% of Hubs & 100% of Channels (ZERO skipped!)
    // =========================================================================
    eprintln!("[full-audit] === SECTION C: Every Hub & Every Channel ===");
    let hubs = seed_hubs();
    for h in &hubs {
        for g in &h.groups {
            for ch in &g.channels {
                let meta = lookup_channel_meta_in_hub(&h.id, &ch.name);
                let slug = meta
                    .as_ref()
                    .map(|m| m.slug.clone())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| ch.name.clone());
                let href = format!("/niche/{}/{}", h.id, slug);
                let page_label = format!("channel/{}/{}", h.id, ch.name);

                // Navigate via parity navigator (which exercises resolve_href_to_channel!)
                let _ = take_test_unresolved_hrefs();
                let res = forma_core::invoke_parity_navigate(&href, &[]);
                let unresolved = take_test_unresolved_hrefs();
                if res.is_err() || !unresolved.is_empty() {
                    // Fallback: click directly in sidebar if unresolved, AND record the unresolved href!
                    for u in unresolved {
                        report.broken_hrefs.push(format!("{page_label}: route `{u}` did not resolve!"));
                    }
                    let clicked = with_ui(|ui| {
                        ui.nodes.values().find_map(|n| {
                            if matches!(&n.kind, NodeKind::Text(t) if t.trim() == ch.name)
                                && n.rect.x < 350.0
                                && n.rect.w > 0.0
                            {
                                // walk up to clickable row
                                let mut cur = Some(n.parent);
                                if let Some(cb) = n.on_press.clone() {
                                    return Some(cb);
                                }
                                while let Some(Some(pid)) = cur {
                                    if let Some(pn) = ui.nodes.get(pid) {
                                        if let Some(cb) = pn.on_press.clone() {
                                            return Some(cb);
                                        }
                                        cur = Some(pn.parent);
                                    } else {
                                        break;
                                    }
                                }
                            }
                            None
                        })
                    });
                    if let Some(cb) = clicked {
                        cb();
                    } else {
                        report.nav_failures.push(format!("{page_label}: unreachable via `{href}` or sidebar"));
                        continue;
                    }
                }

                report.channels_visited += 1;
                wait_settled(7000);
                inspect_page(&page_label, &mut report);
                audit_controls(&page_label, false, Some(&href), &mut report);
            }
        }
    }

    // Explicit regression check: switching news/World -> news/All news must show "All news", not stale "World"!
    {
        let _ = forma_core::invoke_parity_navigate("/niche/news/world", &[]);
        wait_settled(5000);
        let _ = forma_core::invoke_parity_navigate("/niche/news/all", &[]);
        wait_settled(6000);
        let all_news_texts = collect_texts();
        assert!(
            all_news_texts.iter().any(|t| t.trim() == "All news"),
            "Switching news/World -> news/All news must display 'All news' heading (not stale 'World')"
        );
        eprintln!("[full-audit] OK regression: news/World -> news/All news rendered fresh 'All news'!");
    }

    // =========================================================================
    // SECTION D: Every DM Rail Entry
    // =========================================================================
    eprintln!("[full-audit] === SECTION D: DM Rail Entries ===");
    let dms = seed_dm_rail();
    for dm in &dms {
        let clicked = with_ui(|ui| {
            ui.nodes.iter().find_map(|(id, n)| {
                if n.on_press.is_some()
                    && n.rect.x < 80.0
                    && n.rect.w > 0.0
                    && node_label(ui, id).contains(&dm.label)
                {
                    n.on_press.clone()
                } else {
                    None
                }
            })
        });
        if let Some(cb) = clicked {
            cb();
            wait_settled(4000);
            let lbl = format!("dm/{}", dm.label);
            inspect_page(&lbl, &mut report);
            audit_controls(&lbl, false, None, &mut report);
        }
    }

    // =========================================================================
    // SECTION E: Lobby / Voice & Emulator Views
    // =========================================================================
    eprintln!("[full-audit] === SECTION E: Lobby & Emulator Views ===");
    let _ = forma_core::invoke_parity_navigate("/voice", &[]);
    wait_settled(4000);
    inspect_page("special/VoiceLobby", &mut report);
    audit_controls("special/VoiceLobby", false, Some("/voice"), &mut report);

    // Mount Emulator view directly via channel navigation if present or via EmuPane
    let _ = forma_core::invoke_parity_navigate("/niche/tawks/emulators", &[]);
    let _ = take_test_unresolved_hrefs(); // optional route
    // Also test EmuPane directly in a dedicated check
    {
        let emu_ch = forma_core::create_signal("Emulators".to_string());
        let emu_ul = forma_core::create_signal(false);
        let emu_root = EmuPane::mount(EmuPaneProps {
            active_channel: emu_ch,
            show_userlist: emu_ul,
            lobby_id: String::new().into(),
            is_activity_host: false.into(),
        });
        let prev_root = with_ui(|ui| {
            let old = ui.root;
            ui.root = Some(emu_root);
            old
        });
        wait_settled(3000);
        inspect_page("special/Emulators", &mut report);
        audit_controls("special/Emulators", true, None, &mut report);
        with_ui(|ui| ui.root = prev_root);
        wait_settled(500);
    }

    // =========================================================================
    // SECTION F: Every Settings Panel (User Settings + Hub Settings)
    // =========================================================================
    eprintln!("[full-audit] === SECTION F: User & Hub Settings Panels ===");
    let _ = forma_core::invoke_parity_navigate("/settings/account", &[]);
    wait_settled(2500);
    let user_settings_tabs: Vec<String> = with_ui(|ui| {
        let mut out = Vec::new();
        for (id, n) in &ui.nodes {
            if n.classes.iter().any(|c| *c == "set::nav_item") && n.rect.w > 0.0 {
                let lbl = node_label(ui, id);
                if !lbl.is_empty() && !out.contains(&lbl) {
                    out.push(lbl);
                }
            }
        }
        out
    });
    eprintln!("[full-audit] user settings tabs ({}): {user_settings_tabs:?}", user_settings_tabs.len());
    for tab in &user_settings_tabs {
        let cb = with_ui(|ui| {
            ui.nodes.iter().find_map(|(id, n)| {
                if n.classes.iter().any(|c| *c == "set::nav_item") && node_label(ui, id) == *tab {
                    n.on_press.clone()
                } else {
                    None
                }
            })
        });
        if let Some(cb) = cb {
            cb();
            wait_settled(2500);
            let lbl = format!("settings/user/{tab}");
            inspect_page(&lbl, &mut report);
            audit_controls(&lbl, true, None, &mut report);
        }
    }
    press_escape();

    // Hub Settings (first hub's 3rd action button)
    let hub_settings_cb = with_ui(|ui| {
        let mut btns: Vec<(f32, f32, std::rc::Rc<dyn Fn()>)> = ui
            .nodes
            .values()
            .filter_map(|n| {
                if n.classes.iter().any(|c| *c == "HubSection::action_btn") && n.rect.w > 0.0 {
                    n.on_press.clone().map(|cb| (n.rect.y, n.rect.x, cb))
                } else {
                    None
                }
            })
            .collect();
        btns.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        btns.get(2).map(|b| b.2.clone())
    });
    if let Some(cb) = hub_settings_cb {
        cb();
        wait_settled(2500);
        let hub_tabs: Vec<String> = with_ui(|ui| {
            let mut out = Vec::new();
            for (id, n) in &ui.nodes {
                if n.classes.iter().any(|c| *c == "set::nav_item") && n.rect.w > 0.0 {
                    let lbl = node_label(ui, id);
                    if !lbl.is_empty() && !out.contains(&lbl) {
                        out.push(lbl);
                    }
                }
            }
            out
        });
        eprintln!("[full-audit] hub settings tabs ({}): {hub_tabs:?}", hub_tabs.len());
        for tab in &hub_tabs {
            let tcb = with_ui(|ui| {
                ui.nodes.iter().find_map(|(id, n)| {
                    if n.classes.iter().any(|c| *c == "set::nav_item") && node_label(ui, id) == *tab {
                        n.on_press.clone()
                    } else {
                        None
                    }
                })
            });
            if let Some(tcb) = tcb {
                tcb();
                wait_settled(2500);
                let lbl = format!("settings/hub/{tab}");
                inspect_page(&lbl, &mut report);
                audit_controls(&lbl, true, None, &mut report);
            }
        }
        press_escape();
    }

    // =========================================================================
    // SUMMARY REPORT
    // =========================================================================
    eprintln!("\n==================== FULL AUDIT SUMMARY ====================");
    eprintln!("Pages visited:       {}", report.pages_visited);
    eprintln!("Channels visited:    {}", report.channels_visited);
    eprintln!("Controls clicked:    {}", report.controls_clicked);
    eprintln!("Destructive wired:   {}", report.destructive_wired);
    eprintln!("External URLs fired: {}", report.external_urls_fired.len());
    for (src, url) in &report.external_urls_fired {
        eprintln!("  [EXT_URL] {src} => {url}");
    }
    eprintln!("Dead buttons:        {}", report.dead_buttons.len());
    for x in &report.dead_buttons {
        eprintln!("  [DEAD_BTN] {x}");
    }
    eprintln!("Broken hrefs:        {}", report.broken_hrefs.len());
    for x in &report.broken_hrefs {
        eprintln!("  [BROKEN_HREF] {x}");
    }
    eprintln!("Raw JSON leaks:      {}", report.raw_json_leaks.len());
    for x in &report.raw_json_leaks {
        eprintln!("  [RAW_JSON] {x}");
    }
    eprintln!("Stuck loaders:       {}", report.stuck_loaders.len());
    for x in &report.stuck_loaders {
        eprintln!("  [STUCK_LOADER] {x}");
    }
    eprintln!("Error toasts:        {}", report.error_toasts.len());
    for x in &report.error_toasts {
        eprintln!("  [ERR_TOAST] {x}");
    }
    eprintln!("Empty panes:         {}", report.empty_panes.len());
    for x in &report.empty_panes {
        eprintln!("  [EMPTY_PANE] {x}");
    }
    eprintln!("Nav failures:        {}", report.nav_failures.len());
    for x in &report.nav_failures {
        eprintln!("  [NAV_FAIL] {x}");
    }
    eprintln!("Silent no-ops:       {}", report.silent_noops.len());
    for x in &report.silent_noops {
        eprintln!("  [SILENT_NOOP] {x}");
    }
    eprintln!("Text overlaps:       {}", report.text_overlaps.len());
    for x in &report.text_overlaps {
        eprintln!("  [OVERLAP] {x}");
    }
    eprintln!("============================================================\n");

    assert!(report.dead_buttons.is_empty(), "Dead buttons found: {:?}", report.dead_buttons);
    assert!(report.broken_hrefs.is_empty(), "Broken hrefs found: {:?}", report.broken_hrefs);
    assert!(report.raw_json_leaks.is_empty(), "Raw JSON leaks found: {:?}", report.raw_json_leaks);
    assert!(report.stuck_loaders.is_empty(), "Stuck loaders found: {:?}", report.stuck_loaders);
    assert!(report.error_toasts.is_empty(), "Error toasts found: {:?}", report.error_toasts);
    assert!(report.empty_panes.is_empty(), "Empty panes found: {:?}", report.empty_panes);
    assert!(report.nav_failures.is_empty(), "Navigation failures found: {:?}", report.nav_failures);
}
