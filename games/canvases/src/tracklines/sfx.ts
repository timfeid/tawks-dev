import { PartySfx } from '../party/sfx';

/**
 * Rails sounds on the party sound bank and its settings: the same mute switch,
 * master, effects and ambience levels. Nothing plays until the page gets a tap
 * or key press.
 */
export class TracklinesSfx extends PartySfx {
  private hornIn = 25 + Math.random() * 35;

  /** A train horn: a three note chord held, softened, then let go. */
  private horn(volume: number, seconds: number, delay = 0, pitch = 1) {
    const ctx = this.ready();
    if (!ctx || !this.out || volume <= 0.0001) return;
    const start = ctx.currentTime + delay;
    const filter = ctx.createBiquadFilter();
    filter.type = 'lowpass';
    filter.frequency.value = 1500;
    const gain = ctx.createGain();
    gain.gain.setValueAtTime(0.0001, start);
    gain.gain.exponentialRampToValueAtTime(volume, start + 0.06);
    gain.gain.setValueAtTime(volume, start + seconds - 0.12);
    gain.gain.exponentialRampToValueAtTime(0.0001, start + seconds);
    filter.connect(gain).connect(this.out);
    for (const hz of [277, 349, 415]) {
      const osc = ctx.createOscillator();
      osc.type = 'sawtooth';
      osc.frequency.setValueAtTime(hz * pitch * 1.02, start);
      osc.frequency.exponentialRampToValueAtTime(hz * pitch, start + 0.08);
      osc.connect(filter);
      osc.start(start);
      osc.stop(start + seconds + 0.02);
    }
  }

  /** Wheels over rail joints, one pair of clicks per car. */
  private clatter(cars: number, volume: number, gap: number, delay = 0) {
    for (let i = 0; i < cars; i++) {
      const at = delay + i * gap;
      if (!this.sample('tick', volume, 0.7, at)) this.tone(1900, 900, 0.03, volume * 0.25, 'square', at);
      if (!this.sample('tick', volume * 0.8, 0.62, at + gap * 0.28)) this.tone(1700, 800, 0.03, volume * 0.2, 'square', at + gap * 0.28);
    }
  }

  draw(mine: boolean) {
    if (!this.sample('chips', mine ? 0.45 : 0.2, 1.3)) this.tone(1200, 700, 0.06, mine ? 0.06 : 0.03, 'triangle');
  }

  tickets(mine: boolean) {
    if (!this.sample('soft', mine ? 0.6 : 0.3, 1.2)) this.tone(500, 380, 0.1, 0.05, 'sine');
    if (mine) this.sample('chips', 0.3, 0.9, 0.12);
  }

  /** A route built: the cars rolling on, a clank as it locks in, and a horn when it is yours. */
  claim(length: number, mine: boolean) {
    const level = mine ? 1 : 0.5;
    this.clatter(length, 0.5 * level, 0.12);
    if (!this.sample('metal', 0.45 * level, 1.25, length * 0.12)) this.tone(320, 140, 0.2, 0.1 * level, 'triangle', length * 0.12);
    if (mine) this.horn(0.06, 0.55, length * 0.12 + 0.05);
  }

  rights() {
    this.coins(true);
  }

  washout() {
    this.splash();
  }

  ticketDone() {
    this.prize();
  }

  lastRound() {
    this.sample('bell', 0.5);
    this.horn(0.05, 0.35, 0.1);
    this.horn(0.05, 0.6, 0.55);
  }

  finished(won: boolean) {
    if (won) this.win();
    else this.over();
  }

  /** Now and then a train far off sounds its horn and runs past. Called each frame. */
  distantTrains(dt: number) {
    if (!this.ready()) return;
    this.hornIn -= dt;
    if (this.hornIn > 0) return;
    this.hornIn = 45 + Math.random() * 75;
    const level = this.volume.ambience / Math.max(0.05, this.volume.effects);
    this.horn(0.018 * level, 0.9, 0, 0.85);
    this.horn(0.014 * level, 1.4, 1.2, 0.85);
    this.clatter(6, 0.08 * level, 0.32, 0.6);
  }
}
