import * as THREE from 'three';

type MeshFactory = (geometry: THREE.BufferGeometry, material: THREE.Material, parent?: THREE.Object3D) => THREE.Mesh;
type Cloth = (color: string) => THREE.Material;

export const PLATE_GREEN = '#2f5a24';
export const LEAF_GREEN = '#5cae3a';
const VISOR_AMBER = '#f2b632';

/** Spread and length of each leaflet pair, from the middle one out; native leafplate.rs draws the same fan. */
export const LEAFLETS: readonly (readonly [number, number])[] = [[0, 1], [0.42, 0.84], [0.86, 0.62], [1.32, 0.4]];

/** A seven-leaflet fan of `size`, rising up +Y in the parent's XY plane from its stem at the origin. */
export function addLeaf(parent: THREE.Object3D, mesh: MeshFactory, material: THREE.Material, size: number) {
  const leaf = new THREE.Group();
  parent.add(leaf);
  for (const [spread, length] of LEAFLETS) {
    for (const side of spread === 0 ? [1] : [-1, 1]) {
      const pivot = new THREE.Group();
      pivot.rotation.z = side * spread;
      leaf.add(pivot);
      const leaflet = mesh(new THREE.SphereGeometry(0.5, 10, 8), material, pivot);
      const reach = size * length;
      leaflet.scale.set(reach * 0.24, reach, reach * 0.06);
      leaflet.position.y = reach * 0.5;
    }
  }
  const stem = mesh(new THREE.CylinderGeometry(size * 0.025, size * 0.03, size * 0.3, 6), material, leaf);
  stem.position.y = -size * 0.12;
  return leaf;
}

/** The leaf-plumed helmet, on the round head; it sits tipped back like a cap so the eyes stay clear. */
export function addKushHelmet(head: THREE.Object3D, mesh: MeshFactory, cloth: Cloth, tint?: string) {
  const helmet = new THREE.Group();
  helmet.name = 'kush-helmet';
  helmet.rotation.x = -0.3;
  helmet.position.y = 0.075;
  helmet.userData.pumpkinFit = { tilt: 0, lift: 0 };
  head.add(helmet);
  const plate = cloth(tint ?? PLATE_GREEN), leaves = cloth(LEAF_GREEN);
  const shell = mesh(new THREE.SphereGeometry(0.43, 24, 12, 0, Math.PI * 2, 0, Math.PI / 2), plate, helmet);
  shell.position.y = 0.08;
  const brow = mesh(new THREE.TorusGeometry(0.42, 0.035, 8, 32), leaves, helmet);
  brow.rotation.x = Math.PI / 2;
  brow.position.y = 0.1;
  const visor = mesh(new THREE.BoxGeometry(0.3, 0.045, 0.03), cloth(VISOR_AMBER), helmet);
  visor.position.set(0, 0.17, 0.41);
  addLeaf(helmet, mesh, leaves, 0.28).position.set(0, 0.5, 0);
  for (const side of [-1, 1]) {
    const plume = addLeaf(helmet, mesh, leaves, 0.2);
    plume.position.set(side * 0.4, 0.26, -0.04);
    plume.rotation.set(0, side * Math.PI / 2, side * -0.45);
  }
}

/** Leaf trim over the plated shirt: a crest on the chest, a ring of leaves at the hem and a pauldron on each shoulder. */
export function addLeafplate(torso: THREE.Object3D, shoulders: readonly THREE.Object3D[], mesh: MeshFactory, cloth: Cloth, plate: THREE.Material) {
  const leaves = cloth(LEAF_GREEN);
  addLeaf(torso, mesh, leaves, 0.24).position.set(0, 0.6, 0.43);
  for (let i = 0; i < 8; i++) {
    const angle = (i / 8) * Math.PI * 2;
    const leaf = addLeaf(torso, mesh, leaves, 0.13);
    leaf.position.set(Math.sin(angle) * 0.37, 0.3, Math.cos(angle) * 0.37);
    leaf.rotation.y = angle;
  }
  for (const shoulder of shoulders) {
    const pauldron = mesh(new THREE.SphereGeometry(0.15, 16, 8, 0, Math.PI * 2, 0, Math.PI / 2), plate, shoulder);
    pauldron.scale.set(1, 0.7, 1);
    pauldron.position.y = 0.02;
  }
}
