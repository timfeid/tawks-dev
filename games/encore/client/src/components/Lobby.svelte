<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import { BadgeCheck, Check, Drum, Flag, Gamepad2, Guitar, Mic, Music, Piano, Plus, Search, Trash2, Trophy, Upload as UploadIcon, Users, Volume2, VolumeX, X } from '@lucide/svelte';
  import { SongPreview, unlockAudio } from '../lib/audio';
  import { listConnectedPads, type ConnectedPadInfo } from '../lib/input';
  import {
    MAX_LOCAL_INSTRUMENTS,
    nonVocalInstruments,
    parseSourceKey,
    resolveLocalSlots,
    songHasVocals,
    sourceKey,
    suggestNextInstrument,
    suggestNextSource,
    type BandInstrument,
  } from '../lib/local-band';
  import { deleteSong } from '../lib/songs';
  import type { RoomConnection } from '../lib/room.svelte';
  import type { Settings } from '../lib/settings';
  import {
    DIFFICULTIES,
    INSTRUMENT_LABELS,
    bestKey,
    formatLength,
    type Difficulty,
    type Instrument,
    type SongInfo,
  } from '../lib/types';
  import BandList from './BandList.svelte';
  import FullCombo from './FullCombo.svelte';
  import MyBests from './MyBests.svelte';
  import Report from './Report.svelte';
  import Scores from './Scores.svelte';
  import Stars from './Stars.svelte';
  import Upload from './Upload.svelte';

  let {
    conn,
    catalog,
    catalogFailed,
    catalogLoaded,
    settings,
    onSetup,
    onCatalogChange,
  }: {
    conn: RoomConnection;
    catalog: SongInfo[];
    catalogFailed: boolean;
    catalogLoaded: boolean;
    settings: Settings;
    onSetup: () => void;
    onCatalogChange: () => void;
  } = $props();

  let uploading = $state(false);
  let reporting = $state<SongInfo | null>(null);
  let confirmDelete = $state<string | null>(null);
  let bestsOpen = $state(false);
  let previewMuted = $state(false);
  let previewState = $state<'idle' | 'loading' | 'playing'>('idle');
  let detectedPads = $state<ConnectedPadInfo[]>([]);
  const preview = new SongPreview();

  const mine = (entry: SongInfo) => !!conn.userId && entry.uploaded_by === conn.userId;
  const reportable = (entry: SongInfo) => entry.source === 'upload' && !mine(entry);

  function uploader(entry: SongInfo) {
    if (entry.official) return 'Official';
    if (entry.source !== 'upload') return null;
    return mine(entry) ? 'Your upload' : `Uploaded by ${entry.uploader_name ?? 'a player'}`;
  }

  async function remove(entry: SongInfo) {
    if (confirmDelete !== entry.id) {
      confirmDelete = entry.id;
      return;
    }
    confirmDelete = null;
    try {
      await deleteSong(conn, entry.id);
      onCatalogChange();
    } catch (error) {
      conn.flash((error as Error).message);
    }
  }

  const PAGE_SIZE = 200;
  const ICONS = { guitar: Guitar, bass: Guitar, rhythm: Guitar, keys: Piano, drums: Drum, vocals: Mic };

  let query = $state('');
  let brokenArt = $state<string | null>(null);
  let partFilter = $state<Instrument | 'any'>('any');
  let visibleCount = $state(PAGE_SIZE);
  let listEl = $state<HTMLDivElement | null>(null);
  let sentinelEl = $state<HTMLDivElement | null>(null);

  const room = $derived(conn.room!);
  const song = $derived(room.song);
  const me = $derived(conn.me);
  const busy = $derived(room.phase === 'loading' || room.phase === 'playing');

  const matches = $derived.by(() => {
    const words = query.toLowerCase().split(/\s+/).filter(Boolean);
    return catalog.filter((s) => {
      if (partFilter !== 'any' && !s.parts.some((p) => p.instrument === partFilter)) return false;
      const text = `${s.name} ${s.artist} ${s.album ?? ''} ${s.genre ?? ''}`.toLowerCase();
      return words.every((w) => text.includes(w));
    });
  });

  const visibleMatches = $derived(matches.slice(0, visibleCount));
  const hasMore = $derived(visibleCount < matches.length);

  function loadMore() {
    if (visibleCount < matches.length) {
      visibleCount = Math.min(matches.length, visibleCount + PAGE_SIZE);
    }
  }

  function handleListScroll() {
    if (!listEl || !hasMore) return;
    if (listEl.scrollTop + listEl.clientHeight >= listEl.scrollHeight - 400) {
      loadMore();
    }
  }

  $effect(() => {
    void query;
    void partFilter;
    visibleCount = PAGE_SIZE;
    if (listEl) listEl.scrollTop = 0;
  });

  $effect(() => {
    const root = listEl;
    const sentinel = sentinelEl;
    if (!root || !sentinel || !hasMore || typeof IntersectionObserver === 'undefined') return;
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) {
          loadMore();
        }
      },
      { root, rootMargin: '400px 0px' },
    );
    observer.observe(sentinel);
    return () => observer.disconnect();
  });

  function art(id: string) {
    const pass = conn.current;
    return `${pass.api_url}/songs/${id}/files/album?token=${encodeURIComponent(pass.token)}`;
  }

  function pick(id: string) {
    unlockAudio();
    conn.send({ type: 'pick', song_id: id });
  }

  function choose(instrument: Instrument | null, difficulty: Difficulty | null = me?.part?.difficulty ?? 'medium') {
    unlockAudio();
    conn.send({ type: 'part', instrument, difficulty: instrument ? difficulty : null });
  }

  function toggleReady() {
    unlockAudio();
    conn.send({ type: 'ready', ready: !me?.ready });
  }

  const myBest = $derived(song && me?.part ? conn.bests[bestKey(song.id, me.part)] : undefined);
  const layoutHint = $derived(me?.part?.instrument === 'drums' ? 'drums' : 'guitar');
  const firstBinding = $derived(settings.bindings[layoutHint].lane0[0]);

  const songBandInsts = $derived(nonVocalInstruments(song));
  const songCanSing = $derived(songHasVocals(song));
  const localSlots = $derived(
    song ? resolveLocalSlots(me?.name ?? 'You', me?.part ?? null, song, conn.localBand, detectedPads) : { instruments: [], vocalist: null },
  );
  const canAddLocalInstrument = $derived(
    !!song && songBandInsts.length > 0 && localSlots.instruments.length < MAX_LOCAL_INSTRUMENTS,
  );
  const showPrimarySourcePicker = $derived(
    !!me?.part && me.part.instrument !== 'vocals' && conn.localBand.extras.length > 0,
  );

  function refreshPads() {
    detectedPads = listConnectedPads();
  }

  onMount(() => {
    refreshPads();
    window.addEventListener('gamepadconnected', refreshPads);
    window.addEventListener('gamepaddisconnected', refreshPads);
    const timer = setInterval(refreshPads, 1000);
    return () => {
      window.removeEventListener('gamepadconnected', refreshPads);
      window.removeEventListener('gamepaddisconnected', refreshPads);
      clearInterval(timer);
    };
  });

  onDestroy(() => preview.stop());

  function startPreview(target: SongInfo) {
    const pass = conn.current;
    const q = `token=${encodeURIComponent(pass.token)}`;
    void preview.play(
      (stem) => `${pass.api_url}/songs/${target.id}/files/${stem}?${q}`,
      target,
      settings.volume,
      (st) => (previewState = st),
    );
  }

  $effect(() => {
    const currentSong = song;
    const isBusy = busy;
    const muted = previewMuted;
    if (!currentSong || isBusy || muted) {
      preview.stop();
      previewState = 'idle';
      return;
    }
    if (preview.currentSongId !== currentSong.id) {
      startPreview(currentSong);
    }
  });

  $effect(() => {
    preview.setVolume(settings.volume);
  });

  function togglePreview() {
    unlockAudio();
    previewMuted = !previewMuted;
    if (previewMuted) {
      preview.stop();
      previewState = 'idle';
    } else if (song && !busy) {
      startPreview(song);
    }
  }

  function addLocalPlayer() {
    if (!song || !canAddLocalInstrument) return;
    unlockAudio();
    refreshPads();
    const takenInsts: Instrument[] = [
      ...(me?.part ? [me.part.instrument] : []),
      ...conn.localBand.extras.map((e) => e.instrument),
    ];
    const nextInst = suggestNextInstrument(song, takenInsts);
    if (!nextInst) return;

    // Auto-pin primary player to controller 1 / keyboard when expanding from solo to local band.
    let primarySource = conn.localBand.primarySource;
    if (me?.part && me.part.instrument !== 'vocals' && primarySource.kind === 'any') {
      primarySource =
        detectedPads.length > 0
          ? { kind: 'pad', id: detectedPads[0].id, occurrence: detectedPads[0].occurrence }
          : { kind: 'keyboard' };
    }
    const usedSources = [
      ...(me?.part && me.part.instrument !== 'vocals' ? [primarySource] : []),
      ...conn.localBand.extras.map((e) => e.source),
    ];
    const nextSource = suggestNextSource(usedSources, detectedPads);
    const num = (me?.part && me.part.instrument !== 'vocals' ? 2 : 1) + conn.localBand.extras.length;
    conn.localBand = {
      ...conn.localBand,
      primarySource,
      extras: [
        ...conn.localBand.extras,
        {
          id: `local-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
          name: `Player ${num}`,
          instrument: nextInst,
          difficulty: me?.part?.difficulty ?? 'medium',
          source: nextSource,
        },
      ],
    };
  }

  function removeLocalPlayer(id: string) {
    const extras = conn.localBand.extras.filter((e) => e.id !== id);
    conn.localBand = {
      ...conn.localBand,
      primarySource: extras.length === 0 ? { kind: 'any' } : conn.localBand.primarySource,
      extras,
    };
  }

  function updateLocalPlayer(
    id: string,
    patch: Partial<{ instrument: BandInstrument; difficulty: Difficulty; sourceKeyVal: string; name: string }>,
  ) {
    conn.localBand = {
      ...conn.localBand,
      extras: conn.localBand.extras.map((e) =>
        e.id === id
          ? {
              ...e,
              ...(patch.instrument !== undefined ? { instrument: patch.instrument } : {}),
              ...(patch.difficulty !== undefined ? { difficulty: patch.difficulty } : {}),
              ...(patch.sourceKeyVal !== undefined ? { source: parseSourceKey(patch.sourceKeyVal) } : {}),
              ...(patch.name !== undefined ? { name: patch.name } : {}),
            }
          : e,
      ),
    };
  }

  function toggleLocalVocals() {
    if (!songCanSing) return;
    unlockAudio();
    conn.localBand = {
      ...conn.localBand,
      vocalist: {
        ...conn.localBand.vocalist,
        enabled: !conn.localBand.vocalist.enabled,
      },
    };
  }

  function setLocalVocalDifficulty(difficulty: Difficulty) {
    conn.localBand = {
      ...conn.localBand,
      vocalist: {
        ...conn.localBand.vocalist,
        difficulty,
      },
    };
  }
</script>

<div class="grid h-full grid-cols-1 md:grid-cols-[minmax(0,1fr)_380px]">
  <section class="flex min-h-0 flex-col border-r border-white/10">
    <header class="space-y-3 border-b border-white/10 px-5 py-4">
      <div class="flex items-center gap-2">
        <Music class="size-5 shrink-0 text-primary" />
        <h1 class="text-lg font-bold tracking-tight">Encore</h1>
        <span class="text-sm whitespace-nowrap text-neutral-500">{catalog.length.toLocaleString()} songs</span>
        {#if conn.uploads}
          <button
            class="ml-auto flex items-center gap-1.5 rounded-lg border border-white/10 px-3 py-1 text-sm hover:border-white/30"
            onclick={() => (uploading = true)}
          >
            <UploadIcon class="size-4" /> Upload a song
          </button>
        {/if}
      </div>
      <div class="flex items-center gap-2 rounded-lg bg-white/5 px-3 py-1.5">
        <Search class="size-4 shrink-0 text-neutral-500" />
        <input
          bind:value={query}
          placeholder="Search songs, artists, albums"
          class="min-w-0 flex-1 bg-transparent text-sm outline-none placeholder:text-neutral-500"
        />
      </div>
      <div class="flex flex-wrap gap-1.5">
        {#each ['any', 'guitar', 'bass', 'drums', 'keys', 'vocals'] as const as filter (filter)}
          <button
            class="rounded-full border px-3 py-0.5 text-xs transition-colors {partFilter === filter
              ? 'border-primary/60 bg-primary/15 text-primary'
              : 'border-white/10 text-neutral-400 hover:text-white'}"
            onclick={() => (partFilter = filter)}
          >
            {filter === 'any' ? 'Any part' : INSTRUMENT_LABELS[filter]}
          </button>
        {/each}
      </div>
    </header>
    <div
      bind:this={listEl}
      onscroll={handleListScroll}
      class="min-h-0 flex-1 overflow-y-auto"
    >
      {#if catalogFailed}
        <p class="p-6 text-sm text-neutral-400">The song list did not load.</p>
      {:else if !catalogLoaded}
        <p class="p-6 text-sm text-neutral-400">Loading the song list...</p>
      {:else if !catalog.length}
        <p class="p-6 text-sm leading-relaxed text-neutral-400">
          {conn.uploads
            ? 'No songs here yet. Upload a song you own or have the right to use, and the people in this room can play it with you.'
            : 'No songs here yet.'}
        </p>
      {/if}
      {#each visibleMatches as entry (entry.id)}
        <div class="flex items-center transition-colors hover:bg-white/5 {song?.id === entry.id ? 'bg-primary/10' : ''}">
        <button
          class="flex min-w-0 flex-1 items-center gap-3 py-2 pl-5 text-left disabled:opacity-50 {reportable(entry) ? 'pr-2' : 'pr-5'}"
          disabled={busy}
          onclick={() => pick(entry.id)}
        >
          <div class="min-w-0 flex-1">
            <div class="truncate text-sm font-semibold">{entry.name}</div>
            <div class="truncate text-xs text-neutral-400">
              {entry.artist}{entry.year ? ` (${entry.year})` : ''}{#if uploader(entry)}<span class="text-neutral-500"> / {uploader(entry)}</span>{/if}
            </div>
          </div>
          {#if me?.part && conn.bests[bestKey(entry.id, me.part)]}
            {@const best = conn.bests[bestKey(entry.id, me.part)]}
            <div class="flex shrink-0 items-center gap-1.5" title="Your best on this part">
              {#if best.full_combo}<FullCombo />{/if}
              <Stars stars={best.stars} />
              <span class="w-16 text-right font-mono text-xs text-neutral-300">{best.score.toLocaleString()}</span>
            </div>
          {/if}
          <div class="flex gap-1 text-neutral-500">
            {#each entry.parts as part (part.instrument)}
              {@const Icon = ICONS[part.instrument]}
              <span title={INSTRUMENT_LABELS[part.instrument]}><Icon class="size-3.5" /></span>
            {/each}
          </div>
          <span class="w-10 text-right font-mono text-xs text-neutral-500">{formatLength(entry.length_ms)}</span>
        </button>
        {#if reportable(entry)}
          <button
            class="mr-3 rounded-md p-1.5 text-neutral-500 hover:bg-white/10 hover:text-white"
            title="Report this song"
            aria-label="Report this song"
            onclick={() => (reporting = entry)}
          >
            <Flag class="size-3.5" />
          </button>
        {/if}
        </div>
      {/each}
      {#if hasMore}
        <div bind:this={sentinelEl} class="flex items-center justify-between px-5 py-3 text-xs text-neutral-500">
          <span>Showing {visibleMatches.length.toLocaleString()} of {matches.length.toLocaleString()}</span>
          <button
            type="button"
            class="rounded-md border border-white/10 px-2.5 py-1 text-neutral-300 hover:border-white/30 hover:text-white"
            onclick={loadMore}
          >
            Load more
          </button>
        </div>
      {/if}
    </div>
  </section>

  <aside class="flex min-h-0 flex-col gap-4 overflow-y-auto p-5">
    {#if song}
      <div class="flex gap-4">
        {#if song.art && brokenArt !== song.id}
          <img
            src={art(song.id)}
            alt=""
            class="size-24 shrink-0 rounded-lg object-cover"
            onerror={() => (brokenArt = song.id)}
          />
        {:else}
          <div
            class="flex size-24 shrink-0 items-center justify-center rounded-lg border border-primary/20 bg-gradient-to-br from-primary/20 to-black"
          >
            <Music class="size-9 text-primary/80" />
          </div>
        {/if}
        <div class="min-w-0">
          <div class="text-xs tracking-wider text-neutral-500 uppercase">
            {busy ? 'Now playing' : `Picked by ${room.picked_by ?? 'someone'}`}
          </div>
          <div class="text-lg leading-tight font-bold">{song.name}</div>
          <div class="text-sm text-neutral-400">{song.artist}</div>
          <div class="mt-1 text-xs text-neutral-500">
            {formatLength(song.length_ms)}{song.charter ? ` / charted by ${song.charter}` : ''}
          </div>
          {#if uploader(song)}
            <div class="mt-1 flex items-center gap-1 text-xs text-neutral-500">
              {#if song.official}<BadgeCheck class="size-3.5 text-primary" />{/if}
              {uploader(song)}
            </div>
          {/if}
          {#if !busy}
            <button
              type="button"
              class="mt-2 inline-flex items-center gap-1.5 rounded-md border border-white/10 px-2 py-0.5 text-[11px] text-neutral-300 transition-colors hover:border-white/30 hover:text-white"
              onclick={togglePreview}
            >
              {#if previewMuted}
                <VolumeX class="size-3 text-neutral-500" /> Preview muted
              {:else if previewState === 'loading'}
                <Volume2 class="size-3 animate-pulse text-primary" /> Loading preview...
              {:else if previewState === 'playing'}
                <Volume2 class="size-3 text-primary" /> Previewing middle
              {:else}
                <Volume2 class="size-3 text-neutral-400" /> Preview song
              {/if}
            </button>
          {/if}
        </div>
      </div>

      {#if song.source === 'upload' && !busy}
        <div class="flex gap-1.5">
          {#if mine(song)}
            <button
              class="flex items-center gap-1.5 rounded-lg border border-white/10 px-3 py-1 text-xs text-neutral-300 hover:border-white/30"
              onclick={() => remove(song)}
            >
              <Trash2 class="size-3.5" />
              {confirmDelete === song.id ? 'Delete it for good' : 'Delete this song'}
            </button>
          {:else}
            <button
              class="flex items-center gap-1.5 rounded-lg border border-white/10 px-3 py-1 text-xs text-neutral-300 hover:border-white/30"
              onclick={() => (reporting = song)}
            >
              <Flag class="size-3.5" /> Report
            </button>
          {/if}
        </div>
      {/if}

      {#if !busy}
        <div class="space-y-2">
          <div class="text-xs font-semibold tracking-wider text-neutral-500 uppercase">Your part</div>
          <div class="flex flex-wrap gap-1.5">
            {#each song.parts as part (part.instrument)}
              {@const Icon = ICONS[part.instrument]}
              <button
                class="flex items-center gap-1.5 rounded-lg border px-3 py-1.5 text-sm transition-colors {me?.part?.instrument ===
                part.instrument
                  ? 'border-primary bg-primary/15'
                  : 'border-white/10 hover:border-white/30'}"
                onclick={() => choose(part.instrument)}
              >
                <Icon class="size-4" />
                {INSTRUMENT_LABELS[part.instrument]}
              </button>
            {/each}
            <button
              class="rounded-lg border px-3 py-1.5 text-sm transition-colors {!me?.part
                ? 'border-white/40 bg-white/10'
                : 'border-white/10 text-neutral-400 hover:border-white/30'}"
              onclick={() => choose(null)}
            >
              Watch
            </button>
          </div>
          {#if me?.part}
            <div class="flex gap-1.5">
              {#each DIFFICULTIES as difficulty (difficulty)}
                <button
                  class="flex-1 rounded-lg border px-2 py-1 text-xs capitalize transition-colors {me.part.difficulty === difficulty
                    ? 'border-primary bg-primary/15'
                    : 'border-white/10 text-neutral-400 hover:border-white/30'}"
                  onclick={() => choose(me.part!.instrument, difficulty)}
                >
                  {difficulty}
                </button>
              {/each}
            </div>
              {#if myBest}
                <div class="flex items-center gap-1.5 text-xs text-neutral-400">
                  Your best on this part: <span class="font-mono text-white">{myBest.score.toLocaleString()}</span>
                  <Stars stars={myBest.stars} />
                  {#if myBest.full_combo}<FullCombo />{/if}
                </div>
              {/if}
              {#if showPrimarySourcePicker}
                <label class="flex items-center justify-between gap-2 text-xs text-neutral-400">
                  <span>Your input</span>
                  <select
                    class="max-w-[200px] rounded-md border border-white/10 bg-black/60 px-2 py-1 text-xs text-white outline-none"
                    value={sourceKey(conn.localBand.primarySource)}
                    onchange={(e) => {
                      conn.localBand = {
                        ...conn.localBand,
                        primarySource: parseSourceKey((e.currentTarget as HTMLSelectElement).value),
                      };
                    }}
                  >
                    <option value="any">Any input</option>
                    <option value="keyboard">Keyboard</option>
                    {#each detectedPads as pad (`${pad.occurrence}:${pad.id}`)}
                      <option value={`pad:${pad.occurrence}:${pad.id}`}>{pad.label}</option>
                    {/each}
                  </select>
                </label>
              {/if}

              <div class="space-y-2 rounded-xl border border-white/10 bg-white/[0.03] p-3">
                <div class="flex items-center justify-between gap-2">
                  <div class="flex items-center gap-1.5 text-xs font-semibold tracking-wider text-neutral-400 uppercase">
                    <Users class="size-3.5 text-primary" />
                    Local band ({localSlots.instruments.length}/4{localSlots.vocalist ? ' + mic' : ''})
                  </div>
                  <div class="flex items-center gap-1.5">
                    {#if canAddLocalInstrument}
                      <button
                        type="button"
                        class="inline-flex items-center gap-1 rounded-md border border-white/15 px-2 py-0.5 text-[11px] font-medium text-neutral-200 hover:border-primary/60 hover:text-primary"
                        onclick={addLocalPlayer}
                      >
                        <Plus class="size-3" /> Player
                      </button>
                    {/if}
                    {#if songCanSing && me.part.instrument !== 'vocals'}
                      <button
                        type="button"
                        class="inline-flex items-center gap-1 rounded-md border px-2 py-0.5 text-[11px] font-medium transition-colors {conn.localBand.vocalist.enabled
                          ? 'border-primary/60 bg-primary/15 text-primary'
                          : 'border-white/15 text-neutral-200 hover:border-primary/60 hover:text-primary'}"
                        onclick={toggleLocalVocals}
                      >
                        <Mic class="size-3" /> {conn.localBand.vocalist.enabled ? 'Vocals on' : '+ Vocals'}
                      </button>
                    {/if}
                  </div>
                </div>

                {#if conn.localBand.extras.length === 0 && !conn.localBand.vocalist.enabled}
                  <p class="text-[11px] leading-relaxed text-neutral-500">
                    Play solo or add up to 4 local instruments and 1 vocalist on this screen.
                  </p>
                {/if}

                {#each conn.localBand.extras as member (member.id)}
                  {@const supported = songBandInsts.includes(member.instrument)}
                  <div class="space-y-1.5 rounded-lg border border-white/10 bg-black/35 p-2 text-xs">
                    <div class="flex items-center gap-1.5">
                      <span class="font-semibold text-white">{member.name}</span>
                      {#if !supported}
                        <span class="text-[10px] text-amber-400">(no {INSTRUMENT_LABELS[member.instrument]} on this song)</span>
                      {/if}
                      <button
                        type="button"
                        class="ml-auto rounded p-0.5 text-neutral-500 hover:bg-white/10 hover:text-white"
                        aria-label="Remove {member.name}"
                        onclick={() => removeLocalPlayer(member.id)}
                      >
                        <X class="size-3.5" />
                      </button>
                    </div>
                    <div class="grid grid-cols-2 gap-1.5">
                      <select
                        class="rounded-md border border-white/10 bg-black/60 px-2 py-1 text-xs text-white outline-none"
                        value={member.instrument}
                        onchange={(e) =>
                          updateLocalPlayer(member.id, {
                            instrument: (e.currentTarget as HTMLSelectElement).value as BandInstrument,
                          })}
                      >
                        {#each songBandInsts as inst (inst)}
                          <option value={inst}>{INSTRUMENT_LABELS[inst]}</option>
                        {/each}
                      </select>
                      <select
                        class="rounded-md border border-white/10 bg-black/60 px-2 py-1 text-xs capitalize text-white outline-none"
                        value={member.difficulty}
                        onchange={(e) =>
                          updateLocalPlayer(member.id, {
                            difficulty: (e.currentTarget as HTMLSelectElement).value as Difficulty,
                          })}
                      >
                        {#each DIFFICULTIES as diff (diff)}
                          <option value={diff}>{diff}</option>
                        {/each}
                      </select>
                    </div>
                    <select
                      class="w-full rounded-md border border-white/10 bg-black/60 px-2 py-1 text-xs text-neutral-200 outline-none"
                      value={sourceKey(member.source)}
                      onchange={(e) =>
                        updateLocalPlayer(member.id, {
                          sourceKeyVal: (e.currentTarget as HTMLSelectElement).value,
                        })}
                    >
                      <option value="keyboard">Keyboard</option>
                      {#each detectedPads as pad (`${pad.occurrence}:${pad.id}`)}
                        <option value={`pad:${pad.occurrence}:${pad.id}`}>{pad.label}</option>
                      {/each}
                      {#if member.source.kind === 'pad' && !detectedPads.some((p) => p.id === member.source.id && p.occurrence === (member.source.occurrence ?? 0))}
                        <option value={sourceKey(member.source)}>{member.source.id} (disconnected)</option>
                      {/if}
                      <option value="any">Any input</option>
                    </select>
                  </div>
                {/each}

                {#if conn.localBand.vocalist.enabled && songCanSing && me.part.instrument !== 'vocals'}
                  <div class="flex items-center justify-between gap-2 rounded-lg border border-primary/25 bg-primary/5 px-2.5 py-1.5 text-xs">
                    <div class="flex items-center gap-1.5 font-semibold text-white">
                      <Mic class="size-3.5 text-primary" /> Vocals (Mic)
                    </div>
                    <select
                      class="rounded-md border border-white/10 bg-black/60 px-2 py-0.5 text-xs capitalize text-white outline-none"
                      value={conn.localBand.vocalist.difficulty}
                      onchange={(e) => setLocalVocalDifficulty((e.currentTarget as HTMLSelectElement).value as Difficulty)}
                    >
                      {#each DIFFICULTIES as diff (diff)}
                        <option value={diff}>{diff}</option>
                      {/each}
                    </select>
                  </div>
                {/if}
              </div>

              <button
                class="flex w-full items-center justify-center gap-2 rounded-lg py-2.5 text-sm font-bold transition-colors {me.ready
                  ? 'bg-secondary text-primary hover:bg-secondary/80'
                  : 'bg-primary text-primary-foreground hover:bg-primary/90'}"
                onclick={toggleReady}
              >
                {#if me.ready}<Check class="size-4" /> Ready{:else}I'm ready{/if}
              </button>
          {/if}
        </div>
      {/if}
    {:else}
      <div class="rounded-lg border border-dashed border-white/15 p-6 text-center text-sm text-neutral-400">
        Pick a song from the list. Anyone in the lobby can choose.
      </div>
    {/if}

    {#if song && me?.part}
      <Scores {conn} {song} part={me.part} />
    {/if}

    {#if busy && room.host === conn.conn}
      <button
        class="flex w-full items-center justify-center gap-2 rounded-lg border border-white/10 py-2 text-sm hover:border-white/30"
        onclick={() => conn.send({ type: 'stop' })}
      >
        <X class="size-4" /> Exit song
      </button>
    {/if}

    <BandList {conn} live={busy} />

    <div class="mt-auto space-y-2 border-t border-white/10 pt-4">
      <div class="flex gap-2">
        <button
          class="flex flex-1 items-center justify-center gap-2 rounded-lg border border-white/10 py-2 text-sm hover:border-white/30"
          onclick={onSetup}
        >
          <Gamepad2 class="size-4" /> Controller and calibration
        </button>
        <button
          class="flex items-center justify-center gap-2 rounded-lg border border-white/10 px-3 py-2 text-sm hover:border-white/30"
          onclick={() => (bestsOpen = true)}
        >
          <Trophy class="size-4" /> My best
        </button>
      </div>
      <p class="text-xs leading-relaxed text-neutral-500">
        Plug in a guitar or drum kit, or play on the keyboard{firstBinding?.kind === 'key' ? ` (${layoutHint === 'drums' ? 'Space, J, K, L, ;' : 'A S D F G to fret, arrows or Enter to strum'})` : ''}.
        Headphones help: your mic would pick up the song.
        {#if conn.rtt !== null}<span class="font-mono">Ping {conn.rtt} ms.</span>{/if}
      </p>
    </div>
  </aside>
</div>

{#if uploading}
  <Upload {conn} onClose={() => (uploading = false)} onUploaded={onCatalogChange} />
{/if}
{#if bestsOpen}
  <MyBests {conn} {catalog} onClose={() => (bestsOpen = false)} />
{/if}
{#if reporting}
  <Report {conn} song={reporting} onClose={() => (reporting = null)} />
{/if}
