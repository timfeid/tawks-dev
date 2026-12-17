<script lang="ts">
  import { Flame, Navigation, Siren, Timer } from '@lucide/svelte';
  import { carLine } from '../../heist/condition';
  import type { HeistHud } from '../../heist/heistGame';
  import { heistKeys, keyOf } from '../../lib/controls.svelte';
  import type { Press } from '../../lib/input';
  import type { DriveConnection } from '../../lib/net.svelte';
  import type { HeistView } from '../../heist/protocol';

  let { conn, view, hud, units, touch = false, onpress }: { conn: DriveConnection; view: HeistView; hud: HeistHud; units: 'mph' | 'kmh'; touch?: boolean; onpress: (press: Press) => void } = $props();

  const role = $derived(view.me?.role);
  const left = $derived(view.phase.phase === 'running' ? view.phase.left : 0);
  const clock = $derived(`${Math.floor(left / 60)}:${String(Math.floor(left % 60)).padStart(2, '0')}`);
  const perSecond = $derived(units === 'mph' ? 2.23694 : 3.6);
  const speed = $derived(Math.round(Math.abs(hud.speed) * perSecond));
  /** Signs come in fives. Heat only builds a fifth over the limit, which is when the number turns. */
  const limit = $derived(role === 'thief' && view.limit ? Math.round((view.limit * perSecond) / 5) * 5 : null);
  const speeding = $derived(role === 'thief' && !!view.limit && Math.abs(hud.speed) > view.limit * 1.2);
  const spikes = $derived(view.spikes_left ?? null);
  const heat = $derived(Math.round(view.heat ?? 0));
  const mine = $derived(view.vehicles.find((v) => v.driver === conn.me || v.riders.includes(conn.me ?? '')));
  const condition = $derived(mine ? carLine(mine, units) : null);
  const RADIO = ['Need backup', 'In pursuit', 'Lost visual', 'Suspect on foot', 'Spikes set'];
</script>

<div class="top">
  <div class="chip clock"><Timer size={16} /> {clock}</div>
  {#if role === 'thief' && view.contract}
    <div class="chip contract" title="The buyer's order">{view.contract.text}</div>
    <div class="chip heat" class:hot={heat >= 45} title="Heat is how much the car stands out. Past 45, police who see it give chase"><Flame size={16} /> Heat {heat}{#if view.heat_why}<em>{view.heat_why}</em>{/if}</div>
    {#if view.reported}<div class="chip warn">Reported stolen</div>{/if}
  {:else if role === 'cop'}
    <div class="chip wanted">{view.wanted ? `Wanted: ${view.wanted}` : 'No stolen car reported yet'}</div>
  {/if}
  {#if view.pursuit === 'pursuit'}<div class="chip chase"><Siren size={16} /> Pursuit</div>
  {:else if view.pursuit === 'search'}<div class="chip search">Police searching</div>{/if}
  {#if hud.objective}
    <div class="objective" class:police={role === 'cop'}>
      <Navigation size={15} />
      <span>{hud.objective.text}</span>
      {#if hud.distance !== null}<em>{hud.distance >= 1000 ? `${(hud.distance / 1000).toFixed(1)} km` : `${Math.round(hud.distance / 10) * 10} m`}</em>{/if}
    </div>
  {/if}
</div>

<div class="bottom" class:touch>
  {#if hud.prompt}<div class="chip prompt">{#if keyOf(heistKeys, 'interact')}<kbd>{keyOf(heistKeys, 'interact')}</kbd>{/if} {hud.prompt}</div>{/if}
  {#if hud.inspect}<div class="chip inspect" class:match={hud.inspect.matches}>{hud.inspect.text}</div>{/if}
  {#if hud.mode === 'drive' || hud.mode === 'ride'}
    <div class="speed panel"><span class:over={speeding}>{speed}</span> {units === 'mph' ? 'mph' : 'km/h'}{#if limit !== null}<small class:over={speeding}>limit {limit}</small>{/if}</div>
    {#if hud.street}<div class="sign">{hud.street}</div>{/if}
  {/if}
  {#if mine}
    <div class="chip damage" class:urgent={condition?.urgent} title="The car's condition">{condition?.text}</div>
  {/if}
</div>

{#if role === 'cop'}
  <div class="cop panel">
    <button class="ghost small" class:lit={mine?.siren} disabled={hud.mode !== 'drive'} onclick={() => onpress('siren')}>{#if keyOf(heistKeys, 'siren')}<kbd>{keyOf(heistKeys, 'siren')}</kbd>{/if} Siren</button>
    <button class="ghost small" class:lit={hud.mode === 'foot' ? hud.torch : mine?.spotlight} onclick={() => onpress('torch')}>{#if keyOf(heistKeys, 'torch')}<kbd>{keyOf(heistKeys, 'torch')}</kbd>{/if} {hud.mode === 'foot' ? 'Flashlight' : 'Spotlight'}</button>
    <button class="ghost small" disabled={spikes === 0} onclick={() => onpress('spike')}>{#if keyOf(heistKeys, 'spike')}<kbd>{keyOf(heistKeys, 'spike')}</kbd>{/if} Spikes{#if spikes !== null}<em>{spikes} left</em>{/if}</button>
    <div class="radio">
      {#each RADIO as text}<button class="ghost tiny" onclick={() => conn.heistSend({ op: 'ping', kind: 'radio', x: hud.x, z: hud.z, text })}>{text}</button>{/each}
    </div>
  </div>
{:else if role === 'thief'}
  <div class="crew panel">
    <button class="ghost tiny" onclick={() => conn.heistSend({ op: 'ping', kind: 'pickup', x: hud.x, z: hud.z, text: 'Pick me up here' })}>Call the car here</button>
    <button class="ghost tiny" onclick={() => conn.heistSend({ op: 'ping', kind: 'danger', x: hud.x, z: hud.z, text: 'Cops here' })}>Warn the crew</button>
  </div>
{/if}

<style>
  .top {
    position: absolute;
    top: calc(14px + env(safe-area-inset-top));
    left: 50%;
    transform: translateX(-50%);
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
    justify-content: center;
    max-width: calc(100% - 520px);
    z-index: 5;
    pointer-events: none;
  }
  .contract {
    color: var(--signal);
  }
  .objective {
    flex-basis: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    margin: 2px auto 0;
    padding: 7px 14px;
    max-width: 560px;
    border-radius: var(--radius-small);
    background: rgba(5, 8, 12, 0.84);
    border: 1px solid rgba(255, 181, 71, 0.5);
    border-left: 4px solid var(--signal);
    color: var(--text);
    font-size: 15px;
    font-weight: 700;
    text-shadow: 0 1px 2px #000;
  }
  .objective :global(svg) {
    flex: none;
    color: var(--signal);
  }
  .objective em {
    font-style: normal;
    font-weight: 600;
    color: var(--signal);
    white-space: nowrap;
  }
  .objective.police {
    border-color: rgba(77, 141, 255, 0.55);
    border-left-color: #4d8dff;
  }
  .objective.police :global(svg),
  .objective.police em {
    color: #8fb6ff;
  }
  .damage {
    height: auto;
    min-height: var(--control);
    padding-block: 4px;
    white-space: normal;
    text-align: center;
  }
  .damage.urgent {
    color: #ff7a5a;
    border-color: #ff7a5a;
  }
  .heat em {
    font-style: normal;
    font-weight: 600;
    color: #ff7a5a;
  }
  .speed small {
    margin-left: 8px;
    padding-left: 8px;
    border-left: 1px solid var(--line-strong);
    font-size: 12px;
    color: var(--text-faint);
  }
  .speed .over {
    color: #ff7a5a;
  }
  .cop em {
    margin-left: auto;
    font-style: normal;
    font-size: 12px;
    color: var(--text-faint);
  }
  .cop .lit {
    border-color: #5a8cff;
    color: #9bbcff;
  }
  .cop button:disabled {
    opacity: 0.45;
  }
  .heat.hot,
  .warn {
    color: #ff7a5a;
    border-color: #ff7a5a;
  }
  .chase {
    color: #fff;
    background: rgba(200, 30, 30, 0.75);
    border-color: #ff5b4a;
    animation: pulse 0.6s infinite alternate;
  }
  @keyframes pulse {
    to {
      background: rgba(30, 60, 200, 0.75);
    }
  }
  .search {
    color: #ffd24a;
  }
  .wanted {
    color: #9bbcff;
  }
  .bottom {
    position: absolute;
    left: 50%;
    bottom: calc(18px + env(safe-area-inset-bottom));
    transform: translateX(-50%);
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    justify-content: center;
    max-width: calc(100% - 32px);
    z-index: 5;
  }
  .bottom.touch {
    bottom: calc(128px + env(safe-area-inset-bottom));
  }
  kbd {
    font-family: ui-monospace, monospace;
    font-size: 12px;
    padding: 1px 6px;
    border: 1px solid var(--line-strong);
    border-radius: 4px;
  }
  .inspect.match {
    color: var(--go);
    border-color: var(--go);
  }
  .speed {
    padding: 4px 12px;
    font-size: 13px;
    color: var(--text-dim);
  }
  .speed span {
    font-family: var(--font-sign);
    font-size: 26px;
    color: var(--text);
  }
  .sign {
    padding: 6px 14px;
    border-radius: 8px;
    background: var(--sign);
    border: 2px solid rgba(255, 255, 255, 0.85);
    font-family: var(--font-sign);
    font-size: 19px;
    max-width: min(380px, 50vw);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .cop,
  .crew {
    position: absolute;
    left: 16px;
    bottom: calc(70px + env(safe-area-inset-bottom));
    padding: 10px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    width: 200px;
    z-index: 5;
  }
  .small {
    height: 32px;
    font-size: 13px;
    display: flex;
    gap: 6px;
    align-items: center;
  }
  .tiny {
    height: 28px;
    font-size: 12px;
    padding: 0 8px;
  }
  .radio {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  @media (min-width: 641px) {
    .bottom {
      max-width: calc(100% - 464px);
    }
  }
  @media (max-width: 640px) {
    .top {
      max-width: calc(100% - 140px);
      left: 12px;
      transform: none;
      justify-content: flex-start;
      top: calc(64px + env(safe-area-inset-top));
    }
    .top :global(.chip) {
      height: auto;
      min-height: var(--control);
      padding-block: 4px;
      white-space: normal;
    }
    .cop,
    .crew {
      left: auto;
      right: 10px;
      bottom: auto;
      top: calc(222px + env(safe-area-inset-top));
      width: 116px;
      padding: 6px;
    }
    .cop .small {
      height: 30px;
      font-size: 12px;
    }
  }
</style>
