//! Seats, conceding, the sparring bot and the portal duel of Party contests.
use super::*;

impl PetArena {
    pub(super) fn spend_bot_point(p: &mut Fighter) {
        let order = bot_skill_order(p.champ);
        while p.points > 0 {
            let slot = if can_rank_up(3, p.ranks[3], p.level) { Some(3) } else {
                order.iter().copied().find(|&slot| p.ranks[slot] == 0)
                    .or_else(|| order.iter().copied()
                        .find(|&slot| can_rank_up(slot, p.ranks[slot], p.level)))
            };
            let Some(slot) = slot else { break };
            p.ranks[slot] += 1;
            p.points -= 1;
        }
    }
    /// A Roamer is paid in full (scaled by minigame duration so longer games do
    /// not put roamers behind lane soak) and, when behind, brought up to its
    /// lanes and never past them; a lane seat that walked off its lane gets half.
    #[cfg(test)]
    pub(super) fn portal_xp_for(&self, index: usize, won: bool) -> u16 {
        self.portal_xp_for_duration(index, won, 0.0)
    }
    /// Portal duel XP including duration compensation for `elapsed` seconds
    /// spent in the minigame.
    pub(super) fn portal_xp_for_duration(&self, index: usize, won: bool, elapsed: f32) -> u16 {
        let base_flat = if won { PORTAL_XP.0 } else { PORTAL_XP.1 };
        let duration_xp = (elapsed.max(0.0) * PORTAL_XP_PER_SECOND).round() as u16;
        let base = base_flat.saturating_add(duration_xp);
        let roamer = &self.players[index];
        if roamer.position.is_some_and(|position| position != 3) { return base / 2; }
        let side = self.side_size();
        if self.players.len() < side * 2 || roamer.position != Some(3) { return base; }
        let mut lane_levels = self.players.iter()
            .filter(|p| p.team == roamer.team && p.position != Some(3))
            .map(|p| p.level).collect::<Vec<_>>();
        if lane_levels.len() != side - 1 { return base; }
        lane_levels.sort_unstable();
        let target = (i16::from(lane_levels[lane_levels.len() / 2]) - if won { 0 } else { 1 })
            .clamp(1, i16::from(MAX_LEVEL)) as u8;
        let needed = (roamer.level..target)
            .map(xp_to_next_level)
            .sum::<u16>().saturating_sub(roamer.xp);
        base.max(needed)
    }
    pub(super) fn portal_gold_for(&self, index: usize, won: bool) -> u16 {
        let base = if won { 45 } else { 10 };
        if self.players[index].position.is_some_and(|position| position != 3) { base / 2 }
            else { base }
    }
    /// A duel takes one champion from each team or does not start.
    pub(super) fn start_side_bout(&mut self, seats: [u8; 2], events: &mut Vec<Value>) {
        let key = portal_pick_fresh(self.seed, self.portal_started, &self.portal_played,
            self.portal_last_game, self.portal_games);
        let contestants = seats.iter().filter_map(|&seat| {
            let p = self.players.iter().find(|p| p.seat == seat)?;
            Some(Contestant {
                seat, is_bot: p.is_bot, skill: p.skill, team: p.team,
                ally: None, body_width: p.width, pet: p.pet,
            })
        }).collect::<Vec<_>>();
        if contestants.len() != 2 || contestants[0].team == contestants[1].team { return; }
        let Some(mut game) = crate::bout::create(key, &contestants, self.seed ^ self.turn) else { return };
        game.configure(&portal_options(key));
        self.portal_started += 1;
        self.portal_last_game = Some(key);
        if !self.portal_played.contains(&key) {
            self.portal_played.push(key);
        }
        for p in &mut self.players {
            if seats.contains(&p.seat) { p.busy = true; }
        }
        self.portal_queue = None;
        self.side_bout = Some(SideBout { key, practice: 0.0, contestants, intro: self.portal_intro, game, seats: seats.to_vec(),
            elapsed: 0.0, knocked_off: false, party_trial: None, results: None });
        let (name, rules) = portal_words(key);
        events.push(json!({"kind":"crownfall_portal_match","game":key,"name":name,"rules":rules,
            "intro":self.portal_intro,"seats":seats,"seconds":PORTAL_DUEL_CAP}));
    }
    /// Camp clears (Snowlings +1, Buff camps +2) and 1v1 Portal wins (+1) charge Rift Shards.
    /// Reaching `PARTY_TRIAL_SHARDS` (10) awakens the Rift (`RIFT_SHARD_WARN` = 15 s warning)
    /// and grants the activating team a small Activation Buff (`Rallied` +10% & `Haste` +10%
    /// for 20 s). Shards stay at 10/10 until the Rift is captured, then reset to `[0, 0]`.
    pub(super) fn award_party_shards(&mut self, team: u8, amount: u8, events: &mut Vec<Value>) {
        if self.kind != 1 || self.short || !self.party_contests || self.time < DRAFT
            || self.side_bout.is_some() || self.party_trial_call.is_some()
            || self.rift.open || self.crown_open(0) || self.crown_open(1) {
            return;
        }
        // While the Rift is already counting down its shard warning, hold shard buildup.
        if self.rift.opens_at <= self.time + RIFT_SHARD_WARN {
            return;
        }
        let slot = usize::from(team);
        let total = self.party_shards[slot].saturating_add(amount).min(PARTY_TRIAL_SHARDS);
        if total >= PARTY_TRIAL_SHARDS {
            self.party_shards[slot] = PARTY_TRIAL_SHARDS;
            self.rift.opens_at = self.time + RIFT_SHARD_WARN;
            self.rift.warned = true;
            for p in &mut self.players {
                if p.in_play() && p.team == team {
                    p.effects.apply(Effect::new(EffectKind::Rallied, None, TAG_MAP, 20.0, 0.10));
                    p.effects.apply(Effect::new(EffectKind::Haste, None, TAG_MAP, 20.0, 0.10));
                }
            }
            events.push(json!({
                "kind": "crownfall_rift_soon",
                "seconds": RIFT_SHARD_WARN,
                "first": self.rift.records.is_empty(),
                "activated_by": team,
            }));
            events.push(json!({
                "kind": "crownfall_party_shard",
                "team": team,
                "shards": PARTY_TRIAL_SHARDS,
                "needed": PARTY_TRIAL_SHARDS,
                "ready": true,
                "triggered": true,
            }));
        } else if total > self.party_shards[slot] {
            self.party_shards[slot] = total;
            events.push(json!({
                "kind": "crownfall_party_shard",
                "team": team,
                "shards": total,
                "needed": PARTY_TRIAL_SHARDS,
                "ready": false,
                "triggered": false,
            }));
        }
    }
    pub(super) fn can_ring_party_trial(&self, _index: usize) -> bool {
        false
    }
    /// Schedule a whole-lobby Party Trial `PARTY_TRIAL_WARN` (10 s) after a team captures the Rift
    /// so minigames feel like a natural climactic payoff to the Rift fight instead of interrupting lane play.
    /// Returns `true` when a Party Trial was scheduled (in which case the Rift buff is held until after it).
    pub(super) fn schedule_party_trial_after_rift(&mut self, team: u8, events: &mut Vec<Value>) -> bool {
        if self.kind != 1 || self.short || !self.party_contests || self.time < DRAFT
            || self.party_trial_call.is_some() || self.side_bout.is_some()
            || self.crown_open(0) || self.crown_open(1) {
            return false;
        }
        let caller = self.players.iter()
            .find(|p| p.team == team && p.selected && p.position == Some(3))
            .or_else(|| self.players.iter().find(|p| p.team == team && p.selected))
            .map_or(0, |p| p.seat);
        self.party_shards = [0, 0];
        self.portal_queue = None;
        let key = portal_pick_fresh(self.seed, self.portal_started, &self.portal_played,
            self.portal_last_game, self.portal_games);
        self.party_trial_call = Some(PartyTrialCall {
            team,
            caller,
            key,
            remaining: PARTY_TRIAL_WARN,
        });
        let (name, rules) = portal_words(key);
        events.push(json!({
            "kind": "crownfall_party_trial_called",
            "team": team,
            "seat": caller,
            "game": key,
            "name": name,
            "rules": rules,
            "seconds": PARTY_TRIAL_WARN,
        }));
        true
    }
    pub(super) fn start_party_trial(&mut self, call: PartyTrialCall, events: &mut Vec<Value>) {
        let seats: Vec<u8> = self.players.iter().filter(|p| p.selected).map(|p| p.seat).collect();
        let contestants = seats.iter().filter_map(|&seat| {
            let p = self.players.iter().find(|p| p.seat == seat)?;
            Some(Contestant {
                seat, is_bot: p.is_bot, skill: p.skill, team: p.team,
                ally: None, body_width: p.width, pet: p.pet,
            })
        }).collect::<Vec<_>>();
        if contestants.len() < 2
            || !contestants.iter().any(|c| c.team == 0)
            || !contestants.iter().any(|c| c.team == 1) {
            self.release_pending_rift_surge();
            return;
        }
        let Some(mut game) = crate::bout::create(call.key, &contestants, self.seed ^ self.turn) else {
            self.release_pending_rift_surge();
            return;
        };
        game.configure(&party_trial_options(call.key));
        self.portal_started += 1;
        self.portal_last_game = Some(call.key);
        if !self.portal_played.contains(&call.key) {
            self.portal_played.push(call.key);
        }
        for p in &mut self.players {
            if seats.contains(&p.seat) { p.busy = true; }
        }
        self.portal_queue = None;
        let has_human = contestants.iter().any(|c| !c.is_bot);
        let practice = if has_human && self.portal_intro > 0.0 { PARTY_TRIAL_PRACTICE } else { 0.0 };
        self.side_bout = Some(SideBout {
            key: call.key,
            practice,
            contestants,
            intro: self.portal_intro,
            game,
            seats: seats.clone(),
            elapsed: 0.0,
            knocked_off: false,
            party_trial: Some((call.team, call.caller)),
            results: None,
        });
        let (name, rules) = portal_words(call.key);
        events.push(json!({
            "kind": "crownfall_portal_match",
            "party_trial": true,
            "caller_team": call.team,
            "caller": call.caller,
            "game": call.key,
            "name": name,
            "rules": rules,
            "intro": self.portal_intro,
            "seats": seats,
            "seconds": PARTY_TRIAL_CAP,
        }));
    }
    /// At the cap the ball nearer the middle of the platform wins; a ball
    /// already falling has lost, and two as near as each other draw.
    fn side_bout_at_the_cap(side: &SideBout) -> Vec<u8> {
        if side.key != "bumper" { return Vec::new(); }
        let view = side.game.snapshot();
        let mut reach = side.seats.iter().map(|&seat| {
            let ball = view["balls"].as_array().and_then(|balls| balls.iter()
                .find(|ball| ball["seat"].as_u64() == Some(u64::from(seat))
                    && ball["state"] == "rolling"));
            (seat, ball.map_or(f32::MAX, |ball| (ball["x"].as_f64().unwrap_or(0.0) as f32)
                .hypot(ball["z"].as_f64().unwrap_or(0.0) as f32)))
        }).collect::<Vec<_>>();
        reach.sort_by(|a, b| a.1.total_cmp(&b.1));
        if reach.len() == 2 && (reach[1].1 - reach[0].1).abs() < 0.05 { return Vec::new(); }
        reach.first().map(|(seat, _)| vec![*seat]).unwrap_or_default()
    }

    fn party_trial_groups(side: &SideBout) -> Vec<Vec<u8>> {
        if side.key != "bumper" {
            return vec![side.seats.clone()];
        }
        let view = side.game.snapshot();
        let mut rolling = Vec::new();
        let mut fallen = Vec::new();
        for &seat in &side.seats {
            let ball = view["balls"].as_array().and_then(|balls| balls.iter()
                .find(|ball| ball["seat"].as_u64() == Some(u64::from(seat))
                    && ball["state"] == "rolling"));
            if let Some(ball) = ball {
                let dist = (ball["x"].as_f64().unwrap_or(0.0) as f32)
                    .hypot(ball["z"].as_f64().unwrap_or(0.0) as f32);
                rolling.push((seat, dist));
            } else {
                fallen.push(seat);
            }
        }
        rolling.sort_by(|a, b| a.1.total_cmp(&b.1));
        let mut groups: Vec<Vec<u8>> = rolling.into_iter().map(|(seat, _)| vec![seat]).collect();
        if !fallen.is_empty() { groups.push(fallen); }
        groups
    }
    fn finish_party_trial(
        &mut self,
        mut side: SideBout,
        caller_team: u8,
        caller_seat: u8,
        groups: Vec<Vec<u8>>,
        capped: bool,
        events: &mut Vec<Value>,
    ) {
        let n = side.seats.len() as u32;
        let mut team_scores = [0u32; 2];
        let mut rank = 0u32;
        for group in &groups {
            let pts = n.saturating_sub(rank);
            for &seat in group {
                if let Some(team) = self.players.iter().find(|p| p.seat == seat).map(|p| p.team) {
                    team_scores[usize::from(team)] += pts;
                }
            }
            rank += group.len() as u32;
        }
        // If the bout itself tracks direct team scores (e.g. sports), prefer those for display!
        let snap = side.game.snapshot();
        let display_scores = snap["scores"].as_array().filter(|s| s.len() == 2).map(|s| [
            s[0].as_u64().unwrap_or(0) as u32,
            s[1].as_u64().unwrap_or(0) as u32,
        ]).unwrap_or(team_scores);
        let winning_team = if team_scores[0] > team_scores[1] {
            Some(0)
        } else if team_scores[1] > team_scores[0] {
            Some(1)
        } else if let Some(first) = groups.first().filter(|g| !g.is_empty()) {
            let mut first_teams = first.iter()
                .filter_map(|&s| self.players.iter().find(|p| p.seat == s).map(|p| p.team));
            let t0 = first_teams.next();
            if t0.is_some() && first_teams.all(|t| Some(t) == t0) { t0 } else { None }
        } else {
            None
        };
        let winners: Vec<u8> = winning_team.map_or_else(Vec::new, |wt| {
            side.seats.iter().copied()
                .filter(|&seat| self.players.iter().any(|p| p.seat == seat && p.team == wt))
                .collect()
        });
        // Start any Rift Surge that was held while the Party Trial ran.
        self.release_pending_rift_surge();
        if let Some(wt) = winning_team {
            let slot = usize::from(wt);
            self.rift.surge[slot] = self.rift.surge[slot].max(PARTY_TRIAL_BARON_SECONDS);
            self.set_surge(wt, true);
        }
        let mut portal_rewards = Vec::new();
        for &seat in &side.seats {
            let Some(index) = self.players.iter().position(|p| p.seat == seat) else { continue };
            if self.players[index].respawn <= 0.0 {
                self.players[index].effects.apply(Effect::timed(EffectKind::Untouchable,
                    SIDE_RETURN_GRACE));
                events.push(json!({"kind":"crownfall_side_return","seat":seat,
                    "seconds":SIDE_RETURN_GRACE}));
            }
            let team = self.players[index].team;
            let (xp, mut gold) = match winning_team {
                Some(wt) if team == wt => {
                    if self.players[index].respawn <= 0.0 {
                        self.players[index].effects.apply(Effect::new(
                            EffectKind::Rallied, None, TAG_PASSIVE, PARTY_TRIAL_BARON_SECONDS, 0.20));
                        self.players[index].effects.apply(Effect::new(
                            EffectKind::Haste, None, TAG_PASSIVE, PARTY_TRIAL_BARON_SECONDS, PARTY_TRIAL_HASTE));
                        self.players[index].effects.apply(Effect::new(
                            EffectKind::Fortify, None, TAG_PASSIVE, PARTY_TRIAL_BARON_SECONDS, 18.0));
                    }
                    (PARTY_TRIAL_WIN_XP, PARTY_TRIAL_WIN_GOLD)
                }
                Some(_) => (PARTY_TRIAL_LOSE_XP, PARTY_TRIAL_LOSE_GOLD),
                None => (PARTY_TRIAL_DRAW_XP, PARTY_TRIAL_DRAW_GOLD),
            };
            if seat == caller_seat && winning_team == Some(caller_team) {
                gold += PARTY_TRIAL_CALLER_BONUS_GOLD;
            }
            let awarded_xp = self.gain_xp(index, xp, events);
            if gold > 0 { self.players[index].earn(gold); }
            portal_rewards.push(json!({"seat":seat,"xp":awarded_xp,"gold":gold}));
        }
        self.party_trial_cd = PARTY_TRIAL_COOLDOWN;
        self.portal_cd = self.portal_cd.max(60.0);
        // Hold the resume countdown INSIDE the minigame so players see results there
        // and resume INSTANTLY the moment Snowdrift comes back on screen!
        self.trial_resume = None;
        for p in &mut self.players {
            p.orders.clear();
        }
        let result_summary = json!({
            "winning_team": winning_team,
            "team_scores": display_scores,
            "rewards": portal_rewards,
            "baron_seconds": if winning_team.is_some() { PARTY_TRIAL_BARON_SECONDS } else { 0.0 },
        });
        events.push(json!({
            "kind": "crownfall_portal_result",
            "party_trial": true,
            "caller_team": caller_team,
            "caller": caller_seat,
            "team_scores": team_scores,
            "display_scores": display_scores,
            "winning_team": winning_team,
            "winners": winners,
            "seats": side.seats,
            "rewards": portal_rewards,
            "capped": capped,
            "knocked_off": side.knocked_off,
            "cooldown": PARTY_TRIAL_COOLDOWN,
            "baron_seconds": if winning_team.is_some() { PARTY_TRIAL_BARON_SECONDS } else { 0.0 },
            "resume_seconds": PARTY_TRIAL_RESUME,
        }));
        side.results = Some(SideBoutResults {
            remaining: PARTY_TRIAL_RESUME,
            summary: result_summary,
        });
        self.side_bout = Some(side);
    }

    pub(super) fn tick_side_bout(&mut self, inputs: &[(u8, Input)], dt: f32, events: &mut Vec<Value>) {
        let Some(side) = self.side_bout.as_mut() else { return };
        // Phase 3: Results screen & countdown INSIDE the minigame -> instant Snowdrift resume!
        if let Some(res) = side.results.as_mut() {
            res.remaining = (res.remaining - dt).max(0.0);
            if res.remaining <= 0.0 {
                self.side_bout = None;
                self.trial_resume = None;
                for p in &mut self.players {
                    p.busy = false;
                    p.orders.clear();
                }
                events.push(json!({"kind": "crownfall_trial_resumed"}));
            }
            return;
        }
        // Phase 1: Interactive warm-up practice before the 3..2..1 intro!
        if side.practice > 0.0 {
            let mut bout_inputs = Vec::with_capacity(side.seats.len());
            for &seat in &side.seats {
                let input = if self.players.iter().any(|p| p.seat == seat && p.is_bot) {
                    side.game.bot_input(seat, dt)
                } else {
                    inputs.iter().find(|(s, _)| *s == seat).map(|(_, input)| *input).unwrap_or_default()
                };
                bout_inputs.push((seat, input));
            }
            let mut practice_events = Vec::new();
            side.game.step(&bout_inputs, dt, &mut practice_events);
            side.practice = (side.practice - dt).max(0.0);
            if side.practice <= 0.0 {
                // Reset the minigame cleanly so the scored match starts fresh at 0-0!
                let key = side.key;
                let contestants = side.contestants.clone();
                let seed = self.seed ^ self.turn ^ 0x51A7;
                if let Some(mut fresh) = crate::bout::create(key, &contestants, seed) {
                    fresh.configure(&party_trial_options(key));
                    side.game = fresh;
                }
                side.elapsed = 0.0;
                side.knocked_off = false;
            }
            return;
        }
        if side.intro > 0.0 {
            side.intro = (side.intro - dt).max(0.0);
            return;
        }
        let mut bout_inputs = Vec::with_capacity(side.seats.len());
        for &seat in &side.seats {
            let input = if self.players.iter().any(|p| p.seat == seat && p.is_bot) {
                side.game.bot_input(seat, dt)
            } else {
                inputs.iter().find(|(s, _)| *s == seat).map(|(_, input)| *input).unwrap_or_default()
            };
            bout_inputs.push((seat, input));
        }
        let first_side_event = events.len();
        side.game.step(&bout_inputs, dt, events);
        side.elapsed += dt;
        for event in &mut events[first_side_event..] {
            if event["kind"] == "fall" && event["bumped"] == true { side.knocked_off = true; }
            event["crownfall_side_bout"] = json!(true);
            event["crownfall_side_seats"] = json!(side.seats);
        }
        let cap = if side.party_trial.is_some() { PARTY_TRIAL_CAP } else { PORTAL_DUEL_CAP };
        let capped = side.elapsed >= cap;
        if let Some((caller_team, caller_seat)) = side.party_trial {
            let placements = side.game.placements();
            if placements.is_none() && !capped { return; }
            let groups = placements.unwrap_or_else(|| Self::party_trial_groups(side));
            let side = self.side_bout.take().unwrap();
            self.finish_party_trial(side, caller_team, caller_seat, groups, capped, events);
            return;
        }
        let first = side.game.placements().map(|placements|
            placements.into_iter().next().unwrap_or_default());
        let winners = match first {
            Some(first) if first.len() == 1 => first,
            // Two who fall together share first place in the bout: a draw here.
            Some(_) if !capped => Vec::new(),
            None if !capped => return,
            _ => Self::side_bout_at_the_cap(side),
        };
        let side = self.side_bout.take().unwrap();
        let mut portal_rewards = Vec::new();
        for &seat in &side.seats {
            let Some(index) = self.players.iter().position(|p| p.seat == seat) else { continue };
            self.players[index].busy = false;
            self.players[index].effects.apply(Effect::timed(EffectKind::Untouchable,
                SIDE_RETURN_GRACE));
            events.push(json!({"kind":"crownfall_side_return","seat":seat,
                "seconds":SIDE_RETURN_GRACE}));
            let won = winners.contains(&seat);
            let xp = self.portal_xp_for_duration(index, won, side.elapsed);
            let awarded_xp = self.xp_award_for(index, xp);
            let gold = self.portal_gold_for(index, won);
            self.gain_xp(index, xp, events);
            self.players[index].earn(gold);
            portal_rewards.push(json!({"seat":seat,"xp":awarded_xp,"gold":gold}));
        }
        self.portal_cd = PORTAL_COOLDOWN;
        self.portal_duels.push(PortalDuel { at: self.time - DRAFT, seconds: side.elapsed,
            seats: [side.seats[0], side.seats[1]], winner: winners.first().copied(),
            knocked_off: side.knocked_off });
        if winners.len() == 1 {
            let winner_seat = winners[0];
            if let Some(winner_team) = self.players.iter().find(|p| p.seat == winner_seat).map(|p| p.team) {
                let slot = usize::from(winner_team);
                self.portal_boons[slot] = self.portal_boons[slot].saturating_add(1).min(PORTAL_BOON_MAX);
                let boons = self.portal_boons[slot];
                for p in self.players.iter_mut().filter(|p| p.team == winner_team) {
                    p.portal_boons = boons;
                }
                self.award_party_shards(winner_team, 1, events);
            }
        }
        // Spawn any waiting neutral camps immediately after a 1v1 duel so
        // roamers always return to live camps (including early opening duels).
        self.spawn_pending_camps(events);
        events.push(json!({"kind":"crownfall_portal_result","winners":winners,
            "seats":side.seats,"rewards":portal_rewards,"capped":capped,
            "knocked_off":side.knocked_off,
            "cooldown":PORTAL_COOLDOWN,
            "portal_boons":self.portal_boons}));
    }

    /// Draft only: a person trades places with the bot holding `target`
    /// (team * side_size + slot), on either side.
    pub(super) fn take_seat(&mut self, seat: u8, target: usize, events: &mut Vec<Value>) {
        let side = self.side_size();
        let (team, slot) = ((target / side) as u8, target % side);
        if !self.seat_move_allowed(seat, team, events) { return; }
        let Some(mover) = self.players.iter().position(|p| p.seat == seat && !p.is_bot) else { return };
        let Some(bot) = self.players.iter().position(|p| p.is_bot && p.team == team && p.slot == slot) else { return };
        let from = (self.players[mover].team, self.players[mover].slot, self.players[mover].position);
        let to = (self.players[bot].team, self.players[bot].slot, self.players[bot].position);
        let seed = self.seed;
        let short = self.short;
        let count = self.players.len();
        // A confirmed champion comes along unless the new team has it.
        let champion = self.players[mover].champ;
        let kept = self.players[mover].selected && !self.players.iter().enumerate()
            .any(|(other, mate)| other != mover && mate.team == team && !mate.is_bot
                && mate.selected && mate.champ == champion);
        let layout = self.layout();
        {
            let p = &mut self.players[mover];
            (p.team, p.slot, p.position) = to;
            p.selected = kept;
            p.hp = p.stats().health;
            let (x, z) = layout.draft_spawn(p.team, p.slot);
            p.runner = Runner::at(x, z).with_width(p.width);
        }
        {
            let p = &mut self.players[bot];
            (p.team, p.slot, p.position) = from;
            let champ = p.position.map_or_else(|| bot_champion(p.slot, seed.wrapping_add(u64::from(p.team) * u64::from(short))),
                |pos| bot_champion_for_team_position(pos, seed, p.team));
            Self::set_champion(p, champ);
            p.hp = p.stats().health;
            let (x, z) = layout.draft_bot_spawn(bot, count, p.team, 1, p.role, seed);
            p.runner = Runner::at(x, z).with_width(p.width);
        }
        events.push(json!({"kind":"crownfall_seat_taken","seat":seat,"team":team,"slot":slot}));
    }
    fn on_own_pad(&self, seat: u8, reach: f32) -> bool {
        let portals = self.layout().portals;
        self.players.iter().any(|p| p.seat == seat && p.selected && p.respawn <= 0.0 && !p.busy
            && (p.runner.x - portals[p.team as usize].0)
                .hypot(p.runner.z - portals[p.team as usize].1) < reach)
    }
    pub(super) fn side_events(&mut self, inputs: &[(u8, Input)], dt: f32, events: &mut Vec<Value>) {
        if self.kind != 1 || self.time < DRAFT || self.short || !self.party_contests { return; }
        self.portal_cd = (self.portal_cd - dt).max(0.0);
        if self.side_bout.is_none() && self.party_trial_call.is_none() {
            self.party_trial_cd = (self.party_trial_cd - dt).max(0.0);
        }
        self.tick_side_bout(inputs, dt, events);
        if self.side_bout.is_some() { return; }
        if let Some(call) = self.party_trial_call.as_mut() {
            call.remaining -= dt;
            if call.remaining <= 0.0 {
                let call = self.party_trial_call.take().unwrap();
                self.start_party_trial(call, events);
            }
            return;
        }
        let asking = inputs.iter().map(|(seat, _)| *seat)
            .chain(self.players.iter().map(|p| p.seat)
                .filter(|seat| !inputs.iter().any(|(other, _)| other == seat)))
            .filter(|&seat| self.interacting(seat, inputs))
            .collect::<Vec<_>>();
        for &seat in &asking {
            if !self.on_own_pad(seat, 2.8) { continue; }
            let Some(index) = self.players.iter().position(|p| p.seat == seat) else { continue };
            if !self.can_ring_party_trial(index) { continue; }
            let team = self.players[index].team;
            self.party_shards[usize::from(team)] = 0;
            self.portal_queue = None;
            let key = portal_pick_fresh(self.seed, self.portal_started, &self.portal_played,
                self.portal_last_game, self.portal_games);
            self.party_trial_call = Some(PartyTrialCall {
                team,
                caller: seat,
                key,
                remaining: PARTY_TRIAL_WARN,
            });
            let (name, rules) = portal_words(key);
            events.push(json!({
                "kind": "crownfall_party_trial_called",
                "team": team,
                "seat": seat,
                "game": key,
                "name": name,
                "rules": rules,
                "seconds": PARTY_TRIAL_WARN,
            }));
            return;
        }
        if self.portal_cd > 0.0 { return; }
        if let Some(queue) = self.portal_queue.as_mut() {
            queue.remaining -= dt;
            let (seat, over) = (queue.seat, queue.remaining <= 0.0);
            if over || !self.on_own_pad(seat, 3.6) {
                self.portal_queue = None;
                self.portal_cd = PORTAL_LAPSE_COOLDOWN;
                self.portal_lapses += 1;
                if let Some(team) = self.players.iter().find(|p| p.seat == seat).map(|p| p.team) {
                    self.portal_lapsed[team as usize] = Some(self.time);
                }
                events.push(json!({"kind":"crownfall_portal_lapsed","seat":seat,
                    "cooldown":PORTAL_LAPSE_COOLDOWN}));
                return;
            }
        }
        for seat in asking {
            if !self.on_own_pad(seat, 2.8) { continue; }
            let Some(team) = self.players.iter().find(|p| p.seat == seat).map(|p| p.team) else { continue };
            if let Some(queue) = &self.portal_queue {
                let first = self.players.iter().find(|p| p.seat == queue.seat);
                if first.is_some_and(|first| first.team != team) {
                    self.start_side_bout([queue.seat, seat], events);
                    return;
                }
            } else {
                self.portal_queue = Some(PortalQueue { seat, remaining: PORTAL_WAIT });
                events.push(json!({"kind":"crownfall_portal_queued","seat":seat,"seconds":PORTAL_WAIT}));
                return;
            }
        }
    }

    /// The sparring bot can be stunned too, so stuns can be tried in the draft.
    pub(super) fn stun_spar(&mut self, owner: usize, hold: f32, events: &mut Vec<Value>) {
        if hold <= 0.0 { return; }
        let team = self.players[owner].team as usize;
        let bot = &mut self.spar[team];
        bot.stun = bot.stun.max(hold);
        events.push(json!({"kind":"crownfall_stun","seat":self.players[owner].seat,
            "spar":team,"seconds":hold,"x":bot.x,"z":bot.z}));
    }
    /// Displaces the team's sparring bot in the draft so knockbacks and pulls can be tested.
    pub(super) fn knock_spar(&mut self, owner: usize, vx: f32, vz: f32, seconds: f32) {
        if seconds <= 0.0 { return; }
        let team = self.players[owner].team as usize;
        let bot = &mut self.spar[team];
        bot.knock_vx = vx;
        bot.knock_vz = vz;
        bot.knock_left = seconds.max(0.01);
    }
    pub(super) fn burn_spar(&mut self, owner: usize, seconds: f32) {
        if seconds <= 0.0 { return; }
        let team = self.players[owner].team as usize;
        let bot = &mut self.spar[team];
        bot.burn = bot.burn.max(seconds);
    }
    pub(super) fn kindle_spar(&mut self, owner: usize, seconds: f32) {
        if seconds <= 0.0 { return; }
        let team = self.players[owner].team as usize;
        let bot = &mut self.spar[team];
        bot.kindling = bot.kindling.max(seconds);
    }
    pub(super) fn root_spar(&mut self, owner: usize, hold: f32) {
        if hold <= 0.0 { return; }
        let team = self.players[owner].team as usize;
        let bot = &mut self.spar[team];
        bot.root = bot.root.max(hold);
    }
    pub(super) fn silence_spar(&mut self, owner: usize, hold: f32) {
        if hold <= 0.0 { return; }
        let team = self.players[owner].team as usize;
        let bot = &mut self.spar[team];
        bot.silence = bot.silence.max(hold);
    }
    pub(super) fn spar_in_cone(&self, index: usize, range: f32, yaw: f32, cone: f32) -> bool {
        if self.kind != 1 || self.time >= DRAFT {
            return false;
        }
        let p = &self.players[index];
        let bot = &self.spar[p.team as usize];
        let (dx, dz) = (bot.x - p.runner.x, bot.z - p.runner.z);
        let distance = dx.hypot(dz);
        let (ax, az) = direction(yaw);
        distance <= range && (dx * ax + dz * az) / distance.max(0.01) >= cone
    }
    pub(super) fn blunt_spar(&mut self, owner: usize, seconds: f32) {
        if seconds <= 0.0 { return; }
        let team = self.players[owner].team as usize;
        let bot = &mut self.spar[team];
        bot.blunted = bot.blunted.max(seconds);
    }
    pub(super) fn slow_spar(&mut self, owner: usize, seconds: f32) {
        if seconds <= 0.0 { return; }
        let team = self.players[owner].team as usize;
        let bot = &mut self.spar[team];
        bot.slow = bot.slow.max(seconds);
    }
    pub(super) fn taunt_spar(&mut self, owner: usize, seconds: f32) {
        if seconds <= 0.0 { return; }
        let team = self.players[owner].team as usize;
        let bot = &mut self.spar[team];
        bot.taunt = bot.taunt.max(seconds);
        bot.taunter = Some(owner);
    }
    /// True when the seat is alive and active, including unlocked draft practice.
    pub(super) fn active_in_arena(&self, index: usize) -> bool {
        let p = &self.players[index];
        (p.selected || self.time < DRAFT) && p.respawn <= 0.0 && !p.busy
    }
    /// Applies any ability crowd control (Stun, Root, Silence, Slow, Knock) to the draft sparring bot.
    pub(super) fn apply_control_spar(
        &mut self,
        owner: usize,
        control: Option<Control>,
        origin: (f32, f32),
        events: &mut Vec<Value>,
    ) {
        if self.kind != 1 || self.time >= DRAFT { return; }
        let Some(ctrl) = control else { return };
        match ctrl.kind {
            EffectKind::Stun => self.stun_spar(owner, ctrl.seconds, events),
            EffectKind::Taunt => self.taunt_spar(owner, ctrl.seconds),
            EffectKind::Root => self.root_spar(owner, ctrl.seconds),
            EffectKind::Silence => self.silence_spar(owner, ctrl.seconds),
            EffectKind::Slow => self.slow_spar(owner, ctrl.seconds),
            EffectKind::Knock => {
                let secs = ctrl.seconds.max(0.15);
                if ctrl.strength <= 0.01 {
                    // Pure vertical knock-up (e.g. Snapjaws R Sonic Uppercut): lift/stun in place, zero forward shove!
                    let team = self.players[owner].team as usize;
                    self.knock_spar(owner, 0.0, 0.0, secs);
                    self.spar[team].fling_arc = true;
                    self.stun_spar(owner, secs, events);
                    return;
                }
                let team = self.players[owner].team as usize;
                let (bx, bz) = (self.spar[team].x, self.spar[team].z);
                let (ox, oz) = (bx - origin.0, bz - origin.1);
                let gap = ox.hypot(oz);
                let (ux, uz) = if gap > 0.01 { (ox / gap, oz / gap) } else {
                    direction(self.players[owner].facing)
                };
                let speed = ctrl.strength.max(1.0) / secs;
                self.knock_spar(owner, ux * speed, uz * speed, secs);
            }
            _ => {}
        }
    }
    pub(super) fn quill_spar(&mut self, owner: usize, add: u8) {
        if self.kind != 1 || self.time >= DRAFT || add == 0 { return; }
        let team = self.players[owner].team as usize;
        let bot = &mut self.spar[team];
        bot.quills = bot.quills.saturating_add(add).min(QUILL_MAX);
        bot.quills_left = QUILL_SECONDS;
    }
    /// Damages the draft sparring bot if it lies along the dash path `(from -> landing)`
    /// within `half_width`, or within `blast` of `landing`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn damage_spar_segment(
        &mut self,
        index: usize,
        from: (f32, f32),
        landing: (f32, f32),
        half_width: f32,
        blast: f32,
        amount: f32,
        hold: f32,
        events: &mut Vec<Value>,
    ) -> bool {
        if self.kind != 1 || self.time >= DRAFT {
            return false;
        }
        let team = self.players[index].team as usize;
        let bot = &self.spar[team];
        let pos = (bot.x, bot.z);
        let hit = gap_to_segment(from, landing, pos) < half_width
            || (blast > 0.0 && (pos.0 - landing.0).hypot(pos.1 - landing.1) < blast);
        if !hit {
            return false;
        }
        self.damage_spar_bot(team, amount);
        self.stun_spar(index, hold, events);
        true
    }
    pub(super) fn damage_spar(
        &mut self,
        index: usize,
        amount: f32,
        hold: f32,
        range: f32,
        yaw: f32,
        cone: f32,
        events: &mut Vec<Value>,
    ) {
        if self.kind != 1 || self.time >= DRAFT {
            return;
        }
        let p = &self.players[index];
        let bot = &mut self.spar[p.team as usize];
        let (dx, dz) = (bot.x - p.runner.x, bot.z - p.runner.z);
        let distance = dx.hypot(dz);
        let (ax, az) = direction(yaw);
        if distance > range || (dx * ax + dz * az) / distance.max(0.01) < cone {
            return;
        }
        let team = p.team as usize;
        self.damage_spar_bot(team, amount);
        self.stun_spar(index, hold, events);
    }
    pub(super) fn step_spar(&mut self, dt: f32, inputs: &[(u8, Input)], events: &mut Vec<Value>) {
        if self.kind != 1 || self.time >= DRAFT {
            return;
        }
        let layout = self.layout();
        for team in 0..2 {
            let held_by_kit = self.players.iter().any(|p| {
                p.kit.drag_spar.is_some_and(|(t, _)| t == team)
                    || p.kit.swallow_spar.is_some_and(|(t, _, _)| t == team)
            }) || self.zones.iter().any(|z| {
                z.kind == ZoneKind::ArcStorm
                    && z.landed
                    && self.players[z.owner].team == team as u8
                    && (self.spar[team].x - z.x).hypot(self.spar[team].z - z.z) <= z.radius + 0.5
            });
            let time_scale = self.enemy_time_scale(1 - team as u8);
            let bot = &mut self.spar[team];
            bot.burn = (bot.burn - dt).max(0.0);
            bot.kindling = (bot.kindling - dt).max(0.0);
            bot.root = (bot.root - dt).max(0.0);
            bot.silence = (bot.silence - dt).max(0.0);
            bot.blunted = (bot.blunted - dt).max(0.0);
            bot.slow = (bot.slow - dt).max(0.0);
            bot.taunt = (bot.taunt - dt).max(0.0);
            if bot.taunt <= 0.0 {
                bot.taunter = None;
            }
            bot.puppet = (bot.puppet - dt).max(0.0);
            if bot.puppet <= 0.0 {
                bot.puppet_caster = None;
            }
            bot.thorn = (bot.thorn - dt).max(0.0);
            bot.rune_mark = (bot.rune_mark - dt).max(0.0);
            bot.quills_left = (bot.quills_left - dt).max(0.0);
            if bot.quills_left <= 0.0 { bot.quills = 0; }
            if bot.mortal_vial_left > 0.0 {
                bot.mortal_vial_left -= dt;
                if bot.mortal_vial_left <= 0.0 {
                    let stored = bot.mortal_vial_stored;
                    let share = bot.mortal_vial_share;
                    bot.mortal_vial_left = 0.0;
                    bot.mortal_vial_stored = 0.0;
                    bot.mortal_vial_share = 0.0;
                    let pop_dmg = stored * share;
                    if pop_dmg > 0.5 {
                        let (bx, bz) = (bot.x, bot.z);
                        bot.hit_dmg += pop_dmg;
                        bot.hp -= pop_dmg.min(bot.hp);
                        if bot.hp <= 0.0 { bot.hp = SPAR_HP; }
                        events.push(json!({"kind":"crownfall_vial_pop","spar":team,
                            "x":bx,"z":bz,"damage":pop_dmg}));
                    }
                }
            }
            if bot.hit_dmg >= 0.5 {
                let dmg = bot.hit_dmg;
                bot.hit_dmg = 0.0;
                events.push(json!({"kind":"pet_arena_spar_hit","spar":team,
                    "x":bot.x,"z":bot.z,"hp":bot.hp,"damage":dmg}));
            }
            if held_by_kit {
                continue;
            }
            if bot.knock_left > 0.0 {
                let move_dt = dt.min(bot.knock_left);
                let (nx, nz) = layout.clamp_bounds((
                    bot.x + bot.knock_vx * move_dt,
                    bot.z + bot.knock_vz * move_dt,
                ));
                let hit_wall = self.walls.iter().any(|w| w.team == team as u8 && w.left > 0.0
                    && gap_to_segment((w.x0, w.z0), (w.x1, w.z1), (nx, nz)) < w.half_thick + 0.45);
                if hit_wall {
                    bot.knock_left = 0.0;
                    bot.fling_arc = false;
                    bot.knock_vx = 0.0;
                    bot.knock_vz = 0.0;
                    let crag = self.players.iter().enumerate()
                        .find(|(_, p)| p.team == team as u8 && p.champ == CRAGBEAVER)
                        .map(|(i, p)| (i, p.seat, p.level, bot.x, bot.z));
                    if let Some((caster_idx, seat, level, bx, bz)) = crag {
                        let bonus = 40.0 + 8.0 * f32::from(level);
                        self.damage_spar_bot(team, bonus);
                        self.stun_spar(caster_idx, WALL_SLAM_STUN, events);
                        events.push(json!({"kind":"pet_arena_blast","seat":seat,
                            "champ":CRAGBEAVER,"slot":2,"zone":"wall_slam",
                            "x":bx,"z":bz,"radius":2.0}));
                    }
                    continue;
                }
                bot.x = nx;
                bot.z = nz;
                bot.knock_left = (bot.knock_left - dt).max(0.0);
                if bot.knock_left <= 0.0 {
                    bot.fling_arc = false;
                }
                continue;
            }
            if bot.stun > 0.0 {
                bot.stun = (bot.stun - dt).max(0.0);
                continue;
            }
            let puppet_aim = if bot.puppet > 0.0 {
                bot.puppet_caster.and_then(|idx| {
                    let p = self.players.get(idx)?;
                    (p.respawn <= 0.0).then_some((p.seat, p.facing))
                })
            } else {
                None
            };
            let taunter_pos = if bot.taunt > 0.0 {
                bot.taunter.and_then(|idx| {
                    let p = self.players.get(idx)?;
                    (p.respawn <= 0.0).then_some((idx, p.runner.x, p.runner.z))
                })
            } else {
                None
            };
            let walls_active: Vec<((f32, f32), (f32, f32), f32)> = self.walls.iter()
                .filter(|w| w.left > 0.0)
                .map(|w| ((w.x0, w.z0), (w.x1, w.z1), w.half_thick + 0.50))
                .collect();
            let hits_wall = |pt: (f32, f32)| -> bool {
                walls_active.iter().any(|&(a, b, pad)| gap_to_segment(a, b, pt) < pad)
            };
            let bot = &mut self.spar[team];
            // If an Ice Wall spawned directly on top of the sparring bot, nudge it cleanly out perpendicular to the wall.
            for &(a, b, pad) in &walls_active {
                let d = gap_to_segment(a, b, (bot.x, bot.z));
                if d < pad {
                    let (wx, wz) = (b.0 - a.0, b.1 - a.1);
                    let wl = wx.hypot(wz).max(0.01);
                    let (nx, nz) = (-wz / wl, wx / wl);
                    let mid = ((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5);
                    let side = if (bot.x - mid.0) * nx + (bot.z - mid.1) * nz >= 0.0 { 1.0 } else { -1.0 };
                    let push = (pad - d) + 0.08;
                    let pushed = layout.clamp_bounds((bot.x + nx * side * push, bot.z + nz * side * push));
                    bot.x = pushed.0;
                    bot.z = pushed.1;
                }
            }
            if bot.root <= 0.0 {
                let sway_dt = dt * time_scale;
                let try_step = |bot: &mut SparBot, nx: f32, nz: f32| {
                    let next = layout.clamp_bounds((nx, nz));
                    if !hits_wall(next) {
                        bot.x = next.0;
                        bot.z = next.1;
                    } else if !hits_wall((next.0, bot.z)) {
                        bot.x = next.0;
                    } else if !hits_wall((bot.x, next.1)) {
                        bot.z = next.1;
                    }
                };
                if let Some((p_seat, p_yaw)) = puppet_aim {
                    // Loommoth R (Puppet Strings): marionetted sparring bot marches along Loommoth's live facing
                    // and pulses lunar puppet-string thrashes every 0.60s!
                    let (dx, dz) = direction(p_yaw);
                    let speed = if bot.slow > 0.0 { 2.8 } else { 4.2 };
                    try_step(bot, bot.x + dx * speed * sway_dt, bot.z + dz * speed * sway_dt);
                    bot.puppet_tick -= dt;
                    if bot.puppet_tick <= 0.0 {
                        bot.puppet_tick = 0.60;
                        let (bx, bz) = (bot.x, bot.z);
                        bot.hit_dmg += 35.0;
                        bot.hp -= 35.0f32.min(bot.hp);
                        if bot.hp <= 0.0 { bot.hp = SPAR_HP; }
                        events.push(json!({"kind":"crownfall_puppet_hit","seat":p_seat,
                            "x":bx,"z":bz}));
                    }
                } else if let Some((_, tx, tz)) = taunter_pos {
                    // Taunted sparring bot abandons its patrol sway and marches straight toward the taunter!
                    let (dx, dz) = (tx - bot.x, tz - bot.z);
                    let dist = dx.hypot(dz);
                    if dist > 1.35 {
                        let speed = if bot.slow > 0.0 { 3.0 } else { 4.6 };
                        let step = (speed * sway_dt).min(dist - 1.35);
                        try_step(bot, bot.x + (dx / dist) * step, bot.z + (dz / dist) * step);
                    }
                } else {
                    bot.sway += if bot.slow > 0.0 { sway_dt * 0.5 } else { sway_dt };
                    let target_z = bot.home_z + (bot.sway * 1.6 + team as f32).sin() * 2.5;
                    let glide = (4.0 * sway_dt).min(1.0);
                    try_step(bot, bot.x + (bot.home_x - bot.x) * glide, bot.z + (target_z - bot.z) * glide);
                }
            }
            bot.shot -= dt * time_scale;
            if bot.shot > 0.0 || bot.silence > 0.0 || puppet_aim.is_some() {
                continue;
            }
            bot.shot = 2.0;
            let target = taunter_pos
                .map(|(idx, _, _)| idx)
                .or_else(|| self.players.iter().enumerate()
                .filter(|(_, p)| p.team as usize == team && !p.is_bot
                    && p.respawn <= 0.0
                    && (p.selected || matches!(p.orders.command,
                            Some(ArenaCommand::DraftPreview { .. }))
                        || inputs.iter().any(|(seat, input)| *seat == p.seat
                            && (1.15..1.25).contains(&input.pitch)))
                    && (p.runner.x - bot.x).hypot(p.runner.z - bot.z) < 8.0)
                .min_by(|(_, a), (_, b)|
                    (a.runner.x - bot.x).hypot(a.runner.z - bot.z)
                        .total_cmp(&(b.runner.x - bot.x).hypot(b.runner.z - bot.z)))
                .map(|(index, _)| index));
            let from = (bot.x, bot.z);
            if let Some(index) = target {
                // The sparring bot never knocks anyone out.
                let hit = Hit::new(SPAR_SHOT, DamageType::Physical, Origin::Spar, CAST_BASIC)
                    .deferred();
                if self.deal_damage(index, hit, events).killed { self.spare(index); }
                let (p_seat, p_champ, p_level, p_barkskin, px, pz) = {
                    let p = &self.players[index];
                    (p.seat, p.champ, p.level, p.kit.barkskin, p.runner.x, p.runner.z)
                };
                events.push(json!({"kind":"pet_arena_spar_shot","seat":p_seat,
                    "x":from.0,"z":from.1,"target_x":px,"target_z":pz}));
                // Thornhide Passive (Bramble Coat): reflect magic thorns back onto the Practice Bot
                // (2x damage + marks Thorned for 4 s while Barkskin holds!).
                if p_champ == 3 {
                    let reflect = bramble_damage(p_level) * if p_barkskin { 2.0 } else { 1.0 };
                    self.damage_spar_bot(team, reflect);
                    if p_barkskin {
                        self.spar[team].thorn = 4.0;
                    }
                    events.push(json!({
                        "kind": "pet_arena_blast", "seat": p_seat, "champ": 3, "slot": 1,
                        "zone": "bramble_reflect", "x": from.0, "z": from.1, "radius": 1.6
                    }));
                }
            }
        }
    }
}

/// The minigame of the next portal duel or Party Trial: drawn from the match's
/// seed without repeating any game already played in the same match until the
/// entire pool has been exhausted (and still never repeating the immediately
/// previous one).
pub fn portal_pick_fresh(
    seed: u64,
    duel: u32,
    played: &[&'static str],
    last: Option<&str>,
    games: &[&'static str],
) -> &'static str {
    let mut pool = games
        .iter()
        .copied()
        .filter(|key| !played.contains(key))
        .collect::<Vec<_>>();
    if pool.is_empty() {
        pool = games
            .iter()
            .copied()
            .filter(|key| games.len() < 2 || Some(*key) != last)
            .collect();
    }
    let mut x = seed ^ u64::from(duel + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    pool[(x % pool.len() as u64) as usize]
}

/// The minigame of the next portal duel: the same for both, drawn from the
/// match's seed and how many duels came before, never the last one again
/// while there is another.
pub fn portal_pick(seed: u64, duel: u32, last: Option<&str>, games: &[&'static str])
    -> &'static str {
    let pool = games.iter().copied().filter(|key| games.len() < 2 || Some(*key) != last)
        .collect::<Vec<_>>();
    let mut x = seed ^ u64::from(duel + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    pool[(x % pool.len() as u64) as usize]
}
/// How a portal minigame is set up to fit inside the 1v1 duel (short form).
pub fn portal_options(key: &str) -> Value {
    if key == "bumper" {
        json!({"shrink_from":PORTAL_DUEL_SHRINK.0,"shrink_until":PORTAL_DUEL_SHRINK.1,
            "min_radius":0.0,"seconds":PORTAL_DUEL_CAP,"bots":"pushers",
            "recovery_grip":PORTAL_DUEL_GRIP})
    } else {
        json!({"seconds":PORTAL_GAME_SECONDS})
    }
}
/// How a portal minigame is set up for an 8/10-player Whole-Party Rift Trial (longer form).
pub fn party_trial_options(key: &str) -> Value {
    if key == "bumper" {
        json!({"shrink_from":3.0,"shrink_until":22.0,
            "min_radius":0.0,"seconds":PARTY_TRIAL_CAP,"bots":"pushers",
            "recovery_grip":PORTAL_DUEL_GRIP})
    } else {
        json!({"seconds":PARTY_TRIAL_GAME_SECONDS})
    }
}
/// The minigame's name and its one line of how to play.
pub fn portal_words(key: &str) -> (&'static str, &'static str) {
    crate::bout::BOUTS.iter().find(|spec| spec.key == key)
        .map_or(("Minigame", ""), |spec| (spec.name, spec.rules))
}
