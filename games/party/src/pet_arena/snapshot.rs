//! The public snapshot, each seat's fogged view and the events it may see.
use super::*;

fn r(v: f32) -> f32 {
    (v * 100.0).round() / 100.0
}

fn lock_view(lock: ShotLock) -> Value {
    match lock {
        ShotLock::Champion(seat) => json!({"kind":"champion","seat":seat}),
        ShotLock::Minion(id) => json!({"kind":"minion","id":id}),
        ShotLock::Spar(team) => json!({"kind":"spar","team":team}),
        ShotLock::Tower(index) => json!({"kind":"tower","index":index}),
        ShotLock::Crown => json!({"kind":"crown"}),
        ShotLock::Beacon(id) => json!({"kind":"beacon","id":id}),
        ShotLock::Turret(id) => json!({"kind":"turret","id":id}),
    }
}

/// The stats of a champion as its snapshot entry reports them, for the
/// tooltips; a champion out of sight falls back to its level with nothing
/// bought.
pub fn stats_of(player: &Value) -> Stats {
    let champion = player["champ"].as_u64().unwrap_or(0) as usize;
    let mut stats = base_stats(champion, player["level"].as_u64().unwrap_or(1) as u8);
    let view = &player["stats"];
    let read = |source: &Value, field: &str, into: &mut f32| {
        if let Some(value) = source[field].as_f64() { *into = value as f32; }
    };
    read(player, "max_hp", &mut stats.health);
    read(player, "max_mana", &mut stats.mana);
    read(view, "attack", &mut stats.attack);
    read(view, "spell", &mut stats.spell);
    read(view, "armor", &mut stats.armor);
    read(view, "resist", &mut stats.resist);
    read(view, "attack_speed", &mut stats.attack_speed);
    read(view, "haste", &mut stats.haste);
    read(view, "move_speed", &mut stats.move_speed);
    stats
}

impl PetArena {
    pub(super) fn snapshot_value(&self) -> Value {
        let players = self.players.iter().enumerate().map(|(index, p)| {
            let stats = p.stats();
            let tower_target = self.towers.iter().enumerate().find(|(_, tower)|
                tower.hp > 0.0 && tower.target == Some(TowerTarget::Champion(p.seat))
                && (tower.x-p.runner.x).hypot(tower.z-p.runner.z) < TOWER_RANGE
                && p.in_play() && !p.effects.untouchable());
            let next_tower_damage = tower_target.map(|(index, _)|
                self.tower_next_shot(index) * mitigation(stats.armor, 0.0));
            let tower_incoming_damage = self.tower_projectiles.iter()
                .filter(|shot| shot.target == TowerTarget::Champion(p.seat))
                .map(|shot| shot.damage).sum::<f32>();
            let mut player = json!({
                "seat":p.seat,"team":p.team,"pet":p.pet,"body_width":p.width,
                "x":if self.kind == 1 { p.runner.x } else { p.avatar_x },
                "y":if self.kind == 1 { 0.0 } else { 1.05 },
                "z":if self.kind == 1 { p.runner.z } else { -13.3 },
                "vx":if self.kind == 1 { p.runner.vx } else { 0.0 },
                "vz":if self.kind == 1 { p.runner.vz } else { 0.0 },
                "pet_x":p.runner.x,"pet_z":p.runner.z,"pet_y":if p.respawn > 0.0 { -2.0 } else { p.height },
                "score":p.score,"hp":p.hp,"max_hp":if self.kind == 1 { stats.health }
                    else { MAX_HP },
                "mana":p.mana,"max_mana":stats.mana,
                "last_hits":p.last_hits,
                "level":p.level,"xp":p.xp,"xp_next":if p.level >= MAX_LEVEL {
                    0
                } else { xp_to_next_level(p.level) },
                "points":p.points,"ranks":p.ranks,
                "shield":p.effects.shield(),"damage":p.damage,
                "stocks":p.stocks,"respawn":p.respawn,
                "lock":if self.kind == 1 { 0.0 } else { p.lock },
                "invuln":if self.kind == 1 { p.effects.left(EffectKind::Untouchable) }
                    else { p.invuln },
                "charge":p.charge,
                "tower_aggro":if tower_target.is_some() { 1.0 } else { 0.0 },
                "champ":p.champ,"role":p.role,"position":p.position,
                "selected":p.selected,"reveal":p.effects.left(EffectKind::Reveal),
                "hidden":p.busy,
                "cooldowns":p.cooldown,"action_n":p.action_n,"cast":p.cast,
                "yaw":if self.kind == 1 && self.time < p.action_facing_until {
                    Some(p.action_yaw)
                } else { None }
            });
            player["skin"] = json!(p.skin);
            player["spells"] = json!([p.spells[0], p.spells[1]]);
            player["spell_cooldowns"] = json!([r(p.spell_cd[0]), r(p.spell_cd[1])]);
            player["tower_target"] = json!(tower_target.map(|(index, _)| index));
            player["tower_next_damage"] = json!(next_tower_damage);
            player["tower_incoming_damage"] = json!(tower_incoming_damage);
            player["slot"] = json!(p.slot);
            player["stun"] = json!(p.effects.left(EffectKind::Stun));
            // Seconds for which the champion cannot walk, whatever holds it.
            player["held"] = json!(p.effects.held().max(p.effects.left(EffectKind::Root)));
            player["root"] = json!(p.effects.left(EffectKind::Root));
            player["knock"] = json!(p.effects.left(EffectKind::Knock));
            player["silence"] = json!(p.effects.left(EffectKind::Silence));
            player["taunt"] = json!(p.effects.left(EffectKind::Taunt));
            player["slow"] = json!(p.effects.slow());
            player["braced"] = json!(p.effects.left(EffectKind::Braced));
            player["effects"] = json!(p.effects.rows().iter().map(|row| json!({
                "kind":row.kind.code(),"left":row.left,"total":row.total,"strength":row.strength,
                "source":row.source,"tag":row.tag})).collect::<Vec<_>>());
            player["stats"] = json!({"attack":stats.attack,"spell":stats.spell,
                "armor":stats.armor,"resist":stats.resist,"attack_speed":stats.attack_speed,
                "haste":stats.haste,"move_speed":stats.move_speed,"range":stats.range,
                "health_regen":stats.health_regen,"mana_regen":stats.mana_regen});
            player["tower_warning"] = json!(tower_target.map(|(_, tower)| tower.warning));
            player["streak"] = json!(p.streak);
            player["bounty"] = json!(if p.streak >= STREAK_START {
                Some(takedown_gold(p.streak, 0)) } else { None });
            player["deaths"] = json!(p.deaths);
            player["assists"] = json!(p.assists);
            player["bot"] = json!(p.is_bot);
            player["phantom"] = json!(p.phantom);
            player["concede"] = json!(p.concede_until > self.time);
            player["absent"] = json!(p.absent());
            player["gold"] = json!(p.gold);
            player["items"] = json!(p.items);
            player["flasks"] = json!(p.flasks);
            player["mana_vials"] = json!(p.mana_vials);
            player["beacons"] = json!(p.beacon_charges);
            player["mana_vial_left"] = json!(p.mana_vial_left);
            player["active"] = json!(active_item(&p.items).map_or(0, |item| item + 1));
            player["item_cd"] = json!(p.active_cd());
            player["item_cds"] = json!(p.item_cds);
            player["elixir"] = json!(p.elixir
                .filter(|_| p.elixir_left > 0.0)
                .and_then(ItemEffect::elixir_code));
            player["elixir_left"] = json!(p.elixir_left);
            player["undo"] = json!(p.undo.is_some());
            player["veil"] = json!(p.veil);
            player["flask_left"] = json!(p.effects.find(EffectKind::Mend, None, TAG_FLASK)
                .map_or(0.0, |row| row.left));
            player["earned"] = json!(p.earned);
            player["shop_open"] = json!(self.shop_open(index));
            player["team_charm"] = json!(self.players.iter().any(|other| other.team == p.team
                && other.seat != p.seat && holds(&other.items, SHARING_CHARM)));
            player["stasis"] = json!(p.effects.left(EffectKind::Stasis));
            player["auto_windup"] = json!(p.auto_windup);
            player["facing"] = json!(p.facing);
            player["attack"] = json!({
                "target":p.auto_windup_target.map(lock_view),
                "windup":if p.auto_windup > 0.0 && p.auto_windup_total > 0.0 {
                    (1.0 - p.auto_windup / p.auto_windup_total).clamp(0.0, 1.0)
                } else { 0.0 },
                "windup_left":p.auto_windup,
                "backswing":p.auto_backswing,
                "interval":if self.kind == 1 { stats.attack_interval() } else { 0.0 },
            });
            player["haste"] = json!(p.effects.left(EffectKind::Haste)
                .max(p.effects.left(EffectKind::HomeRun))
                .max(p.effects.left(EffectKind::Gust)));
            if self.is_crown_train() && index < 16 && self.train.payload_sprint[index] {
                player["payload_sprint"] = json!(true);
            }
            player["chill"] = json!(p.effects.left(EffectKind::Slow));
            player["rune_mark"] = json!(p.effects.mark(TAG_RUNE).map_or(0.0, |row| row.left));
            player["recall"] = json!(p.recall);
            player["augments"] = json!(p.augments);
            player["deflect"] = json!(r(p.deflect_left));
            player["element_prime"] = json!(p.element_prime
                .filter(|&(_, until, _)| until > self.time)
                .map(|(elem, _, _)| elem.code()));
            player["kit"] = self.kit_view(index);
            if p.champ == CLOCKOWL && p.in_play() {
                let target_time = self.rewind_clock - GLOBAL_REWIND_SECONDS;
                if let Some(frame) = self.rewind_history.iter()
                    .rev()
                    .find(|f| f.time <= target_time)
                    .or_else(|| self.rewind_history.first())
                {
                    if let Some(snap) = frame.fighters.iter().find(|f| f.seat == p.seat) {
                        player["rewind_echo"] = json!([r(snap.x), r(snap.z)]);
                    }
                }
            }
            if let Some((victim, _)) = p.kit.drag_victim {
                if victim < self.players.len() && self.players[victim].in_play() {
                    player["drag_at"] = json!([
                        r(self.players[victim].runner.x),
                        r(self.players[victim].runner.z)
                    ]);
                }
            } else if let Some((t, _)) = p.kit.drag_spar {
                if t < self.spar.len() {
                    player["drag_at"] = json!([r(self.spar[t].x), r(self.spar[t].z)]);
                }
            }
            if p.kit.swallow_victim.is_some() || p.kit.swallow_spar.is_some() {
                player["swallowing"] = json!(true);
            }
            if p.champ == SOOTBARREL {
                player["mimic_slot"] = json!(p.kit.mimic_slot.unwrap_or(0));
            }
            if let Some(claw) = p.kit.crane_claw {
                player["crane"] = json!({
                    "phase": if claw.drop_left > 0.0 { "drop" } else { "carry" },
                    "carrying": claw.drop_left <= 0.0 && (claw.victim.is_some() || claw.spar_team.is_some()),
                    "x": r(claw.x),
                    "z": r(claw.z),
                    "tx": r(claw.target.0),
                    "tz": r(claw.target.1),
                    "left": r(if claw.drop_left > 0.0 { claw.drop_left } else { claw.carry_left }),
                });
            }
            if p.kit.crane_hoisted_by.is_some() {
                player["crane_hoist"] = json!(true);
            }
            if let Some(ref sb) = p.kit.snowball {
                player["snowball"] = json!({
                    "size": r(sb.size),
                    "yaw": r(sb.yaw),
                    "left": r(sb.left),
                    "carried": sb.carried_champs.len() + sb.carried_pets.len() + usize::from(sb.carried_spar),
                });
            }
            if p.kit.death_debt_left > 0.0 {
                player["death_debt"] = json!({
                    "left": r(p.kit.death_debt_left),
                    "stored": r(p.kit.death_debt_stored),
                });
            }
            if p.kit.scale_left > 0.0 && p.kit.scale_mult > 0.0 {
                player["scale_mult"] = json!(r(p.kit.scale_mult));
                player["scale_left"] = json!(r(p.kit.scale_left));
            }
            if p.champ == 6 {
                player["frost_charges"] = json!(3u8.saturating_sub(p.kit.frost_q_used));
            }
            if p.kit.chill_stacks > 0 && p.kit.chill_left > 0.0 {
                player["chill_stacks"] = json!(p.kit.chill_stacks);
            }
            if let Some((_, left, _)) = p.kit.puppet_by {
                player["puppet"] = json!(r(left));
            }
            if p.kit.mirror_spin_left > 0.0 {
                player["mirror_spin"] = json!(r(p.kit.mirror_spin_left));
            }
            if p.champ == 1 && self.zones.iter().any(|z| z.owner == index && z.kind == ZoneKind::ShadeShadow) {
                player["has_shadow"] = json!(true);
                if !p.kit.shadow_w_swapped {
                    player["shadow_w_recast"] = json!(true);
                }
                if p.kit.shadow_e_recast > 0.0 {
                    player["shadow_e_recast"] = json!(r(p.kit.shadow_e_recast));
                }
            }
            if p.champ == GLASSVEIL && self.zones.iter().any(|z| z.owner == index && z.kind == ZoneKind::VeilGhost) {
                player["has_ghost"] = json!(true);
            }
            if p.champ == PUFFGUARD && self.zones.iter().any(|z| z.owner == index && z.kind == ZoneKind::PuffClone) {
                player["has_clones"] = json!(true);
            }
            if p.kit.puff_mg_left > 0.0 {
                player["puff_mg"] = json!(r(p.kit.puff_mg_left));
            }
            if p.kit.puff_overheat_left > 0.0 {
                player["puff_overheat"] = json!(r(p.kit.puff_overheat_left));
            }
            if p.kit.puff_e_spin_left > 0.0 {
                player["puff_e_spin"] = json!(r(p.kit.puff_e_spin_left));
            }
            if p.kit.boiler_fuse_left > 0.0 {
                player["boiler_fuse"] = json!(r(p.kit.boiler_fuse_left));
            }
            if p.kit.abyssal_grab_left > 0.0 {
                let grabbed_seats: Vec<u8> = p.kit.abyssal_grab_victims.iter()
                    .filter_map(|&vi| self.players.get(vi).map(|vp| vp.seat))
                    .collect();
                player["abyssal_grab"] = json!({
                    "left": r(p.kit.abyssal_grab_left),
                    "x": r(p.kit.abyssal_grab_pos.0),
                    "z": r(p.kit.abyssal_grab_pos.1),
                    "victims": grabbed_seats,
                    "spar": p.kit.abyssal_grab_spar,
                    "dist": r(p.kit.abyssal_grab_dist),
                });
            }
            if p.kit.fling_arc_left > 0.0 {
                player["fling_arc"] = json!(true);
            }
            if p.champ == PEBBLEPOP {
                if let Some(c) = p.kit.casting.filter(|c| c.slot == 3) {
                    let orig = p.kit.slingshot_origin.unwrap_or((p.runner.x, p.runner.z));
                    let share = (1.0 - c.left / c.total.max(0.01)).clamp(0.0, 1.0);
                    player["slingshot_windup"] = json!({
                        "ox": r(orig.0),
                        "oz": r(orig.1),
                        "yaw": r(c.yaw),
                        "share": r(share),
                    });
                }
            }
            if p.champ == VOLTRAM {
                let e_rank = p.ranks[2].max(1);
                let max_zips = ability_spec(VOLTRAM, 2).power_at(2, e_rank).round() as u8;
                player["volt_zips"] = json!(max_zips.saturating_sub(p.kit.volt_zip_used));
                player["volt_zip_max"] = json!(max_zips);
                player["volt_zip_timer"] = json!(r(p.kit.volt_zip_timer));
                player["storm_targets"] = json!(self.voltbun_w_targets(index));
                player["arc_nodes"] = json!(self.zones.iter().filter(|z| z.owner == index && z.kind == ZoneKind::TeslaSpike).count());
                if self.zones.iter().any(|z| z.owner == index && z.kind == ZoneKind::BallLightning) {
                    player["has_ball_lightning"] = json!(true);
                }
            }
            if p.champ == TUSKRAM {
                player["tusk_targets"] = json!(self.tuskram_fling_targets(index));
            }
            if let Some((gx, gz, gyaw)) = p.kit.echo_ghost_pos {
                player["echo_ghost"] = json!({"x": r(gx), "z": r(gz), "yaw": r(gyaw), "left": r(p.kit.echo_replay_left)});
            }
            if p.kit.prism_mirror_left > 0.0 {
                player["prism_mirror"] = json!(r(p.kit.prism_mirror_left));
            }
            if let Some(anc) = p.kit.magnetic_anchor {
                if anc < self.players.len() && self.players[anc].in_play() {
                    player["magnetic_anchor"] = json!(self.players[anc].seat);
                    player["magnetic_anchor_champ"] = json!(CHAMPIONS[self.players[anc].champ]);
                }
            }
            if p.kit.siphon_left > 0.0 {
                player["cd_siphon"] = json!(r(p.kit.siphon_left));
            }
            player["at_base"] = json!(self.kind == 1 && self.layout().at_hut(p.team, p.runner.x, p.runner.z));
            player["hitbox_radius"] = json!(r(champion_gameplay_radius(p.champ)));
            player["field_gadget"] = json!(p.field_gadget.map(|g| g.code()));
            player["is_train_leader"] = json!(self.is_crown_train() && self.train.leader_seat == Some(p.seat));
            if let Some(ref list) = p.unlocked {
                player["unlocked"] = json!(list);
            }
            if let Some(ref mask) = p.unlocked_skins {
                player["unlocked_skins"] = json!(mask);
            }
            if let Some(tickets) = p.tickets {
                player["tickets"] = json!(tickets);
            }
            self.seating_view(index, &mut player);
            player
        }).collect::<Vec<_>>();
        let has_voltram = self.players.iter().any(|p| p.champ == VOLTRAM && !p.kit.pet_storm_marks.is_empty());
        let has_nightlynx = self.players.iter().any(|p| p.champ == NIGHTLYNX && p.kit.veil_pet.is_some());
        let has_incoming = !self.minion_projectiles.is_empty() || !self.tower_projectiles.is_empty();
        let has_quills = !self.pet_quills.is_empty();
        let minions = self
            .minions
            .iter()
            .map(|m| {
                let incoming = if has_incoming {
                    self.minion_projectiles.iter()
                        .filter(|(id, _, remaining)| *id == m.id && *remaining > 0.0)
                        .map(|(_, damage, _)| damage)
                        .sum::<f32>()
                        + self.tower_projectiles.iter()
                            .filter(|shot| shot.target == TowerTarget::Minion(m.id))
                            .map(|shot| shot.damage)
                            .sum::<f32>()
                } else {
                    0.0
                };
                let quills = if has_quills { self.pet_quill_count(m.id) } else { 0.0 };
                let storm = has_voltram && self.players.iter().any(|p| p.champ == VOLTRAM
                    && p.kit.pet_storm_marks.iter().any(|&(id, left)| id == m.id && left > 0.0));
                let veil = has_nightlynx && self.players.iter().any(|p| p.champ == NIGHTLYNX
                    && p.kit.veil_pet.is_some_and(|(id, left)| id == m.id && left > 0.0));
                json!({"team":m.team,"lane":m.lane,"melee":m.kind == PetKind::Guard,
            "kind":m.kind.code(),"max_hp":m.max_hp,"held":m.held,"surged":m.surged,
            "quills":quills,
            "storm":storm,
            "veil":veil,
            "camp":m.camp.map(|(camp, _)| camp),
            "x":m.x,"z":m.z,"hp":m.hp,"id":m.id,
            "incoming_damage":incoming,
            "target_seat":m.chase.or(m.aggro.filter(|(_, until, _)| *until > self.time)
                .map(|(seat, _, _)| seat))})
            })
            .collect::<Vec<_>>();
        let towers = self.towers.iter().enumerate().map(|(index, t)| {
            let aim_target = if t.hp > 0.0 {
                t.target.or_else(|| self.tower_pick(index))
            } else {
                None
            };
            let target_pos = match aim_target {
                Some(TowerTarget::Champion(seat)) => self.players.iter()
                    .find(|p| p.seat == seat && p.in_play())
                    .map(|p| (p.runner.x, p.runner.z)),
                Some(TowerTarget::Minion(id)) => self.minions.iter()
                    .find(|m| m.id == id && m.hp > 0.0)
                    .map(|m| (m.x, m.z)),
                None => None,
            };
            let reload = tower_reload(t.tier);
            let windup_window = 0.55f32.min(reload * 0.55);
            let windup = if t.hp <= 0.0 || target_pos.is_none() {
                0.0
            } else if t.warning > 0.0 {
                1.0 - (t.warning / TOWER_WARNING).clamp(0.0, 1.0)
            } else if t.shot > 0.0 && t.shot < windup_window {
                (1.0 - t.shot / windup_window).clamp(0.0, 1.0)
            } else if t.shot <= 0.0 {
                1.0
            } else {
                0.0
            };
            let mut row = json!({
                "team": t.team,
                "lane": t.lane,
                "tier": t.tier,
                "x": t.x,
                "z": t.z,
                "hp": t.hp,
                "max_hp": t.max_hp,
                "plates": tower_plates(t),
                "open": self.tower_open(index),
                "range": TOWER_RANGE,
                "target_seat": match t.target {
                    Some(TowerTarget::Champion(seat)) => Some(seat),
                    _ => None,
                },
                "warning": t.warning,
                "shot": t.shot,
                "reload": reload,
                "windup": windup,
                "shielded": !self.tower_takes_hits_in_full(index),
            });
            if let Some((tx, tz)) = target_pos {
                row["target_x"] = json!(tx);
                row["target_z"] = json!(tz);
            }
            row
        }).collect::<Vec<_>>();
        let skillshots: Vec<Value> = self.skillshots.iter().map(|shot| {
            let mut s = json!({
                "id":shot.id,
                "seat":self.players[shot.owner].seat,"slot":shot.slot,
                "champ":self.players[shot.owner].champ,
                "x":shot.x,"z":shot.z,"yaw":shot.vx.atan2(shot.vz),
                "speed":shot.vx.hypot(shot.vz),
                "radius":shot.radius,
                "growth":self.shot_growth(shot),
                "empowered":shot.empowered,
                "ice_line":shot.spell_ice_line,
                "ricocheted":shot.ricocheted,
                "deflected":shot.deflected,
                "target":shot.lock.map(lock_view),
                "home":shot.bobber.map(|run| run.home),
            });
            if shot.caught_by.is_some() { s["caught"] = json!(true); }
            if shot.portal_warped { s["portal_warped"] = json!(true); }
            s
        }).collect();
        let fate_tethers: Vec<Value> = self.fate_tethers.iter().filter_map(|t| {
            let a = if let Some(ai) = t.a_champ {
                Some((self.players[ai].runner.x, self.players[ai].runner.z))
            } else if t.a_spar {
                Some((self.spar[t.team as usize].x, self.spar[t.team as usize].z))
            } else { None };
            let b = if let Some(bi) = t.b_champ {
                Some((self.players[bi].runner.x, self.players[bi].runner.z))
            } else {
                t.beacon_pos
            };
            let (Some((ax, az)), Some((bx, bz))) = (a, b) else { return None };
            Some(json!({
                "team": t.team, "ax": r(ax), "az": r(az), "bx": r(bx), "bz": r(bz),
                "left": r(t.left), "max_len": t.max_len, "beacon": t.beacon_pos.is_some(),
            }))
        }).collect();
        let spar_view: Vec<Value> = self.spar.iter().enumerate().map(|(team, bot)| json!({
            "x":bot.x,"z":bot.z,"hp":bot.hp,
            "stun":bot.stun,"root":bot.root,"silence":bot.silence,"blunted":bot.blunted,"slow":bot.slow,
            "taunt":r(bot.taunt),
            "thorn":r(bot.thorn),
            "knock":r(bot.knock_left),
            "fling_arc":bot.fling_arc,
            "scale_mult": if bot.scale_left > 0.0 { 0.45 } else { 1.0 },
            "rune_mark":bot.rune_mark,"burn":bot.burn,"kindling":bot.kindling,
            "quills":bot.quills,
            "storm_stacks":self.players.iter().filter(|p| p.team as usize == team && p.champ == VOLTRAM)
                .map(|p| p.kit.spar_storm_stacks).max().unwrap_or(0),
            "paint_color":self.players.iter().filter(|p| p.team as usize == team && p.champ == PRISMINK)
                .map(|p| p.kit.spar_paint_color).max().unwrap_or(0),
            "swallowed":self.players.iter().any(|p| p.kit.swallow_spar.is_some_and(|(t, ..)| t == team)),
            "crane_hoist":self.players.iter().any(|p| p.kit.crane_claw.is_some_and(|c| c.drop_left <= 0.0 && c.spar_team == Some(team))),
            "veil":self.players.iter().filter(|p| p.team as usize == team && p.champ == NIGHTLYNX)
                .map(|p| p.kit.veil_spar).fold(0.0f32, f32::max)
        })).collect();
        let blackout_view = self.blackouts.first().map(|&(seat, team, left, total)| json!({
            "seat": seat, "team": team, "left": r(left), "total": r(total),
        }));
        let duel_realms_view: Vec<Value> = self.duel_realms.iter().map(|dr| json!({
            "owner": self.players[dr.owner].seat,
            "victim": dr.victim.map(|v| self.players[v].seat),
            "x": r(dr.center.0), "z": r(dr.center.1), "radius": dr.radius, "left": r(dr.left),
        })).collect();
        let duel_realm_view = duel_realms_view.first().cloned();
        let layout = self.layout();
        let mut snapshot = json!({"game":self.key(),"time":self.time,"turn":self.turn,"limit":self.limit(),
            "draft":self.kind == 1 && self.time < DRAFT,
            "map":layout.code,
            "short":self.short,"half_width":if self.short { Some(self.short_half_width()) } else { layout.half_width },
            "showdown_side":if self.short { Some(self.side) } else { None },
            "concede_opens_in":(self.concede_opens()-self.time).max(0.0),
            "overtime_in":if self.lesson.is_some() { None }
                else if self.short { Some((self.short_overtime_at() - self.time).max(0.0)) }
                else { Some((DRAFT + self.pacing().overtime - self.time).max(0.0)) },
            "starts_in":if self.time < DRAFT { 0.0 }
                else { (DRAFT + MATCH_HOLD - self.time).max(0.0) },
            "first_clash_in":if self.time < DRAFT { 0.0 }
                else { (DRAFT + FIRST_CLASH - self.time).max(0.0) },
            "team_score":self.team_score,"champions":CHAMPIONS,
"crown_open":[self.crown_open(0),self.crown_open(1)],
            "crown_hp":self.crown_hp,"crown_max_hp":self.crown_max_hp(),
            "crown_shield":(CROWN_SHIELD_END-self.time).max(0.0),
            "players":players,"minions":minions,"towers":towers,
            "tower_projectiles":self.tower_projectiles.iter().map(|shot| json!({
                "x":shot.x,"y":shot.y,"z":shot.z,
                "team":self.towers[shot.tower].team,
                "damage":shot.damage,
                "target_champion":matches!(shot.target, TowerTarget::Champion(_)),
            })).collect::<Vec<_>>(),
            "skillshots":skillshots,
            "fate_tethers":fate_tethers,
            "blackout":blackout_view,
            "duel_realm":duel_realm_view,
            "duel_realms":duel_realms_view,
            "seed_traps":self.seed_traps.iter().map(|trap| json!({
                "team":self.players[trap.owner].team,"champ":trap.champ,"x":trap.x,"z":trap.z,
                "arm":trap.arm,"remaining":trap.remaining,"scale":trap.scale
            })).collect::<Vec<_>>(),
            "spar":spar_view,
            "props":[]});
        snapshot["beacons"] = json!(self.beacons.iter().map(|beacon| json!({
            "id":beacon.id,"team":beacon.team,"seat":beacon.owner,"x":beacon.x,"z":beacon.z,
            "left":beacon.left,"hits":beacon.hits,"planting":beacon.planting,
        })).collect::<Vec<_>>());
        snapshot["portal"] = json!({
            "on":self.party_contests,
            "queue":self.portal_queue.as_ref().map(|queue| queue.seat),
            "remaining":self.portal_queue.as_ref().map(|queue| queue.remaining),
            "cooldown":self.portal_cd,
            "boons":self.portal_boons,
            "shards":self.party_shards,
            "shards_needed":PARTY_TRIAL_SHARDS,
            "party_cd":self.party_trial_cd,
            "party_call":self.party_trial_call.as_ref().map(|call| json!({
                "team":call.team,
                "caller_team":call.team,
                "seat":call.caller,
                "game":call.key,
                "name":portal_words(call.key).0,
                "remaining":r(call.remaining),
                "total":PARTY_TRIAL_WARN,
            })),
            "trial_resume":self.trial_resume.map(r),
            "house_gates_closed":self.house_gates_closed(),
        });
        snapshot["rift"] = self.rift_view();
        snapshot["weather"] = self.weather_view();
        snapshot["tracks"] = json!(self.tracks.iter().map(|t| json!({
            "x": r(t.x),
            "z": r(t.z),
            "yaw": r(t.yaw),
            "team": t.team,
            "alpha": r((t.left / t.total.max(0.01)).clamp(0.0, 1.0)),
            "stealth": t.stealth,
        })).collect::<Vec<_>>());
        snapshot["pause"] = self.pause_view();
        snapshot["pings"] = json!([]);
        snapshot["lesson"] = self.lesson_view();
        if self.kind == 1 && self.time < DRAFT { snapshot["draft_flow"] = self.draft_view(); }
        if self.kind == 1 { self.bans_snapshot_fields(&mut snapshot); }
        snapshot["late_join"] = self.late_join_view();
        if self.kind == 1 && (self.ending.is_some() || self.result.is_some()) {
            snapshot["summary"] = self.summary_view();
        }
        snapshot["camps"] = self.camps_view();
        snapshot["buff_clears"] = json!(self.team_buff_clears);
        // Seconds to the next lane wave and the waves sent so far, for "pets spawn in".
        snapshot["wave_in"] = if self.kind == 1 && self.time >= DRAFT {
            json!(self.minion_wave.max(0.0)) } else { Value::Null };
        snapshot["waves"] = json!(self.wave_count);
        snapshot["zones"] = self.zones_view();
        snapshot["walls"] = json!(self.walls.iter().map(|w| json!({
            "id": w.id,
            "seat": self.players[w.owner].seat,
            "team": w.team,
            "x0": w.x0,
            "z0": w.z0,
            "x1": w.x1,
            "z1": w.z1,
            "left": w.left.max(0.0),
            "total": w.total,
        })).collect::<Vec<_>>());
        static PASSIVES_JSON: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
        snapshot["passives"] = PASSIVES_JSON.get_or_init(|| json!(PASSIVES)).clone();
        snapshot["crowns"] = json!([self.crown_pos(0), self.crown_pos(1)].map(|(x, z)| json!({"x":x,"z":z})));
        snapshot["portals"] = if self.is_crown_train() {
            json!([])
        } else {
            json!(layout.portals.map(|(x, z)| json!({"x":x,"z":z})))
        };
        snapshot["huts"] = json!([self.hut_pos(0), self.hut_pos(1)].map(|(x, z)| json!({"x":x,"z":z,
            "radius":FOUNTAIN_RADIUS})));
        snapshot["bounds"] = if layout.kind.is_yule_valley() {
            json!({"shape":"square","half":YULE_HALF_EXTENT,"half_x":YULE_HALF_X,"half_z":YULE_HALF_Z})
        } else if layout.kind == MapKind::CrownTrain {
            json!({"shape":"rect","half_x":TRAIN_HALF_X,"half_z":TRAIN_HALF_Z})
        } else if layout.short {
            json!({"shape":"rect","half_x":self.short_half_length(),"half_z":self.short_half_width()})
        } else {
            json!({"shape":"circle","radius":ARENA_RADIUS})
        };
        if self.is_crown_train() {
            snapshot["train"] = self.train_view();
        }
        snapshot["ending"] = json!(self.ending.map(|(team, left)| json!({"team":team,
            "left":left,"seconds":CROWN_FALL_SECONDS})));
        snapshot["time_slow"] = json!(self.time_slows.first().map(|&(seat, team, left, total, scale)| json!({
            "seat": seat,
            "team": team,
            "left": r(left),
            "total": r(total),
            "scale": scale,
        })));
        snapshot["rewind"] = json!(self.rewind_anim.as_ref().map(|anim| json!({
            "seat": anim.caster_seat,
            "team": anim.caster_team,
            "left": r(anim.left),
            "total": r(anim.total),
            "seconds": GLOBAL_REWIND_SECONDS,
            "progress": r((1.0 - anim.left / anim.total.max(0.01)).clamp(0.0, 1.0)),
        })));
        if self.is_market() {
            snapshot["riders"] = json!(self.riders.iter().map(|r| json!({
                "id": r.id,
                "run": r.run,
                "boarder": r.boarder,
                "x": r.x,
                "z": r.z,
                "vx": r.vx,
                "vz": r.vz,
                "yaw": r.yaw,
                "carve": r.carve,
                "telegraph": r.telegraph,
                "s": r.s,
                "offset": r.lane_offset,
                "sway_amp": r.sway_amp,
                "sway_freq": r.sway_freq,
                "sway_phase": r.sway_phase,
            })).collect::<Vec<_>>());
        }
        snapshot
    }
    pub(super) fn snapshot_for_seat(&self, seat: Option<u8>) -> Option<Value> {
        self.snapshot_for_seat_with_base(seat, None)
    }
    pub(super) fn snapshot_for_seat_with_base(
        &self,
        seat: Option<u8>,
        base: Option<&Value>,
    ) -> Option<Value> {
        if self.kind != 1 {
            return None;
        }
        if let Some(side) = self.side_bout.as_ref().filter(|side| seat.is_some_and(|seat| side.seats.contains(&seat))) {
            let mut view = side.game.snapshot_for(seat).unwrap_or_else(|| side.game.snapshot());
            view["crownfall_side"] = json!("portal");
            view["nested_setup"] = side.game.setup();
            let (name, rules) = portal_words(side.key);
            let roster = side.seats.iter().filter_map(|&s| {
                let p = self.players.iter().find(|p| p.seat == s)?;
                Some(json!({"seat": p.seat, "team": p.team, "champ": p.champ}))
            }).collect::<Vec<_>>();
            view["crownfall_side_game"] = json!({
                "key": side.key,
                "name": name,
                "rules": rules,
                "practice": side.practice,
                "intro": side.intro,
                "party_trial": side.party_trial.is_some(),
                "resume_left": side.results.as_ref().map(|res| r(res.remaining)),
                "results": side.results.as_ref().map(|res| res.summary.clone()),
                "roster": roster,
            });
            return Some(view);
        }
        if seat.is_none() {
            let mut view = base.cloned().unwrap_or_else(|| self.snapshot());
            if let Some(players) = view["players"].as_array_mut() {
                for player in players.iter_mut() {
                    if let Some(obj) = player.as_object_mut() {
                        obj.remove("tickets");
                    }
                }
            }
            if self.time < DRAFT { return Some(view); }
            if let Some(players) = view["players"].as_array_mut() {
                for (index, player) in players.iter_mut().enumerate() {
                    let enemy = 1 - self.players[index].team;
                    let visible = self.players.iter().enumerate().any(|(observer, other)|
                        other.team == enemy && !self.hidden_from(observer, index));
                    if !visible { hide_fogged_player(player); }
                }
            }
            if let Some(minions) = view["minions"].as_array_mut() {
                for (index, minion) in minions.iter_mut().enumerate() {
                    let live = &self.minions[index];
                    let seen = |team: u8| self.point_visible_to_team(team, live.x, live.z);
                    if if live.team < 2 { !seen(1 - live.team) } else { !seen(0) || !seen(1) } {
                        minion["hidden"] = json!(true);
                        for field in ["x", "z", "hp", "incoming_damage", "target_seat"] {
                            minion[field] = Value::Null;
                        }
                    }
                }
            }
            for field in ["skillshots", "tower_projectiles"] {
                if let Some(shots) = view[field].as_array_mut() {
                    shots.retain(|shot| (0..2).all(|team| self.point_visible_to_team(team,
                        shot["x"].as_f64().unwrap_or(0.0) as f32,
                        shot["z"].as_f64().unwrap_or(0.0) as f32)));
                }
            }
            view["seed_traps"] = json!([]);
            if let Some(zones) = view["zones"].as_array_mut() {
                zones.retain(|zone| zone["kind"] != "rune"
                    && (0..2).all(|team| self.point_visible_to_team(team,
                        zone["x"].as_f64().unwrap_or(0.0) as f32,
                        zone["z"].as_f64().unwrap_or(0.0) as f32)));
            }
            if let Some(walls) = view["walls"].as_array_mut() {
                walls.retain(|w| {
                    let x0 = w["x0"].as_f64().unwrap_or(0.0) as f32;
                    let z0 = w["z0"].as_f64().unwrap_or(0.0) as f32;
                    let x1 = w["x1"].as_f64().unwrap_or(0.0) as f32;
                    let z1 = w["z1"].as_f64().unwrap_or(0.0) as f32;
                    (0..2).all(|team| self.point_visible_to_team(team, (x0 + x1) * 0.5, (z0 + z1) * 0.5)
                        || self.point_visible_to_team(team, x0, z0)
                        || self.point_visible_to_team(team, x1, z1))
                });
            }
            let champ_seen_by_team = |tm: u8, ci: usize| {
                self.players[ci].team == tm || self.players.iter().enumerate().any(|(obs, other)|
                    other.team == tm && !self.hidden_from(obs, ci))
            };
            let tether_visible = |tm: u8, t: &FateTether| {
                let a_vis = if let Some(ai) = t.a_champ {
                    champ_seen_by_team(tm, ai)
                } else if t.a_spar {
                    let sp = &self.spar[t.team as usize];
                    self.point_visible_to_team(tm, sp.x, sp.z)
                } else { false };
                let b_vis = if let Some(bi) = t.b_champ {
                    champ_seen_by_team(tm, bi)
                } else if let Some((bx, bz)) = t.beacon_pos {
                    self.point_visible_to_team(tm, bx, bz)
                } else { false };
                a_vis && b_vis
            };
            if let Some(tethers) = view["fate_tethers"].as_array_mut() {
                let keep: Vec<bool> = self.fate_tethers.iter()
                    .filter(|t| (t.a_champ.is_some() || t.a_spar) && (t.b_champ.is_some() || t.beacon_pos.is_some()))
                    .map(|t| (0..2).all(|tm| tether_visible(tm, t)))
                    .collect();
                let mut idx = 0usize;
                tethers.retain(|_| {
                    let ok = keep.get(idx).copied().unwrap_or(false);
                    idx += 1;
                    ok
                });
            }
            if !self.duel_realms.is_empty() {
                let visible_realms: Vec<Value> = self.duel_realms.iter().filter(|dr| {
                    (0..2).all(|tm| {
                        (champ_seen_by_team(tm, dr.owner)
                            || dr.victim.is_some_and(|v| champ_seen_by_team(tm, v)))
                            && self.point_visible_to_team(tm, dr.center.0, dr.center.1)
                    })
                }).map(|dr| json!({
                    "owner": self.players[dr.owner].seat,
                    "victim": dr.victim.map(|v| self.players[v].seat),
                    "x": r(dr.center.0), "z": r(dr.center.1), "radius": dr.radius, "left": r(dr.left),
                })).collect();
                view["duel_realm"] = visible_realms.first().cloned().unwrap_or(Value::Null);
                view["duel_realms"] = json!(visible_realms);
            }
            if let Some(beacons) = view["beacons"].as_array_mut() {
                beacons.retain(|beacon| (0..2).all(|team| self.point_visible_to_team(team,
                    beacon["x"].as_f64().unwrap_or(0.0) as f32,
                    beacon["z"].as_f64().unwrap_or(0.0) as f32)));
            }
            if let Some(tracks) = view["tracks"].as_array_mut() {
                tracks.retain(|track| (0..2).all(|team| self.point_visible_to_team(team,
                    track["x"].as_f64().unwrap_or(0.0) as f32,
                    track["z"].as_f64().unwrap_or(0.0) as f32)));
            }
            return Some(view);
        }
        let observer = self.players.iter().position(|p| Some(p.seat) == seat)?;
        let mut view = base.cloned().unwrap_or_else(|| self.snapshot());
        if let Some(players) = view["players"].as_array_mut() {
            for (index, player) in players.iter_mut().enumerate() {
                if index != observer {
                    if let Some(obj) = player.as_object_mut() {
                        obj.remove("tickets");
                    }
                }
                if self.hidden_from(observer, index) {
                    hide_fogged_player(player);
                }
            }
        }
        let team = self.players[observer].team;
        view["concede_opens_in"] = json!((self.concede_opens_for(team) - self.time).max(0.0));
        // What is aimed at a champion the team cannot see would say where it is.
        let unseen = |seat: &Value| seat.as_u64().and_then(|seat| self.players.iter()
            .position(|p| u64::from(p.seat) == seat))
            .is_some_and(|target| self.hidden_from_team(team, target));
        for field in ["minions", "towers"] {
            for row in view[field].as_array_mut().into_iter().flatten() {
                if unseen(&row["target_seat"]) {
                    row["target_seat"] = Value::Null;
                    if field == "towers" {
                        row["target_x"] = Value::Null;
                        row["target_z"] = Value::Null;
                        row["windup"] = json!(0.0);
                    }
                }
            }
        }
        if let Some(train_obj) = view.get_mut("train").and_then(Value::as_object_mut) {
            if let Some(target) = train_obj.get("cannon_target_seat") {
                if unseen(target) {
                    train_obj.insert("cannon_target_seat".to_string(), Value::Null);
                }
            }
            if let Some(mines) = train_obj.get_mut("frost_mines").and_then(Value::as_array_mut) {
                mines.retain(|mine| {
                    mine["team"].as_u64() == Some(u64::from(team))
                        || self.players.iter().any(|p| {
                            p.team == team
                                && p.in_play()
                                && (p.runner.x - mine["x"].as_f64().unwrap_or(0.0) as f32)
                                    .hypot(p.runner.z - mine["z"].as_f64().unwrap_or(0.0) as f32)
                                    < TRAP_SIGHT
                        })
                });
            }
        }
        for shot in view["skillshots"].as_array_mut().into_iter().flatten() {
            if shot["target"]["kind"] == "champion" && unseen(&shot["target"]["seat"]) {
                shot["target"] = Value::Null;
            }
        }
        if let Some(minions) = view["minions"].as_array_mut() {
            for (index, minion) in minions.iter_mut().enumerate() {
                let live = &self.minions[index];
                let camp_fighting_team = live.team == NEUTRAL
                    && live.aggro.map(|(s, _, _)| s).or(live.chase).is_some_and(|seat| {
                        self.players.iter().any(|p| {
                            p.seat == seat
                                && p.team == team
                                && p.in_play()
                                && (p.runner.x - live.x).hypot(p.runner.z - live.z) < CHAMPION_SIGHT
                        })
                    });
                if live.team != team
                    && !camp_fighting_team
                    && !self.point_visible_to_team(team, live.x, live.z)
                {
                    minion["hidden"] = json!(true);
                    minion["x"] = Value::Null;
                    minion["z"] = Value::Null;
                    minion["hp"] = Value::Null;
                    minion["incoming_damage"] = Value::Null;
                    minion["target_seat"] = Value::Null;
                }
            }
        }
        if let Some(shots) = view["skillshots"].as_array_mut() {
            shots.retain(|shot| {
                let owner_team = self.players.iter()
                    .find(|p| Some(u64::from(p.seat)) == shot["seat"].as_u64())
                    .map(|p| p.team);
                owner_team == Some(team) || self.point_visible_to_team(team,
                    shot["x"].as_f64().unwrap_or(0.0) as f32,
                    shot["z"].as_f64().unwrap_or(0.0) as f32)
            });
        }
        if let Some(shots) = view["tower_projectiles"].as_array_mut() {
            shots.retain(|shot| self.point_visible_to_team(team,
                shot["x"].as_f64().unwrap_or(0.0) as f32,
                shot["z"].as_f64().unwrap_or(0.0) as f32));
        }
        if let Some(traps) = view["seed_traps"].as_array_mut() {
            traps.retain(|trap| trap["team"].as_u64() == Some(u64::from(team))
                || self.players.iter().any(|p| p.team == team && p.in_play()
                    && (p.runner.x - trap["x"].as_f64().unwrap_or(0.0) as f32)
                        .hypot(p.runner.z - trap["z"].as_f64().unwrap_or(0.0) as f32)
                        < TRAP_SIGHT));
        }
        if let Some(zones) = view["zones"].as_array_mut() {
            zones.retain(|zone| zone["team"].as_u64() == Some(u64::from(team))
                || self.point_visible_to_team(team,
                    zone["x"].as_f64().unwrap_or(0.0) as f32,
                    zone["z"].as_f64().unwrap_or(0.0) as f32));
        }
        if let Some(walls) = view["walls"].as_array_mut() {
            walls.retain(|w| w["team"].as_u64() == Some(u64::from(team)) || {
                let x0 = w["x0"].as_f64().unwrap_or(0.0) as f32;
                let z0 = w["z0"].as_f64().unwrap_or(0.0) as f32;
                let x1 = w["x1"].as_f64().unwrap_or(0.0) as f32;
                let z1 = w["z1"].as_f64().unwrap_or(0.0) as f32;
                self.point_visible_to_team(team, (x0 + x1) * 0.5, (z0 + z1) * 0.5)
                    || self.point_visible_to_team(team, x0, z0)
                    || self.point_visible_to_team(team, x1, z1)
            });
        }
        if let Some(beacons) = view["beacons"].as_array_mut() {
            beacons.retain(|beacon| beacon["team"].as_u64() == Some(u64::from(team))
                || self.point_visible_to_team(team,
                    beacon["x"].as_f64().unwrap_or(0.0) as f32,
                    beacon["z"].as_f64().unwrap_or(0.0) as f32));
        }
        if let Some(tracks) = view["tracks"].as_array_mut() {
            tracks.retain(|track| self.point_visible_to_team(team,
                track["x"].as_f64().unwrap_or(0.0) as f32,
                track["z"].as_f64().unwrap_or(0.0) as f32));
        }
        let champ_seen_by_observer = |ci: usize| {
            self.players[ci].team == team || !self.hidden_from(observer, ci)
        };
        if let Some(tethers) = view["fate_tethers"].as_array_mut() {
            let keep: Vec<bool> = self.fate_tethers.iter()
                .filter(|t| (t.a_champ.is_some() || t.a_spar) && (t.b_champ.is_some() || t.beacon_pos.is_some()))
                .map(|t| {
                    if t.team == team { return true; }
                    let a_vis = if let Some(ai) = t.a_champ {
                        champ_seen_by_observer(ai)
                    } else if t.a_spar {
                        let sp = &self.spar[t.team as usize];
                        self.point_visible_to_team(team, sp.x, sp.z)
                    } else { false };
                    let b_vis = if let Some(bi) = t.b_champ {
                        champ_seen_by_observer(bi)
                    } else if let Some((bx, bz)) = t.beacon_pos {
                        self.point_visible_to_team(team, bx, bz)
                    } else { false };
                    a_vis && b_vis
                })
                .collect();
            let mut idx = 0usize;
            tethers.retain(|_| {
                let ok = keep.get(idx).copied().unwrap_or(false);
                idx += 1;
                ok
            });
        }
        if !self.duel_realms.is_empty() {
            let visible_realms: Vec<(&DuelRealm, Value)> = self.duel_realms.iter().filter_map(|dr| {
                let involves_team = self.players[dr.owner].team == team
                    || dr.victim.is_some_and(|v| self.players[v].team == team);
                let duelist_seen = champ_seen_by_observer(dr.owner)
                    || dr.victim.is_some_and(champ_seen_by_observer);
                if involves_team || (duelist_seen && self.point_visible_to_team(team, dr.center.0, dr.center.1)) {
                    Some((dr, json!({
                        "owner": self.players[dr.owner].seat,
                        "victim": dr.victim.map(|v| self.players[v].seat),
                        "x": r(dr.center.0), "z": r(dr.center.1), "radius": dr.radius, "left": r(dr.left),
                    })))
                } else {
                    None
                }
            }).collect();
            let primary = visible_realms.iter()
                .find(|(dr, _)| dr.owner == observer || dr.victim == Some(observer))
                .or_else(|| visible_realms.first())
                .map(|(_, v)| v.clone())
                .unwrap_or(Value::Null);
            view["duel_realm"] = primary;
            view["duel_realms"] = json!(visible_realms.into_iter().map(|(_, v)| v).collect::<Vec<_>>());
        }
        if !self.blackouts.is_empty() {
            let chosen = self.blackouts.iter().find(|&&(_, caster_team, _, _)| caster_team != team)
                .or_else(|| self.blackouts.first());
            view["blackout"] = json!(chosen.map(|&(seat, t, left, total)| json!({
                "seat": seat, "team": t, "left": r(left), "total": r(total),
            })));
        }
        if !self.time_slows.is_empty() {
            let chosen = self.time_slows.iter().filter(|&&(_, caster_team, _, _, _)| caster_team != team)
                .min_by(|a, b| a.4.total_cmp(&b.4))
                .or_else(|| self.time_slows.first());
            view["time_slow"] = json!(chosen.map(|&(seat, t, left, total, scale)| json!({
                "seat": seat, "team": t, "left": r(left), "total": r(total), "scale": scale,
            })));
        }
        let preview_target = if self.players[observer].auto_windup > 0.0 {
            self.players[observer].auto_windup_target
                .and_then(|lock| self.locked_auto_target(observer, lock))
        } else {
            self.auto_target(observer)
        };
        view["auto_target"] = match preview_target {
            Some(AutoTarget::Minion(index)) => json!({"kind":"minion","index":index}),
            Some(AutoTarget::Champion(index)) => json!({"kind":"champion","seat":self.players[index].seat}),
            Some(AutoTarget::Spar(team)) => json!({"kind":"spar","team":team}),
            Some(AutoTarget::Tower(index)) => json!({"kind":"tower","index":index}),
            Some(AutoTarget::Crown) => json!({"kind":"crown","team":1-team}),
            Some(AutoTarget::Beacon(id)) => json!({"kind":"beacon","id":id}),
            Some(AutoTarget::Turret(id)) => json!({"kind":"turret","id":id}),
            None => Value::Null,
        };
        view["commanded_target"] = match self.players[observer].arena_target {
            Some(ArenaTarget::Champion { seat }) => json!({"kind":"champion","seat":seat}),
            Some(ArenaTarget::Minion { id }) => json!({"kind":"minion","id":id}),
            Some(ArenaTarget::Tower { index }) => json!({"kind":"tower","index":index}),
            Some(ArenaTarget::Crown) => json!({"kind":"crown"}),
            Some(ArenaTarget::Beacon { id }) => json!({"kind":"beacon","id":id}),
            Some(ArenaTarget::Turret { id }) => json!({"kind":"turret","id":id}),
            Some(ArenaTarget::Spar) => json!({"kind":"spar","team":team}),
            None => Value::Null,
        };
        view["order_seq"] = json!(self.players[observer].orders.seq);
        view["cast_seq"] = json!(self.players[observer].orders.cast_seq);
        view["order"] = self.order_view(observer);
        view["pings"] = self.pings_view(Some(team));
        let me = &self.players[observer];
        view["back_in_control"] = json!((me.back_until - self.time).max(0.0));
        view["speed"] = json!(me.speed());
        view["auto_ready_in"] = json!(if me.auto_windup > 0.0 { me.auto_windup } else { me.auto_cd }
            .max(me.effects.held()));
        view["auto_damage"] = json!(me.stats().attack + PET_LAST_HIT_BONUS);
        view["auto_range"] = json!(me.stats().range);
        view["beacon_charges"] = json!(me.beacon_charges);
        view["beacon_next"] = json!(0.0);
        view["pending_augment"] = self.pending_augment_view(observer);
        view["recap"] = if me.respawn > 0.0 { self.recap_view(observer) } else { Value::Null };
        Some(view)
    }
    /// The three sources that dealt the most damage to a champion in the
    /// ten seconds before it went down.
    pub(super) fn recap_view(&self, index: usize) -> Value {
        struct CastSplit { cast: u8, physical: f32, magic: f32, true_dmg: f32 }
        struct Source {
            origin: Origin,
            casts: Vec<u8>,
            breakdown: Vec<CastSplit>,
            physical: f32,
            magic: f32,
            true_dmg: f32,
        }
        let normalize = |origin: Origin| match origin {
            Origin::Tower(_) => Origin::Tower(0),
            other => other,
        };
        let recap = &self.players[index].recap;
        let mut sources: Vec<Source> = Vec::new();
        for record in recap {
            let origin = normalize(record.origin);
            let at = sources.iter().position(|source| source.origin == origin)
                .unwrap_or_else(|| {
                    sources.push(Source {
                        origin,
                        casts: Vec::new(),
                        breakdown: Vec::new(),
                        physical: 0.0,
                        magic: 0.0,
                        true_dmg: 0.0,
                    });
                    sources.len() - 1
                });
            let source = &mut sources[at];
            if !source.casts.contains(&record.cast) { source.casts.push(record.cast); }
            let split_at = source.breakdown.iter().position(|entry| entry.cast == record.cast)
                .unwrap_or_else(|| {
                    source.breakdown.push(CastSplit {
                        cast: record.cast,
                        physical: 0.0,
                        magic: 0.0,
                        true_dmg: 0.0,
                    });
                    source.breakdown.len() - 1
                });
            let split = &mut source.breakdown[split_at];
            match record.kind {
                DamageType::Physical => {
                    source.physical += record.amount;
                    split.physical += record.amount;
                }
                DamageType::Magic => {
                    source.magic += record.amount;
                    split.magic += record.amount;
                }
                DamageType::True => {
                    source.true_dmg += record.amount;
                    split.true_dmg += record.amount;
                }
            }
        }
        sources.sort_by(|a, b| (b.physical + b.magic + b.true_dmg)
            .total_cmp(&(a.physical + a.magic + a.true_dmg)));
        let physical = sources.iter().map(|source| source.physical).sum::<f32>();
        let magic = sources.iter().map(|source| source.magic).sum::<f32>();
        let true_dmg = sources.iter().map(|source| source.true_dmg).sum::<f32>();
        let total = physical + magic + true_dmg;
        let killing = recap.last().map(|record| (normalize(record.origin), record.cast));
        let killing_origin = killing.map(|(origin, _)| origin);
        let killing_cast = killing.map(|(_, cast)| cast);
        let duration = match (recap.first(), recap.last()) {
            (Some(first), Some(last)) => (last.at - first.at).clamp(0.1, RECAP_SECONDS),
            _ => RECAP_SECONDS,
        };
        let top = sources.iter().take(3).map(|source| {
            let (kind, seat, champ) = match source.origin {
                Origin::Champion(from) => ("champion", Some(self.players[from].seat),
                    Some(self.players[from].champ)),
                Origin::Tower(_) => ("tower", None, None),
                Origin::Pet => ("pets", None, None),
                Origin::Spar | Origin::Fountain | Origin::Creature => ("other", None, None),
            };
            let mut casts_out: Vec<(u8, f32, &'static str)> = source.breakdown.iter().map(|split| {
                let amount = split.physical + split.magic + split.true_dmg;
                let kind_str = if split.true_dmg >= split.physical
                    && split.true_dmg >= split.magic && split.true_dmg > 0.0 {
                    "true"
                } else if split.magic > split.physical {
                    "magic"
                } else {
                    "physical"
                };
                (split.cast, amount, kind_str)
            }).collect();
            casts_out.sort_by(|a, b| b.1.total_cmp(&a.1));
            let breakdown = casts_out.into_iter().map(|(cast, amount, kind_str)| json!({
                "cast": cast, "amount": amount, "kind": kind_str
            })).collect::<Vec<_>>();
            json!({
                "source": kind,
                "seat": seat,
                "champ": champ,
                "casts": source.casts,
                "amount": source.physical + source.magic + source.true_dmg,
                "physical": source.physical,
                "magic": source.magic,
                "true": source.true_dmg,
                "killer": killing_origin == Some(source.origin),
                "breakdown": breakdown,
            })
        }).collect::<Vec<_>>();
        let me = &self.players[index];
        // Healing counts against the victim when a healer stood on the
        // other side or an attacker drained.
        let healed = self.players.iter().any(|p| p.team != me.team
            && matches!(p.champ, 4 | 8 | GLIMMERBELL | BOREALIS | HONEYGRIT | CHINCHIME | AXLBLOOM))
            || sources.iter().any(|source| matches!(source.origin, Origin::Champion(from)
                if self.players[from].has_item(ItemEffect::Drain)));
        let ref_time = recap.last().map(|r| r.at)
            .or_else(|| me.cc_recap.last().map(|&(at, _)| at))
            .unwrap_or(self.time);
        let cc_raw: f32 = me.cc_recap.iter()
            .filter(|&&(at, _)| ref_time - at <= RECAP_SECONDS)
            .map(|&(_, secs)| secs)
            .sum();
        let cc_seconds = (f64::from(cc_raw) * 10.0).round() / 10.0;
        let advice = recap_advice_with_item(physical, magic, healed, &me.items);
        json!({
            "sources": top,
            "total": total,
            "physical": physical,
            "magic": magic,
            "true": true_dmg,
            "seconds": RECAP_SECONDS,
            "duration": duration,
            "killing_cast": killing_cast,
            "cc_seconds": cc_seconds,
            "advice": advice.map(|(_, text)| text),
            "advice_item": advice.map(|(item, _)| item),
        })
    }
    pub(super) fn events_for_seat(&self, seat: Option<u8>, events: &[Value]) -> Vec<Value> {
        if self.kind != 1 || self.time < DRAFT
            || seat.is_some_and(|s| self.players.iter().all(|p| p.seat != s))
        {
            return events.to_vec();
        }
        let team = self.players.iter().find(|player| Some(player.seat) == seat)
            .map(|player| player.team);
        events.iter().filter(|event| {
            if event["crownfall_side_bout"] == true {
                return seat.is_some_and(|seat| event["crownfall_side_seats"]
                    .as_array().is_some_and(|seats| seats.iter().any(|value|
                        value.as_u64() == Some(u64::from(seat)))));
            }
            if event["team_only"] == true {
                return team.is_some_and(|team| event["team"].as_u64() == Some(u64::from(team)));
            }
            if event["kind"] == "crownfall_portal_result" {
                return seat.is_some_and(|seat| event["seats"].as_array()
                    .is_some_and(|seats| seats.iter().any(|value|
                        value.as_u64() == Some(u64::from(seat)))));
            }
            // Tower positions and the central contest are public objectives.
            if matches!(event["kind"].as_str(), Some("crownfall_tower_down"
                | "crownfall_tower_plate" | "crownfall_rift_soon" | "crownfall_rift_open"
                | "crownfall_rift_result" | "crownfall_surge_over" | "crownfall_crown_fallen"
                | "crownfall_camp_up" | "crownfall_player_left" | "crownfall_player_back"
                | "crownfall_concede_vote"
                | "crownfall_ko_notice" | "crownfall_multikill" | "crownfall_streak"
                | "crownfall_shutdown" | "crownfall_party_trial_called"
                | "crownfall_weather" | "crownfall_rewind" | "crownfall_time_slow"
                | "crownfall_blackout")) {
                return true;
            }
            let champion = |key: &str| event[key].as_u64().and_then(|seat|
                self.players.iter().position(|player| u64::from(player.seat) == seat));
            let source = champion("seat");
            // Nothing done to a champion a team cannot see reaches that team.
            // Where a champion fell is judged by the spot alone.
            let struck_unseen = |team: u8| event["kind"] != "pet_arena_ko"
                && ["victim", "target_seat"].into_iter()
                .filter_map(champion)
                .any(|victim| self.players[victim].in_play() && self.hidden_from_team(team, victim));
            if match team {
                Some(team) => struck_unseen(team),
                None => (0..2).any(struck_unseen),
            } { return false; }
            // Where a champion out of a team's sight acts is judged as that
            // champion is: a spot in view does not show into a snow pile.
            let shown = |team: u8, x: f32, z: f32|
                if source.is_some_and(|source| self.hidden_from_team(team, source)) {
                    self.champion_spot_seen_by_team(team, x, z)
                } else { self.point_visible_to_team(team, x, z) };
            match (event["x"].as_f64(), event["z"].as_f64()) {
                (Some(x), Some(z)) => match team {
                    Some(team) => shown(team, x as f32, z as f32),
                    None => (0..2).all(|team| shown(team, x as f32, z as f32)),
                },
                _ => {
                    let Some(source) = source else { return true };
                    let source_team = self.players[source].team;
                    match team {
                        Some(team) if team == source_team => true,
                        Some(team) => self.players.iter().enumerate().any(|(observer, player)|
                            player.team == team && !self.hidden_from(observer, source)),
                        None => self.players.iter().enumerate().any(|(observer, player)|
                            player.team != source_team && !self.hidden_from(observer, source)),
                    }
                },
            }
        }).map(|event| {
            let mut visible = event.clone();
            if event["kind"] == "crownfall_tower_plate" {
                let attacker = event["team"].as_u64().map(|tower_team| 1 - tower_team as u8);
                if team != attacker {
                    visible["recipients"] = Value::Null;
                    visible["gold_each"] = Value::Null;
                }
            }
            visible
        }).collect()
    }
}
