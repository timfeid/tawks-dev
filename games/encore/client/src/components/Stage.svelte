<script lang="ts">
  import { onDestroy, onMount, untrack } from 'svelte';
  import { Mic, X } from '@lucide/svelte';
  import { SongPlayer, playScratch } from '../lib/audio';
  import { DrumKit } from '../lib/drums';
  import { CUE_HOLD_MS, StemGate } from '../lib/gate';
  import { Engine, type Action } from '../lib/engine';
  import { Controls, listConnectedPads, type Control, type Layout } from '../lib/input';
  import { resolveLocalSlots, type ActiveLocalSlot, type LocalRunResult } from '../lib/local-band';
  import { drawHighway } from '../lib/render';
  import { drawVocals, pitchRange } from '../lib/render-vocals';
  import { VocalEngine, hzToMidi, type VoiceSample } from '../lib/vocals';
  import { host, listen, type HeardSample } from '../lib/voice';
  import type { MicrophoneState } from '@tawks/activity-sdk';
  import type { RoomConnection } from '../lib/room.svelte';
  import { readSettings, type Settings } from '../lib/settings';
  import { autoStep, playSuggestion } from '../lib/calibration';
  import { DIFFICULTIES, INSTRUMENT_LABELS, type Chart, type Instrument, type PartChoice, type Track } from '../lib/types';
  import BandList from './BandList.svelte';
  import Lyrics from './Lyrics.svelte';

  let { conn, settings }: { conn: RoomConnection; settings: Settings } = $props();

  const PROGRESS_EVERY_MS = 200;
  const PRE_SONG_MS = 1e9;
  const params = new URLSearchParams(location.search);
  const autoplay = params.has('autoplay');
  const autoMode = params.get('autoplay') ?? '';
  const AUTO_KICK_AHEAD_MS = 120;
  const MILESTONE_EVERY = 50;

  const song = untrack(() => conn.room!.song!);
  const me = untrack(() => conn.me!);
  const resolved = untrack(() => resolveLocalSlots(me.name, me.part, song, conn.localBand, listConnectedPads()));
  const instrumentSlots: ActiveLocalSlot[] = resolved.instruments;
  const vocalSlot: ActiveLocalSlot | null = resolved.vocalist;
  const isSoloVocals = instrumentSlots.length === 0 && !!vocalSlot;
  const isSoloInstrument = instrumentSlots.length === 1 && !vocalSlot;
  const isMultiLocal = !isSoloVocals && !isSoloInstrument;
  const room = $derived(conn.room!);

  type LaneHud = {
    id: string;
    name: string;
    instrument: Instrument;
    score: number;
    multiplier: number;
    streak: number;
    star: number;
    starActive: boolean;
    missing: boolean;
    autoKick: boolean;
  };

  type InstrumentLane = {
    slot: ActiveLocalSlot;
    layout: Layout;
    engine: Engine;
    controls: Controls | null;
    kit: DrumKit | null;
    queue: { control: Control; down: boolean; at: number }[];
    kickSoundIndex: number;
    autoIndex: number;
    lastOverstrum: number;
    lastCueAt: number;
    syntheticConn: number;
  };

  let status = $state<'loading' | 'ready' | 'failed'>('loading');
  let loaded = $state(0);
  let failure = $state<string | null>(null);
  let laneCanvases = $state<(HTMLCanvasElement | undefined)[]>(Array.from({ length: instrumentSlots.length }, () => undefined));
  let vocalCanvas = $state<HTMLCanvasElement | undefined>(undefined);
  let lyricTime = $state(-1e9);

  let laneHuds = $state<LaneHud[]>(
    instrumentSlots.map((s) => ({
      id: s.id,
      name: s.name,
      instrument: s.instrument,
      score: 0,
      multiplier: 1,
      streak: 0,
      star: 0,
      starActive: false,
      missing: false,
      autoKick: false,
    })),
  );
  let vocalHud = $state<LaneHud>({
    id: vocalSlot?.id ?? 'vocals',
    name: vocalSlot?.name ?? 'Vocals',
    instrument: 'vocals',
    score: 0,
    multiplier: 1,
    streak: 0,
    star: 0,
    starActive: false,
    missing: false,
    autoKick: false,
  });

  let hud = $state({
    score: 0,
    multiplier: 1,
    streak: 0,
    star: 0,
    starActive: false,
    countdown: 0,
    section: '',
    done: false,
    missing: false,
    autoKick: false,
  });
  let multiplierPops = $state(0);
  let callout = $state<{ id: number; text: string; bad: boolean } | null>(null);
  let calloutTimer: ReturnType<typeof setTimeout> | null = null;

  let lanes: InstrumentLane[] = [];
  let vocal: VocalEngine | null = null;
  let range = { low: 55, high: 72 };
  let voice: { state: MicrophoneState; stop: () => void } | null = null;
  let micState = $state<MicrophoneState | null>(null);
  const heardQueue: HeardSample[] = [];
  let player: SongPlayer | null = null;
  let gate: StemGate | null = null;
  let stopCues: (() => void) | null = null;
  let vocalLastCueAt = -1e9;
  let chart = $state.raw<Chart | null>(null);
  let started = false;
  let raf = 0;
  let lastSent = 0;
  let sentDone = false;
  let songEnd = 0;
  let lastSung = 0;
  let lobbyMuted = false;

  const totalLocalScore = $derived(
    laneHuds.reduce((sum, l) => sum + l.score, 0) + (vocalSlot ? vocalHud.score : 0),
  );

  function pickTrack(chart: Chart, part: PartChoice): Track | null {
    const tracks = chart.tracks.filter((t) => t.instrument === part.instrument);
    const want = DIFFICULTIES.indexOf(part.difficulty);
    tracks.sort((a, b) => Math.abs(DIFFICULTIES.indexOf(a.difficulty) - want) - Math.abs(DIFFICULTIES.indexOf(b.difficulty) - want));
    return tracks[0] ?? null;
  }

  onMount(async () => {
    const pass = conn.current;
    const query = `token=${encodeURIComponent(pass.token)}`;
    try {
      const response = await fetch(`${pass.api_url}/songs/${song.id}/chart?${query}`);
      if (!response.ok) throw new Error('The chart did not load');
      chart = (await response.json()) as Chart;

      let maxEnd = Math.max(song.length_ms, chart.length);
      let nextSyntheticConn = -100;

      for (const slot of instrumentSlots) {
        const track = pickTrack(chart, { instrument: slot.instrument, difficulty: slot.difficulty });
        if (!track) throw new Error(`This chart has no ${INSTRUMENT_LABELS[slot.instrument].toLowerCase()} part`);
        const layout: Layout = slot.instrument === 'drums' ? 'drums' : 'guitar';
        const engine = new Engine(track, chart.beats, { autoKick: layout === 'drums' && settings.autoKick });
        maxEnd = Math.max(maxEnd, engine.end);
        lanes.push({
          slot,
          layout,
          engine,
          controls: null,
          kit: null,
          queue: [],
          kickSoundIndex: 0,
          autoIndex: 0,
          lastOverstrum: -1e9,
          lastCueAt: -1e9,
          syntheticConn: slot.primary ? (conn.conn ?? -1) : nextSyntheticConn--,
        });
      }

      if (vocalSlot) {
        if (!chart.vocals?.length) {
          if (vocalSlot.primary) throw new Error('This chart has no vocal part');
        } else {
          vocal = new VocalEngine(chart.vocals, vocalSlot.difficulty);
          range = pitchRange(vocal);
          maxEnd = Math.max(maxEnd, vocal.end);
        }
      }

      if (!lanes.length && !vocal) {
        throw new Error('No playable part selected');
      }

      songEnd = maxEnd + 500;
      player = new SongPlayer(settings.volume);
      const onlineBand = untrack(() => room.players.filter((p) => p.playing && p.part).map((p) => p.part!.instrument));
      const localBandInsts: Instrument[] = [
        ...lanes.map((l) => l.slot.instrument),
        ...(vocal ? (['vocals'] as Instrument[]) : []),
      ];
      await player.load(
        (stem) => `${pass.api_url}/songs/${song.id}/files/${stem}?${query}`,
        song,
        [...new Set([...onlineBand, ...localBandInsts])],
        (done, total) => (loaded = total ? done / total : 1),
      );
      gate = new StemGate((instrument, out, at) => player?.setMissing(instrument, out, at));
      if (!params.has('nocues')) stopCues = conn.onCue((from, t, out) => gate?.cue(from, t, out, CUE_HOLD_MS));
      if (vocal && !settings.vocalGuide) player.silence('vocals');

      if (autoplay || params.has('debug')) {
        const p = player;
        (window as unknown as { encore: unknown }).encore = {
          gain: (part: Instrument) => p.gainOf(part),
          songTime: () => p.songTime(),
          engine: () => primaryScorer(),
        };
      }

      status = 'ready';
      if (vocal) void startMic();

      for (const lane of lanes) {
        if (lane.layout === 'drums') lane.kit = new DrumKit(player.ctx, settings.drumVolume);
        lane.controls = new Controls(
          settings.bindings[lane.layout],
          (control, down, at) => {
            if (lane.kit && down && control.startsWith('lane') && !(control === 'lane0' && lane.engine.autoKick)) {
              lane.kit.play(Number(control.slice(4)));
            }
            lane.queue.push({ control, down, at });
          },
          lane.slot.source,
        );
        lane.controls.start();
      }

      raf = requestAnimationFrame(frame);
    } catch (error) {
      failure = (error as Error).message;
      status = 'failed';
      conn.send({ type: 'progress', progress: emptyProgress(), done: true });
    } finally {
      conn.send({ type: 'loaded' });
    }
  });

  function primaryScorer(): Engine | VocalEngine | null {
    const primaryLane = lanes.find((l) => l.slot.primary);
    if (primaryLane) return primaryLane.engine;
    if (vocalSlot?.primary && vocal) return vocal;
    return lanes[0]?.engine ?? vocal;
  }

  async function startMic() {
    if (autoplay) return;
    voice?.stop();
    voice = await listen((samples) => heardQueue.push(...samples));
    micState = voice.state;
  }

  onDestroy(() => {
    cancelAnimationFrame(raf);
    for (const lane of lanes) {
      lane.controls?.stop();
      lane.kit?.dispose();
    }
    voice?.stop();
    stopCues?.();
    if (lobbyMuted) host.activity?.singing(false);
    player?.dispose();
    if (calloutTimer) clearTimeout(calloutTimer);
  });

  $effect(() => {
    const startAt = room.start_at;
    if (status === 'ready' && startAt && !started && player) {
      started = true;
      player.start(startAt - conn.serverNow());
    }
  });

  $effect(() => {
    if (status === 'failed' && room.phase === 'playing' && !sentDone) {
      sentDone = true;
      conn.send({ type: 'progress', progress: emptyProgress(), done: true });
    }
  });

  function emptyProgress() {
    return { score: 0, streak: 0, best_streak: 0, multiplier: 1, hit: 0, missed: 0, total: 0, star_meter: 0, star_active: false, muted: false, auto_kick: false };
  }

  function applyMissing(heard: number) {
    if (!player || !gate || conn.conn === null) return;
    const primary = primaryScorer();
    const roster: { conn: number; instrument: Instrument; out: boolean }[] = room.players
      .filter((p) => p.playing && p.part)
      .map((p) => ({
        conn: p.conn,
        instrument: p.part!.instrument,
        out: p.conn === conn.conn && primary ? primary.muted : p.progress.muted,
      }));

    for (const lane of lanes) {
      if (!lane.slot.primary) {
        roster.push({ conn: lane.syntheticConn, instrument: lane.slot.instrument, out: lane.engine.muted });
      }
    }
    if (vocal && vocalSlot && !vocalSlot.primary) {
      roster.push({ conn: -99, instrument: 'vocals', out: vocal.muted });
    }

    gate.roster(roster, heard);

    for (const lane of lanes) {
      if (lane.engine.mutedAt !== lane.lastCueAt) {
        lane.lastCueAt = lane.engine.mutedAt;
        const cid = lane.slot.primary ? conn.conn : lane.syntheticConn;
        gate.cue(cid, lane.engine.mutedAt, lane.engine.muted, 0);
        if (lane.slot.primary) conn.send({ type: 'cue', t: lane.engine.mutedAt, out: lane.engine.muted });
      }
    }
    if (vocal && vocal.mutedAt !== vocalLastCueAt) {
      vocalLastCueAt = vocal.mutedAt;
      const cid = vocalSlot?.primary ? conn.conn : -99;
      gate.cue(cid, vocal.mutedAt, vocal.muted, 0);
      if (vocalSlot?.primary) conn.send({ type: 'cue', t: vocal.mutedAt, out: vocal.muted });
    }
  }

  function learnTiming(engine: Engine) {
    const late = playSuggestion(engine.hitErrors);
    conn.timing = null;
    if (late === null) return;
    if (!settings.autoAdjust) {
      conn.timing = { late, adjusted: null };
      return;
    }
    const saved = readSettings(conn.settings);
    const inputOffset = autoStep(saved.inputOffset, late);
    conn.saveSettings({ ...saved, inputOffset });
    conn.timing = { late, adjusted: inputOffset - saved.inputOffset };
  }

  function scheduleAutoKicks(lane: InstrumentLane, heard: number) {
    if (!lane.kit || !player || !lane.engine.autoKick) return;
    const notes = lane.engine.notes;
    while (lane.kickSoundIndex < notes.length && notes[lane.kickSoundIndex].t < heard) lane.kickSoundIndex++;
    for (; lane.kickSoundIndex < notes.length && notes[lane.kickSoundIndex].t <= heard + AUTO_KICK_AHEAD_MS; lane.kickSoundIndex++) {
      if (lane.engine.isAutoKick(lane.kickSoundIndex)) lane.kit.play(0, player.contextTime(notes[lane.kickSoundIndex].t));
    }
  }

  function playAhead(lane: InstrumentLane, until: number) {
    const engine = lane.engine;
    for (; lane.autoIndex < engine.notes.length && engine.notes[lane.autoIndex].t <= until; lane.autoIndex++) {
      const note = engine.notes[lane.autoIndex];
      if (autoMode === 'sloppy' && Math.floor(note.t / 4000) % 2 === 1) continue;
      if (engine.drums) {
        if (engine.isAutoKick(lane.autoIndex)) continue;
        const idx = 31 - Math.clz32(note.lanes);
        engine.input({ action: `lane${idx}` as Action, down: true, time: note.t });
        continue;
      }
      for (let idx = 0; idx < 5; idx++) {
        const down = !!(note.lanes & (1 << idx));
        if (!!(engine.held & (1 << idx)) !== down) engine.input({ action: `lane${idx}` as Action, down, time: note.t - 1 });
      }
      engine.input({ action: 'strum', down: true, time: note.t });
    }
  }

  function singAhead(v: VocalEngine, from: number, to: number) {
    const samples: VoiceSample[] = [];
    for (let t = Math.max(from, 0); t < to; t += 16) {
      const i = v.noteAt(t);
      const offKey = autoMode === 'offkey' || (autoMode === 'alternate' && Math.floor(t / 4000) % 2 === 1);
      samples.push({ time: t, midi: i >= 0 ? v.notes[i].pitch + (offKey ? 6 : 0) : null, level: i >= 0 ? 0.1 : 0 });
    }
    v.feed(samples);
  }

  function holdLobbyMic(want: boolean) {
    if (want === lobbyMuted) return;
    lobbyMuted = want;
    host.activity?.singing(want);
  }

  function sizeCanvas(cEl: HTMLCanvasElement) {
    const dpr = window.devicePixelRatio || 1;
    const width = cEl.clientWidth;
    const height = cEl.clientHeight;
    if (cEl.width !== Math.round(width * dpr) || cEl.height !== Math.round(height * dpr)) {
      cEl.width = Math.round(width * dpr);
      cEl.height = Math.round(height * dpr);
    }
    const c = cEl.getContext('2d')!;
    c.setTransform(dpr, 0, 0, dpr, 0, 0);
    return c;
  }

  function say(text: string, bad = false) {
    callout = { id: (callout?.id ?? 0) + 1, text, bad };
    if (calloutTimer) clearTimeout(calloutTimer);
    calloutTimer = setTimeout(() => (callout = null), 1200);
  }

  function snapshotLocalResults(): LocalRunResult[] {
    const out: LocalRunResult[] = lanes.map((l) => ({
      id: l.slot.id,
      name: l.slot.name,
      instrument: l.slot.instrument,
      difficulty: l.slot.difficulty,
      primary: l.slot.primary,
      progress: l.engine.progress(),
    }));
    if (vocal && vocalSlot) {
      out.push({
        id: vocalSlot.id,
        name: vocalSlot.name,
        instrument: 'vocals',
        difficulty: vocalSlot.difficulty,
        primary: vocalSlot.primary,
        progress: vocal.progress(),
      });
    }
    return out;
  }

  function updateSoloHud(scorer: Engine | VocalEngine, heard: number) {
    const section = chart!.sections.findLast((s) => s.t <= heard)?.name ?? '';
    if (scorer.multiplier > hud.multiplier) {
      multiplierPops++;
      if (!scorer.starActive || hud.starActive) say(`${scorer.multiplier}x multiplier`);
    }
    if (scorer.streak > 0 && scorer.streak % MILESTONE_EVERY === 0 && scorer.streak !== hud.streak) say(`${scorer.streak} note streak`);
    if (hud.streak >= 10 && scorer.streak === 0) say('Streak lost', true);
    hud = {
      autoKick: lanes[0]?.engine.autoKick ?? false,
      score: scorer.score,
      multiplier: scorer.multiplier,
      streak: scorer.streak,
      star: scorer.starMeter,
      starActive: scorer.starActive,
      countdown: started && heard < 0 ? Math.ceil(-heard / 1000) : 0,
      missing: heard - scorer.lastMissAt < 400,
      section,
      done: sentDone,
    };
  }

  function frame() {
    raf = requestAnimationFrame(frame);
    if (!player || !chart) return;
    const now = performance.now();
    const heard = started ? player.songTime(now) : now - PRE_SONG_MS;
    const judged = heard - settings.inputOffset;
    const done = started && heard > songEnd;

    // 1. Step every local instrument lane.
    for (let i = 0; i < lanes.length; i++) {
      const lane = lanes[i];
      if (started) {
        lane.queue.sort((a, b) => a.at - b.at);
        for (const event of lane.queue.splice(0)) {
          const action: Action = event.control === 'strum_up' || event.control === 'strum_down' ? 'strum' : event.control;
          lane.engine.input({ action, down: event.down, time: player.songTime(event.at) - settings.inputOffset });
        }
        if (autoplay) playAhead(lane, judged);
        lane.engine.update(judged);
        scheduleAutoKicks(lane, heard);
        if (lane.engine.overstrumAt !== lane.lastOverstrum) {
          lane.lastOverstrum = lane.engine.overstrumAt;
          if (judged > 0) playScratch(settings.volume * (lanes.length > 1 ? 0.35 : 0.6));
        }
      } else {
        for (const event of lane.queue.splice(0)) {
          const action: Action = event.control === 'strum_up' || event.control === 'strum_down' ? 'strum' : event.control;
          if (action !== 'strum') lane.engine.input({ action, down: event.down, time: event.at - PRE_SONG_MS - settings.inputOffset });
        }
      }

      const cEl = laneCanvases[i];
      if (cEl) {
        const c = sizeCanvas(cEl);
        drawHighway(c, cEl.clientWidth, cEl.clientHeight, {
          engine: lane.engine,
          beats: chart.beats,
          time: heard - settings.videoOffset,
          lookahead: settings.lookahead,
        });
      }

      laneHuds[i] = {
        id: lane.slot.id,
        name: lane.slot.name,
        instrument: lane.slot.instrument,
        score: lane.engine.score,
        multiplier: lane.engine.multiplier,
        streak: lane.engine.streak,
        star: lane.engine.starMeter,
        starActive: lane.engine.starActive,
        missing: heard - lane.engine.lastMissAt < 400,
        autoKick: lane.engine.autoKick,
      };
    }

    // 2. Step simultaneous local vocalist (if active).
    if (vocal) {
      if (started) {
        if (autoplay) singAhead(vocal, lastSung, heard);
        lastSung = heard;
        const samples = heardQueue.splice(0).map((s) => ({
          time: player!.songTime(s.at),
          midi: s.hz === null ? null : hzToMidi(s.hz),
          level: s.level,
        }));
        vocal.feed(samples);
        vocal.update(heard);
        holdLobbyMic(settings.muteLobbyWhileSinging && !done);
      } else {
        heardQueue.length = 0;
      }

      if (vocalCanvas) {
        const c = sizeCanvas(vocalCanvas);
        drawVocals(
          c,
          vocalCanvas.clientWidth,
          vocalCanvas.clientHeight,
          vocal,
          (started ? heard : -3000) - settings.videoOffset,
          range,
          '#39ff14',
          !isSoloVocals,
        );
      }

      vocalHud = {
        id: vocalSlot?.id ?? 'vocals',
        name: vocalSlot?.name ?? 'Vocals',
        instrument: 'vocals',
        score: vocal.score,
        multiplier: vocal.multiplier,
        streak: vocal.streak,
        star: vocal.starMeter,
        starActive: vocal.starActive,
        missing: heard - vocal.lastMissAt < 400,
        autoKick: false,
      };
    }

    // 3. Stem gating & room progress sync.
    if (started) {
      applyMissing(lanes.length ? judged : heard);
      if (done && !sentDone) {
        const primaryLane = lanes.find((l) => l.slot.primary);
        if (primaryLane) learnTiming(primaryLane.engine);
        conn.localResults = isMultiLocal ? snapshotLocalResults() : null;
      }
      const primary = primaryScorer();
      if (primary && ((now - lastSent > PROGRESS_EVERY_MS && !sentDone) || (done && !sentDone))) {
        lastSent = now;
        sentDone = done;
        conn.send({ type: 'progress', progress: primary.progress(), done });
      }
    }

    // 4. Shared HUD state (lyrics clock, section, countdown, solo callouts).
    lyricTime = started ? heard : -3000;
    const primary = primaryScorer();
    if (primary) {
      if (!isMultiLocal) {
        updateSoloHud(primary, started ? heard : -3000);
      } else {
        const section = chart.sections.findLast((s) => s.t <= heard)?.name ?? '';
        hud = {
          ...hud,
          score: totalLocalScore,
          countdown: started && heard < 0 ? Math.ceil(-heard / 1000) : 0,
          section,
          done: sentDone,
        };
      }
    }
  }
</script>

<div class="relative flex h-full w-full flex-col overflow-hidden bg-[radial-gradient(ellipse_at_bottom,rgba(57,255,20,0.07)_0%,#000_70%)]">
  {#if isSoloVocals}
    <canvas bind:this={vocalCanvas} class="absolute inset-0 h-full w-full"></canvas>
  {:else if isSoloInstrument}
    <canvas bind:this={laneCanvases[0]} class="absolute inset-0 h-full w-full"></canvas>
  {:else}
    {#if vocalSlot}
      <div class="relative h-[22%] min-h-[132px] w-full shrink-0 border-b border-white/10 bg-black/55">
        <canvas bind:this={vocalCanvas} class="absolute inset-0 h-full w-full"></canvas>
        {#if chart?.lyrics?.length && status === 'ready'}
          <Lyrics lines={chart.lyrics} time={lyricTime} top="72%" />
        {/if}
        <div class="pointer-events-none absolute top-2 right-4 flex items-center gap-2 rounded-lg bg-black/70 px-3 py-1 text-xs">
          <Mic class="size-3.5 text-primary" />
          <span class="font-semibold text-white">{vocalHud.name}</span>
          <span class="font-mono font-bold text-primary">{vocalHud.score.toLocaleString()}</span>
          <span
            class="rounded px-1.5 py-0.5 font-mono font-black {vocalHud.starActive
              ? 'bg-cyan-300 text-black'
              : vocalHud.multiplier >= 4
                ? 'bg-primary text-primary-foreground'
                : 'bg-white/10 text-white'}">{vocalHud.multiplier}x</span
          >
          <span class="font-mono {vocalHud.missing ? 'text-red-400' : 'text-neutral-300'}">{vocalHud.streak}</span>
        </div>
        {#if micState && micState !== 'on'}
          <div class="absolute bottom-2 left-1/2 flex -translate-x-1/2 items-center gap-2 rounded-lg border border-red-400/30 bg-black/85 px-3 py-1 text-xs text-neutral-200">
            {micState === 'denied' ? 'Encore cannot hear your microphone.' : 'No microphone here.'}
            {#if micState !== 'unavailable'}
              <button class="font-semibold text-primary hover:underline" onclick={() => void startMic()}>Try again</button>
            {/if}
          </div>
        {/if}
      </div>
    {/if}

    <div
      class="grid min-h-0 flex-1 w-full"
      style="grid-template-columns: repeat({Math.max(1, instrumentSlots.length)}, minmax(0, 1fr));"
    >
      {#each instrumentSlots as slot, i (slot.id)}
        {@const lh = laneHuds[i]}
        <div class="relative h-full min-w-0 border-r border-white/10 last:border-r-0">
          <canvas bind:this={laneCanvases[i]} class="absolute inset-0 h-full w-full"></canvas>
          <div class="pointer-events-none absolute top-2 left-1/2 flex w-[min(92%,260px)] -translate-x-1/2 flex-col gap-1 rounded-lg bg-black/65 px-2.5 py-1.5 backdrop-blur-xs">
            <div class="flex items-center justify-between gap-2 text-xs">
              <span class="truncate font-semibold text-white">{lh.name}</span>
              <span class="shrink-0 text-[10px] tracking-wider text-neutral-400 uppercase">{INSTRUMENT_LABELS[lh.instrument]}</span>
            </div>
            <div class="flex items-center justify-between gap-2">
              <span class="font-mono text-sm font-bold tabular-nums text-white">{lh.score.toLocaleString()}</span>
              <div class="flex items-center gap-1.5">
                <span
                  class="rounded px-1.5 py-0.5 font-mono text-xs font-black {lh.starActive
                    ? 'bg-cyan-300 text-black'
                    : lh.multiplier >= 4
                      ? 'bg-primary text-primary-foreground'
                      : 'bg-white/10 text-white'}">{lh.multiplier}x</span
                >
                <span class="font-mono text-xs {lh.missing ? 'text-red-400' : 'text-neutral-300'}">{lh.streak}</span>
              </div>
            </div>
            <div class="h-1.5 w-full overflow-hidden rounded-full bg-white/10">
              <div class="h-full bg-cyan-300 transition-[width] duration-100" style="width: {Math.round(lh.star * 100)}%"></div>
            </div>
          </div>
        </div>
      {/each}
    </div>
  {/if}

  {#if status === 'loading'}
    <div class="absolute inset-0 z-20 flex flex-col items-center justify-center gap-3 bg-black/70">
      <div class="text-sm text-neutral-300">Loading {song.name}...</div>
      <div class="h-1.5 w-64 overflow-hidden rounded-full bg-white/10">
        <div class="h-full bg-primary transition-[width]" style="width: {Math.round(loaded * 100)}%"></div>
      </div>
    </div>
  {:else if status === 'failed'}
    <div class="absolute inset-0 z-20 flex items-center justify-center bg-black/80 p-6 text-center text-sm text-neutral-300">
      {failure}. You can join the next song.
    </div>
  {:else if !room.start_at}
    <div class="absolute inset-0 z-20 flex items-center justify-center text-sm text-neutral-300">Waiting for the band to load...</div>
  {/if}

  {#if chart?.lyrics?.length && status === 'ready' && !isMultiLocal}
    <Lyrics lines={chart.lyrics} time={lyricTime} top={isSoloVocals ? '56%' : '4rem'} />
  {:else if chart?.lyrics?.length && status === 'ready' && isMultiLocal && !vocalSlot}
    <Lyrics lines={chart.lyrics} time={lyricTime} top="4rem" />
  {/if}

  {#if isSoloVocals && micState && micState !== 'on'}
    <div class="absolute top-[56%] left-1/2 mt-24 flex -translate-x-1/2 items-center gap-3 rounded-lg border border-red-400/30 bg-black/80 px-4 py-2 text-sm text-neutral-200">
      {micState === 'denied' ? 'Encore cannot hear your microphone.' : 'No microphone here.'}
      {#if micState !== 'unavailable'}
        <button class="font-semibold text-primary hover:underline" onclick={() => void startMic()}>Try again</button>
      {/if}
    </div>
  {/if}

  {#if hud.countdown > 0}
    <div class="pointer-events-none absolute inset-0 z-30 flex items-center justify-center text-8xl font-black text-white/90">
      {hud.countdown}
    </div>
  {/if}

  {#if !isMultiLocal}
    <div class="pointer-events-none absolute top-4 right-5 text-right">
      <div class="font-mono text-3xl font-bold tabular-nums">{hud.score.toLocaleString()}</div>
      <div class="mt-1 flex items-center justify-end gap-2">
        {#key multiplierPops}
          <span
            class="pop rounded-md px-2 py-0.5 font-mono text-lg font-black {hud.starActive
              ? 'bg-cyan-300 text-black'
              : hud.multiplier >= 4
                ? 'bg-primary text-primary-foreground'
                : 'bg-white/10 text-white'}">{hud.multiplier}x</span
          >
        {/key}
        <span class="font-mono text-sm transition-colors {hud.missing ? 'text-red-400' : 'text-neutral-300'}">{hud.streak} streak</span>
      </div>
      {#if !isSoloVocals}
        <div class="mt-1.5 ml-auto flex w-40 gap-0.5" aria-hidden="true">
          {#each Array.from({ length: 10 }, (_, i) => i) as pip (pip)}
            <span
              class="h-1 flex-1 rounded-full {hud.multiplier >= 4 || hud.streak % 10 > pip
                ? hud.missing
                  ? 'bg-red-400'
                  : 'bg-primary'
                : 'bg-white/10'}"
            ></span>
          {/each}
        </div>
      {/if}
      <div class="mt-2 ml-auto h-2 w-40 overflow-hidden rounded-full bg-white/10">
        <div class="h-full bg-cyan-300 transition-[width] duration-100" style="width: {Math.round(hud.star * 100)}%"></div>
      </div>
      <div class="mt-1 text-[11px] text-neutral-400">
        {hud.star >= 0.5 && !hud.starActive ? 'Star power ready' : hud.starActive ? 'Star power!' : 'Star power'}
      </div>
    </div>
  {:else}
    <div class="pointer-events-none absolute right-4 {vocalSlot ? 'bottom-3' : 'top-3'} z-10 rounded-lg bg-black/70 px-3 py-1.5 text-right">
      <div class="text-[10px] tracking-wider text-neutral-400 uppercase">Band score</div>
      <div class="font-mono text-xl font-bold tabular-nums text-primary">{totalLocalScore.toLocaleString()}</div>
    </div>
  {/if}

  <div class="absolute {isMultiLocal && vocalSlot ? 'top-2 left-3' : 'top-4 left-5'} z-10">
    <div class="pointer-events-none">
      <div class="text-sm font-semibold">{song.name}</div>
      <div class="text-xs text-neutral-400">{song.artist}</div>
      {#if hud.section}<div class="mt-1 text-xs tracking-wider text-primary uppercase">{hud.section}</div>{/if}
      {#if !isMultiLocal && hud.autoKick}<div class="mt-1 text-xs text-orange-300">Auto kick on, no best saved</div>{/if}
    </div>
    {#if room.host === conn.conn}
      <button
        class="mt-2 flex items-center gap-1.5 rounded-lg border border-white/10 bg-black/60 px-3 py-1.5 text-xs text-neutral-300 hover:border-white/30 hover:text-white"
        onclick={() => conn.send({ type: 'stop' })}
      >
        <X class="size-3.5" /> Exit song
      </button>
    {/if}
  </div>

  {#if !isMultiLocal}
    <div class="absolute bottom-4 left-4 w-64">
      <BandList {conn} live compact />
    </div>
  {/if}

  {#if callout && !isMultiLocal}
    {#key callout.id}
      <div
        class="callout pointer-events-none absolute top-[38%] left-1/2 -translate-x-1/2 font-black tracking-wide whitespace-nowrap {callout.bad
          ? 'text-2xl text-red-400'
          : 'text-3xl text-white'}"
      >
        {callout.text}
      </div>
    {/key}
  {/if}

  {#if hud.done}
    <div class="pointer-events-none absolute bottom-6 left-1/2 z-20 -translate-x-1/2 rounded-lg bg-black/70 px-4 py-2 text-sm text-neutral-300">
      Waiting for the rest of the band to finish
    </div>
  {/if}
</div>

<style>
  .pop {
    animation: pop 260ms ease-out;
  }
  .callout {
    animation: rise 1200ms ease-out forwards;
    text-shadow: 0 2px 12px rgba(0, 0, 0, 0.8);
  }
  @keyframes pop {
    0% {
      transform: scale(1.6);
    }
    100% {
      transform: scale(1);
    }
  }
  @keyframes rise {
    0% {
      opacity: 0;
      transform: translate(-50%, 8px) scale(0.9);
    }
    15% {
      opacity: 1;
      transform: translate(-50%, 0) scale(1);
    }
    75% {
      opacity: 1;
    }
    100% {
      opacity: 0;
      transform: translate(-50%, -12px);
    }
  }
</style>
