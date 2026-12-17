//! Rule tests for the economy and the shop: prices, the inventory, buying,
//! selling and undo, every item's effect, and what gold is paid for.
use super::*;
use crate::bout::ArenaOrder;

const TICK: f32 = 1.0 / 60.0;

/// Two champions two units apart in the middle of the bottom lane, no pets,
/// each holding the items listed.
fn duel(champions: [usize; 2], level: u8, items: [&'static [usize]; 2]) -> PetArena {
    PetArena::new_duel(DuelSetup { champions, level, items, gap: 2.0, ultimates: true,
        at: (-1.0, LANE_Z[1]) }, 3)
}
fn tick(game: &mut PetArena, ticks: usize) -> Vec<Value> {
    let mut events = Vec::new();
    for _ in 0..ticks {
        game.step(&[(0, Input::default()), (1, Input::default())], TICK, &mut events);
    }
    events
}
fn strike(game: &mut PetArena, from: usize, to: usize, raw: f32, kind: DamageType, cast: u8)
    -> (Landed, Vec<Value>) {
    let mut events = Vec::new();
    let landed = game.strike(from, to, raw, kind, cast, None, &mut events);
    (landed, events)
}
fn procs(events: &[Value], item: usize) -> Vec<f32> {
    events.iter().filter(|e| e["kind"] == "crownfall_item_proc" && e["item"] == item + 1)
        .map(|e| e["amount"].as_f64().unwrap() as f32).collect()
}
/// One champion at its fountain with gold to spend.
fn shopper(gold: u16) -> PetArena {
    let mut game = duel([5, 3], 1, [&[], &[]]);
    let home = HUT_POS[0];
    game.time = DRAFT + OPENING_SHOP + 1.0;
    game.players[0].is_bot = false;
    game.players[0].runner = Runner::at(home.0 + 2.0, home.1);
    game.players[0].gold = gold;
    tick(&mut game, 1);
    game.players[0].gold = gold;
    game
}
fn command(game: &mut PetArena, command: ArenaCommand) -> Vec<Value> {
    game.arena_action(0, ArenaAction::Command(command));
    tick(game, 2)
}
fn buy(game: &mut PetArena, item: usize) -> Vec<Value> {
    command(game, ArenaCommand::Buy { item: item as u8 + 1 })
}
fn pet(game: &mut PetArena, kind: PetKind, team: u8, x: f32, z: f32, hp: f32) -> usize {
    let id = game.next_minion_id;
    game.next_minion_id += 1;
    game.minions.push(Minion { kind, id, team, lane: 1, x, z, hp, max_hp: kind.max_health(0.0),
        attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None });
    game.minions.len() - 1
}

#[test]
fn the_shop_has_fifty_two_rows_and_every_price_is_its_parts_plus_a_fee() {
    assert_eq!(BASE_ITEM_COUNT, 63);
    assert_eq!(ITEMS.len(), 83);
    let count = |tier: ItemTier| ITEMS[..BASE_ITEM_COUNT].iter().filter(|item| item.tier == tier).count();
    assert_eq!((count(ItemTier::Component), count(ItemTier::Boots), count(ItemTier::Mid),
        count(ItemTier::Finished)), (8, 5, 6, 36));
    assert_eq!(count(ItemTier::Consumable) + count(ItemTier::Starter), 8);
    for (index, item) in ITEMS.iter().enumerate() {
        let parts = item.builds_from.iter().map(|part| ITEMS[*part].cost).sum::<u16>();
        assert!(item.cost >= parts, "{} costs less than its parts", item.name);
        assert!(item.builds_from.iter().all(|part| *part < index));
        assert!(!item.name.contains('\u{2014}') && !item_text(index, 9, 60.0).contains('\u{2014}'));
        match item.tier {
            ItemTier::Mid => {
                assert_eq!(item.builds_from.len(), 2, "{}", item.name);
                assert!(item.builds_from.iter().all(|part| ITEMS[*part].tier == ItemTier::Component));
                assert!((130..=150).contains(&item.fee()), "{} fee {}", item.name, item.fee());
            }
            ItemTier::Finished if index == TITANS_HEARTH => {
                assert_eq!(item.builds_from.len(), 2, "{}", item.name);
                assert!(item.builds_from.iter().all(|part| ITEMS[*part].tier == ItemTier::Mid),
                    "{}", item.name);
                assert_eq!(item.fee(), 0);
            }
            ItemTier::Finished if index != BITTERROOT => {
                assert_eq!(item.builds_from.len(), 2, "{}", item.name);
                assert_eq!(ITEMS[item.builds_from[0]].tier, ItemTier::Mid, "{}", item.name);
                assert_eq!(ITEMS[item.builds_from[1]].tier, ItemTier::Component, "{}", item.name);
                assert!((180..=380).contains(&item.fee()), "{} fee {}", item.name, item.fee());
            }
            _ => {}
        }
        if item.tier == ItemTier::Finished {
            assert!(item.effect.is_some(), "{} has its one idea", item.name);
            assert!(SHOP_TABS.contains(&item.class));
        }
    }
    let actives = ITEMS[..BASE_ITEM_COUNT].iter().filter(|item| item.active()).map(|item| item.name)
        .collect::<Vec<_>>();
    assert_eq!(actives, ["Amber Shell", "Wind Charm", "Chrono Locket", "Titan's Hearth",
        "Sunbell Lantern", "Frostbreak Edge", "Gale Step", "Mirror Aegis", "Rime Siphon"]);
    let effects = ITEMS[..BASE_ITEM_COUNT].iter().filter(|item| item.tier == ItemTier::Finished)
        .filter_map(|item| item.effect).collect::<Vec<_>>();
    for (index, effect) in effects.iter().enumerate() {
        assert!(!effects[..index].contains(effect), "{effect:?} belongs to one base item");
    }
}
#[test]
fn every_price_sits_on_the_gold_per_stat_scale() {
    for item in &ITEMS {
        let value = stat_value(&item.stats);
        let share = value / f32::from(item.cost);
        match item.tier {
            ItemTier::Component => assert!((0.95..=1.05).contains(&share),
                "{} is worth {value:.0} for {}", item.name, item.cost),
            ItemTier::Mid => assert!((0.94..=1.06).contains(&share),
                "{} is worth {value:.0} for {}", item.name, item.cost),
            // A finished item's effect carries part of its price: none is
            // under four fifths in stats and none gives away too much.
            ItemTier::Finished => assert!((0.8..=1.30).contains(&share),
                "{} is worth {value:.0} for {}", item.name, item.cost),
            _ => {}
        }
    }
    let finished = ITEMS.iter().filter(|item| item.tier == ItemTier::Finished)
        .map(|item| stat_value(&item.stats) / f32::from(item.cost)).collect::<Vec<_>>();
    let mean = finished.iter().sum::<f32>() / finished.len() as f32;
    assert!((1.03..=1.15).contains(&mean), "finished items average {mean:.2} of their price");
}
#[test]
fn remaining_cost_takes_held_parts_off_at_any_depth() {
    let none = [0u8; INVENTORY_SLOTS];
    for (index, item) in ITEMS.iter().enumerate() {
        assert_eq!(item_remaining_cost(index, &none), item.cost, "{}", item.name);
        // Holding every direct part leaves the fee.
        let mut held = none;
        for (slot, part) in item.builds_from.iter().enumerate() { held[slot] = *part as u8 + 1; }
        let plan = purchase_plan(index, &held);
        assert_eq!(plan.cost, item.fee(), "{}", item.name);
        assert_eq!(plan.consumed.len(), item.builds_from.len());
        // Holding one base component of the tree takes exactly its price off.
        let mut leaf = index;
        while let Some(part) = ITEMS[leaf].builds_from.first() { leaf = *part; }
        if leaf != index {
            let mut held = none;
            held[3] = leaf as u8 + 1;
            assert_eq!(item_remaining_cost(index, &held), item.cost - ITEMS[leaf].cost,
                "{} holding {}", item.name, ITEMS[leaf].name);
        }
    }
    // Two Whetstones make a Twin Fang; a third is left alone.
    let held = [WHETSTONE as u8 + 1; INVENTORY_SLOTS];
    let plan = purchase_plan(TWIN_FANG, &held);
    assert_eq!((plan.cost, plan.consumed.len()), (150, 2));
    // Night Edge from three Whetstones costs both fees.
    assert_eq!(purchase_plan(NIGHT_EDGE, &held).cost, 150 + 300);
    assert_eq!(builds_into(TWIN_FANG), [THORNPIERCER, NIGHT_EDGE, LEECH_FANG, CLEAVEHAMMER,
        SHATTERFANG, FROSTBREAK_EDGE, STAR_CORE_AD, FROST_LENS_AD, CINDER_CENSER_AD]);
    assert_eq!(builds_into(SAGE_LOOP).len(), 10);
}
#[test]
fn buying_happens_at_the_fountain_and_uses_up_held_parts() {
    let mut game = shopper(2000);
    buy(&mut game, WHETSTONE);
    buy(&mut game, HEARTWOOD);
    buy(&mut game, WHETSTONE);
    assert_eq!(game.players[0].items[4..7], [WHETSTONE as u8 + 1, HEARTWOOD as u8 + 1,
        WHETSTONE as u8 + 1]);
    let health = game.players[0].stats().health;
    let events = buy(&mut game, TWIN_FANG);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_buy" && e["cost"] == 150));
    assert_eq!(game.players[0].items, [0, 0, 0, 0, TWIN_FANG as u8 + 1, HEARTWOOD as u8 + 1, 0, 0]);
    assert_eq!(game.players[0].gold, 2000 - 900 - 150);
    assert_eq!(game.players[0].stats().health, health);
    assert_eq!(game.players[0].stats().attack, base_stats(5, 1).attack + 24.0);
    // Leech Fang takes the Twin Fang and the Heartwood.
    let hp = game.players[0].hp;
    buy(&mut game, LEECH_FANG);
    assert_eq!(game.players[0].items, [0, 0, 0, 0, LEECH_FANG as u8 + 1, 0, 0, 0]);
    assert_eq!(game.players[0].gold, 2000 - 1350);
    assert_eq!(game.players[0].hp, hp + 50.0, "health gained by a purchase is added");
    assert_eq!(game.report().champions[0].finished_at.len(), 1);
    // Away from the fountain the shop sells nothing.
    game.players[0].runner = Runner::at(0.0, 0.0);
    tick(&mut game, 2);
    let gold = game.players[0].gold;
    buy(&mut game, WHETSTONE);
    assert_eq!(game.players[0].items[5], 0);
    assert!(game.players[0].gold >= gold);
}
#[test]
fn a_knocked_out_champion_shops_where_it_fell_and_comes_back_with_what_it_bought() {
    let mut game = shopper(2000);
    game.players[0].runner = Runner::at(0.0, LANE_Z[1]);
    tick(&mut game, 2);
    let mut events = Vec::new();
    game.knock_out(0, Some(1), "champion", &mut events);
    assert!(game.players[0].respawn > 0.0);
    game.players[0].gold = 2000;
    tick(&mut game, 1);
    assert!(game.shop_open(0));
    let bought = buy(&mut game, HEARTWOOD);
    assert!(bought.iter().any(|e| e["kind"] == "crownfall_buy" && e["cost"] == 300));
    buy(&mut game, WHETSTONE);
    assert_eq!(game.players[0].gold, 2000 - 600);
    assert_eq!(game.players[0].hp, 0.0, "a purchase does not stand a champion up");
    let sold = command(&mut game, ArenaCommand::Sell { slot: 5 });
    assert!(sold.iter().any(|e| e["kind"] == "crownfall_sell"));
    assert_eq!(game.players[0].gold, 2000 - 600 + ITEMS[WHETSTONE].sells_for());
    command(&mut game, ArenaCommand::Undo);
    assert_eq!(game.players[0].gold, 2000 - 600);
    assert!(holds(&game.players[0].items, WHETSTONE));
    command(&mut game, ArenaCommand::SwapSlots { from: 4, to: 1 });
    assert_eq!(game.players[0].items[1], HEARTWOOD as u8 + 1);
    // Only the shop survives being down: an order to walk is forgotten.
    game.arena_action(0, ArenaAction::Order { seq: 9, order: ArenaOrder::Move { x: 5.0, z: 5.0 } });
    tick(&mut game, 2);
    assert!(game.players[0].orders.current.is_none());
    let ticks = (game.players[0].respawn / TICK) as usize + 2;
    tick(&mut game, ticks);
    let p = &game.players[0];
    assert!(p.respawn <= 0.0);
    assert_eq!(p.stats().health, base_stats(5, 1).health + 130.0);
    assert_eq!(p.hp, p.stats().health);
    assert_eq!(p.stats().attack, base_stats(5, 1).attack + 10.0);
    assert!(p.orders.current.is_none(), "it does not set off for where it clicked while down");
}
#[test]
fn the_shop_refuses_a_second_copy_of_an_opening_item() {
    let mut game = shopper(2000);
    buy(&mut game, TRAIL_KNIFE);
    assert_eq!(game.players[0].gold, 2000 - 250);
    assert_eq!(game.buy_block_for(0, TRAIL_KNIFE), Some(BuyBlock::Held));
    assert_eq!(BuyBlock::Held.label(), "You already carry one");
    let refused = buy(&mut game, TRAIL_KNIFE);
    assert!(!refused.iter().any(|e| e["kind"] == "crownfall_buy"));
    assert_eq!(game.players[0].gold, 2000 - 250);
    assert_eq!(game.players[0].items.iter().filter(|slot| usize::from(**slot) == TRAIL_KNIFE + 1)
        .count(), 1);
    // A part is still bought twice, and the knife again once the first is sold.
    buy(&mut game, WHETSTONE);
    assert_eq!(game.buy_block_for(0, WHETSTONE), None);
    command(&mut game, ArenaCommand::Sell { slot: 4 });
    assert_eq!(game.buy_block_for(0, TRAIL_KNIFE), None);
}
#[test]
fn a_person_at_level_eighteen_with_a_full_bag_has_what_a_bot_with_the_same_has() {
    const FULL: &[usize] = &[GALE_BOW, THORNPIERCER, STONEHIDE_PLATE, ICEBREAKER, NIGHT_EDGE,
        FLEET_SKATES];
    for skill in [0.35, 0.7, 0.95] {
        let mut game = duel([5, 5], 18, [FULL, FULL]);
        game.players[0].is_bot = false;
        game.players[1].skill = skill;
        let (person, bot) = (game.players[0].stats(), game.players[1].stats());
        assert_eq!(person, bot, "a bot of skill {skill} has other stats than a person");
        let bare = base_stats(5, 18);
        let bought = FULL.iter().map(|item| ITEMS[*item].stats.attack).sum::<f32>();
        assert!(bought > 100.0);
        assert_eq!(person.attack, bare.attack + bought);
        assert!(person.attack_speed > bare.attack_speed);
        assert_eq!(game.players[0].ranks, [5, 5, 5, 3]);
        for slot in 0..4 {
            assert_eq!(game.ability_damage(0, slot), game.ability_damage(1, slot));
        }
        let on_bot = strike(&mut game, 0, 1, person.attack, DamageType::Physical, CAST_BASIC).0;
        let on_person = strike(&mut game, 1, 0, bot.attack, DamageType::Physical, CAST_BASIC).0;
        assert_eq!(on_bot.health, on_person.health);
    }
}
#[test]
fn a_knocked_out_bot_buys_without_waiting_for_the_hut() {
    let mut game = duel([5, 3], 1, [&[], &[]]);
    game.bot_shop_on = true;
    game.players[0].shopped = true;
    game.players[1].shopped = true;
    let mut events = Vec::new();
    game.knock_out(0, Some(1), "champion", &mut events);
    game.players[0].gold = 450;
    tick(&mut game, 2);
    assert!(game.players[0].respawn > 0.0);
    assert!(holds(&game.players[0].items, WHETSTONE), "{:?}", game.players[0].items);
}
#[test]
fn a_whole_tree_is_bought_at_once_and_a_full_bag_still_combines() {
    let mut game = shopper(1350);
    buy(&mut game, GALE_BOW);
    assert_eq!((game.players[0].items[4], game.players[0].gold), (GALE_BOW as u8 + 1, 0));
    let mut game = shopper(8000);
    for item in [AMBER_SHELL, WIND_CHARM, TRAIL_BOOTS, WHETSTONE, WHETSTONE, HEARTWOOD, IRON_SCALE, WOVEN_WARD] {
        buy(&mut game, item);
    }
    assert!(game.players[0].items.iter().all(|slot| *slot > 0));
    assert_eq!(game.buy_block_for(0, QUICK_FEATHER), Some(BuyBlock::Room));
    buy(&mut game, QUICK_FEATHER);
    assert!(!holds(&game.players[0].items, QUICK_FEATHER));
    assert_eq!(game.buy_block_for(0, TWIN_FANG), None);
    buy(&mut game, TWIN_FANG);
    assert!(holds(&game.players[0].items, TWIN_FANG));
    assert_eq!(game.players[0].items.iter().filter(|slot| **slot == 0).count(), 1);
}
#[test]
fn flasks_stack_to_three_in_one_slot_and_restore_over_time() {
    let mut game = shopper(400);
    for _ in 0..4 { buy(&mut game, FLASK); }
    assert_eq!((game.players[0].flasks, game.players[0].gold), (3, 400 - 120));
    assert_eq!(game.players[0].items.iter().filter(|slot| **slot > 0).count(), 1);
    assert_eq!(game.buy_block_for(0, FLASK), Some(BuyBlock::Flasks));
    game.players[0].runner = Runner::at(0.0, LANE_Z[1]);
    game.players[1].runner = Runner::at(30.0, LANE_Z[0]);
    game.players[0].hp = 100.0;
    game.players[0].mana = 20.0;
    command(&mut game, ArenaCommand::UseFlask);
    command(&mut game, ArenaCommand::UseFlask);
    assert_eq!(game.players[0].flasks, 2, "a second flask waits for the first to finish");
    let before = (game.players[0].hp, game.players[0].mana);
    // Being hit by a champion does not stop it.
    strike(&mut game, 1, 0, 10.0, DamageType::True, CAST_BASIC);
    tick(&mut game, (FLASK_SECONDS / TICK) as usize + 30);
    let regen = game.players[0].stats();
    let gained = game.players[0].hp - before.0 + 10.0 - regen.health_regen * (FLASK_SECONDS + 0.5);
    assert!((gained - FLASK_HEALTH).abs() < 12.0, "a flask restored {gained}");
    let mana = game.players[0].mana - before.1 - regen.mana_regen * (FLASK_SECONDS + 0.5);
    assert!((mana - FLASK_MANA).abs() < 8.0, "a flask restored {mana} mana");
    command(&mut game, ArenaCommand::UseFlask);
    tick(&mut game, (FLASK_SECONDS / TICK) as usize + 30);
    command(&mut game, ArenaCommand::UseFlask);
    assert_eq!(game.players[0].flasks, 0);
    assert!(!holds(&game.players[0].items, FLASK), "the empty slot is free again");
}
#[test]
fn only_one_active_item_and_one_charm_a_team() {
    let mut game = shopper(6000);
    buy(&mut game, AMBER_SHELL);
    assert_eq!(game.buy_block_for(0, AMBER_SHELL), Some(BuyBlock::Held));
    assert_eq!(game.buy_block_for(0, WIND_CHARM), None);
    buy(&mut game, WIND_CHARM);
    assert_eq!(game.buy_block_for(0, GALE_STEP), Some(BuyBlock::Active));
    buy(&mut game, GALE_STEP);
    assert!(!holds(&game.players[0].items, GALE_STEP));
    assert_eq!(BuyBlock::Active.label(), "You already carry two active items");
    let contestants = (0..8).map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = PetArena::new(1, &contestants, 5);
    game.time = DRAFT + MATCH_HOLD + 1.0;
    let support = game.players.iter().position(|p| p.team == 0 && p.position == Some(2)).unwrap();
    let other = game.players.iter().position(|p| p.team == 0 && p.position == Some(0)).unwrap();
    game.players[support].items[0] = SHARING_CHARM as u8 + 1;
    assert_eq!(game.buy_block_for(other, SHARING_CHARM), Some(BuyBlock::Charm));
    assert_eq!(game.buy_block_for(support, HEARTWOOD), None);
    let enemy = game.players.iter().position(|p| p.team == 1).unwrap();
    assert_eq!(game.buy_block_for(enemy, SHARING_CHARM), None);
}
#[test]
fn selling_returns_three_fifths_and_undo_returns_everything() {
    let mut game = shopper(2000);
    buy(&mut game, WHETSTONE);
    buy(&mut game, WHETSTONE);
    buy(&mut game, TWIN_FANG);
    let gold = game.players[0].gold;
    assert!(game.snapshot()["players"][0]["undo"] == true);
    // Undo after a purchase that used parts gives the parts back in their slots.
    command(&mut game, ArenaCommand::Undo);
    assert_eq!(game.players[0].items[4..6], [WHETSTONE as u8 + 1; 2]);
    assert_eq!(game.players[0].gold, gold + 150);
    command(&mut game, ArenaCommand::Undo);
    assert_eq!(game.players[0].gold, gold + 150, "only the last step can be undone");
    let events = command(&mut game, ArenaCommand::Sell { slot: 4 });
    assert!(events.iter().any(|e| e["kind"] == "crownfall_sell" && e["refund"] == 180));
    assert_eq!(game.players[0].items[4], 0);
    assert_eq!(game.players[0].stats().attack, base_stats(5, 1).attack + 10.0);
    command(&mut game, ArenaCommand::Undo);
    assert_eq!(game.players[0].items[4], WHETSTONE as u8 + 1);
    assert_eq!(game.players[0].gold, gold + 150);
    assert_eq!(ITEMS[FLASK].sells_for(), 40);
    assert_eq!(ITEMS[TRAIL_KNIFE].sells_for(), 250);
    assert_eq!(ITEMS[STAR_CORE].sells_for(), 870);
    // Leaving the fountain ends the offer; so does taking damage.
    buy(&mut game, HEARTWOOD);
    game.players[0].runner = Runner::at(0.0, 0.0);
    tick(&mut game, 2);
    assert!(game.players[0].undo.is_none());
    let mut game = shopper(600);
    buy(&mut game, HEARTWOOD);
    strike(&mut game, 1, 0, 5.0, DamageType::True, CAST_BASIC);
    assert!(game.players[0].undo.is_none());
    // Slots can be reordered anywhere (including dragging a passive item into slot 0 or Sight Beacon into slot 1).
    command(&mut game, ArenaCommand::SwapSlots { from: 4, to: 0 });
    assert_eq!((game.players[0].items[4], game.players[0].items[0]), (0, HEARTWOOD as u8 + 1));
}
#[test]
fn an_active_item_keeps_its_cooldown_when_sold_and_bought_again() {
    let mut game = shopper(4000);
    buy(&mut game, AMBER_SHELL);
    let events = command(&mut game, ArenaCommand::UseItem);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_item"));
    assert!(game.players[0].effects.has(EffectKind::Stasis));
    assert!(game.players[0].undo.is_none(), "using the item ends the undo");
    tick(&mut game, (ITEM_STASIS / TICK) as usize + 10);
    command(&mut game, ArenaCommand::Sell { slot: 0 });
    buy(&mut game, AMBER_SHELL);
    assert!(game.players[0].item_cds[0] > AMBER_COOLDOWN - 5.0);
    assert!((2180..2186).contains(&game.players[0].gold), "rebuying costs the full price");
    assert!(command(&mut game, ArenaCommand::UseItem).iter().all(|e| e["kind"] != "crownfall_item"));
}
#[test]
fn only_the_faster_boots_count_and_star_core_raises_all_spell() {
    let mut held = [0u8; INVENTORY_SLOTS];
    held[0] = TRAIL_BOOTS as u8 + 1;
    held[1] = GUARD_SKATES as u8 + 1;
    let bonus = inventory_bonus(&held);
    assert_eq!((bonus.move_speed, bonus.armor), (0.6, 15.0));
    held[2] = FLEET_SKATES as u8 + 1;
    let bonus = inventory_bonus(&held);
    assert_eq!((bonus.move_speed, bonus.armor), (0.85, 0.0));
    let held = [STAR_CORE as u8 + 1, GLOWSHARD as u8 + 1, 0, 0, 0, 0, 0, 0];
    assert!((inventory_bonus(&held).spell - 96.0 * 1.15).abs() < 0.01);
}
#[test]
fn pierce_ignores_a_share_of_the_matching_defence() {
    for (item, kind) in [(THORNPIERCER, DamageType::Physical), (VOID_NEEDLE, DamageType::Magic)] {
        let other = if kind == DamageType::Physical { DamageType::Magic } else { DamageType::Physical };
        let mut plain = duel([5, 3], 9, [&[], &[]]);
        let mut pierced = duel([5, 3], 9, [&[], &[]]);
        pierced.players[0].grant(&[item]);
        let stats = plain.players[1].stats();
        let defence = if kind == DamageType::Physical { stats.armor } else { stats.resist };
        let landed = strike(&mut pierced, 0, 1, 100.0, kind, 0).0.health;
        assert!((landed - 100.0 * mitigation(defence, PIERCE_SHARE)).abs() < 0.01);
        assert!(landed > strike(&mut plain, 0, 1, 100.0, kind, 0).0.health);
        let a = strike(&mut pierced, 0, 1, 100.0, other, 0).0.health;
        let b = strike(&mut plain, 0, 1, 100.0, other, 0).0.health;
        assert!((a - b).abs() < 0.01, "{} leaves the other damage type alone", ITEMS[item].name);
    }
}
#[test]
fn gale_bow_adds_magic_damage_to_every_third_attack_on_one_target() {
    let mut game = duel([5, 3], 6, [&[GALE_BOW], &[]]);
    let expected = (THIRD_SHOT_BASE + THIRD_SHOT_PER_LEVEL * 6.0)
        * mitigation(game.players[1].stats().resist, 0.0);
    let mut seen = Vec::new();
    for _ in 0..6 {
        seen.push(procs(&strike(&mut game, 0, 1, 40.0, DamageType::Physical, CAST_BASIC).1,
            GALE_BOW));
    }
    assert!(seen[0].is_empty() && seen[1].is_empty() && seen[3].is_empty());
    assert!((seen[2][0] - expected).abs() < 0.01 && seen[5].len() == 1);
    // An ability is not a basic attack, and a new target starts the count again.
    assert!(procs(&strike(&mut game, 0, 1, 40.0, DamageType::Physical, 0).1, GALE_BOW).is_empty());
    let target = pet(&mut game, PetKind::Plow, 1, 0.0, LANE_Z[1], 900.0);
    let mut events = Vec::new();
    for _ in 0..2 { game.basic_on_pet(0, target, 0.0, &mut events); }
    let before = game.minions[target].hp;
    game.basic_on_pet(0, target, 0.0, &mut events);
    let attack = game.players[0].stats().attack;
    assert!((before - game.minions[target].hp - attack - (THIRD_SHOT_BASE + 24.0)).abs() < 0.01);
}
#[test]
fn night_edge_opens_on_a_champion_not_hit_for_ten_seconds() {
    let mut game = duel([1, 3], 6, [&[NIGHT_EDGE], &[]]);
    let expected = (AMBUSH_BASE + AMBUSH_PER_LEVEL * 6.0)
        * mitigation(game.players[1].stats().armor, 0.0);
    let first = procs(&strike(&mut game, 0, 1, 40.0, DamageType::Magic, 0).1, NIGHT_EDGE);
    assert!((first[0] - expected).abs() < 0.01);
    assert!(procs(&strike(&mut game, 0, 1, 40.0, DamageType::Physical, CAST_BASIC).1, NIGHT_EDGE)
        .is_empty());
    game.time += AMBUSH_SECONDS - 1.0;
    assert!(procs(&strike(&mut game, 0, 1, 40.0, DamageType::Physical, CAST_BASIC).1, NIGHT_EDGE)
        .is_empty(), "each hit keeps the target marked");
    game.time += AMBUSH_SECONDS + 0.1;
    assert_eq!(procs(&strike(&mut game, 0, 1, 40.0, DamageType::Physical, CAST_BASIC).1,
        NIGHT_EDGE).len(), 1);
}
#[test]
fn leech_fang_heals_from_physical_damage_and_less_from_area_damage() {
    let mut game = duel([3, 7], 6, [&[LEECH_FANG], &[]]);
    game.players[0].hp = 200.0;
    let dealt = strike(&mut game, 0, 1, 100.0, DamageType::Physical, CAST_BASIC).0.health;
    assert!((game.players[0].hp - 200.0 - dealt * DRAIN_SHARE).abs() < 0.01);
    game.players[0].hp = 200.0;
    let dealt = strike(&mut game, 0, 1, 100.0, DamageType::Physical, 3).0.health;
    assert!((game.players[0].hp - 200.0 - dealt * DRAIN_AREA_SHARE).abs() < 0.01);
    game.players[0].hp = 200.0;
    strike(&mut game, 0, 1, 100.0, DamageType::Magic, 0);
    assert_eq!(game.players[0].hp, 200.0);
    let target = pet(&mut game, PetKind::Guard, 1, 0.0, LANE_Z[1], 400.0);
    game.basic_on_pet(0, target, 0.0, &mut Vec::new());
    let attack = game.players[0].stats().attack;
    assert!((game.players[0].hp - 200.0 - attack * DRAIN_SHARE).abs() < 0.01);
}
#[test]
fn icebreaker_hits_structures_harder_under_the_same_limit() {
    let plain = duel([5, 3], 9, [&[], &[]]);
    let mut breaker = duel([5, 3], 9, [&[], &[]]);
    breaker.players[0].grant(&[ICEBREAKER]);
    let attack = breaker.players[0].stats().attack;
    assert!((breaker.structure_hit(0, 100_000.0) - attack * (1.0 + BREAKER_SHARE)).abs() < 0.01);
    assert_eq!(breaker.structure_hit(0, 1000.0), 1000.0 * STRUCTURE_HIT_CAP);
    assert!(plain.structure_hit(0, 100_000.0) < breaker.structure_hit(0, 100_000.0));
}
#[test]
fn frost_lens_slows_with_abilities_and_not_with_attacks() {
    let mut game = duel([6, 3], 6, [&[FROST_LENS], &[]]);
    strike(&mut game, 0, 1, 40.0, DamageType::Physical, CAST_BASIC);
    assert_eq!(game.players[1].effects.slow(), 0.0);
    strike(&mut game, 0, 1, 40.0, DamageType::Magic, 0);
    assert_eq!(game.players[1].effects.slow(), RIME_SLOW);
    assert!((game.players[1].effects.left(EffectKind::Slow) - RIME_SECONDS).abs() < 0.01);
}
#[test]
fn echo_bell_empowers_one_attack_after_a_cast() {
    let mut game = duel([2, 3], 6, [&[ECHO_BELL], &[]]);
    let spell = game.players[0].stats().spell;
    let expected = (ECHO_BASE + ECHO_SPELL * spell) * mitigation(game.players[1].stats().resist, 0.0);
    assert!(procs(&strike(&mut game, 0, 1, 30.0, DamageType::Physical, CAST_BASIC).1, ECHO_BELL)
        .is_empty(), "no cast, no echo");
    game.item_on_cast(0);
    let echo = procs(&strike(&mut game, 0, 1, 30.0, DamageType::Physical, CAST_BASIC).1, ECHO_BELL);
    assert!((echo[0] - expected).abs() < 0.01);
    assert!(procs(&strike(&mut game, 0, 1, 30.0, DamageType::Physical, CAST_BASIC).1, ECHO_BELL)
        .is_empty(), "one attack only");
    game.item_on_cast(0);
    assert!(procs(&strike(&mut game, 0, 1, 30.0, DamageType::Physical, CAST_BASIC).1, ECHO_BELL)
        .is_empty(), "once every two seconds");
    game.time += ECHO_COOLDOWN;
    game.item_on_cast(0);
    game.time += ECHO_WINDOW + 0.1;
    assert!(procs(&strike(&mut game, 0, 1, 30.0, DamageType::Physical, CAST_BASIC).1, ECHO_BELL)
        .is_empty(), "the echo fades after four seconds");
}
#[test]
fn quickening_glass_shortens_basic_cooldowns_on_a_takedown_or_assist() {
    let mut game = duel([0, 3], 6, [&[QUICKENING_GLASS], &[]]);
    game.players[0].cooldown = [8.0, 4.0, 2.0, 60.0];
    game.players[1].hp = 1.0;
    strike(&mut game, 0, 1, 500.0, DamageType::True, 0);
    assert_eq!(game.players[0].cooldown, [6.0, 3.0, 1.5, 60.0]);
}
#[test]
fn stonehide_plate_blunts_whoever_attacks_its_wearer() {
    let mut game = duel([5, 3], 9, [&[], &[STONEHIDE_PLATE]]);
    let speed = game.players[0].stats().attack_speed;
    strike(&mut game, 0, 1, 40.0, DamageType::Magic, 0);
    assert_eq!(game.players[0].stats().attack_speed, speed, "abilities are not blunted");
    strike(&mut game, 0, 1, 40.0, DamageType::Physical, CAST_BASIC);
    assert!((game.players[0].stats().attack_speed - speed * (1.0 - BLUNT_SHARE)).abs() < 0.001);
    game.players[1].runner = Runner::at(25.0, LANE_Z[1]);
    tick(&mut game, (BLUNT_SECONDS / TICK) as usize + 2);
    assert_eq!(game.players[0].stats().attack_speed, speed);
}
#[test]
fn spellbreak_shroud_absorbs_magic_only_and_refills_after_ten_quiet_seconds() {
    let mut game = duel([0, 3], 6, [&[], &[SPELLBREAK_SHROUD]]);
    let veil = VEIL_BASE + VEIL_PER_LEVEL * 6.0;
    assert_eq!(game.players[1].veil, veil);
    let physical = strike(&mut game, 0, 1, 50.0, DamageType::Physical, CAST_BASIC).0;
    assert!(physical.health > 0.0 && physical.shield == 0.0);
    let magic = strike(&mut game, 0, 1, 50.0, DamageType::Magic, 0).0;
    assert!(magic.health == 0.0 && magic.shield > 0.0);
    assert!((game.players[1].veil - (veil - magic.shield)).abs() < 0.01);
    let big = strike(&mut game, 0, 1, 2000.0, DamageType::Magic, 0).0;
    assert!(big.health > 0.0 && game.players[1].veil == 0.0);
    game.players[1].hp = 500.0;
    game.players[1].runner = Runner::at(25.0, LANE_Z[1]);
    tick(&mut game, ((VEIL_REFILL - 1.0) / TICK) as usize);
    assert_eq!(game.players[1].veil, 0.0);
    strike(&mut game, 0, 1, 20.0, DamageType::Physical, CAST_BASIC);
    tick(&mut game, (1.5 / TICK) as usize);
    assert_eq!(game.players[1].veil, veil, "physical damage does not hold the refill back");
    assert_eq!(game.snapshot()["players"][1]["veil"], veil);
}
#[test]
fn heartoak_core_regenerates_after_six_seconds_unhurt() {
    let mut game = duel([0, 3], 6, [&[], &[HEARTOAK_CORE]]);
    let stats = game.players[1].stats();
    game.players[1].hp = 300.0;
    strike(&mut game, 0, 1, 10.0, DamageType::True, CAST_BASIC);
    game.players[0].runner = Runner::at(-25.0, LANE_Z[1]);
    tick(&mut game, (SECOND_BREATH_WAIT / TICK) as usize - 5);
    let waited = game.players[1].hp;
    assert!(waited < 290.0 + stats.health_regen * SECOND_BREATH_WAIT + 1.0);
    tick(&mut game, (2.0 / TICK) as usize);
    let gained = game.players[1].hp - waited - stats.health_regen * 2.0;
    assert!((gained - stats.health * SECOND_BREATH_SHARE * 2.0).abs() < stats.health * 0.006,
        "regenerated {gained}");
}
#[test]
fn pocket_ember_shields_once_when_its_holder_is_brought_low() {
    let mut game = duel([0, 5], 6, [&[], &[POCKET_EMBER]]);
    let health = game.players[1].stats().health;
    game.players[1].hp = health * 0.5;
    let (_, events) = strike(&mut game, 0, 1, health * 0.1, DamageType::True, 0);
    assert!(procs(&events, POCKET_EMBER).is_empty() && game.players[1].effects.shield() == 0.0);
    let (_, events) = strike(&mut game, 0, 1, health * 0.15, DamageType::True, 0);
    assert!((procs(&events, POCKET_EMBER)[0] - health * EMBER_SHARE).abs() < 0.01);
    assert!((game.players[1].effects.left(EffectKind::Shield) - EMBER_SECONDS).abs() < 0.01);
    tick(&mut game, (EMBER_SECONDS / TICK) as usize + 2);
    assert_eq!(game.players[1].effects.shield(), 0.0);
    let (_, events) = strike(&mut game, 0, 1, 5.0, DamageType::True, 0);
    assert!(procs(&events, POCKET_EMBER).is_empty(), "once every ninety seconds");
    game.time += EMBER_COOLDOWN;
    let (_, events) = strike(&mut game, 0, 1, 5.0, DamageType::True, 0);
    assert_eq!(procs(&events, POCKET_EMBER).len(), 1);
}
#[test]
fn gentle_chime_strengthens_heals_and_shields_and_rally_horn_quickens_the_ally() {
    let contestants = [Contestant::bot(0, 1.0).on_team(0), Contestant::bot(1, 1.0).on_team(0),
        Contestant::bot(2, 1.0).on_team(1)];
    let stage = |items: &[usize]| {
        let mut game = PetArena::new(1, &contestants, 3);
        game.time = DRAFT + MATCH_HOLD + 5.0;
        game.minion_wave = f32::MAX;
        for p in &mut game.players {
            p.selected = true;
            p.shopped = true;
            p.runner = Runner::at(f32::from(p.seat) * 2.0, LANE_Z[1]);
            p.hp = 100.0;
        }
        game.players[0].grant(items);
        game
    };
    let mut plain = stage(&[]);
    let mut kind = stage(&[GENTLE_CHIME]);
    let healed = plain.support_heal(0, 1, 100.0);
    assert!((kind.support_heal(0, 1, 100.0) - healed * (1.0 + KINDNESS_SHARE)).abs() < 0.01);
    let shield = plain.support_shield(0, 1, 50.0, 3.0, 1);
    assert!((kind.support_shield(0, 1, 50.0, 3.0, 1) - shield * (1.0 + KINDNESS_SHARE)).abs() < 0.01);
    let mut horn = stage(&[RALLY_HORN]);
    let speed = horn.players[1].stats().attack_speed;
    horn.support_shield(0, 0, 50.0, 3.0, 1);
    assert_eq!(horn.players[0].effects.attack_speed(), 0.0, "an ally, not yourself");
    horn.support_heal(0, 1, 50.0);
    assert!((horn.players[1].stats().attack_speed - speed * (1.0 + RALLY_SHARE)).abs() < 0.001);
    assert!((horn.players[1].effects.left(EffectKind::Rallied) - RALLY_SECONDS).abs() < 0.01);
    // Wind Charm: the holder and allies within reach, nobody else.
    let mut wind = stage(&[WIND_CHARM]);
    wind.players[2].runner = Runner::at(1.0, LANE_Z[1]);
    assert!(wind.use_active(0, &mut Vec::new()));
    assert_eq!(wind.players[0].effects.haste(), WIND_HASTE);
    assert_eq!(wind.players[1].effects.haste(), WIND_HASTE);
    assert_eq!(wind.players[2].effects.haste(), 0.0);
    assert_eq!(wind.players[0].item_cds[0], WIND_COOLDOWN);
    // Warden's Banner: allies in reach gain defence, the holder does not,
    // and two Banners do not add up.
    let mut banner = stage(&[WARDENS_BANNER]);
    let armor = banner.players[1].stats().armor;
    let own = banner.players[0].stats().armor;
    banner.step(&[], TICK, &mut Vec::new());
    assert_eq!(banner.players[1].stats().armor, armor + BANNER_DEFENCE);
    assert_eq!(banner.players[1].stats().resist,
        base_stats(banner.players[1].champ, 1).resist + BANNER_DEFENCE);
    assert_eq!(banner.players[0].stats().armor, own);
    banner.players[1].grant(&[WARDENS_BANNER]);
    banner.step(&[], TICK, &mut Vec::new());
    assert_eq!(banner.players[0].stats().armor, own + BANNER_DEFENCE);
    assert_eq!(banner.players[1].stats().armor, armor + 25.0 + BANNER_DEFENCE);
    banner.players[1].runner = Runner::at(BANNER_RANGE + 1.0, LANE_Z[1]);
    banner.step(&[], TICK, &mut Vec::new());
    assert_eq!(banner.players[0].stats().armor, own);
}
#[test]
fn bitterroot_wounds_and_a_wound_weakens_healing() {
    let mut game = duel([0, 4], 6, [&[BITTERROOT], &[]]);
    strike(&mut game, 0, 1, 20.0, DamageType::Magic, 0);
    assert!((game.players[1].effects.left(EffectKind::Wound) - WOUND_SECONDS).abs() < 0.01);
    game.players[1].hp = 100.0;
    assert!((game.heal(1, 100.0) - 100.0 * WOUND_SHARE).abs() < 0.01);
}
#[test]
fn the_sharing_charm_pays_for_an_allys_last_hits_and_cannot_be_farmed() {
    let contestants = [Contestant::bot(0, 1.0).on_team(0), Contestant::bot(1, 1.0).on_team(0),
        Contestant::bot(2, 1.0).on_team(1)];
    let mut game = PetArena::new(1, &contestants, 3);
    game.time = DRAFT + MATCH_HOLD + 5.0;
    game.minion_wave = f32::MAX;
    for p in &mut game.players {
        p.selected = true;
        p.shopped = true;
        p.runner = Runner::at(f32::from(p.seat) * 2.0, LANE_Z[1]);
    }
    game.players[2].runner = Runner::at(30.0, LANE_Z[0]);
    game.players[1].grant(&[SHARING_CHARM]);
    assert_eq!(game.players[1].stats().health, base_stats(game.players[1].champ, 1).health + 60.0);
    let mut last_hit = |game: &mut PetArena, by: usize| {
        let target = pet(game, PetKind::Guard, 1, 1.0, LANE_Z[1], 1.0);
        let before = [game.players[0].gold, game.players[1].gold];
        game.damage_pet(target, 5.0, Some(by), &mut Vec::new());
        game.minions.clear();
        [game.players[0].gold - before[0], game.players[1].gold - before[1]]
    };
    let guard = (f32::from(PetKind::Guard.stats().gold) * CLASH_PET_GOLD).round() as u16;
    assert_eq!(last_hit(&mut game, 0), [guard, CHARM_GOLD]);
    // The holder's own last hit pays the holder the pet and nothing more.
    assert_eq!(last_hit(&mut game, 1), [0, guard]);
    assert_eq!(last_hit(&mut game, 0), [guard, CHARM_GOLD], "one last hit is allowed");
    game.time += 5.0;
    assert_eq!(last_hit(&mut game, 1), [0, guard]);
    assert_eq!(last_hit(&mut game, 0), [guard, 0], "two in twenty seconds switch the Charm off");
    game.time += CHARM_QUIET - 1.0;
    assert_eq!(last_hit(&mut game, 0), [guard, 0]);
    game.time += 1.5;
    assert_eq!(last_hit(&mut game, 0), [guard, CHARM_GOLD]);
    // Out of reach it pays nothing.
    game.players[1].runner = Runner::at(CHARM_RANGE + 3.0, LANE_Z[1]);
    assert_eq!(last_hit(&mut game, 0), [guard, 0]);
    assert_eq!(game.camp_damage_share(0), 1.0);
    game.players[0].grant(&[TRAIL_KNIFE]);
    assert_eq!(game.camp_damage_share(0), 1.0 + KNIFE_CAMP_DAMAGE);
}
#[test]
fn bounties_and_cheap_deaths_are_the_designs_table() {
    assert_eq!(takedown_gold(0, 0), 150);
    assert_eq!([3, 4, 5, 9].map(|streak| takedown_gold(streak, 0)), [200, 250, 300, 300]);
    assert_eq!([1, 2, 3, 7].map(|deaths| takedown_gold(0, deaths)), [120, 90, 60, 60]);
    assert_eq!(takedown_gold(3, 2), 200, "a streak outranks the victim's own deaths");
}
#[test]
fn gold_starts_at_four_hundred_and_trickles_once_the_gates_open() {
    let contestants = (0..8).map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = PetArena::new(1, &contestants, 9);
    assert!(game.players.iter().all(|p| p.gold == START_GOLD && p.earned == 400));
    game.time = DRAFT;
    for _ in 0..(MATCH_HOLD / 0.05) as usize - 2 { game.step(&[], 0.05, &mut Vec::new()); }
    assert!(game.players.iter().all(|p| p.earned == 400), "nothing before the gates open");
    game.minion_wave = f32::MAX;
    for _ in 0..(10.0 / 0.05) as usize + 4 { game.step(&[], 0.05, &mut Vec::new()); }
    assert!(game.players.iter().all(|p| (419..=421).contains(&p.earned)),
        "Clash trickles CLASH_PASSIVE_GOLD (2.0/s): {:?}",
        game.players.iter().map(|p| p.earned).collect::<Vec<_>>());
    // Summit 5v5 keeps classic PASSIVE_GOLD (1.0/s).
    let summit_c = (0..10).map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut summit = PetArena::new_summit(&summit_c, 9);
    summit.time = DRAFT;
    for _ in 0..(MATCH_HOLD / 0.05) as usize - 2 { summit.step(&[], 0.05, &mut Vec::new()); }
    assert!(summit.players.iter().all(|p| p.earned == 400), "nothing before Summit gates open");
    summit.minion_wave = f32::MAX;
    for _ in 0..(10.0 / 0.05) as usize + 4 { summit.step(&[], 0.05, &mut Vec::new()); }
    assert!(summit.players.iter().all(|p| (409..=411).contains(&p.earned)),
        "Summit trickles PASSIVE_GOLD (1.0/s): {:?}",
        summit.players.iter().map(|p| p.earned).collect::<Vec<_>>());
    // Bots open on their recommended start.
    for p in &game.players {
        let build = recommended_build(p.champ, p.position);
        assert!(holds(&p.items, build.start), "{} holds its start", CHAMPIONS[p.champ]);
        assert_eq!(p.flasks, build.flasks);
        assert!(p.gold < 60);
    }
    assert_eq!(game.players.iter().filter(|p| holds(&p.items, SHARING_CHARM)).count(), 2);
    let short = PetArena::new_short(&contestants[..2], 9);
    assert!(short.players.iter().all(|p| p.gold == SHORT_START_GOLD));
}
#[test]
fn a_takedown_pays_the_killer_the_first_bonus_and_three_assisters() {
    let contestants = (0..8).map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = PetArena::new(1, &contestants, 9);
    game.time = DRAFT + 60.0;
    for p in &mut game.players {
        p.shopped = true;
        p.runner = Runner::at(if p.team == 0 { 0.0 } else { 40.0 }, 0.0);
    }
    let victim = game.players.iter().position(|p| p.team == 1).unwrap();
    game.players[victim].runner = Runner::at(1.0, 0.0);
    let team = game.players.iter().enumerate().filter(|(_, p)| p.team == 0).map(|(i, _)| i)
        .collect::<Vec<_>>();
    let gold = |game: &PetArena| team.iter().map(|i| game.players[*i].gold).collect::<Vec<_>>();
    let before = gold(&game);
    let mut events = Vec::new();
    for &ally in &team[1..] {
        game.strike(ally, victim, 5.0, DamageType::True, 0, None, &mut events);
    }
    game.players[victim].hp = 1.0;
    game.strike(team[0], victim, 50.0, DamageType::True, 0, None, &mut events);
    let after = gold(&game);
    assert_eq!(after[0] - before[0], TAKEDOWN_GOLD + FIRST_TAKEDOWN_GOLD);
    assert!(after[1..].iter().zip(&before[1..]).all(|(a, b)| a - b == ASSIST_GOLD));
    assert!(events.iter().any(|e| e["kind"] == "crownfall_ko_notice" && e["first"] == true
        && e["gold"] == 200));
    // The second takedown of the match carries no bonus, and this victim is
    // now worth less.
    game.players[victim].respawn = 0.0;
    game.players[victim].hp = 1.0;
    let before = gold(&game);
    game.strike(team[0], victim, 50.0, DamageType::True, 0, None, &mut events);
    assert_eq!(gold(&game)[0] - before[0], takedown_gold(0, 1));
    assert_eq!(game.players[team[0]].earned, 400 + 200 + 120);
}
#[test]
fn a_tower_and_the_rift_pay_the_whole_team() {
    let contestants = (0..8).map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = PetArena::new(1, &contestants, 9);
    game.time = DRAFT + 60.0;
    for p in &mut game.players { p.runner = Runner::at(if p.team == 0 { -30.0 } else { 30.0 }, 0.0); }
    let tower = game.towers.iter().position(|t| t.team == 1 && t.tier == 0).unwrap();
    let (x, z) = (game.towers[tower].x, game.towers[tower].z);
    pet(&mut game, PetKind::Guard, 0, x - 2.0, z, 400.0);
    game.towers[tower].hp = 1.0;
    let mut events = Vec::new();
    game.damage_tower(tower, 50.0, &mut events);
    assert!(game.players.iter().all(|p| p.gold == START_GOLD + if p.team == 0 { TOWER_GOLD }
        else { 0 }));
    game.rift_reward(1, &mut events);
    assert!(game.players.iter().all(|p| p.gold == START_GOLD + if p.team == 0 { TOWER_GOLD }
        else { RIFT_GOLD }));
    assert!(game.players.iter().filter(|p| p.team == 1).all(|p| p.xp >= RIFT_XP));
}
#[test]
fn every_class_has_a_build_it_can_afford_to_open_and_finish_from_the_shop() {
    for champion in 0..CHAMPIONS.len() {
        for position in [None, Some(0), Some(1), Some(2), Some(3), Some(4)] {
            let build = recommended_build(champion, position);
            let opening = ITEMS[build.start].cost + 40 * u16::from(build.flasks);
            assert!(opening <= START_GOLD, "{} opens for {opening}", CHAMPIONS[champion]);
            assert!(build.core.iter().all(|item| ITEMS[*item].tier == ItemTier::Finished));
            for (index, item) in build.core.iter().enumerate() {
                assert!(!build.core[..index].contains(item), "{} twice", ITEMS[*item].name);
            }
            assert_eq!(build.core.iter().filter(|item| ITEMS[**item].active()).count()
                .min(1), build.core.iter().filter(|item| ITEMS[**item].active()).count(),
                "a build holds one active item at most");
            assert_eq!(ITEMS[build.boots].tier, ItemTier::Boots);
            assert_eq!(build.situational.len(), 3);
            for (item, reason) in build.situational {
                assert!(reason.split_whitespace().count() <= 6 && !reason.contains('\u{2014}'));
                assert_eq!(ITEMS[*item].tier, ItemTier::Finished);
            }
            assert_eq!(build.start == TRAIL_KNIFE, position == Some(3),
                "the Roamer seat opens on the Trail Knife");
        }
    }
    assert_eq!(recommended_build(4, Some(2)).start, SHARING_CHARM);
    assert_eq!(recommended_build(4, Some(0)).start, GLOWSHARD);
}
#[test]
fn a_bot_at_the_fountain_buys_the_furthest_step_it_can_afford() {
    let mut game = duel([5, 3], 1, [&[], &[]]);
    let home = HUT_POS[0];
    game.bot_shop_on = true;
    game.players[1].shopped = true;
    game.players[0].shopped = false;
    game.players[0].gold = START_GOLD;
    game.players[0].runner = Runner::at(home.0 + 2.0, home.1);
    tick(&mut game, 2);
    assert_eq!(game.players[0].items[..2], [WHETSTONE as u8 + 1, FLASK as u8 + 1]);
    assert!(!game.bot_wants_shop(0));
    // Enough for the mid-tier step: Quickfang from the Whetstone it holds.
    game.players[0].gold = 450;
    assert!(game.bot_wants_shop(0));
    tick(&mut game, 2);
    assert!(holds(&game.players[0].items, QUICKFANG));
    assert!((30..33).contains(&game.players[0].gold));
    game.players[0].gold = 700;
    tick(&mut game, 2);
    assert!(holds(&game.players[0].items, GALE_BOW) && game.players[0].gold >= 70);
    // With a finished item in hand the light boots come next, then parts.
    game.players[0].gold = 620;
    tick(&mut game, 2);
    assert!(holds(&game.players[0].items, TRAIL_BOOTS));
    assert!(holds(&game.players[0].items, WHETSTONE), "{:?}", game.players[0].items);
    // An Easy bot stops at three finished items; a Steady one carries on.
    for (skill, expected) in [(0.35, 3), (0.7, 5)] {
        let mut game = duel([5, 3], 1, [&[], &[]]);
        game.bot_shop_on = true;
        game.players[1].shopped = true;
        game.players[0].skill = skill;
        game.players[0].shopped = false;
        game.players[0].gold = 9000;
        game.players[0].runner = Runner::at(home.0 + 2.0, home.1);
        tick(&mut game, 4);
        assert_eq!(finished_count(&game.players[0].items), expected, "skill {skill}");
        assert!(game.players[0].items.iter().any(|slot| *slot > 0
            && ITEMS[usize::from(*slot) - 1].tier == ItemTier::Boots));
    }
}
#[test]
fn a_person_who_buys_nothing_by_the_first_clash_is_given_the_recommended_start() {
    let stage = || {
        let mut game = PetArena::new(1, &[Contestant::person(0).on_team(0),
            Contestant::bot(1, 0.7).on_team(1)], 4);
        game.players[0].selected = true;
        game.time = DRAFT - 0.02;
        game.minion_wave = f32::MAX;
        game
    };
    let run = |game: &mut PetArena, seconds: f32| {
        let mut events = Vec::new();
        for _ in 0..(seconds / 0.05) as usize { game.step(&[], 0.05, &mut events); }
        events
    };
    let mut game = stage();
    let mut events = run(&mut game, MATCH_HOLD + 2.0);
    assert_eq!(game.players[0].items, [0; INVENTORY_SLOTS], "a person chooses first");
    assert!(holds(&game.players[1].items, recommended_build(game.players[1].champ, None).start),
        "a bot opens on its start as the gates open");
    assert!(game.snapshot()["players"][0]["shop_open"] == true);
    events.extend(run(&mut game, OPENING_SHOP));
    let build = recommended_build(game.players[0].champ, game.players[0].position);
    assert!(holds(&game.players[0].items, build.start));
    assert_eq!(game.players[0].flasks, build.flasks);
    assert_eq!(events.iter().filter(|e| e["kind"] == "crownfall_start_items"
        && e["seat"] == 0).count(), 1);
    // Someone who bought in the opening, wherever they stood, is left alone.
    let mut game = stage();
    run(&mut game, MATCH_HOLD + 1.0);
    game.players[0].runner = Runner::at(0.0, LANE_Z[1]);
    game.arena_action(0, ArenaAction::Command(ArenaCommand::Buy { item: FLASK as u8 + 1 }));
    run(&mut game, OPENING_SHOP);
    assert_eq!(game.players[0].flasks, 1);
    assert_eq!(game.players[0].items.iter().filter(|slot| **slot > 0).count(), 1);
    assert!(game.snapshot()["players"][0]["shop_open"] == false);
}
#[test]
fn the_recap_advice_names_what_would_have_helped() {
    let none = [0u8; INVENTORY_SLOTS];
    assert!(recap_advice(100.0, 600.0, false, &none).unwrap().contains("Resist"));
    assert!(recap_advice(600.0, 100.0, false, &none).unwrap().contains("Armor"));
    assert!(recap_advice(300.0, 300.0, true, &none).unwrap().contains("Bitterroot"));
    let mut held = none;
    held[0] = STONEHIDE_PLATE as u8 + 1;
    assert_eq!(recap_advice(600.0, 100.0, false, &held), None);
    assert_eq!(recap_advice(0.0, 0.0, false, &none), None);
}

/// Where lane pets go, by seat: last hits, pets that died beside an enemy
/// champion who did not take them, and pets that died with nobody near.
/// `cargo test --release -p party --lib -- --ignored --nocapture last_hit_report`
#[test]
#[ignore]
fn last_hit_report() {
    let samples = std::env::var("CROWNFALL_LAST_HIT_SAMPLES").ok()
        .and_then(|value| value.parse().ok()).unwrap_or(24u64);
    let contestants = (0..8).map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    // [taken, missed in reach, missed within farm reach, away dead, away at base, away elsewhere]
    let mut by_seat = [[0u32; 6]; 4];
    // elsewhere: [Rift, siege call, own lane, other lane, between the lanes]
    let mut elsewhere = [[0u32; 5]; 4];
    // own lane but far: [pet at my tower, I am behind the pet, I am ahead of it, I am under half health]
    let mut far = [[0u32; 4]; 4];
    let mut unowned = 0u32;
    let minutes = 12.0;
    for sample in 0..samples {
        let mut game = PetArena::new(1, &contestants, 100 + sample * 7919);
        game.tuning.bots_off = std::env::var("CROWNFALL_BOTS_OFF").ok()
            .and_then(|value| value.parse().ok()).unwrap_or(0);
        let mut events = Vec::new();
        while game.time < DRAFT + minutes * 60.0 && game.placements().is_none() {
            let alive = game.minions.iter().filter(|m| m.hp > 0.0)
                .map(|m| (m.id, m.team, m.lane, m.x, m.z)).collect::<Vec<_>>();
            let inputs = contestants.iter().map(|c| (c.seat, game.bot_input(c.seat, TICK)))
                .collect::<Vec<_>>();
            game.step(&inputs, TICK, &mut events);
            let farmed = events.iter().filter(|e| e["kind"] == "pet_minion_farm")
                .filter_map(|e| e["seat"].as_u64()).collect::<Vec<_>>();
            for (id, team, lane, x, z) in alive {
                if game.minions.iter().any(|m| m.id == id && m.hp > 0.0) { continue; }
                let owners = game.players.iter().filter(|p| p.team != team && p.position
                    .is_some_and(|position| if lane == 0 { position == 0 } else { position == 1 || position == 2 }))
                    .collect::<Vec<_>>();
                if owners.is_empty() { unowned += 1; continue; }
                for p in owners {
                    let seat = p.position.unwrap();
                    let gap = (p.runner.x - x).hypot(p.runner.z - z);
                    let column = if farmed.contains(&u64::from(p.seat)) { 0 }
                        else if p.respawn > 0.0 { 3 }
                        else if gap < p.stats().range + 0.5 { 1 }
                        else if gap < 8.0 { 2 }
                        else if p.busy || p.recall > 0.0 || {
                            let home = CROWN_POS[usize::from(p.team)];
                            (p.runner.x - home.0).hypot(p.runner.z - home.1) < 14.0
                        } { 4 }
                        else { 5 };
                    by_seat[seat][column] += 1;
                    if column == 5 {
                        let own = usize::from(lane != 0);
                        let off = |lane: usize| (p.runner.z - lane_path_z(lane, p.runner.x)).abs();
                        let why = if game.rift.open || game.rift_calls(30.0) { 0 }
                            else if game.bot_siege_call(p.team).is_some() { 1 }
                            else if off(own) < 7.0 { 2 }
                            else if off(1 - own) < 7.0 { 3 }
                            else { 4 };
                        elsewhere[seat][why] += 1;
                        if why == 2 {
                            let forward = if p.team == 0 { 1.0 } else { -1.0 };
                            let at_tower = game.towers.iter().any(|t| t.team == p.team && t.hp > 0.0
                                && (t.x - x).hypot(t.z - z) < TOWER_RANGE + 2.0);
                            far[seat][0] += u32::from(at_tower);
                            far[seat][if (p.runner.x - x) * forward < 0.0 { 1 } else { 2 }] += 1;
                            far[seat][3] += u32::from(p.hp < p.stats().health * 0.5);
                        }
                    }
                }
            }
            events.clear();
        }
    }
    println!("lane pets that died in the first {minutes} minutes, {samples} matches (each laner counts the pets of its lane; the Carry and Support share one)");
    println!("{:<12} {:>7} {:>9} {:>9} {:>7} {:>7} {:>9}", "seat", "taken", "in reach",
        "near", "dead", "base", "elsewhere");
    for (seat, row) in by_seat.iter().enumerate().take(3) {
        let total = row.iter().sum::<u32>().max(1) as f32;
        println!("{:<12} {}", ["solo laner", "carry", "support"][seat], row.iter()
            .map(|count| format!("{:>8.0}%", 100.0 * *count as f32 / total))
            .collect::<Vec<_>>().join(" "));
    }
    println!("of the pets a laner was elsewhere for: Rift, siege call, own lane, other lane, between");
    for (seat, row) in elsewhere.iter().enumerate().take(3) {
        let total = row.iter().sum::<u32>().max(1) as f32;
        println!("{:<12} {}", ["solo laner", "carry", "support"][seat], row.iter()
            .map(|count| format!("{:>8.0}%", 100.0 * *count as f32 / total))
            .collect::<Vec<_>>().join(" "));
    }
    println!("in its own lane but out of reach: pet at my tower, behind the pet, ahead of it, under half health");
    for (seat, row) in far.iter().enumerate().take(3) {
        println!("{:<12} {:?}", ["solo laner", "carry", "support"][seat], row);
    }
    println!("pets with no laner seat to count against: {unowned}");
}

fn bag(items: &[usize]) -> [u8; INVENTORY_SLOTS] {
    std::array::from_fn(|slot| items.get(slot).map_or(0, |item| *item as u8 + 1))
}
#[test]
fn next_purchase_is_the_goal_when_its_remaining_price_is_within_the_gold() {
    assert_eq!(next_purchase(STAR_CORE, &bag(&[]), 1450), Some(STAR_CORE));
    assert_eq!(next_purchase(STAR_CORE, &bag(&[SPELL_PRISM]), 660), Some(STAR_CORE),
        "the Spell Prism held comes off the price");
    assert_eq!(next_purchase(TRAIL_BOOTS, &bag(&[]), 300), Some(TRAIL_BOOTS));
}
#[test]
fn next_purchase_falls_to_a_component_when_only_that_is_affordable() {
    assert_eq!(next_purchase(STAR_CORE, &bag(&[SPELL_PRISM]), 505), Some(GLOWSHARD));
    assert_eq!(next_purchase(STAR_CORE, &bag(&[]), 320), Some(GLOWSHARD));
    assert_eq!(next_purchase(NIGHT_EDGE, &bag(&[WHETSTONE]), 310), Some(WHETSTONE));
}
#[test]
fn next_purchase_prefers_a_mid_tier_part_over_a_component() {
    assert_eq!(next_purchase(STAR_CORE, &bag(&[]), 790), Some(SPELL_PRISM));
    assert_eq!(next_purchase(STAR_CORE, &bag(&[GLOWSHARD]), 470), Some(SPELL_PRISM),
        "one Glowshard held leaves 470 to pay for the Spell Prism");
    assert_eq!(next_purchase(STAR_CORE, &bag(&[GLOWSHARD]), 469), Some(GLOWSHARD));
    assert_eq!(next_purchase(ECHO_BELL, &bag(&[]), 700), Some(SAGE_LOOP));
    assert_eq!(next_purchase(ECHO_BELL, &bag(&[]), 300), Some(WELL_STONE),
        "the dearest component in reach");
}
#[test]
fn next_purchase_is_nothing_when_nothing_on_the_way_is_affordable() {
    assert_eq!(next_purchase(STAR_CORE, &bag(&[SPELL_PRISM]), 319), None);
    assert_eq!(next_purchase(STAR_CORE, &bag(&[]), 0), None);
    assert_eq!(next_purchase(TRAIL_BOOTS, &bag(&[]), 299), None);
}
#[test]
fn a_pinned_goal_comes_before_the_build_until_it_is_held() {
    let build = recommended_build(0, Some(1));
    let held = bag(&[build.start, TRAIL_BOOTS]);
    assert_eq!(build_goal(&build, build.start, None, &held), Some(build.core[0]));
    assert_eq!(next_step(&build, build.start, Some(AMBER_SHELL), &held, 2, 700),
        Some(NextStep { goal: AMBER_SHELL, buy: Some(SAGE_LOOP) }));
    assert_eq!(next_step(&build, build.start, Some(AMBER_SHELL), &held, 2, 100),
        Some(NextStep { goal: AMBER_SHELL, buy: None }), "the goal shows with the gold missing");
    let done = bag(&[build.start, TRAIL_BOOTS, AMBER_SHELL]);
    assert_eq!(build_goal(&build, build.start, Some(AMBER_SHELL), &done), Some(build.core[0]),
        "a pin that is held gives way to the build");
}
#[test]
fn a_full_bag_takes_only_a_purchase_that_uses_up_parts() {
    let full = bag(&[SPELL_PRISM, GLOWSHARD, HEARTWOOD, IRON_SCALE, WOVEN_WARD, TRAIL_BOOTS, AMBER_SHELL, WIND_CHARM]);
    assert_eq!(buy_block(GLOWSHARD, &full, 0, 5000, false), Some(BuyBlock::Room));
    assert_eq!(next_purchase(STAR_CORE, &full, 340), Some(STAR_CORE),
        "the Spell Prism and the Glowshard make room");
    let stuck = bag(&[SPELL_PRISM, HEARTWOOD, HEARTWOOD, IRON_SCALE, WOVEN_WARD, TRAIL_BOOTS, AMBER_SHELL, WIND_CHARM]);
    assert_eq!(next_purchase(STAR_CORE, &stuck, 400), None,
        "a lone Glowshard has no slot to land in");
    assert_eq!(next_purchase(STAR_CORE, &stuck, 660), Some(STAR_CORE));
    let mut after = full;
    (after[0], after[1]) = (0, STAR_CORE as u8 + 1);
    assert_eq!(bag_after(STAR_CORE, &full), Some(after));
    assert_eq!(bag_after(GLOWSHARD, &full), None);
}
#[test]
fn the_build_starts_with_the_start_item_then_flasks_then_its_order() {
    let build = recommended_build(0, Some(1));
    let none = bag(&[]);
    assert_eq!(next_step(&build, build.start, None, &none, 0, 400),
        Some(NextStep { goal: build.start, buy: Some(build.start) }));
    let started = bag(&[build.start]);
    let left = 400 - u32::from(ITEMS[build.start].cost);
    assert_eq!(next_step(&build, build.start, None, &started, 0, left),
        Some(NextStep { goal: TRAIL_BOOTS, buy: Some(FLASK) }),
        "a flask only when nothing else is affordable");
    assert_eq!(next_step(&build, build.start, None, &bag(&[build.start, FLASK]), 2, 40),
        Some(NextStep { goal: TRAIL_BOOTS, buy: None }), "two flasks are enough");
    assert_eq!(next_step(&build, build.start, None, &started, 0, 300),
        Some(NextStep { goal: TRAIL_BOOTS, buy: Some(TRAIL_BOOTS) }));
    let mut all = build.order().to_vec();
    all.retain(|item| *item != TRAIL_BOOTS);
    assert_eq!(next_step(&build, build.start, None, &bag(&all), 3, 9000), None,
        "nothing left to recommend");
}
#[test]
fn buying_an_item_that_consumes_parts_takes_their_stats_off_first() {
    let held = bag(&[TWIN_FANG, WHETSTONE]);
    let lines = purchase_stats(5, 6, NIGHT_EDGE, &held);
    assert_eq!(lines.len(), 1, "{lines:?}");
    let attack = lines[0];
    assert_eq!(attack.stat, "Attack");
    let base = base_stats(5, 6).attack;
    assert!((attack.before - (base + 34.0)).abs() < 1e-3, "Twin Fang 24 and Whetstone 10");
    assert!((attack.after - (base + 50.0)).abs() < 1e-3, "the parts are gone, Night Edge is 50");
    let boots = purchase_stats(5, 6, GUARD_SKATES, &bag(&[TRAIL_BOOTS]));
    let by = |stat: &str| boots.iter().find(|line| line.stat == stat).map(|line| line.after - line.before);
    assert!((by("Move Speed").unwrap() - 0.2).abs() < 1e-3, "0.6 in place of 0.4");
    assert!((by("Armor").unwrap() - 15.0).abs() < 1e-3 && (by("Resist").unwrap() - 15.0).abs() < 1e-3);
    assert!(purchase_stats(5, 6, HEARTWOOD,
        &bag(&[WHETSTONE, WHETSTONE, WHETSTONE, WHETSTONE, WHETSTONE, WHETSTONE])).is_empty(),
        "no slot, no purchase");
}
#[test]
fn star_cores_multiplier_shows_in_the_before_and_after() {
    let lines = purchase_stats(0, 9, STAR_CORE, &bag(&[SPELL_PRISM, TRAIL_BOOTS, FLASK]));
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert_eq!(lines[0].stat, "Spell");
    assert!((lines[0].before - 40.0).abs() < 1e-3);
    assert!((lines[0].after - 92.0).abs() < 1e-3, "80 Spell and 15% on top");
    let more = purchase_stats(0, 9, GLOWSHARD, &bag(&[STAR_CORE]));
    assert!((more[0].before - 92.0).abs() < 1e-3);
    assert!((more[0].after - 110.4).abs() < 1e-3, "the Glowshard's 16 is raised by the Star Core too");
    assert!(purchase_stats(0, 9, FLASK, &bag(&[FLASK])).is_empty(), "a flask changes no stat");
}

fn stage_team(items: &[usize]) -> PetArena {
    let contestants = [Contestant::bot(0, 1.0).on_team(0), Contestant::bot(1, 1.0).on_team(0),
        Contestant::bot(2, 1.0).on_team(1), Contestant::bot(3, 1.0).on_team(1)];
    let mut game = PetArena::new(1, &contestants, 7);
    game.time = DRAFT + MATCH_HOLD + 5.0;
    game.minion_wave = f32::MAX;
    for p in &mut game.players {
        p.selected = true;
        p.shopped = true;
        p.runner = Runner::at(f32::from(p.seat) * 1.2, LANE_Z[1]);
    }
    game.players[0].grant(items);
    game
}

#[test]
fn cleavehammer_splashes_nearby_enemies_and_skips_sleeping_camps() {
    let mut game = stage_team(&[CLEAVEHAMMER]);
    game.players[1].runner = Runner::at(25.0, LANE_Z[1]);
    game.players[2].runner = Runner::at(0.0, LANE_Z[1]);
    game.players[3].runner = Runner::at(1.8, LANE_Z[1]);
    let wake_pet = pet(&mut game, PetKind::Guard, 1, 2.0, LANE_Z[1], 300.0);
    let camp_pet = {
        let id = game.next_minion_id;
        game.next_minion_id += 1;
        game.minions.push(Minion { kind: PetKind::Snowling, id, team: 2, lane: 0, x: 1.5,
            z: LANE_Z[1], hp: 300.0, max_hp: 300.0, attack: 0.0, held: 0.0, aggro: None,
            chase: None, surged: false, camp: Some((0, 0)) });
        game.minions.len() - 1
    };
    let camp_hp = game.minions[camp_pet].hp;
    let wake_hp = game.minions[wake_pet].hp;
    let p3_hp = game.players[3].hp;
    let mut events = Vec::new();
    game.basic_on_champion(0, 2, &mut events);
    let expected = game.players[0].stats().attack * CLEAVE_SHARE;
    assert!((wake_hp - game.minions[wake_pet].hp - expected).abs() < 0.01);
    assert_eq!(game.minions[camp_pet].hp, camp_hp, "sleeping camp is left alone");
    let splash_champion = expected * mitigation(game.players[3].stats().armor, 0.0);
    assert!((p3_hp - game.players[3].hp - splash_champion).abs() < 0.05);
}

#[test]
fn shatterfang_breaks_shields_harder_and_shreds_defences() {
    let mut plain = duel([5, 3], 6, [&[], &[]]);
    let mut fang = duel([5, 3], 6, [&[SHATTERFANG], &[]]);
    plain.add_shield(1, 200.0, 5.0, None, TAG_ITEM);
    fang.add_shield(1, 200.0, 5.0, None, TAG_ITEM);
    let armor_before = fang.players[1].stats().armor;
    let plain_hit = strike(&mut plain, 0, 1, 80.0, DamageType::Physical, CAST_BASIC).0;
    let fang_hit = strike(&mut fang, 0, 1, 80.0, DamageType::Physical, CAST_BASIC).0;
    assert!((fang_hit.shield - plain_hit.shield * (1.0 + SHIELDBREAK_SHARE)).abs() < 0.05,
        "fang broke {} vs plain {}", fang_hit.shield, plain_hit.shield);
    assert!((fang.players[1].stats().armor - (armor_before - SHATTER_SHRED).max(0.0)).abs() < 0.01);
    assert!((fang.players[1].effects.left(EffectKind::Shred) - SHATTER_SHRED_SECONDS).abs() < 0.01);
}

#[test]
fn tempest_quiver_loads_two_volley_charges_on_cast_and_fires_twin_bolts() {
    let mut game = stage_team(&[TEMPEST_QUIVER]);
    game.players[2].runner = Runner::at(0.0, LANE_Z[1]);
    game.players[3].runner = Runner::at(3.5, LANE_Z[1]);
    game.item_on_cast(0);
    assert_eq!(game.players[0].kit.volley_charges, VOLLEY_CHARGES);
    let p3_hp = game.players[3].hp;
    let mut events = Vec::new();
    game.basic_on_champion(0, 2, &mut events);
    assert_eq!(game.players[0].kit.volley_charges, 1);
    assert_eq!(procs(&events, TEMPEST_QUIVER).len(), 1);
    assert!(game.players[3].hp < p3_hp);
    game.basic_on_champion(0, 2, &mut events);
    assert_eq!(game.players[0].kit.volley_charges, 0);
    game.basic_on_champion(0, 2, &mut events);
    assert_eq!(procs(&events, TEMPEST_QUIVER).len(), 2, "no third bolt without casting");
}

#[test]
fn cinder_censer_burns_and_detonates_cinder_burst_on_second_ability() {
    let mut game = stage_team(&[CINDER_CENSER]);
    game.players[2].runner = Runner::at(0.0, LANE_Z[1]);
    game.players[3].runner = Runner::at(1.8, LANE_Z[1]);
    let (_, e1) = strike(&mut game, 0, 2, 30.0, DamageType::Magic, 0);
    assert!(procs(&e1, CINDER_CENSER).is_empty());
    assert!(game.players[2].effects.find(EffectKind::Burn, Some(0), TAG_ITEM).is_some());
    let (_, e2) = strike(&mut game, 0, 2, 30.0, DamageType::Magic, 1);
    assert_eq!(procs(&e2, CINDER_CENSER).len(), 2, "hits victim and nearby ally");
    let (_, e3) = strike(&mut game, 0, 2, 30.0, DamageType::Magic, 2);
    assert!(procs(&e3, CINDER_CENSER).is_empty(), "internal cooldown blocks immediate burst");
}

#[test]
fn resonance_rod_emits_shockwave_and_slows_on_control() {
    let mut game = stage_team(&[RESONANCE_ROD]);
    game.players[2].runner = Runner::at(0.0, LANE_Z[1]);
    game.players[3].runner = Runner::at(2.5, LANE_Z[1]);
    let mut events = Vec::new();
    game.apply_control(2, Some(0), 1, Control { kind: EffectKind::Stun, seconds: 1.0,
        strength: 0.0 }, (0.0, 0.0), &mut events);
    assert_eq!(procs(&events, RESONANCE_ROD).len(), 2);
    assert_eq!(game.players[3].effects.slow(), RESONANCE_SLOW);
    let mut second = Vec::new();
    game.apply_control(2, Some(0), 1, Control { kind: EffectKind::Root, seconds: 1.0,
        strength: 0.0 }, (0.0, 0.0), &mut second);
    assert!(procs(&second, RESONANCE_ROD).is_empty(), "four second cooldown");
}

#[test]
fn chrono_locket_restores_missing_mana_and_shortens_basic_cooldowns() {
    let mut game = duel([0, 3], 6, [&[CHRONO_LOCKET], &[]]);
    let max_mana = game.players[0].stats().mana;
    game.players[0].mana = max_mana - 200.0;
    game.players[0].cooldown = [6.0, 4.0, 1.5, 40.0];
    let mut events = Vec::new();
    assert!(game.use_active(0, &mut events));
    assert!((game.players[0].mana - (max_mana - 200.0 + 200.0 * CHRONO_MANA_SHARE)).abs() < 0.01);
    assert_eq!(game.players[0].cooldown, [3.5, 1.5, 0.0, 40.0]);
    assert_eq!(game.players[0].item_cds[0], CHRONO_COOLDOWN);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_item"));
}

#[test]
fn glacier_aegis_blunts_nearby_enemies_and_bursts_on_hard_control() {
    let mut game = duel([3, 5], 6, [&[GLACIER_AEGIS], &[]]);
    let base_as = game.players[1].stats().attack_speed;
    tick(&mut game, 2);
    assert!((game.players[1].stats().attack_speed - base_as * (1.0 - PERMAFROST_BLUNT)).abs()
        < 0.01);
    let mut events = Vec::new();
    game.apply_control(0, Some(1), 1, Control { kind: EffectKind::Stun, seconds: 1.0,
        strength: 0.0 }, (0.0, 0.0), &mut events);
    assert_eq!(procs(&events, GLACIER_AEGIS).len(), 1);
    let mut second = Vec::new();
    game.apply_control(0, Some(1), 1, Control { kind: EffectKind::Root, seconds: 1.0,
        strength: 0.0 }, (0.0, 0.0), &mut second);
    assert!(procs(&second, GLACIER_AEGIS).is_empty(), "five second cooldown");
}

#[test]
fn titans_hearth_shields_allies_and_slows_enemies() {
    let mut game = stage_team(&[TITANS_HEARTH]);
    game.players[1].runner = Runner::at(2.0, LANE_Z[1]);
    game.players[2].runner = Runner::at(3.0, LANE_Z[1]);
    let expected = game.players[0].stats().health * BASTION_SHIELD_SHARE;
    let mut events = Vec::new();
    assert!(game.use_active(0, &mut events));
    assert!((game.players[0].effects.shield() - expected).abs() < 0.01);
    assert!((game.players[1].effects.shield() - expected).abs() < 0.01);
    assert_eq!(game.players[2].effects.slow(), BASTION_SLOW);
    assert_eq!(game.players[0].item_cds[0], BASTION_COOLDOWN);
}

#[test]
fn bramble_crown_reflects_magic_damage_and_wounds_basic_attackers() {
    let mut game = duel([5, 3], 6, [&[], &[BRAMBLE_CROWN]]);
    let events = strike(&mut game, 0, 1, 120.0, DamageType::Physical, CAST_BASIC).1;
    let expected = 120.0 * THORNS_SHARE * mitigation(game.players[0].stats().resist, 0.0);
    let hits = procs(&events, BRAMBLE_CROWN);
    assert_eq!(hits.len(), 1);
    assert!((hits[0] - expected).abs() < 0.05);
    assert!((game.players[0].effects.left(EffectKind::Wound) - WOUND_SECONDS).abs() < 0.01);
}

#[test]
fn sunbell_lantern_places_beacon_zone_buffing_allies_and_revealing_enemies() {
    let mut game = stage_team(&[SUNBELL_LANTERN]);
    for p in &mut game.players { p.is_bot = false; }
    game.players[1].runner = Runner::at(2.0, LANE_Z[1]);
    game.players[2].runner = Runner::at(3.0, LANE_Z[1]);
    let base_as = game.players[1].stats().attack_speed;
    let base_armor = game.players[1].stats().armor;
    assert!(game.use_active(0, &mut Vec::new()));
    assert!(game.zones.iter().any(|z| z.kind == ZoneKind::Sunbell));
    tick(&mut game, 2);
    assert!((game.players[1].stats().attack_speed - base_as * (1.0 + SUNBELL_RALLY)).abs() < 0.01);
    assert!((game.players[1].stats().armor - (base_armor + SUNBELL_FORTIFY)).abs() < 0.01);
    assert!(game.players[2].effects.has(EffectKind::Reveal));
}

#[test]
fn bonding_ribbon_tethers_allies_grants_haste_and_redirects_damage() {
    let mut game = stage_team(&[BONDING_RIBBON]);
    game.players[1].runner = Runner::at(2.0, LANE_Z[1]);
    game.players[1].hp = 200.0;
    let base_ms_0 = game.players[0].speed();
    let base_ms_1 = game.players[1].speed();
    game.support_heal(0, 1, 50.0);
    assert!(game.players[0].bond_ally.is_some());
    assert!(game.players[0].effects.haste() >= TETHER_HASTE);
    assert!(game.players[1].effects.haste() >= TETHER_HASTE);
    assert!(game.players[0].speed() > base_ms_0);
    assert!(game.players[1].speed() > base_ms_1);
    let hp0 = game.players[0].hp;
    let hp1 = game.players[1].hp;
    strike(&mut game, 2, 1, 100.0, DamageType::True, 0);
    assert!((hp1 - game.players[1].hp - 85.0).abs() < 0.05);
    assert!((hp0 - game.players[0].hp - 15.0).abs() < 0.05);
}

#[test]
fn harmony_flute_heals_lowest_ally_and_grants_haste_on_control() {
    let mut game = stage_team(&[HARMONY_FLUTE]);
    game.players[1].runner = Runner::at(3.0, LANE_Z[1]);
    game.players[1].hp = 120.0;
    game.players[2].runner = Runner::at(2.0, LANE_Z[1]);
    let mut events = Vec::new();
    game.apply_control(2, Some(0), 0, Control { kind: EffectKind::Slow, seconds: 1.5,
        strength: 0.25 }, (0.0, 0.0), &mut events);
    let expected = CHORUS_HEAL_BASE + CHORUS_HEAL_SPELL * game.players[0].stats().spell;
    assert!((game.players[1].hp - 120.0 - expected).abs() < 0.05);
    assert!(game.players[1].effects.haste() >= CHORUS_HASTE);
    assert!(game.players[0].effects.haste() >= CHORUS_HASTE);
}

#[test]
fn item_tags_cover_all_fifty_two_items_accurately() {
    assert_eq!(BASE_ITEM_COUNT, 63);
    assert_eq!(ITEMS.len(), 83);
    assert_eq!(ALL_ITEM_TAGS.len(), 8);
    for tag in ALL_ITEM_TAGS {
        assert!(!tag.label().is_empty());
    }
    assert!(item_tags(BITTERROOT).contains(&ItemTag::AntiHeal));
    assert!(item_tags(BRAMBLE_CROWN).contains(&ItemTag::AntiHeal));
    assert!(item_tags(SHATTERFANG).contains(&ItemTag::AntiShield));
    assert!(item_tags(CLEAVEHAMMER).contains(&ItemTag::Waveclear));
    assert!(item_tags(LEECH_FANG).contains(&ItemTag::Sustain));
    assert!(item_tags(NIGHT_EDGE).contains(&ItemTag::Burst));

    for (id, spec) in ITEMS.iter().enumerate() {
        assert_eq!(item_tags(id), spec.tags);
        if spec.stats.armor > 0.0 {
            assert!(spec.tags.contains(&ItemTag::Armor), "{} missing Armor tag", spec.name);
        }
        if spec.stats.resist > 0.0 {
            assert!(spec.tags.contains(&ItemTag::MagicResist), "{} missing MagicResist tag", spec.name);
        }
        if matches!(spec.effect, Some(ItemEffect::Wound | ItemEffect::Thorns)) {
            assert!(spec.tags.contains(&ItemTag::AntiHeal), "{} missing AntiHeal tag", spec.name);
        }
        if spec.effect == Some(ItemEffect::Shieldbreak) {
            assert!(spec.tags.contains(&ItemTag::AntiShield), "{} missing AntiShield tag", spec.name);
        }
    }
}

#[test]
fn frostbreak_edge_cleanses_hard_cc_and_new_boots_grant_stats() {
    let mut game = stage_team(&[FROSTBREAK_EDGE]);
    let mut events = Vec::new();
    game.players[0].effects.apply(Effect::new(EffectKind::Stun, Some(1), 0, 2.0, 0.0));
    game.players[0].effects.apply(Effect::new(EffectKind::Root, Some(1), 1, 2.0, 0.0));
    game.players[0].effects.apply(Effect::new(EffectKind::Slow, Some(1), 2, 2.0, 0.4));
    assert!(game.players[0].effects.cannot_move());
    assert!(game.use_active(0, &mut events), "Frostbreak Edge must activate while stunned");
    assert!(!game.players[0].effects.has(EffectKind::Stun));
    assert!(!game.players[0].effects.has(EffectKind::Root));
    assert!(!game.players[0].effects.has(EffectKind::Slow));
    assert!(game.players[0].effects.has(EffectKind::Braced));
    assert!(game.players[0].effects.haste() >= FROSTBREAK_HASTE);
    assert!((game.players[0].item_cds[0] - FROSTBREAK_COOLDOWN).abs() < 0.01);

    let striker = inventory_bonus(&[STRIKER_SKATES as u8 + 1, 0, 0, 0, 0, 0, 0, 0]);
    assert!(striker.move_speed > 0.6 && striker.attack_speed > 0.2);
    let chrono = inventory_bonus(&[CHRONO_SKATES as u8 + 1, 0, 0, 0, 0, 0, 0, 0]);
    assert!(chrono.move_speed > 0.6 && chrono.haste >= 16.0);
}

#[test]
fn eight_slot_composition_enforces_one_boots_two_actives_five_flex() {
    let mut game = shopper(20_000);
    // 1 boots max (but upgrading Trail Boots -> Fleet Skates works!)
    assert!(buy(&mut game, TRAIL_BOOTS).iter().any(|e| e["kind"] == "crownfall_buy"));
    assert_eq!(game.buy_block_for(0, TRAIL_BOOTS), Some(BuyBlock::Boots));
    assert_eq!(game.buy_block_for(0, FLEET_SKATES), None);
    assert!(buy(&mut game, FLEET_SKATES).iter().any(|e| e["kind"] == "crownfall_buy"));
    assert_eq!(game.buy_block_for(0, GUARD_SKATES), Some(BuyBlock::Boots));

    // 2 actives max
    assert!(buy(&mut game, AMBER_SHELL).iter().any(|e| e["kind"] == "crownfall_buy"));
    assert!(buy(&mut game, GALE_STEP).iter().any(|e| e["kind"] == "crownfall_buy"));
    assert_eq!(game.buy_block_for(0, MIRROR_AEGIS), Some(BuyBlock::Active));

    // 5 flex max (1 boots + 2 active + 5 flex = 8 total)
    for item in [GALE_BOW, THORNPIERCER, NIGHT_EDGE, LEECH_FANG, ICEBREAKER] {
        assert!(buy(&mut game, item).iter().any(|e| e["kind"] == "crownfall_buy"));
    }
    assert_eq!(slot_counts(&game.players[0].items), (1, 2, 5));
    // With 5 flex slots filled and boots/actives still open in a fresh bag, 6th flex is blocked by BuyBlock::Flex.
    let mut flex_only = shopper(20_000);
    for item in [GALE_BOW, THORNPIERCER, NIGHT_EDGE, LEECH_FANG, ICEBREAKER] {
        buy(&mut flex_only, item);
    }
    assert_eq!(flex_only.buy_block_for(0, STAR_CORE), Some(BuyBlock::Flex));
    assert_eq!(flex_only.buy_block_for(0, TRAIL_BOOTS), None);
    assert_eq!(flex_only.buy_block_for(0, GALE_STEP), None);
}

#[test]
fn mana_vials_stack_to_three_and_restore_mana_over_time() {
    let mut game = shopper(400);
    for _ in 0..4 { buy(&mut game, MANA_VIAL); }
    assert_eq!((game.players[0].mana_vials, game.players[0].gold), (3, 400 - 120));
    assert_eq!(game.buy_block_for(0, MANA_VIAL), Some(BuyBlock::ManaVials));
    game.players[0].runner = Runner::at(0.0, LANE_Z[1]);
    game.players[0].mana = 10.0;
    command(&mut game, ArenaCommand::UseSlot { slot: 0, yaw: 0.0, reach: 0.0 });
    command(&mut game, ArenaCommand::UseManaVial);
    assert_eq!(game.players[0].mana_vials, 2, "a second vial waits for the first to finish");
    let before = game.players[0].mana;
    tick(&mut game, (MANA_VIAL_SECONDS / TICK) as usize + 10);
    let regen = game.players[0].stats().mana_regen;
    let gained = game.players[0].mana - before - regen * (MANA_VIAL_SECONDS + 10.0 * TICK);
    assert!((gained - MANA_VIAL_MANA).abs() < 12.0, "mana vial restored {gained}");
}

#[test]
fn late_game_elixirs_auto_consume_at_full_bag_and_expire() {
    let mut game = shopper(20_000);
    for item in [FLEET_SKATES, AMBER_SHELL, GALE_STEP, GALE_BOW, THORNPIERCER, NIGHT_EDGE, LEECH_FANG, ICEBREAKER] {
        buy(&mut game, item);
    }
    assert!(game.players[0].items.iter().all(|s| *s > 0));
    let base_atk = game.players[0].stats().attack;
    let base_struct = game.structure_attack(0);
    assert_eq!(game.buy_block_for(0, ELIXIR_FURY), None);
    let ev = buy(&mut game, ELIXIR_FURY);
    assert!(ev.iter().any(|e| e["kind"] == "crownfall_buy"));
    assert!(ev.iter().any(|e| e["kind"] == "crownfall_item" && e["item"] == ELIXIR_FURY + 1));
    assert_eq!(game.players[0].elixir, Some(ItemEffect::ElixirFury));
    assert!((game.players[0].stats().attack - (base_atk + 28.0)).abs() < 0.01);
    assert!(game.structure_attack(0) > base_struct * 1.14);

    // Undo refunds the elixir cleanly.
    command(&mut game, ArenaCommand::Undo);
    assert_eq!(game.players[0].elixir, None);
    assert!((game.players[0].stats().attack - base_atk).abs() < 0.01);

    // Elixir of Iron grants +300 HP / +18 Armor / +18 Resist / +0.30 MS and expires after 180s.
    let base_hp = game.players[0].stats().health;
    buy(&mut game, ELIXIR_IRON);
    assert!((game.players[0].stats().health - (base_hp + 300.0)).abs() < 0.01);
    game.players[0].elixir_left = 0.05;
    tick(&mut game, 6);
    assert_eq!(game.players[0].elixir, None);
    assert!((game.players[0].stats().health - base_hp).abs() < 0.01);
}

#[test]
fn multiple_actives_have_independent_per_slot_cooldowns_that_follow_swaps() {
    let mut game = shopper(6000);
    buy(&mut game, AMBER_SHELL);
    buy(&mut game, WIND_CHARM);
    // Slot 0 = Amber Shell, Slot 1 = Wind Charm. Trigger slot 1 only.
    command(&mut game, ArenaCommand::UseSlot { slot: 1, yaw: 0.0, reach: 0.0 });
    assert_eq!(game.players[0].item_cds[0], 0.0);
    assert!(game.players[0].item_cds[1] > WIND_COOLDOWN - 1.0);
    // Swap slot 1 into slot 5: cooldown follows the item!
    command(&mut game, ArenaCommand::SwapSlots { from: 1, to: 5 });
    assert_eq!(game.players[0].item_cds[1], 0.0);
    assert!(game.players[0].item_cds[5] > WIND_COOLDOWN - 2.0);
    // Slot 0 (Amber Shell) can still fire independently.
    command(&mut game, ArenaCommand::UseSlot { slot: 0, yaw: 0.0, reach: 0.0 });
    assert!(game.players[0].effects.has(EffectKind::Stasis));
    assert!(game.players[0].item_cds[0] > AMBER_COOLDOWN - 2.0);
}

#[test]
fn new_playmaking_actives_gale_step_mirror_aegis_and_rime_siphon() {
    // Gale Step: dash toward aim, haste, bolt damage to nearby enemy.
    let mut gale = duel([5, 3], 6, [&[GALE_STEP], &[]]);
    let start_x = gale.players[0].runner.x;
    let hp_before = gale.players[1].hp;
    let mut events = Vec::new();
    assert!(gale.use_slot(0, 0, std::f32::consts::FRAC_PI_2, 0.0, &mut events));
    assert!(gale.players[0].runner.x > start_x + 3.0, "Gale Step dashed forward");
    assert!(gale.players[0].effects.haste() >= GALE_STEP_HASTE);
    assert!(gale.players[1].hp < hp_before, "Gale Step gale bolt hit enemy");

    // Mirror Aegis: sets deflect_left, grants shield, braced, and haste.
    let mut mirror = duel([3, 0], 6, [&[MIRROR_AEGIS], &[]]);
    assert!(mirror.use_slot(0, 0, 0.0, 0.0, &mut Vec::new()));
    assert!((mirror.players[0].deflect_left - MIRROR_AEGIS_SECONDS).abs() < 0.01);
    assert!(mirror.players[0].effects.shield() >= MIRROR_AEGIS_SHIELD_BASE);
    assert!(mirror.players[0].effects.has(EffectKind::Braced));
    assert!(mirror.players[0].effects.haste() >= MIRROR_AEGIS_HASTE);

    // Rime Siphon: requires target in range; deals magic damage, slows enemy, hastes & heals caster.
    let mut rime = duel([0, 3], 6, [&[RIME_SIPHON], &[]]);
    rime.players[0].hp = 200.0;
    rime.players[1].runner = Runner::at(rime.players[0].runner.x + 25.0, rime.players[0].runner.z);
    assert!(!rime.use_slot(0, 0, 0.0, 0.0, &mut Vec::new()), "must not waste cooldown with no target");
    assert_eq!(rime.players[0].item_cds[0], 0.0);
    rime.players[1].runner = Runner::at(rime.players[0].runner.x + 4.0, rime.players[0].runner.z);
    let enemy_hp = rime.players[1].hp;
    assert!(rime.use_slot(0, 0, std::f32::consts::FRAC_PI_2, 0.0, &mut Vec::new()));
    assert!(rime.players[1].hp < enemy_hp);
    assert_eq!(rime.players[1].effects.slow(), RIME_SIPHON_SLOW);
    assert!(rime.players[0].effects.haste() >= RIME_SIPHON_HASTE);
    assert!(rime.players[0].hp > 200.0, "Rime Siphon healed caster");
}

#[test]
fn consumables_fit_into_open_slots_when_five_flex_items_are_held_and_item_cds_stay_clean() {
    let mut game = shopper(25_000);
    buy(&mut game, TRAIL_BOOTS);
    for item in [GALE_BOW, THORNPIERCER, NIGHT_EDGE, LEECH_FANG, ICEBREAKER] {
        assert!(buy(&mut game, item).iter().any(|e| e["kind"] == "crownfall_buy"));
    }
    assert_eq!(slot_counts(&game.players[0].items), (1, 0, 5));
    // Two bag slots remain open: Sight Beacon and Renewal Flask must not be blocked by BuyBlock::Flex.
    assert_eq!(game.buy_block_for(0, SIGHT_BEACON), None);
    assert!(buy(&mut game, SIGHT_BEACON).iter().any(|e| e["kind"] == "crownfall_buy"));
    assert_eq!(game.buy_block_for(0, FLASK), None);
    assert!(buy(&mut game, FLASK).iter().any(|e| e["kind"] == "crownfall_buy"));
    // Bag is now completely full (8/8), so Mana Vial hits BuyBlock::Room.
    assert_eq!(game.buy_block_for(0, MANA_VIAL), Some(BuyBlock::Room));

    // Selling an active on cooldown preserves its cooldown (anti-reset), swapping follows it, and Undo restores it.
    let mut active_shop = shopper(10_000);
    buy(&mut active_shop, WIND_CHARM);
    command(&mut active_shop, ArenaCommand::UseSlot { slot: 0, yaw: 0.0, reach: 0.0 });
    let cd = active_shop.players[0].item_cds[0];
    assert!(cd > 1.0);
    command(&mut active_shop, ArenaCommand::Sell { slot: 0 });
    assert!(active_shop.players[0].item_cds[0] > 1.0, "active slot cooldown persists across sell");
    command(&mut active_shop, ArenaCommand::SwapSlots { from: 0, to: 3 });
    assert!(active_shop.players[0].item_cds[3] > 1.0, "swap moves slot cooldown");
    command(&mut active_shop, ArenaCommand::Undo);
    assert!((active_shop.players[0].item_cds[3] - cd).abs() < 0.25, "undo restores swapped active cooldown");
}

#[test]
fn renamed_champions_and_skins_preserve_legacy_wardrobe_entitlements() {
    let owned_old = vec![
        "champ-sporeling".to_string(),
        "champ-brambleback".to_string(),
        "skin-sporeling-biolum".to_string(),
        "tawkathon-skin-brambleback-frost-thistle".to_string(),
    ];
    let unlocked = unlocked_from_wardrobe(&owned_old);
    assert!(unlocked.contains(&9), "legacy sporeling unlock grants Prismink (#9)");
    assert!(unlocked.contains(&14), "legacy brambleback unlock grants Jolthare (#14)");
    let skin_mask = unlocked_skins_from_wardrobe(&owned_old);
    assert!(is_skin_unlocked(Some(&skin_mask), 9, 1));
    assert!(is_skin_unlocked(Some(&skin_mask), 14, 1));

    let owned_voltram = vec!["tawkathon-champ-voltram".to_string()];
    assert!(unlocked_from_wardrobe(&owned_voltram).contains(&14), "legacy voltram unlock grants Jolthare (#14)");
}

#[test]
fn clockowl_rewind_rolls_back_rewound_kill_bounty_and_clears_transient_wave_states() {
    let mut game = duel([CLOCKOWL, 0], 6, [&[], &[]]);
    game.players[0].is_bot = false;
    game.players[1].is_bot = false;
    game.players[0].gold = 500;
    game.players[0].earned = 500;
    game.players[1].hp = 400.0;
    // Record a pre-kill rewind frame.
    let pre_frame = game.capture_rewind_frame();
    game.rewind_history.clear();
    game.rewind_history.push(pre_frame);

    // Blue kills Red, earning gold, XP, takedown, and streak.
    let mut events = Vec::new();
    game.knock_out(1, Some(0), "ability", &mut events);
    assert!(game.players[0].gold > 500);
    assert_eq!(game.players[0].score, 1);
    assert_eq!(game.players[1].deaths, 1);
    assert!(game.players[1].respawn > 0.0);

    // Attach transient Wave 1-6 states that must be cleared on rewind completion.
    game.duel_realms.push(DuelRealm {
        owner: 0,
        victim: Some(1),
        spar_team: None,
        center: (0.0, 0.0),
        radius: 9.0,
        left: 3.0,
    });
    game.players[1].kit.death_debt_left = 2.0;
    game.players[1].kit.death_debt_stored = 200.0;
    game.players[1].kit.puppet_by = Some((0, 1.5, 0.0));

    // Trigger Clockowl global rewind and advance until its 1.25s animation completes.
    game.trigger_global_rewind(0, &mut events);
    assert!(game.rewind_anim.is_some(), "rewind animation started");
    for _ in 0..40 {
        if game.rewind_anim.is_none() { break; }
        game.step(&[], 0.05, &mut events);
    }
    assert!(game.rewind_anim.is_none(), "rewind animation completed");

    assert_eq!(game.players[1].deaths, 1, "dead victim is NOT revived by local Midnight Toll");
    assert!(game.players[1].respawn > 0.0, "dead victim stays on respawn timer");
    assert_eq!(game.players[0].score, 1, "killer takedown stays earned when victim stays dead");
    assert_eq!(game.players[0].gold > 500, true);
    assert!(game.duel_realms.is_empty(), "duel_realms cleared on rewind");
}

#[test]
fn interchangeable_attack_and_spell_variants_map_cleanly_and_adapt_recipes_stats_and_effects() {
    // Every Attack/Spell mid-tier and finished base item supports toggling.
    for id in 0..BASE_ITEM_COUNT {
        let spec = &ITEMS[id];
        let should_toggle = matches!(spec.tier, ItemTier::Mid | ItemTier::Finished)
            && matches!(spec.class, "Attack" | "Spell");
        assert_eq!(item_supports_toggle(id), should_toggle, "{} toggle support", spec.name);
    }
    for &(ad, ap) in &ASPECT_PAIRS {
        assert_eq!(ITEMS[ad].class, "Attack", "{} must be Attack", ITEMS[ad].name);
        assert_eq!(ITEMS[ap].class, "Spell", "{} must be Spell", ITEMS[ap].name);
        assert!(ITEMS[ad].stats.attack > 0.0 && ITEMS[ad].stats.spell == 0.0, "{}", ITEMS[ad].name);
        assert!(ITEMS[ap].stats.spell > 0.0 && ITEMS[ap].stats.attack == 0.0, "{}", ITEMS[ap].name);
        assert_eq!(ITEMS[ad].tier, ITEMS[ap].tier);
        assert_eq!(ITEMS[ad].tags, ITEMS[ap].tags);
        assert_eq!(item_variant(ad, true), ap);
        assert_eq!(item_variant(ad, false), ad);
        assert_eq!(item_variant(ap, false), ad);
        assert_eq!(item_variant(ap, true), ap);
        assert!(base_item(ad) < BASE_ITEM_COUNT && base_item(ap) < BASE_ITEM_COUNT);
    }
    // Champion damage preference matches casters vs marksmen.
    assert!(champion_prefers_spell(0), "Pyra prefers Spell (AP)");
    assert!(!champion_prefers_spell(5), "Jolt prefers Attack (AD)");

    // Overflow AD boosts Attack (+15%), Overflow AP boosts Spell (+15%).
    let ad_core = inventory_bonus(&[STAR_CORE_AD as u8 + 1, WHETSTONE as u8 + 1, 0, 0, 0, 0, 0, 0]);
    assert!((ad_core.attack - (52.0 + 10.0) * 1.15).abs() < 0.01);
    assert_eq!(ad_core.spell, 0.0);
    let ap_core = inventory_bonus(&[STAR_CORE as u8 + 1, GLOWSHARD as u8 + 1, 0, 0, 0, 0, 0, 0]);
    assert!((ap_core.spell - (80.0 + 16.0) * 1.15).abs() < 0.01);
    assert_eq!(ap_core.attack, 0.0);

    // Cannot buy both AD and AP copies of the same active item (e.g. Amber Shell).
    let held_amber = [AMBER_SHELL as u8 + 1, 0, 0, 0, 0, 0, 0, 0];
    assert_eq!(buy_block(AMBER_SHELL_AD, &held_amber, 0, 5000, false), Some(BuyBlock::Held));

    // Echo Bell (AD) scales with Attack and deals Physical damage (not Spell/Magic).
    let mut game = duel([5, 3], 6, [&[ECHO_BELL_AD], &[]]);
    game.players[0].effects.clear();
    game.item_on_cast(0);
    let mut events = Vec::new();
    let victim_armor = game.players[1].stats().armor;
    let victim_resist = game.players[1].stats().resist;
    assert_ne!(victim_armor, victim_resist);
    let _ = game.basic_on_champion(0, 1, &mut events);
    let echo_evt = events.iter().find(|e| e["kind"] == "crownfall_item_proc"
        && e["item"] == ECHO_BELL_AD + 1);
    assert!(echo_evt.is_some(), "Echo Bell (AD) procs with its own item id");
    let expected_raw = ECHO_BASE + ECHO_ATTACK * game.players[0].stats().attack;
    let expected_post = expected_raw * (100.0 / (100.0 + victim_armor));
    let actual = echo_evt.unwrap()["amount"].as_f64().unwrap() as f32;
    assert!((actual - expected_post).abs() < 1.0,
        "Echo Bell (AD) dealt {actual:.1}, expected physical {expected_post:.1}");

    // Leech Fang (AP) heals from Magic damage and NOT Physical damage.
    let mut drain_game = duel([0, 7], 6, [&[LEECH_FANG_AP], &[]]);
    drain_game.players[0].hp = 200.0;
    let mut events = Vec::new();
    drain_game.deal_damage(1, Hit::new(100.0, DamageType::Physical, Origin::Champion(0), CAST_BASIC),
        &mut events);
    assert!((drain_game.players[0].hp - 200.0).abs() < 0.01,
        "Leech Fang (AP) ignores physical, hp={}", drain_game.players[0].hp);
    drain_game.deal_damage(1, Hit::new(100.0, DamageType::Magic, Origin::Champion(0), 0),
        &mut events);
    assert!(drain_game.players[0].hp > 201.0, "Leech Fang (AP) heals from magic damage");

    // Gale Step (AP) deals Magic damage scaled by Spell; Rime Siphon (AD) deals Physical scaled by Attack.
    let mut active_game = duel([0, 3], 6, [&[GALE_STEP_AP], &[]]);
    active_game.players[0].runner.x = 0.0;
    active_game.players[0].runner.z = 0.0;
    active_game.players[1].runner.x = 2.0;
    active_game.players[1].runner.z = 0.0;
    let mut events = Vec::new();
    assert!(active_game.use_active(0, &mut events));
    assert!(events.iter().any(|e| e["kind"] == "crownfall_item_proc" && e["item"] == GALE_STEP_AP + 1));

    let mut siphon_game = duel([5, 3], 6, [&[RIME_SIPHON_AD], &[]]);
    siphon_game.players[0].runner.x = 0.0;
    siphon_game.players[0].runner.z = 0.0;
    siphon_game.players[1].runner.x = 3.0;
    siphon_game.players[1].runner.z = 0.0;
    let mut events = Vec::new();
    assert!(siphon_game.use_active(0, &mut events));
    let proc = events.iter().find(|e| e["kind"] == "crownfall_item_proc"
        && e["item"] == RIME_SIPHON_AD + 1).expect("Rime Siphon (AD) proc");
    let raw = RIME_SIPHON_BASE + RIME_SIPHON_ATTACK * siphon_game.players[0].stats().attack;
    let post = raw * (100.0 / (100.0 + siphon_game.players[1].stats().armor));
    assert!((proc["amount"].as_f64().unwrap() as f32 - post).abs() < 1.5);

    // Cleavehammer (AP) and Tempest Quiver (AP) proc with Spell/Magic scaling.
    let mut ap_onhit = duel([0, 3], 6, [&[CLEAVEHAMMER_AP, TEMPEST_QUIVER_AP], &[]]);
    let mut ally = ap_onhit.players[1].clone();
    ally.seat = 2;
    ally.runner.x = ap_onhit.players[1].runner.x + 1.5;
    ap_onhit.players.push(ally);
    ap_onhit.item_on_cast(0);
    let mut events = Vec::new();
    let _ = ap_onhit.basic_on_champion(0, 1, &mut events);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_item_proc" && e["item"] == CLEAVEHAMMER_AP + 1));
    assert!(events.iter().any(|e| e["kind"] == "crownfall_item_proc" && e["item"] == TEMPEST_QUIVER_AP + 1));

    // Shatterfang (AP) shreds armor/resist on magic ability hits.
    let mut sb_game = duel([0, 3], 6, [&[SHATTERFANG_AP], &[]]);
    let mut events = Vec::new();
    sb_game.deal_damage(1, Hit::new(80.0, DamageType::Magic, Origin::Champion(0), 0), &mut events);
    assert!(sb_game.players[1].effects.has(EffectKind::Shred), "Shatterfang (AP) shreds on magic hit");

    // Item text accurately reflects Attack vs Spell scaling & damage types.
    assert!(item_text_for(STAR_CORE_AD, 6, 120.0, 0.0).contains("total Attack"));
    assert!(item_text_for(ECHO_BELL_AD, 6, 100.0, 0.0).contains("extra physical damage"));
    assert!(item_text_for(LEECH_FANG_AP, 6, 0.0, 100.0).contains("magic damage"));
    assert!(item_text_for(CLEAVEHAMMER_AP, 6, 0.0, 100.0).contains("Spell as magic damage"));
}
