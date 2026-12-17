import * as THREE from 'three';
import type { CharacterDef, Member } from '../protocol';
import { TableSeats, buildRoundTable } from '../table/props';

/**
 * The Landlord waiting room: the round table with everyone seated, shown while
 * the room is in its lobby. Once the cards are dealt the HUD draws the game.
 */
export class LandlordTable {
  readonly group = new THREE.Group();
  private seats: TableSeats;

  constructor(scene: THREE.Scene) {
    this.group.visible = false;
    scene.add(this.group);
    buildRoundTable(this.group);
    this.seats = new TableSeats(this.group);
  }

  set visible(value: boolean) {
    this.group.visible = value;
  }

  get visible() {
    return this.group.visible;
  }

  seatAngle(seat: number | null) {
    return this.seats.angle(seat);
  }

  sync(members: Member[], roster: Map<string, CharacterDef>) {
    const seated = [...members]
      .sort((a, b) => a.seat - b.seat)
      .map((m, i) => ({ seat: i, characterId: m.character, name: m.name, alive: true }));
    this.seats.sync(seated, roster);
  }

  update(time: number) {
    this.seats.update(time, null);
  }

  dispose() {
    this.seats.dispose();
    this.group.parent?.remove(this.group);
  }
}
