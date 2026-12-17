# Game activities

An activity is a game whose screen is your own web app. Your bot keeps the rules and the state, as with any game on tawks, but instead of building the page from displays you point tawks at a URL. tawks loads it in a frame inside the lobby or channel and passes state and moves between the frame and your bot.

Use an activity when displays are not enough: a canvas or WebGL game, real-time input, your own art and animation. If your game is buttons, lists and text, a normal workflow page is simpler. See [Building games](06-games.md).

## How it fits together

- **Your bot** registers a workflow, as in [Workflows](04-workflows.md), and then registers the activity: a name, an icon and the URL of your web app.
- **Your workflow** has a page with one `activity` display. It names the response key that holds the game state and the action that receives moves.
- **Your web app** runs in the frame. It says hello to tawks, receives the state, draws it, and sends moves back.
- **A hub admin** turns your game on for their hub. Players then pick it from the game menu in any lobby of that hub.

Each player has their own workflow instance, so each frame only ever receives that player's state. With the game framework, that is exactly what `view_for` returns, so hidden cards stay hidden.

## The workflow

The display takes the response key to read and the action to run for moves:

```rust
let board = WorkflowNodeBuilder::new("Board")
    .visual(
        WorkflowVisualBuilder::new("board")
            .tile(vec![WorkflowDisplayBuilder::new().activity("game", "input").build()])
            .build(),
    )
    .build();

WorkflowDefinitionBuilder::new("tictactoe", "Tic-tac-toe")
    .starting_server_action(&routes.view)
    .response("game", json!(null))
    .add_action(WorkflowActionBuilder::new("view").run_server_action().allow_while_loading().target(&routes.view).build())
    .add_action(WorkflowActionBuilder::new("input").run_server_action().target(&routes.input).build())
    .add_node("board", board)
    .build()
```

Whatever your app sends with `send` arrives at the `input` action as a single input named `input`. With the game framework, map it in the route:

```rust
let input = engine
    .register_route("tictactoe.input", |ctx| {
        let input: Value = ctx.get_input_as("input")?;
        Ok(Action::Input(serde_json::from_value::<Input>(input)?))
    })
    .await?;
```

Every time the `game` response changes, tawks forwards the new value to the frame.

## Registering the activity

Register the workflow first, then the activity with the id `register_workflow` returned. `Activity` is `tawks_bot::Activity`:

```rust
let workflow_id = bot.register_workflow(workflow(&routes)).await?;
bot.register_activity(
    &Activity::new(&workflow_id, "Tic-tac-toe", "https://play.example.com/tictactoe/")
        .description("Three in a row")
        .icon("game")
        .players(2, 2),
)
.await?;
```

Register on every start, as you do with workflows. Registering again updates the name, icon and URL.

- `icon` is shown in the game menu. Use a name from the icon list in the [Display reference](05-displays.md); other names draw a placeholder.
- `players(min, max)` is shown to players. Enforcing it is up to your game.
- `source(url)` is optional: where people can read your game's code. The Play page shows a "View the code" link to it.
- The URL must use `https`. While you develop, `http://localhost` and `http://127.0.0.1` are allowed too, and only you will be able to load them.
- The URL can't be on `tawks.app` or any of its subdomains.

### Games drawn by their workflow

A game doesn't need a web app. If its workflow draws everything with displays, register it with `Activity::workflow` and no URL, and it goes in the game menu the same way:

```rust
let workflow_id = bot.register_workflow(board(&routes)).await?;
bot.register_activity(&Activity::workflow(&workflow_id, "Rails").icon("train-front").players(2, 6))
    .await?;
```

From the JavaScript SDK, leave `client_url` out of `bot.activity({ ... })`. Every lobby game on tawks, including the ones tawks runs itself, is registered this way, and the code for most of them is in [the tawks-dev repository](https://github.com/timfeid/tawks-dev/tree/main/games).

## Turning it on in a hub

An activity shows up in a hub only when both of these are true:

1. Your bot is a member of the hub. A game drawn by its workflow skips this one, since it loads nothing from your server.
2. A hub owner or admin has turned the game on under **Settings → Games**.

Players then open a lobby, open its game menu and pick your game. Everyone in the lobby gets the game tab, each with their own frame.

## Your web app

### The frame

tawks loads your URL in a sandboxed frame:

- Scripts run, and pointer lock, fullscreen, gamepads and autoplay are allowed.
- The frame has no origin of its own, so there are no cookies, `localStorage` or IndexedDB. Keep everything that matters in your bot's state.
- For small per-player settings such as key bindings, call `activity.saveSetting(key, value)` and read them back from `activity.settings`. tawks keeps up to 16 entries of 4 KB each for that player and game, in the browser they play in. They do not follow the player to another device, so anything that matters still belongs in your bot's state.
- Popups, form submission and navigating the tawks page are blocked. Use buttons and your own UI instead of `<form>` submits, `alert` or `window.open`.
- Every request your app makes, including its own scripts, sends `Origin: null`. Your server must answer with `Access-Control-Allow-Origin: *` for scripts, styles, fonts, JSON and images. The same goes for images you draw into WebGL or read back from a canvas: set `crossOrigin = "anonymous"` and serve them with that header.
- Size the app to fill its window. The frame fills the game tab, and players can make it fullscreen.

### Talking to tawks

The protocol is a handshake over `postMessage`, then messages on a private `MessagePort`:

1. Your app posts `{ protocol: "tawks.activity", version: 1, type: "hello" }` to `window.parent`, repeating every half second until tawks answers.
2. tawks answers with `type: "welcome"` and transfers a port in `event.ports[0]`. Everything after this goes over that port.
3. tawks sends `{ type: "init", me: { id }, lobby: { id } | null, state }`.
4. tawks sends `{ type: "state", state }` whenever the state changes.

Your app sends:

- `{ type: "send", id, input }` to run the workflow's move action with `input` as its input.
- `{ type: "call", id, action, inputs }` to run another action of your own workflow, for games that use several actions. Action ids may use letters, digits and `_ . : -`, and input keys can't start with `$`.

tawks answers each `send` and `call` with `{ type: "result", id, ok: true }` once your bot has it, or `{ type: "result", id, ok: false, error }`. The new state arrives separately as a `state` message.

Limits:

- A move can be at most 16 KB of JSON.
- An app can send 20 moves a second, with bursts up to 40. Moves beyond that are refused with an error.

The [tawks-dev repository](https://github.com/timfeid/tawks-dev) has this as the package `@tawks/activity-sdk`, with a working example in `examples/tictactoe`. If you would rather not depend on it, here is the same helper to copy into your app:

```ts
type Json = null | boolean | number | string | Json[] | { [key: string]: Json };

export type Activity<State> = {
  me: { id: string };
  lobby: { id: string } | null;
  readonly state: State;
  onState(listener: (state: State) => void): () => void;
  send(input: Json): Promise<void>;
  call(action: string, inputs: { [key: string]: Json }): Promise<void>;
};

export function connect<State = Json>({ timeoutMs = 10_000 }: { timeoutMs?: number } = {}): Promise<Activity<State>> {
  return new Promise((resolve, reject) => {
    const hello = { protocol: 'tawks.activity', version: 1, type: 'hello' };
    const say = () => window.parent.postMessage(hello, '*');
    const retry = setInterval(say, 500);
    const timeout = setTimeout(() => done(new Error('tawks did not answer')), timeoutMs);

    function done(error?: Error) {
      clearInterval(retry);
      clearTimeout(timeout);
      window.removeEventListener('message', onWelcome);
      if (error) reject(error);
    }

    function onWelcome(event: MessageEvent) {
      if (event.source !== window.parent || event.data?.type !== 'welcome' || !event.ports[0]) return;
      done();
      attach(event.ports[0]);
    }

    function attach(port: MessagePort) {
      let state: State;
      let nextId = 1;
      const listeners = new Set<(state: State) => void>();
      const pending = new Map<number, { resolve: () => void; reject: (error: Error) => void }>();
      const request = (message: object) =>
        new Promise<void>((resolve, reject) => {
          const id = nextId++;
          pending.set(id, { resolve, reject });
          port.postMessage({ ...message, id });
        });

      port.onmessage = ({ data }) => {
        if (data.type === 'init') {
          state = data.state;
          resolve({
            me: data.me,
            lobby: data.lobby,
            get state() {
              return state;
            },
            onState(listener) {
              listeners.add(listener);
              return () => listeners.delete(listener);
            },
            send: (input) => request({ type: 'send', input }),
            call: (action, inputs) => request({ type: 'call', action, inputs }),
          });
        } else if (data.type === 'state') {
          state = data.state;
          listeners.forEach((listener) => listener(state));
        } else if (data.type === 'result') {
          const waiting = pending.get(data.id);
          pending.delete(data.id);
          if (data.ok) waiting?.resolve();
          else waiting?.reject(new Error(data.error));
        }
      };
      port.start();
    }

    window.addEventListener('message', onWelcome);
    say();
  });
}
```

Using it:

```ts
const activity = await connect<View | null>();
render(activity.state);
activity.onState(render);
cell.addEventListener('click', () => activity.send({ type: 'move', cell: 4 }));
```

Treat `state` as the only truth. Draw whatever arrives, and don't apply a move locally until the new state comes back. Your bot checks every move, so a player who edits your app can only send moves your rules reject.

### Push-to-talk

Key presses inside the frame never reach tawks, so a player's push-to-talk key stops working while the game has focus. tawks tells your app the player's binding with `{ type: "push_to_talk", binding }`. `binding` is a `KeyboardEvent.key` in lower case, `mouse3` to `mouse5` for mouse buttons, or `null` when push-to-talk is off. Post `{ type: "push_to_talk", down: true }` on the port when that key or button goes down and `down: false` when it comes up, and also send `down: false` when the window loses focus.

### Showing whose turn it is

A turn-based game can light up the lobby stage tile of whoever is up, with a short label such as a character's name. The frame can't reach the stage, so your bot says it:

```rust
bot.sdk.set_lobby_turn(&lobby_id, &[user_id], Some("Mira")).await?;
bot.sdk.set_lobby_turn(&lobby_id, &[], None).await?; // nobody is up
```

From the JavaScript SDK, call `lobby_set_turn` with `{ lobby_id, user_ids, label }`. Only the bot running the lobby's game may set it, `user_ids` holds up to 8 people, and the label is cut to 48 characters. People who join the lobby later see the current turn too. Clear it when your game ends.

## Developing locally

### Without tawks

The [tawks-dev repository](https://github.com/timfeid/tawks-dev) has `devhost`, a small stand-in for tawks that runs on your machine. It answers the calls your bot makes, runs your server actions, and shows your app in one frame per fake player, with the same sandbox, messages and limits as a real lobby. It shows game activities. For a page built from workflow displays, use the [playground](https://docs.tawks.app/playground): its plug button connects to devhost, loads the pages your bot registered, and sends their server actions to your bot. The first time, your browser asks whether the site may reach apps on your device; allow it, since devhost runs on your machine.

```sh
cargo run -p tawks-devhost
```

It listens on port 8787; set `DEVHOST_PORT` to use another. Point your bot at it and start your app's dev server. `BOT_TOKEN` can be any name, but give each bot its own, since devhost tells bots apart by it:

```sh
RSPC_URL=http://localhost:8787/rspc EVENTS_WS_URL=ws://localhost:8787/events BOT_TOKEN=mygame cargo run
```

Open `http://localhost:8787`, pick your game, choose how many players, and press Start. Each frame is a different player, so you can play every seat yourself. Every Start opens a new lobby, so your bot starts a fresh game. The log under the frames shows what your bot said in the lobby, and any call or result devhost does not fake yet. A move your game refuses also shows there as an error, which is expected.

![devhost running the tic-tac-toe example with two players side by side, mid-game](https://docs.tawks.app/img/docs/devhost.webp)

The [Play page](https://docs.tawks.app/play) works with your devhost too: open `https://docs.tawks.app/play?sandbox=http://localhost:8787` (or your `DEVHOST_PORT`). It lists the games your bots registered and lays every seat side by side, the same as with the sandbox. Your browser may ask whether the site can reach apps on your device; allow it.

The examples register their app at a `localhost` address by default. Set `CLIENT_URL` when you run one to point it somewhere else, such as another port or a deployed `https` build.

### In the sandbox

The sandbox at `https://sandbox.tawks.app` is devhost hosted for everyone. Your bot runs wherever you run it, with its own database and services, and connects to the sandbox instead of tawks. Anyone can then play your game on the [Play page](https://docs.tawks.app/play), every seat side by side, and share a link to a lobby, all without a hub of your own.

1. Make a sandbox bot at [sandbox.tawks.app/sandbox/token](https://sandbox.tawks.app/sandbox/token). You sign in with your tawks account, pick a bot name, and get a token, shown once.
2. Run your bot against the sandbox:

```sh
RSPC_URL=https://sandbox.tawks.app/rspc EVENTS_WS_URL=wss://sandbox.tawks.app/events BOT_TOKEN=sbx_... cargo run
```

3. Register your activity with an `https` client URL, so every player's browser can load it.
4. Open the Play page, pick your game, choose the seats and press Start.

The Play page also lists the open-source games whose players use workflow pages instead of an activity frame: Midnight, Trivia, Tracklines and Cards. Each game with a source link has a "View the code" button.

The sandbox behaves like devhost, with a few differences:

- Lobbies live in memory and close after half an hour without use. Each visitor gets lobbies of their own, and the Copy link button shares one.
- A sandbox bot can register 20 workflows and 100 server actions, and each workflow can be at most 256 KB. An activity must use one of the bot's own workflows.
- Each tawks account can have five sandbox bots. Delete one on the token page to make another; deleting it stops its token at once.
- Nothing reaches real tawks: no hubs, no notifications, no XP or tickets.

The sandbox is devhost with `DEVHOST_PUBLIC_HOST` set, so you can run one yourself from the tawks-dev repository with `docker build -f tools/devhost/Dockerfile .`.

### On tawks

1. Run your app on `http://localhost` with a dev server that sends `Access-Control-Allow-Origin: *`.
2. Register the activity with that URL from your bot.
3. Turn the game on in a hub you own, open a lobby there and pick it from the game menu.

Only your own browser can reach `localhost`, so other players see a blank frame until you register the real `https` URL.

## Where to go next

- [Building games](06-games.md) for lobbies, the game framework, `view_for` and recording results.
- [Workflows](04-workflows.md) for actions and server actions.
