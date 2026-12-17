<script lang="ts">
  import { getContext, onMount, untrack } from 'svelte';
  import * as THREE from 'three';
  import { OrbitControls } from 'three/examples/jsm/controls/OrbitControls.js';
  import { OutputPass } from 'three/examples/jsm/postprocessing/OutputPass.js';
  import type { WorkflowResource } from '@tawks/workflow-types';
  import type { WorkflowStateProvider } from '@tawks/workflow-ui/workflow';
  import { submitServerAction } from '@tawks/workflow-ui/components/workflow';
  import { SceneManager } from './battlefield/engine/SceneManager';
  import { TracklinesBoard } from './tracklines/board';
  import TracklinesHud from './tracklines/hud.svelte';
  import { MAP_HEIGHT, MAP_WIDTH } from './tracklines/geography';
  import { Intro, introSeen, rememberIntro } from './tracklines/intro';
  import { PLAYER_HEX } from './tracklines/symbols';
  import { TracklinesSfx } from './tracklines/sfx';
  import type { Act, Game, LogLine } from './tracklines/types';

  let { workflow }: { workflow: WorkflowResource } = $props();
  const provider = getContext<WorkflowStateProvider>('workflow-provider');

  // ---- the table: the server's game, or the intro's --------------------------

  // A view cached from before a deploy has another shape; the heartbeat replaces it.
  const current = (value: unknown): value is Game => !!value && Array.isArray((value as Game).market) && !!(value as Game).viewer?.projection;
  let server = $derived.by(() => {
    const value = workflow?.responses?.game;
    return current(value) ? value : null;
  });
  let intro = $state.raw<Intro | null>(null);
  let introVersion = $state(0);
  let game = $derived.by(() => {
    void introVersion;
    return intro ? intro.view() : server;
  });
  let introStep = $derived.by(() => {
    void introVersion;
    return intro ? { ...intro.step, ...intro.progress, nudge: intro.nudge } : null;
  });
  let viewer = $derived(game?.viewer ?? null);
  let players = $derived(game?.players ?? []);
  const playerSeat = (id: string | null | undefined) => players.find((p) => p.id === id)?.seat ?? -1;
  const playerColor = (id: string | null | undefined) => {
    const seat = playerSeat(id);
    return seat >= 0 ? PLAYER_HEX[seat % PLAYER_HEX.length] : '#94a3b8';
  };

  function send(action: string, payload: Record<string, any> = {}) {
    if (!workflow?.instance_id) return;
    const lobbyId = workflow?.responses?.lobby_id;
    void submitServerAction(provider, workflow.instance_id, { ...payload, lobby_id: lobbyId ?? null }, `games.tracklines.${action}`);
  }

  function act(action: Act) {
    notice = null;
    if (action.kind === 'claim_route') selected = null;
    if (intro) {
      intro.act(action);
      return;
    }
    const { kind, ...payload } = action;
    send(kind, payload);
  }

  // Asking for the view keeps this player's seat mapped to this page, and catches up a view that
  // went missing on the way here. During a game a missed view is a missed turn, so ask more often.
  let instanceId = $derived(workflow?.instance_id ?? null);
  let playing = $derived(server?.stage === 'playing');
  $effect(() => {
    if (!instanceId) return;
    untrack(() => send('view'));
    const interval = setInterval(() => send('view'), playing ? 10000 : 20000);
    return () => clearInterval(interval);
  });

  // ---- the intro ---------------------------------------------------------------

  let me = $derived(server?.viewer.id ?? null);
  let introOffered = $state(false);
  let offerChecked = false;
  let notice = $state<{ id: number; text: string } | null>(null);
  let noticeTimer: ReturnType<typeof setTimeout> | undefined;
  function say(text: string) {
    notice = { id: (notice?.id ?? 0) + 1, text };
    clearTimeout(noticeTimer);
    noticeTimer = setTimeout(() => (notice = null), 7000);
  }

  $effect(() => {
    if (!server || !me || offerChecked) return;
    offerChecked = true;
    const inGame = server.stage === 'playing' && server.viewer.seated;
    if (!inGame && !introSeen(me)) introOffered = true;
  });

  function startIntro() {
    if (!server || !me) return;
    introOffered = false;
    helpOpen = false;
    selected = null;
    focusTicket = null;
    intro = new Intro({ cities: server.cities, routes: server.routes }, { id: me, name: 'You' }, () => (introVersion += 1));
    introVersion += 1;
    resetCamera();
  }

  function leaveIntro(how: 'done' | 'skipped' | null) {
    intro?.stop();
    intro = null;
    introOffered = false;
    selected = null;
    focusTicket = null;
    if (how && me) rememberIntro(me, how);
  }

  // The real game never waits on the intro: once it starts with this player in it, the intro steps aside.
  $effect(() => {
    if (intro && server?.stage === 'playing' && server.viewer.seated) {
      leaveIntro(null);
      say('Your game has started. The intro is under How to play whenever you want it.');
    }
  });

  // ---- selection, tickets, hints ----------------------------------------------

  let selected = $state<number | null>(null);
  let hovered = $state<number | null>(null);
  let focusTicket = $state<number | null>(null);
  let helpOpen = $state(false);
  // Suggestions are on for the intro and a first game, then off unless the player turns them on.
  let hintChoice = $state<boolean | null>(null);
  let gamesPlayed = $state(0);
  let hintsOn = $derived(!!intro || (hintChoice ?? gamesPlayed < 1));
  let gamepadOn = $state(false);
  let popover = $state<{ x: number; y: number } | null>(null);
  let insets = $state({ top: 0, bottom: 0 });
  let framedInsets = { top: 0, bottom: 0 };
  let refit = () => {};

  function toggleHints() {
    hintChoice = !hintsOn;
    try {
      if (me) localStorage.setItem(`tracklines.hints.${me}`, hintChoice ? 'on' : 'off');
    } catch {
      // The choice then lasts for this visit only.
    }
  }

  let hintsLoadedFor = '';
  $effect(() => {
    if (!me || hintsLoadedFor === me) return;
    hintsLoadedFor = me;
    try {
      const saved = localStorage.getItem(`tracklines.hints.${me}`);
      hintChoice = saved === null ? null : saved === 'on';
      gamesPlayed = Number(localStorage.getItem(`tracklines.played.${me}`) ?? 0) || 0;
    } catch {
      hintChoice = null;
    }
  });

  // A game counts once it is seen to end with this player seated.
  let sawPlaying = false;
  $effect(() => {
    if (!server || !me || !server.viewer.seated) return;
    if (server.stage === 'playing') sawPlaying = true;
    if (server.stage !== 'finished' || !sawPlaying) return;
    sawPlaying = false;
    untrack(() => {
      gamesPlayed += 1;
      try {
        localStorage.setItem(`tracklines.played.${me}`, String(gamesPlayed));
      } catch {
        // Counted for this visit only.
      }
    });
  });

  function showTicket(id: number | null) {
    focusTicket = id;
    if (id !== null) intro?.ticketShown();
  }

  let buildable = $derived(new Set(viewer?.can_build ? viewer.offers.filter((o) => o.payments.length).map((o) => o.route) : []));
  let ticketPath = $derived.by(() => {
    if (!viewer || focusTicket === null) return new Set<number>();
    const ticket = [...viewer.tickets, ...viewer.ticket_offer].find((t) => t.id === focusTicket);
    return new Set(ticket?.path ?? []);
  });
  let suggestedRoute = $derived(
    hintsOn && viewer?.is_active && viewer.suggestion && 'route' in viewer.suggestion ? viewer.suggestion.route : null,
  );
  let pins = $derived.by(() => {
    if (!viewer) return [];
    const open = viewer.tickets.flatMap((t, i) => (t.done && t.id !== focusTicket ? [] : [t.from, t.to].map((city) => ({ city, letter: String.fromCharCode(65 + i), focus: t.id === focusTicket }))));
    const offered = viewer.ticket_offer.flatMap((t, i) => [t.from, t.to].map((city) => ({ city, letter: String(i + 1), focus: t.id === focusTicket })));
    return [...open, ...offered];
  });

  $effect(() => {
    // A route that was taken, or a ticket that left the hand, drops out of focus.
    if (selected !== null && !game?.routes.some((r) => r.id === selected)) selected = null;
    if (focusTicket !== null && viewer && ![...viewer.tickets, ...viewer.ticket_offer].some((t) => t.id === focusTicket)) focusTicket = null;
  });

  let refusalShown = -1;
  $effect(() => {
    const refusal = server?.viewer.refusal;
    if (!refusal || intro || refusal.seq === refusalShown) return;
    refusalShown = refusal.seq;
    untrack(() => {
      say(refusal.text);
      sfx?.blocked();
    });
  });

  // ---- sound ---------------------------------------------------------------------

  let sfx: TracklinesSfx | null = null;
  let muted = $state(false);
  function toggleMuted() {
    muted = !muted;
    sfx?.setMuted(muted);
  }

  function soundFor(line: LogLine) {
    if (!sfx || !game) return;
    const mine = 'player' in line && line.player === game.viewer.id;
    if (line.kind === 'took_card') sfx.draw(mine);
    else if (line.kind === 'took_tickets') sfx.tickets(mine);
    else if (line.kind === 'built') sfx.claim(game.routes.find((r) => r.id === line.route)?.length ?? 2, mine);
    else if (line.kind === 'rights') sfx.rights();
    else if (line.kind === 'washout') sfx.washout();
    else if (line.kind === 'last_round') sfx.lastRound();
    else if (line.kind === 'finished') sfx.finished(line.winner === game.viewer.id);
  }

  let wasActive = false;
  $effect(() => {
    const active = game?.stage === 'playing' && !!game.viewer.is_active;
    if (active && !wasActive) untrack(() => sfx?.turn());
    wasActive = active;
  });

  let doneTickets: Set<number> | null = null;
  let doneFor = '';
  $effect(() => {
    const tickets = game?.viewer.tickets ?? [];
    const key = intro ? 'intro' : `${workflow?.instance_id}:${game?.viewer.id}`;
    const done = new Set(tickets.filter((t) => t.done).map((t) => t.id));
    untrack(() => {
      if (doneTickets && key === doneFor && [...done].some((id) => !doneTickets!.has(id))) sfx?.ticketDone();
      doneTickets = done;
      doneFor = key;
    });
  });

  // ---- what just happened --------------------------------------------------------

  let ticker = $state<(LogLine & { at: number })[]>([]);
  let fresh = $state<Set<number>>(new Set());
  let logKey = '';
  let seenSeq = -1;
  $effect(() => {
    const log = game?.log ?? [];
    const key = intro ? 'intro' : `${workflow?.instance_id}:${game?.stage}`;
    untrack(() => {
      const last = log.length ? log[log.length - 1].seq : -1;
      if (key !== logKey || last < seenSeq) {
        // Another game, or a table opened mid-game: start from here rather than replay its history.
        logKey = key;
        seenSeq = intro ? -1 : last;
        ticker = [];
        if (!intro) return;
      }
      const lines = log.filter((line) => line.seq > seenSeq);
      if (!lines.length) return;
      seenSeq = last;
      const now = performance.now();
      ticker = [...ticker, ...lines.map((line) => ({ ...line, at: now }))].slice(-4);
      lines.forEach(soundFor);
      const built = lines.flatMap((line) => (line.kind === 'built' ? [line.route] : []));
      if (built.length) {
        fresh = new Set([...fresh, ...built]);
        setTimeout(() => {
          const next = new Set(fresh);
          built.forEach((id) => next.delete(id));
          fresh = next;
        }, 2600);
      }
    });
  });
  $effect(() => {
    if (!ticker.length) return;
    const timer = setInterval(() => {
      const cutoff = performance.now() - 9000;
      if (ticker.some((line) => line.at < cutoff)) ticker = ticker.filter((line) => line.at >= cutoff);
    }, 1000);
    return () => clearInterval(timer);
  });

  // ---- 3D board ------------------------------------------------------------------

  let canvas: HTMLCanvasElement;
  let container: HTMLDivElement;
  let viewport: HTMLDivElement;
  let sceneManager: SceneManager | null = null;
  let board: TracklinesBoard | null = null;
  let sceneReady = $state(false);
  let trainsPaused = false;
  let nativeFullscreen = $state(false);
  let expanded = $state(false);
  let fullscreen = $derived(nativeFullscreen || expanded);
  let resetCamera = () => {};
  let zoomMap = (_factor: number) => {};
  let panMap = (_x: number, _z: number) => {};
  let motionTime = 0;
  let boardBuiltFor = '';

  async function toggleFullscreen() {
    if (nativeFullscreen) {
      await document.exitFullscreen();
    } else if (expanded) {
      expanded = false;
    } else {
      try {
        await container.requestFullscreen();
      } catch {
        // Browsers without the Fullscreen API can still fill the app viewport.
        expanded = true;
      }
    }
  }

  $effect(() => {
    if (!expanded) return;
    const previous = document.body.style.overflow;
    document.body.style.overflow = 'hidden';
    return () => { document.body.style.overflow = previous; };
  });

  $effect(() => {
    if (!game || !sceneReady || !sceneManager) return;
    const key = game.cities.map((c) => `${c.id}${c.in_play}`).join() + game.routes.map((r) => `${r.id}${r.color}${r.length}${r.in_play}`).join();
    if (!board || boardBuiltFor !== key) {
      board?.dispose();
      board = new TracklinesBoard(game.cities, game.routes, game.west_edge);
      sceneManager.scene.add(board.group);
      sceneManager.renderer.shadowMap.needsUpdate = true;
      boardBuiltFor = key;
      resetCamera();
    }
    board.paint({
      routes: game.routes, playerColor, playerSeat, buildable, selected, hovered, ticketPath,
      suggested: suggestedRoute, fresh, pins,
    });
    board.animate(motionTime);
  });

  $effect(() => {
    // The coach changes height from step to step; only ever make more room for it, so the map does not bob.
    const top = intro ? Math.max(framedInsets.top, insets.top) : insets.top;
    if (top === framedInsets.top && insets.bottom === framedInsets.bottom) return;
    framedInsets = { top, bottom: insets.bottom };
    refit();
  });

  // ---- keyboard and controller ---------------------------------------------------

  function cycleRoute(step: number) {
    if (!game || !viewer) return;
    const open = viewer.offers.filter((o) => o.payments.length).map((o) => o.route);
    const pool = open.length ? open : viewer.offers.map((o) => o.route);
    if (!pool.length) return;
    const at = selected === null ? -1 : pool.indexOf(selected);
    selected = pool[(at + step + pool.length) % pool.length] ?? pool[0];
  }

  function moveFocus(step: number) {
    const stops = [...container.querySelectorAll<HTMLElement>('[data-nav]:not([disabled])')].filter((el) => el.offsetParent !== null);
    if (!stops.length) return;
    const at = stops.indexOf(document.activeElement as HTMLElement);
    stops[(at + step + stops.length) % stops.length]?.focus();
  }

  function drawFromKey(slot: number | null) {
    if (!game || !viewer?.cards_to_take) return;
    if (slot !== null && slot >= game.market.length) return;
    act({ kind: 'draw_card', slot });
  }

  function onKey(event: KeyboardEvent) {
    const target = event.target as HTMLElement;
    if (target.closest('input, textarea, select, [contenteditable]') || event.ctrlKey || event.metaKey || event.altKey) return;
    const pan: Record<string, [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
    let handled = true;
    if (pan[event.key]) panMap(pan[event.key][0], pan[event.key][1]);
    else if (event.key === '+' || event.key === '=') zoomMap(1 / 1.25);
    else if (event.key === '-') zoomMap(1.25);
    else if (event.key === '0') resetCamera();
    else if (event.key === ']' || event.key === 'r') cycleRoute(1);
    else if (event.key === '[' || event.key === 'R') cycleRoute(-1);
    else if (event.key === 'd') drawFromKey(null);
    else if (/^[1-5]$/.test(event.key)) drawFromKey(Number(event.key) - 1);
    else if (event.key === 't' && viewer?.can_take_tickets) act({ kind: 'draw_tickets' });
    else if (event.key === '?' || event.key === 'h') helpOpen = !helpOpen;
    else if (event.key === 'Escape' && (selected !== null || helpOpen || focusTicket !== null)) {
      selected = null;
      helpOpen = false;
      focusTicket = null;
    } else handled = false;
    if (handled) event.preventDefault();
  }

  onMount(() => {
    sfx = new TracklinesSfx();
    muted = sfx.muted;
    sceneManager = new SceneManager({ canvas, useBloom: false, useSmaa: true });
    sceneManager.composer.addPass(new OutputPass());
    const { scene, camera } = sceneManager;
    scene.fog = null;
    scene.background = new THREE.Color(0x0d2028);
    sceneManager.renderer.shadowMap.enabled = true;
    sceneManager.renderer.shadowMap.type = THREE.PCFSoftShadowMap;
    sceneManager.renderer.shadowMap.autoUpdate = false;
    const mobileRender = window.matchMedia('(pointer: coarse)').matches || window.innerWidth < 760;
    sceneManager.renderer.setPixelRatio(Math.min(window.devicePixelRatio, mobileRender ? 1.35 : 2));
    sceneManager.renderer.toneMapping = THREE.ACESFilmicToneMapping;
    sceneManager.renderer.toneMappingExposure = 1.1;
    scene.add(new THREE.HemisphereLight(0xd6eaf2, 0x294341, 1.7));
    const sun = new THREE.DirectionalLight(0xffe1ac, 3.2);
    sun.position.set(-8, 12, 5);
    sun.castShadow = true;
    sun.shadow.mapSize.set(mobileRender ? 1024 : 2048, mobileRender ? 1024 : 2048);
    sun.shadow.camera.left = -16;
    sun.shadow.camera.right = 16;
    sun.shadow.camera.top = 13;
    sun.shadow.camera.bottom = -13;
    sun.shadow.camera.near = 0.5;
    sun.shadow.camera.far = 45;
    sun.shadow.normalBias = 0.035;
    sun.shadow.bias = -0.00015;
    sun.shadow.radius = 2;
    scene.add(sun);
    const fill = new THREE.DirectionalLight(0x9ccee0, 0.8);
    fill.position.set(10, 8, -8);
    scene.add(fill);
    const floor = new THREE.Mesh(new THREE.PlaneGeometry(200, 200), new THREE.MeshStandardMaterial({ color: '#10242b', roughness: 1 }));
    floor.rotation.x = -Math.PI / 2;
    floor.position.y = -1.12;
    floor.receiveShadow = true;
    scene.add(floor);

    const controls = new OrbitControls(camera, canvas);
    controls.enableDamping = true;
    controls.dampingFactor = 0.08;
    controls.minDistance = 4;
    controls.enableRotate = false;
    controls.zoomToCursor = true;
    // The board is a map, not a model viewer: a plain left drag pans and the
    // wheel zooms. The other buttons pan too, but nothing needs them.
    controls.mouseButtons = { LEFT: THREE.MOUSE.PAN, MIDDLE: THREE.MOUSE.PAN, RIGHT: THREE.MOUSE.PAN };
    controls.touches = { ONE: THREE.TOUCH.PAN, TWO: THREE.TOUCH.DOLLY_PAN };
    controls.screenSpacePanning = false;

    const pitch = THREE.MathUtils.degToRad(64);
    const corner = new THREE.Vector3();
    let framedByPlayer = false;
    const place = (target: THREE.Vector3, distance: number) => {
      camera.position.set(target.x, Math.sin(pitch) * distance, target.z + Math.cos(pitch) * distance);
      camera.lookAt(target);
      camera.updateMatrixWorld();
    };
    // Frames a box on the board so all of it shows, whatever shape the stage has.
    const frame = (box: THREE.Box3) => {
      const width = canvas.clientWidth;
      const height = canvas.clientHeight;
      if (!width || !height) return;
      camera.aspect = width / height;
      camera.updateProjectionMatrix();
      // Room for city names above the northern cities and beside the coasts.
      const min = box.min.clone().add(new THREE.Vector3(-1.5, 0, -1.1));
      const max = box.max.clone().add(new THREE.Vector3(1.5, 0, 0.7));
      const extent = (target: THREE.Vector3, distance: number) => {
        place(target, distance);
        let side = 0, top = -Infinity, bottom = Infinity;
        for (const [x, z] of [[min.x, min.z], [max.x, min.z], [min.x, max.z], [max.x, max.z]]) {
          corner.set(x, 0, z).project(camera);
          side = Math.max(side, Math.abs(corner.x));
          top = Math.max(top, corner.y);
          bottom = Math.min(bottom, corner.y);
        }
        return { side, top, bottom };
      };
      // Panels along the top and bottom edges take their share of the stage.
      const above = (2 * framedInsets.top) / height;
      const below = (2 * framedInsets.bottom) / height;
      const room = Math.max(0.5, 1.94 - above - below);
      const middle = (below - above) / 2;
      const target = min.clone().add(max).multiplyScalar(0.5).setY(0);
      let distance = 30;
      for (let pass = 0; pass < 3; pass++) {
        let near = 2, far = 90;
        for (let i = 0; i < 20; i++) {
          const halfway = (near + far) / 2;
          const seen = extent(target, halfway);
          if (seen.side <= 0.97 && seen.top - seen.bottom <= room) far = halfway;
          else near = halfway;
        }
        distance = far;
        const here = extent(target, distance);
        const offset = (here.top + here.bottom) / 2 - middle;
        const there = extent(target.clone().add(new THREE.Vector3(0, 0, 1)), distance);
        const slope = (there.top + there.bottom) / 2 - middle - offset;
        if (Math.abs(slope) > 1e-5) target.z -= offset / slope;
      }
      controls.target.copy(target);
      place(target, distance);
      controls.maxDistance = distance * 1.3;
      controls.update();
    };
    resetCamera = () => {
      framedByPlayer = false;
      if (board) frame(board.bounds);
    };
    zoomMap = (factor) => {
      framedByPlayer = true;
      const offset = camera.position.clone().sub(controls.target);
      offset.setLength(THREE.MathUtils.clamp(offset.length() * factor, controls.minDistance, controls.maxDistance));
      camera.position.copy(controls.target).add(offset);
      controls.update();
    };
    panMap = (x, z) => {
      framedByPlayer = true;
      const step = camera.position.distanceTo(controls.target) * 0.08;
      const move = new THREE.Vector3(x * step, 0, z * step);
      camera.position.add(move);
      controls.target.add(move);
      controls.update();
    };
    refit = () => {
      if (!framedByPlayer) resetCamera();
    };
    const resizeObserver = new ResizeObserver(() => refit());
    resizeObserver.observe(viewport);

    const raycaster = new THREE.Raycaster();
    const pointer = new THREE.Vector2();
    const ground = new THREE.Plane(new THREE.Vector3(0, 1, 0), 0);
    const hit = new THREE.Vector3();
    let downAt: { x: number; y: number } | null = null;
    const activePointers = new Set<number>();
    let dragged = false;
    const pick = (ev: PointerEvent) => {
      if (!board) return null;
      const rect = canvas.getBoundingClientRect();
      pointer.x = ((ev.clientX - rect.left) / rect.width) * 2 - 1;
      pointer.y = -((ev.clientY - rect.top) / rect.height) * 2 + 1;
      raycaster.setFromCamera(pointer, camera);
      if (!raycaster.ray.intersectPlane(ground, hit)) return null;
      // A finger is wider than a mouse pointer, so it reaches further.
      const pixels = ev.pointerType === 'touch' ? 34 : 22;
      const unitsPerPixel = (2 * camera.position.distanceTo(hit) * Math.tan(THREE.MathUtils.degToRad(camera.fov / 2))) / rect.height;
      return board.pick(hit, pixels * unitsPerPixel);
    };
    const onDown = (ev: PointerEvent) => {
      activePointers.add(ev.pointerId);
      if (activePointers.size > 1) { downAt = null; dragged = true; framedByPlayer = true; return; }
      dragged = false;
      downAt = { x: ev.clientX, y: ev.clientY };
    };
    const onUp = (ev: PointerEvent) => {
      activePointers.delete(ev.pointerId);
      if (!downAt) return;
      const moved = Math.hypot(ev.clientX - downAt.x, ev.clientY - downAt.y);
      downAt = null;
      if (dragged || moved > 6 || ev.button !== 0) return;
      const id = pick(ev);
      selected = id;
      if (id !== null && introStep?.wants === 'ticket') showTicket(viewer?.tickets[0]?.id ?? null);
    };
    let lastHover = 0;
    const onMove = (ev: PointerEvent) => {
      if (downAt && Math.hypot(ev.clientX - downAt.x, ev.clientY - downAt.y) > 6) {
        dragged = true;
        framedByPlayer = true;
      }
      if (ev.pointerType === 'touch' || activePointers.size) return;
      const now = performance.now();
      if (now - lastHover < 40) return;
      lastHover = now;
      const id = pick(ev);
      if (id !== hovered) {
        hovered = id;
        canvas.style.cursor = id !== null ? 'pointer' : 'grab';
      }
    };
    // Only a drag, a pinch or the wheel counts as the player framing the map; a click leaves the fit alone.
    const onWheel = () => { framedByPlayer = true; };
    canvas.addEventListener('wheel', onWheel, { passive: true });
    canvas.addEventListener('pointerdown', onDown);
    canvas.addEventListener('pointerup', onUp);
    canvas.addEventListener('pointermove', onMove);
    const onCancel = (ev: PointerEvent) => { activePointers.delete(ev.pointerId); downAt = null; };
    const onLeave = () => { hovered = null; };
    canvas.addEventListener('pointercancel', onCancel);
    canvas.addEventListener('lostpointercapture', onCancel);
    canvas.addEventListener('pointerleave', onLeave);

    const motionPreference = window.matchMedia('(prefers-reduced-motion: reduce)');
    const onMotionChange = () => { trainsPaused = motionPreference.matches; };
    onMotionChange();
    motionPreference.addEventListener('change', onMotionChange);
    const onFullscreenChange = () => { nativeFullscreen = document.fullscreenElement === container; };
    const onEscape = (event: KeyboardEvent) => { if (event.key === 'Escape') expanded = false; };
    document.addEventListener('fullscreenchange', onFullscreenChange);
    document.addEventListener('keydown', onEscape);

    // A controller drives the same things the keyboard does.
    const held = new Set<number>();
    const pollGamepad = (elapsed: number) => {
      const pad = [...(navigator.getGamepads?.() ?? [])].find((candidate) => candidate?.connected);
      if (!!pad !== gamepadOn) gamepadOn = !!pad;
      if (!pad || !container.offsetParent) return;
      const pressed = (index: number) => {
        const down = !!pad.buttons[index]?.pressed;
        const edge = down && !held.has(index);
        if (down) held.add(index);
        else held.delete(index);
        return edge;
      };
      const [stickX = 0, stickY = 0] = pad.axes;
      if (Math.hypot(stickX, stickY) > 0.2) panMap(stickX * elapsed * 9, stickY * elapsed * 9);
      if (pad.buttons[7]?.pressed) zoomMap(1 - elapsed * 0.9);
      if (pad.buttons[6]?.pressed) zoomMap(1 + elapsed * 0.9);
      if (pressed(5)) cycleRoute(1);
      if (pressed(4)) cycleRoute(-1);
      if (pressed(15) || pressed(13)) moveFocus(1);
      if (pressed(14) || pressed(12)) moveFocus(-1);
      if (pressed(0)) {
        const focused = document.activeElement as HTMLElement | null;
        if (focused && container.contains(focused) && focused.matches('button')) focused.click();
      }
      if (pressed(1)) { selected = null; helpOpen = false; focusTicket = null; }
      if (pressed(3)) resetCamera();
      if (pressed(2)) toggleHints();
      if (pressed(9)) helpOpen = !helpOpen;
    };

    let frameRequest = 0;
    let previousTime = performance.now();
    const anchorOnScreen = new THREE.Vector3();
    // Where a route sits in the page, and what this player was sent, so scripted playthroughs can click the board like a person does.
    (canvas as HTMLCanvasElement & { tableView?: () => Game | null }).tableView = () => server;
    (canvas as HTMLCanvasElement & { routePoint?: (id: number) => [number, number] | null }).routePoint = (id) => {
      const anchor = board?.anchor(id);
      if (!anchor) return null;
      camera.updateMatrixWorld();
      const at = anchor.clone().project(camera);
      const rect = canvas.getBoundingClientRect();
      return [rect.left + ((at.x + 1) / 2) * rect.width, rect.top + ((1 - at.y) / 2) * rect.height];
    };
    const animate = (now: number) => {
      frameRequest = requestAnimationFrame(animate);
      const elapsed = Math.min((now - previousTime) / 1000, 0.05);
      previousTime = now;
      if (document.hidden) return;
      pollGamepad(elapsed);
      if (game?.stage === 'playing') sfx?.distantTrains(elapsed);
      if (!trainsPaused) motionTime += elapsed;
      board?.animate(motionTime);
      controls.update();
      // Keep panning on the board.
      const bounded = new THREE.Vector3(THREE.MathUtils.clamp(controls.target.x, -MAP_WIDTH / 2 + 2.2, MAP_WIDTH / 2 - 2.2), 0, THREE.MathUtils.clamp(controls.target.z, -MAP_HEIGHT / 2 + 1.8, MAP_HEIGHT / 2 - 1.8));
      camera.position.add(bounded.clone().sub(controls.target));
      controls.target.copy(bounded);
      const anchor = selected !== null ? board?.anchor(selected) : null;
      if (anchor) {
        camera.updateMatrixWorld();
        anchorOnScreen.copy(anchor).project(camera);
        const x = ((anchorOnScreen.x + 1) / 2) * canvas.clientWidth;
        const y = ((1 - anchorOnScreen.y) / 2) * canvas.clientHeight;
        if (!popover || Math.abs(popover.x - x) + Math.abs(popover.y - y) > 0.5) popover = { x, y };
      } else if (popover) popover = null;
      sceneManager?.render();
    };
    frameRequest = requestAnimationFrame(animate);
    sceneReady = true;

    return () => {
      cancelAnimationFrame(frameRequest);
      clearTimeout(noticeTimer);
      intro?.stop();
      sfx?.dispose();
      sfx = null;
      canvas.removeEventListener('wheel', onWheel);
      canvas.removeEventListener('pointerdown', onDown);
      canvas.removeEventListener('pointerup', onUp);
      canvas.removeEventListener('pointermove', onMove);
      canvas.removeEventListener('pointercancel', onCancel);
      canvas.removeEventListener('lostpointercapture', onCancel);
      canvas.removeEventListener('pointerleave', onLeave);
      motionPreference.removeEventListener('change', onMotionChange);
      document.removeEventListener('fullscreenchange', onFullscreenChange);
      document.removeEventListener('keydown', onEscape);
      resizeObserver.disconnect();
      controls.dispose();
      sun.shadow.dispose();
      floor.geometry.dispose();
      floor.material.dispose();
      board?.dispose();
      board = null;
      sceneReady = false;
      sceneManager?.composer.passes.forEach((pass) => pass.dispose());
      sceneManager?.dispose();
      sceneManager = null;
    };
  });
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div bind:this={container} class="tracklines-root dark {expanded ? 'expanded' : ''}" role="application" aria-label="Rails" onkeydown={onKey}>
  <TracklinesHud
    {game} {playerColor} {act} {fullscreen} {toggleFullscreen}
    fitMap={() => resetCamera()} zoomIn={() => zoomMap(1 / 1.3)} zoomOut={() => zoomMap(1.3)}
    {selected} select={(id: number | null) => (selected = id)} {popover}
    {focusTicket} {showTicket}
    {hintsOn} {toggleHints} {gamepadOn} {muted} {toggleMuted}
    {notice} dismissNotice={() => (notice = null)} {say} {ticker}
    bind:helpOpen bind:insets
    {introOffered} {introStep} {startIntro}
    skipIntro={() => leaveIntro('skipped')} finishIntro={() => leaveIntro('done')} introNext={() => intro?.next()}
    introAvailable={!!server && !(server.stage === 'playing' && server.viewer.seated)}
  >
    <div bind:this={viewport} class="map-viewport">
      <canvas bind:this={canvas} tabindex="0" aria-label="The rail map of North America. Drag to move it, scroll to zoom, and select a route to see what it costs."></canvas>
    </div>
  </TracklinesHud>
</div>

<style>
  .tracklines-root { position:absolute; inset:0; width:100%; height:100%; overflow:hidden; background:#0d2028; container-type:size; }
  /* In a lobby the tile is the stage; without this the board fills the nearest positioned box, which also holds the lobby's tabs. */
  :global(.lobby-game-frame .workflow-tile:has(> .tracklines-root)) { position:relative; }
  .tracklines-root.expanded { position:fixed; z-index:100; height:100dvh; }
  .tracklines-root:fullscreen { height:100dvh; }
  .map-viewport { position:absolute; inset:0; }
  canvas { display:block; width:100%; height:100%; touch-action:none; cursor:grab; outline:none; }
  canvas:focus-visible { box-shadow:inset 0 0 0 2px #fbbf24; }
</style>
