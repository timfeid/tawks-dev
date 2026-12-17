import {test} from 'node:test';
import assert from 'node:assert/strict';
import * as THREE from 'three';
import {addKushHelmet,addLeaf,addLeafplate} from '../src/party/costumes/leafplate.ts';

const mesh=(geometry:THREE.BufferGeometry,material:THREE.Material,parent?:THREE.Object3D)=>{const part=new THREE.Mesh(geometry,material);parent?.add(part);return part;};
const cloth=(color:string)=>new THREE.MeshBasicMaterial({color});
const meshes=(root:THREE.Object3D)=>{let count=0;root.traverse(part=>{if(part instanceof THREE.Mesh)count++;});return count;};

test('a leaf fans seven leaflets around an upright middle one, mirrored side to side',()=>{
  const root=new THREE.Group();
  const leaf=addLeaf(root,mesh,cloth('#5cae3a'),1);
  assert.equal(meshes(leaf),8,'seven leaflets and a stem');
  leaf.updateMatrixWorld(true);
  const tips=leaf.children.filter(part=>part.children.length).map(pivot=>pivot.children[0].getWorldPosition(new THREE.Vector3()));
  assert.equal(tips.length,7);
  assert.ok(Math.abs(tips.reduce((sum,tip)=>sum+tip.x,0))<1e-6);
  assert.ok(tips.every(tip=>tip.y<=tips[0].y+1e-9),'the middle leaflet stands tallest');
});

test('the helmet takes the hat colour and sits tipped back so the face stays clear',()=>{
  const head=new THREE.Group();
  addKushHelmet(head,mesh,cloth,'#123456');
  const helmet=head.getObjectByName('kush-helmet')!;
  assert.ok(helmet.rotation.x<0);
  assert.deepEqual(helmet.userData.pumpkinFit,{tilt:0,lift:0});
  const shell=helmet.children[0] as THREE.Mesh;
  assert.equal((shell.material as THREE.MeshBasicMaterial).color.getHexString(),'123456');
});

test('the armor adds a pauldron to each shoulder in the plate material',()=>{
  const torso=new THREE.Group(),shoulders=[new THREE.Group(),new THREE.Group()],plate=cloth('#2f5a24');
  addLeafplate(torso,shoulders,mesh,cloth,plate);
  for(const shoulder of shoulders)assert.equal((shoulder.children[0] as THREE.Mesh).material,plate);
  assert.equal(meshes(torso),9*8,'a chest leaf and eight around the hem');
});
