use super::*;

fn game(proximity_voice: bool) -> CityGame {
    let seats: Vec<_> = (0..4).map(|s| (s, false)).collect();
    let config = CityConfig {
        proximity_voice,
        ..Default::default()
    };
    let mut g = CityGame::seeded(&seats, config, false, 7);
    g.briefing_left = 0.;
    g.time = 3.;
    g
}
fn put(g: &mut CityGame, seat: u8, at: (f32, f32), yaw: f32) {
    let a = g.actors.iter_mut().find(|a| a.seat == seat).unwrap();
    a.at = at;
    a.yaw = yaw;
    a.in_car = false;
}
fn heard(g: &CityGame, listener: u8, speaker: u8) -> VoiceGain {
    *g.voice_mix(listener)
        .expect("mix")
        .iter()
        .find(|v| v.seat == speaker)
        .expect("speaker")
}

#[test]
fn a_voice_is_full_up_close_falls_smoothly_and_is_exactly_silent_beyond_range() {
    assert_eq!(proximity(0., false), 1.);
    assert_eq!(proximity(VOICE_FULL, false), 1.);
    let mid = proximity((VOICE_FULL + VOICE_RANGE) / 2., false);
    assert!((mid - 0.5).abs() < 1e-5);
    assert_eq!(proximity(VOICE_RANGE, false), 0.);
    assert_eq!(proximity(VOICE_RANGE + 0.01, false), 0.);
    assert_eq!(proximity(500., false), 0.);
    assert_eq!(proximity(f32::NAN, false), 0.);
    let mut last = 1.;
    for step in 0..=200 {
        let now = proximity(step as f32 * 0.1, false);
        assert!(
            now <= last + 1e-6 && (last - now) < 0.02,
            "smooth and never rising"
        );
        last = now;
    }
    assert_eq!(proximity(6., true), proximity(6., false) * WALL_FACTOR);
}

#[test]
fn sent_gains_come_in_sixteen_steps_and_silence_stays_silent() {
    for step in 0..=1000 {
        let q = quantise(step as f32 / 1000.);
        assert!((q * GAIN_STEPS - (q * GAIN_STEPS).round()).abs() < 1e-5);
        assert!((0. ..=1.).contains(&q));
    }
    assert_eq!(quantise(0.), 0.);
    assert_eq!(quantise(-1.), 0.);
    assert_eq!(quantise(f32::NAN), 0.);
    assert_eq!(
        quantise(0.01),
        1. / GAIN_STEPS,
        "a faint voice is not rounded away"
    );
    assert_eq!(quantise(7.), 1.);
    assert_eq!(quantise_pan(0.3), 0.25);
    assert_eq!(quantise_pan(-9.), -1.);
}

#[test]
fn the_mixer_eases_toward_its_target_and_lands_on_it() {
    let mut mixer = VoiceMixer::default();
    let at = |gain| {
        [VoiceGain {
            seat: 1,
            gain,
            pan: 0.,
        }]
    };
    assert_eq!(
        mixer.update(&at(1.))[0].gain,
        1.,
        "the first value is taken as it is"
    );
    let first = mixer.update(&at(0.))[0].gain;
    assert!(
        first < 1. && first > 0.5,
        "one update moves part of the way: {first}"
    );
    let mut steps = 1;
    while mixer.update(&at(0.))[0].gain > 0. {
        steps += 1;
        assert!(steps < 20);
    }
    assert!(steps >= 4, "silence takes several updates: {steps}");
    assert_eq!(
        mixer.update(&at(0.))[0].gain,
        0.,
        "and then is exactly zero"
    );
    assert!(mixer.update(&[]).is_empty());
}

#[test]
fn the_rule_is_off_by_default_and_only_runs_while_a_night_is_played() {
    assert!(!CityConfig::default().proximity_voice);
    assert!(game(false).voice_mix(1).is_none());
    let mut g = game(true);
    assert!(g.voice_mix(1).is_some());
    assert!(
        g.voice_mix(9).is_none(),
        "not for someone who is not playing"
    );
    g.briefing_left = 5.;
    assert!(g.voice_mix(1).is_none(), "full voice in the briefing");
    g.briefing_left = 0.;
    g.time = 1.;
    assert!(g.voice_mix(1).is_none(), "and in the countdown");
    g.time = 3.;
    g.resolve(Side::Crew, "test");
    assert!(g.voice_mix(1).is_none(), "and on the night-end screen");
    let mut sandbox = game(true);
    sandbox.begin_sandbox();
    assert!(sandbox.voice_mix(1).is_none());
}

#[test]
fn teammates_keep_the_radio_and_the_other_side_is_heard_only_nearby() {
    let mut g = game(true);
    put(&mut g, 0, (16., 0.), 0.);
    put(&mut g, 1, (16., 2.), 0.);
    put(&mut g, 2, (-60., -60.), 0.);
    put(&mut g, 3, (16., 12.), 0.);
    assert_eq!(
        heard(&g, 1, 2).gain,
        RADIO_FLOOR,
        "a teammate across town, by radio"
    );
    assert_eq!(heard(&g, 1, 2).pan, 0., "a radio voice has no direction");
    assert_eq!(heard(&g, 1, 0).gain, 1., "an officer two metres away");
    assert_eq!(
        heard(&g, 0, 2).gain,
        0.,
        "an officer hears nothing of a robber across town"
    );
    let mid = heard(&g, 0, 3).gain;
    assert!(
        mid > 0.3 && mid < 0.8,
        "twelve metres up an open street: {mid}"
    );
    assert!(
        heard(&g, 1, 3).gain >= RADIO_FLOOR,
        "a nearby teammate is never below the radio"
    );
    assert_eq!(
        g.voice_mix(1).unwrap().len(),
        3,
        "everyone but the listener"
    );
}

#[test]
fn a_wall_halves_what_carries_and_hides_the_direction() {
    let mut g = game(true);
    // Officer on the street outside the vault's back wall, robber inside.
    put(&mut g, 0, (14., 30.), 0.);
    put(&mut g, 1, (8., 30.), 0.);
    assert!(city_buildings::sight_blocked((14., 30.), (8., 30.)));
    let through = heard(&g, 0, 1);
    assert!((through.gain - proximity(6., true)).abs() < 1e-5);
    assert_eq!(through.pan, 0., "no direction for someone out of sight");
    put(&mut g, 1, (14., 24.), 0.);
    assert!(!city_buildings::sight_blocked((14., 30.), (14., 24.)));
    assert!((heard(&g, 0, 1).gain - proximity(6., false)).abs() < 1e-5);
}

#[test]
fn a_visible_speaker_is_panned_to_the_side_they_stand_on() {
    let mut g = game(true);
    put(&mut g, 0, (16., 0.), 0.);
    put(&mut g, 1, (22., 0.), 0.);
    assert!(
        heard(&g, 0, 1).pan > 0.9,
        "facing up the street, a robber to the east is on the right"
    );
    put(&mut g, 0, (16., 0.), std::f32::consts::PI);
    assert!(
        heard(&g, 0, 1).pan < -0.9,
        "turned round, the same robber is on the left"
    );
    put(&mut g, 1, (16., 6.), 0.);
    assert!(heard(&g, 0, 1).pan.abs() < 0.05, "dead behind is centre");
}

#[test]
fn a_jailed_robber_keeps_the_radio_and_is_heard_by_anyone_at_the_cell() {
    let mut g = game(true);
    let a = g.actors.iter_mut().find(|a| a.seat == 1).unwrap();
    a.jailed = true;
    a.at = JAIL_CELL;
    put(&mut g, 2, (-60., 60.), 0.);
    put(&mut g, 0, JAIL, 0.);
    assert_eq!(heard(&g, 1, 2).gain, RADIO_FLOOR);
    assert_eq!(heard(&g, 2, 1).gain, RADIO_FLOOR);
    assert!(
        heard(&g, 0, 1).gain > 0.9,
        "the officer at the bars hears the prisoner"
    );
}

#[test]
fn hush_shows_a_talking_enemy_within_twenty_metres_even_through_a_wall() {
    let mut g = game(true);
    put(&mut g, 0, (14., 30.), 0.);
    put(&mut g, 1, (8., 30.), 0.);
    put(&mut g, 2, (-60., -60.), 0.);
    let ripples = |g: &CityGame, seat| g.view_for(Some(seat)).ripples;
    assert!(ripples(&g, 0).is_empty(), "nobody is talking");
    g.set_speaking(1, true);
    assert_eq!(
        ripples(&g, 0),
        vec![[8., 30.]],
        "the robber behind the vault wall gives themselves away"
    );
    let police = g.view_for(Some(0));
    assert!(
        police.actors.iter().any(|a| a.seat == 1 && a.x.is_none()),
        "though still out of sight"
    );
    assert!(ripples(&g, 1).is_empty(), "nobody sees their own ripple");
    assert!(
        g.view_for(Some(2))
            .actors
            .iter()
            .any(|a| a.seat == 1 && a.speaking),
        "teammates see who is on the radio"
    );
    put(&mut g, 0, (40., 30.), 0.);
    assert!(
        ripples(&g, 0).is_empty(),
        "thirty metres off there is nothing to see"
    );
    // It cuts both ways: a chatty officer shows up for the crew.
    put(&mut g, 0, (14., 30.), 0.);
    g.set_speaking(1, false);
    g.set_speaking(0, true);
    assert_eq!(ripples(&g, 1), vec![[14., 30.]]);
    // A report that is not renewed lapses.
    let eligible = [0, 1, 2, 3];
    for _ in 0..((SPEAKING_SECONDS + 0.2) * 60.) as usize {
        g.tick(1. / 60., &[], &eligible, |_, _| false);
    }
    assert!(ripples(&g, 1).is_empty());
    let off = game(false);
    assert!(off.view_for(Some(0)).ripples.is_empty());
}
