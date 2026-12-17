mod counter {
    include!(concat!(env!("OUT_DIR"), "/counter.rs"));
}

fn main() {
    forma_render::run_app("Forma — Native Rust UI", 520.0, 320.0, || {
        counter::mount(counter::CounterProps {
            title: "Forma Counter".into(),
        });
    });
}

#[cfg(test)]
mod tests {
    use super::counter;
    use forma_core::layout::ApproxTextMeasurer;
    use forma_core::{compute_layout, reset_runtime, with_ui, NodeKind};

    fn collect_texts() -> Vec<String> {
        with_ui(|ui| {
            ui.nodes
                .values()
                .filter_map(|n| match &n.kind {
                    NodeKind::Text(s) => Some(s.clone()),
                    _ => None,
                })
                .collect()
        })
    }

    fn click_button(label: &str) {
        let cb = with_ui(|ui| {
            ui.nodes
                .values()
                .find(|n| matches!(&n.kind, NodeKind::Button(s) if s == label))
                .and_then(|n| n.on_press.clone())
        })
        .unwrap_or_else(|| panic!("button `{label}` not found"));
        cb();
    }

    #[test]
    fn counter_forma_end_to_end_reactivity_and_layout() {
        reset_runtime();
        forma_core::tree::reset_ui();

        counter::mount(counter::CounterProps {
            title: "Forma Counter".into(),
        });

        // Initial state: count=0 -> `if count > 0` tags are NOT mounted yet
        let texts = collect_texts();
        assert!(texts.iter().any(|t| t == "Forma Counter"));
        assert!(texts.iter().any(|t| t.contains("Count: 0") && t.contains("2x = 0")));
        assert!(!texts.iter().any(|t| t == "No HTML"));

        // Click `+1` 5 times -> derived `doubled=10`, `[high]` variant activates, tags mount!
        for _ in 0..5 {
            click_button("+1");
        }
        let texts = collect_texts();
        assert!(texts.iter().any(|t| t.contains("Count: 5") && t.contains("2x = 10")));
        assert!(texts.iter().any(|t| t == "No HTML"));
        assert!(texts.iter().any(|t| t == "No CSS"));
        assert!(texts.iter().any(|t| t == "Pure Rust"));

        // Verify `[high]` style variant actually resolved amber color & bold weight
        with_ui(|ui| {
            compute_layout(ui, 520.0, 320.0, &ApproxTextMeasurer);
            let counter_node = ui
                .nodes
                .values()
                .find(|n| matches!(&n.kind, NodeKind::Text(s) if s.contains("Count: 5")))
                .unwrap();
            assert!(counter_node.variants.contains(&"high"));
            assert_eq!(counter_node.style.font_weight, 700);
            assert_eq!(
                counter_node.style.color,
                forma_core::resolve_token("amber.400").unwrap()
            );
            assert!(counter_node.rect.w > 0.0 && counter_node.rect.h > 0.0);
        });

        // Click `Reset` -> count=0, tags unmount cleanly via Scope disposal
        click_button("Reset");
        let texts = collect_texts();
        assert!(texts.iter().any(|t| t.contains("Count: 0") && t.contains("2x = 0")));
        assert!(!texts.iter().any(|t| t == "No HTML"));
    }
}
