import { defineGame, shuffle } from '@tawks/made-kit';

const QUESTIONS = 6;
const ANSWER_SECONDS = 12;
const REVEAL_SECONDS = 2.5;
const STAGE_RADIUS = 7.5;
const LECTERN_GAP = 2.7;

/** A question as written: the right answer first, then three wrong ones. The order is shuffled when it is asked. */
const BANK = [
  ['Which planet is closest to the Sun?', 'Mercury', ['Venus', 'Mars', 'Earth']],
  ['How many sides does a hexagon have?', '6', ['5', '7', '8']],
  ['What is the largest ocean on Earth?', 'Pacific', ['Atlantic', 'Indian', 'Arctic']],
  ['Which gas do plants take in to make their food?', 'Carbon dioxide', ['Oxygen', 'Nitrogen', 'Helium']],
  ['What is the capital of Canada?', 'Ottawa', ['Toronto', 'Vancouver', 'Montreal']],
  ['How many players does a soccer team have on the field?', '11', ['9', '10', '12']],
  ['What is the hardest natural substance?', 'Diamond', ['Granite', 'Quartz', 'Iron']],
  ['What is the largest animal alive today?', 'Blue whale', ['African elephant', 'Sperm whale', 'Giraffe']],
  ['How many minutes are in a day?', '1,440', ['1,240', '1,600', '2,400']],
  ['Who painted the Mona Lisa?', 'Leonardo da Vinci', ['Michelangelo', 'Raphael', 'Rembrandt']],
  ['What is the chemical symbol for gold?', 'Au', ['Ag', 'Gd', 'Go']],
  ['Which country do kangaroos come from?', 'Australia', ['New Zealand', 'South Africa', 'Brazil']],
  ['How many continents are there?', '7', ['5', '6', '8']],
  ['What is the tallest mountain above sea level?', 'Mount Everest', ['K2', 'Kilimanjaro', 'Denali']],
  ['Which instrument usually has 88 keys?', 'Piano', ['Accordion', 'Harpsichord', 'Xylophone']],
  ['At sea level, water boils at how many degrees Celsius?', '100', ['90', '110', '212']],
  ['In which sport do you score a touchdown?', 'American football', ['Baseball', 'Basketball', 'Golf']],
  ['Which planet is known as the Red Planet?', 'Mars', ['Jupiter', 'Venus', 'Saturn']],
  ['What is the longest river in South America?', 'Amazon', ['Orinoco', 'Parana', 'Magdalena']],
  ['How many legs does a spider have?', '8', ['6', '10', '12']],
  ['Which language has the most native speakers?', 'Mandarin Chinese', ['English', 'Spanish', 'Hindi']],
  ['Which metal is liquid at room temperature?', 'Mercury', ['Lead', 'Tin', 'Aluminum']],
  ['What is the smallest prime number?', '2', ['0', '1', '3']],
  ['Which organ pumps blood around the body?', 'Heart', ['Liver', 'Lungs', 'Kidneys']],
  ['What is the capital of Japan?', 'Tokyo', ['Kyoto', 'Osaka', 'Seoul']],
  ['How many strings does a standard guitar have?', '6', ['4', '5', '7']],
  ['Which bird is the usual symbol of peace?', 'Dove', ['Eagle', 'Swan', 'Robin']],
  ['What is the largest planet in our solar system?', 'Jupiter', ['Saturn', 'Neptune', 'Earth']],
  ['Who wrote Romeo and Juliet?', 'William Shakespeare', ['Charles Dickens', 'Jane Austen', 'Mark Twain']],
  ['Mixing blue and yellow paint makes what?', 'Green', ['Purple', 'Orange', 'Brown']],
  ['How many hours are in a week?', '168', ['148', '172', '186']],
  ['Which country gave the Statue of Liberty to the United States?', 'France', ['England', 'Spain', 'Italy']],
  ['What is the main ingredient in guacamole?', 'Avocado', ['Tomato', 'Lime', 'Pea']],
  ['How many degrees are in a right angle?', '90', ['45', '100', '180']],
  ['What is the fastest land animal?', 'Cheetah', ['Lion', 'Pronghorn', 'Greyhound']],
  ['What is the smallest country in the world?', 'Vatican City', ['Monaco', 'San Marino', 'Malta']],
  ['In what year did people first walk on the Moon?', '1969', ['1959', '1965', '1972']],
  ['How many cards are in a standard deck, leaving out the jokers?', '52', ['48', '54', '56']],
  ['Which ocean lies between Africa and Australia?', 'Indian', ['Atlantic', 'Pacific', 'Southern']],
  ['Which planet is best known for its rings?', 'Saturn', ['Uranus', 'Jupiter', 'Neptune']],
  ['How many periods are in a regulation NHL game?', '3', ['2', '4', '5']],
  ['What is the capital of Italy?', 'Rome', ['Milan', 'Venice', 'Naples']],
  ['What do you call a shape with eight sides?', 'Octagon', ['Hexagon', 'Pentagon', 'Decagon']],
  ['Which vitamin does your skin make in sunlight?', 'Vitamin D', ['Vitamin C', 'Vitamin A', 'Vitamin B12']],
  ['How many teeth does an adult usually have?', '32', ['28', '30', '36']],
  ['Which element has the symbol O?', 'Oxygen', ['Osmium', 'Iron', 'Oganesson']],
  ['How many bones are in the adult human body?', '206', ['186', '216', '256']],
  ['What is the square root of 81?', '9', ['7', '8', '11']],
  ['Which city is home to the Eiffel Tower?', 'Paris', ['Lyon', 'Brussels', 'Marseille']],
  ['How many sides does a stop sign have?', '8', ['6', '7', '10']],
];

const crowd = (n) => Math.sqrt(Math.max(n, 4) / 4);

export default defineGame({
  meta: {
    name: 'Buzzer Round',
    players: [2, 8],
    controls: 'choose',
    seconds: QUESTIONS * (ANSWER_SECONDS + REVEAL_SECONDS) + 5,
    goal: 'Answer quick questions before anyone else does',
    win: 'Most points after the last question wins',
    rules: 'Everyone answers the same question at once. The first right answer scores a point, and everyone gets one guess per question, so a wrong one sits you out until the next. Six questions.',
  },

  setup(ctx) {
    const picks = shuffle(ctx.rand, BANK.map((_, i) => i)).slice(0, QUESTIONS);
    return {
      questions: picks.map((index) => {
        const [text, right, wrong] = BANK[index];
        const options = shuffle(ctx.rand, [right, ...wrong]);
        return { text, options, answer: options.indexOf(right) };
      }),
      round: 0,
      stage: 'asking',
      clock: 0,
      scorers: [],
      stage_r: STAGE_RADIUS * crowd(ctx.seats.length),
      players: ctx.seats.map((s) => ({ seat: s.seat, points: 0, guess: null, plan: null })),
      placed: false,
    };
  },

  tick(state, ctx) {
    if (state.placed) return;
    state.clock += ctx.dt;
    if (state.stage === 'reveal') {
      if (state.clock >= REVEAL_SECONDS) {
        if (state.round + 1 >= state.questions.length) {
          state.placed = true;
          const order = state.players.slice().sort((a, b) => b.points - a.points || a.seat - b.seat);
          const groups = [];
          for (const p of order) {
            const last = groups[groups.length - 1];
            if (last && state.players.find((q) => q.seat === last[0]).points === p.points) last.push(p.seat);
            else groups.push([p.seat]);
          }
          ctx.end(groups);
          return;
        }
        state.round += 1;
        state.stage = 'asking';
        state.clock = 0;
        state.scorers = [];
        for (const p of state.players) p.guess = null;
      }
      return;
    }
    const answer = state.questions[state.round].answer;
    for (const p of state.players) {
      const pick = ctx.input(p.seat).picked();
      if (pick === null || pick > 3 || p.guess !== null) continue;
      p.guess = pick;
      const right = pick === answer;
      if (right) {
        p.points += 1;
        state.scorers.push(p.seat);
      }
      ctx.emit({ kind: 'buzz', seat: p.seat, right });
    }
    if (state.scorers.length || state.players.every((p) => p.guess !== null) || state.clock >= ANSWER_SECONDS) {
      state.stage = 'reveal';
      state.clock = 0;
      ctx.emit({ kind: 'reveal', scorers: state.scorers.length });
    }
  },

  bot(state, seat, ctx) {
    if (state.placed || state.stage !== 'asking') return {};
    const me = state.players.find((p) => p.seat === seat);
    if (!me || me.guess !== null) return {};
    const answer = state.questions[state.round].answer;
    if (!me.plan || me.plan.round !== state.round) {
      const skill = ctx.skill(seat);
      // Everyone needs a moment to read; a sharper bot is quicker and more often right, never instant or perfect.
      const at = 1.5 + (1 - skill) * 3.5 + ctx.rand() * 2.5;
      const knows = ctx.rand() < 0.35 + 0.6 * skill;
      me.plan = { round: state.round, at, choice: knows ? answer : (answer + 1 + Math.floor(ctx.rand() * 3)) % 4 };
    }
    return state.clock < me.plan.at ? {} : { pick: me.plan.choice };
  },

  view(state, v) {
    const q = state.questions[state.round];
    const revealing = state.stage === 'reveal';
    const n = state.players.length;
    v.ground('wood');
    v.camera.frame(Math.max(6, ((n - 1) * LECTERN_GAP) / 2 + 2.5), 3.6, 24, { z: 0.6 });
    v.disc('stage', 0, 0.4, state.stage_r, { height: 0.3, color: 'purple' });
    v.disc('rim', 0, 0.4, state.stage_r + 0.3, { height: 0.22, color: 'gold' });
    state.players.forEach((p, i) => {
      const x = (i - (n - 1) / 2) * LECTERN_GAP;
      const right = p.guess !== null && p.guess === q.answer;
      const wrong = p.guess !== null && !right;
      const pose = right ? 'cheer' : wrong ? 'sad' : revealing && state.scorers.length === 0 ? 'idle' : 'play';
      v.player(p.seat, { x, z: -0.3, r: 0.55, yaw: 0 }, { pose, y: 0.3 });
      v.box(`lectern${p.seat}`, x, 0.6, 1.7, 0.7, { h: 1.1, y: 0.3, color: 'seat', seat: p.seat });
      v.box(`light${p.seat}`, x, 0.98, 1.2, 0.08, { h: 0.3, y: 1.0, color: right ? 'green' : wrong ? 'red' : p.guess !== null ? 'yellow' : 'dark' });
    });
    const name = (seat) => (v.seats.find((s) => s.seat === seat) || {}).name || 'Someone';
    const who = state.scorers.map(name);
    v.hud({
      objective: `Question ${state.round + 1} of ${state.questions.length}: first right answer scores`,
      alert: revealing
        ? who.length === 0
          ? 'Nobody got that one'
          : who.length > 1
            ? `${who.join(' and ')} got it at the same moment`
            : `${who[0]} got it first`
        : null,
      timer: revealing ? null : Math.max(0, ANSWER_SECONDS - state.clock),
      scores: state.players.map((p) => ({
        seat: p.seat,
        score: p.points,
        label: `${p.points} ${p.points === 1 ? 'point' : 'points'}`,
      })),
      notes: state.players
        .filter((p) => p.guess !== null && p.guess !== q.answer && !revealing)
        .map((p) => ({ seat: p.seat, text: 'Not that one. Wait for the next question.' })),
      choices: {
        id: state.round + 1,
        prompt: q.text,
        options: q.options,
        open: !revealing,
        // Held back until the reveal, so it is not on the wire while it can still be picked.
        answer: revealing ? q.answer : null,
      },
    });
  },

  effect(e, v) {
    if (e.kind === 'buzz') v.sound(e.right ? 'bell' : 'blocked');
    else if (e.kind === 'reveal' && e.scorers === 0) v.sound('lose');
  },
});
