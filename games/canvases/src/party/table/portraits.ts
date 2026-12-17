import * as THREE from 'three';
import { characterAppearanceKey } from '../appearance';
import { buildCharacter } from '../characters';
import { focusBounds } from '../costumes/framing';
import type { CharacterDef } from '../protocol';

const SIZE = 192;
const FOV = 30;
const stills = new Map<string, Promise<string | null>>();
let renderer: THREE.WebGLRenderer | null = null;
let line: Promise<unknown> = Promise.resolve();

async function draw(def: CharacterDef): Promise<string | null> {
  renderer ??= new THREE.WebGLRenderer({ alpha: true, antialias: true, preserveDrawingBuffer: true });
  renderer.setSize(SIZE, SIZE, false);
  renderer.toneMapping = THREE.ACESFilmicToneMapping;
  renderer.toneMappingExposure = 1.2;
  const scene = new THREE.Scene();
  scene.add(new THREE.HemisphereLight('#ffffff', '#64748b', 2.4));
  const sun = new THREE.DirectionalLight('#fff4db', 2.8);
  sun.position.set(-3, 5, 4);
  scene.add(sun);
  const rig = buildCharacter(def, { reactOnCheer: false });
  scene.add(rig.group);
  try {
    await rig.ready;
    rig.animate('idle', 0, 0);
    const whole = new THREE.Box3().setFromObject(rig.group);
    const head = focusBounds(rig.group, 'head');
    const bounds = head ? head.clone() : whole;
    if (head) {
      // Head and shoulders: a hat above, a little of the body below.
      bounds.max.y = whole.max.y;
      bounds.min.y -= (head.max.y - head.min.y) * 0.35;
    }
    const size = bounds.getSize(new THREE.Vector3());
    const centre = bounds.getCenter(new THREE.Vector3());
    const camera = new THREE.PerspectiveCamera(FOV, 1, 0.1, 30);
    const distance = Math.max(size.x, size.y) / (2 * Math.tan(THREE.MathUtils.degToRad(FOV / 2))) * 1.15 + size.z / 2;
    camera.position.set(centre.x + distance * 0.18, centre.y + distance * 0.06, centre.z + distance);
    camera.lookAt(centre);
    renderer.render(scene, camera);
    return renderer.domElement.toDataURL('image/png');
  } catch {
    return null;
  } finally {
    rig.dispose();
  }
}

/** A head-and-shoulders still of a character as an image URL, drawn once per look. */
export function portrait(def: CharacterDef): Promise<string | null> {
  const key = characterAppearanceKey(def);
  let still = stills.get(key);
  if (!still) {
    still = (line = line.then(
      () => draw(def),
      () => draw(def),
    )) as Promise<string | null>;
    stills.set(key, still);
  }
  return still;
}
