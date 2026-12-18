import React, { useEffect, useRef } from 'react';
import * as THREE from 'three';
import { OrbitControls } from 'three/examples/jsm/controls/OrbitControls.js';
import { getVoxelTextures, type VoxelTextures } from './textures';
import {
  decodeWireMask,
  type BlockState,
  type ChipView,
  type Dir,
  type HorizontalDir,
  type InteractionMode,
  type PortDir,
  type PortKind,
  type SelectedPlacement,
  type ViewState,
} from './types';

export type EncapStage = 'idle' | 'selecting' | 'picking_ports';

export interface EncapPortMarker {
  internal_pos: [number, number, number];
  name: string;
  kind: PortKind;
  dir: PortDir;
}

interface SceneCanvasProps {
  viewState: ViewState | null;
  mode: InteractionMode;
  placement: SelectedPlacement;
  facing: HorizontalDir;
  chipRotation: number;
  chipMirrorX: boolean;
  maxLayerY: number | null;
  selectedPos: [number, number, number] | null;
  selectedChipId: number | null;
  encapStage: EncapStage;
  encapsulateBox: { min: [number, number, number]; max: [number, number, number] } | null;
  encapPorts: EncapPortMarker[];
  highlightedPortIdx: number | null;
  cameraResetNonce: number;
  onBlockInteract: (pos: [number, number, number]) => void;
  onBlockPlace: (pos: [number, number, number]) => void;
  onBlockDelete: (pos: [number, number, number]) => void;
  onBlockSelect: (pos: [number, number, number] | null, chipId: number | null) => void;
  onChipDrillIn: (chipId: number) => void;
  onChipRemove: (chipId: number) => void;
  onBoxSelectChange: (box: { min: [number, number, number]; max: [number, number, number] }) => void;
  onPickPortBlock: (pos: [number, number, number]) => void;
}

const DIR_VEC: Record<Dir, [number, number, number]> = {
  West: [-1, 0, 0],
  East: [1, 0, 0],
  Down: [0, -1, 0],
  Up: [0, 1, 0],
  North: [0, 0, -1],
  South: [0, 0, 1],
};

function horizYaw(h: HorizontalDir): number {
  switch (h) {
    case 'North':
      return 0;
    case 'East':
      return -Math.PI / 2;
    case 'South':
      return Math.PI;
    case 'West':
      return Math.PI / 2;
  }
}

function dirToQuatFromUp(dir: Dir): THREE.Quaternion {
  const q = new THREE.Quaternion();
  switch (dir) {
    case 'Up':
      return q;
    case 'Down':
      return q.setFromAxisAngle(new THREE.Vector3(1, 0, 0), Math.PI);
    case 'North':
      return q.setFromAxisAngle(new THREE.Vector3(1, 0, 0), -Math.PI / 2);
    case 'South':
      return q.setFromAxisAngle(new THREE.Vector3(1, 0, 0), Math.PI / 2);
    case 'East':
      return q.setFromAxisAngle(new THREE.Vector3(0, 0, 1), -Math.PI / 2);
    case 'West':
      return q.setFromAxisAngle(new THREE.Vector3(0, 0, 1), Math.PI / 2);
  }
}

function wirePowerColor(power: number): THREE.Color {
  const t = Math.max(0, Math.min(15, power)) / 15;
  const r = 0.28 + t * 0.72;
  const g = 0.05 + t * t * 0.14;
  const b = 0.04 + t * t * 0.06;
  return new THREE.Color(r, g, b);
}

function makeChipLabelTexture(title: string, subtitle: string): THREE.CanvasTexture {
  const canvas = document.createElement('canvas');
  canvas.width = 256;
  canvas.height = 96;
  const ctx = canvas.getContext('2d')!;
  ctx.fillStyle = '#1f3f38';
  ctx.fillRect(0, 0, 256, 96);
  ctx.strokeStyle = '#d4a656';
  ctx.lineWidth = 5;
  ctx.strokeRect(5, 5, 246, 86);

  ctx.fillStyle = '#f7f3eb';
  ctx.font = 'bold 28px "Space Grotesk", sans-serif';
  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
  ctx.fillText(title.slice(0, 14), 128, 38);

  ctx.fillStyle = '#c5ded6';
  ctx.font = '500 18px "JetBrains Mono", monospace';
  ctx.fillText(subtitle.slice(0, 18), 128, 70);

  const tex = new THREE.CanvasTexture(canvas);
  tex.colorSpace = THREE.SRGBColorSpace;
  tex.needsUpdate = true;
  return tex;
}

// 共享几何体池，避免每刻重建几何产生 GC 抖动
const GEO_CUBE = new THREE.BoxGeometry(1, 1, 1);
const GEO_SLAB = new THREE.BoxGeometry(1, 0.5, 1);
const GEO_BASE_PLATE = new THREE.BoxGeometry(1, 0.14, 1);
const GEO_WIRE_CENTER = new THREE.BoxGeometry(0.24, 0.04, 0.24);
const GEO_WIRE_ARM_Z = new THREE.BoxGeometry(0.18, 0.04, 0.42);
const GEO_WIRE_ARM_X = new THREE.BoxGeometry(0.42, 0.04, 0.18);
const GEO_WIRE_CLIMB = new THREE.BoxGeometry(0.18, 0.96, 0.04);
const GEO_TORCH_STICK = new THREE.BoxGeometry(0.14, 0.54, 0.14);
const GEO_TORCH_HEAD = new THREE.BoxGeometry(0.2, 0.2, 0.2);
const GEO_LOCK_BAR = new THREE.BoxGeometry(0.76, 0.12, 0.14);
const GEO_LEVER_BASE = new THREE.BoxGeometry(0.36, 0.14, 0.48);
const GEO_LEVER_ARM = new THREE.BoxGeometry(0.1, 0.52, 0.1);
const GEO_BUTTON = new THREE.BoxGeometry(0.42, 0.14, 0.28);
const GEO_PLATE = new THREE.BoxGeometry(0.84, 0.06, 0.84);
const GEO_PISTON_BASE = new THREE.BoxGeometry(1, 0.74, 1);
const GEO_PISTON_HEAD = new THREE.BoxGeometry(1, 0.26, 1);
const GEO_PISTON_ROD = new THREE.BoxGeometry(0.26, 0.78, 0.26);
const GEO_HOPPER_TOP = new THREE.BoxGeometry(0.96, 0.34, 0.96);
const GEO_HOPPER_MID = new THREE.BoxGeometry(0.54, 0.32, 0.54);
const GEO_HOPPER_SPOUT = new THREE.BoxGeometry(0.28, 0.28, 0.34);
const GEO_DROPPED = new THREE.BoxGeometry(0.28, 0.28, 0.28);
const GEO_PIN_PAD = new THREE.BoxGeometry(0.32, 0.08, 0.32);

interface MaterialBank {
  stone: THREE.MeshStandardMaterial;
  glass: THREE.MeshStandardMaterial;
  obsidian: THREE.MeshStandardMaterial;
  slime: THREE.MeshStandardMaterial;
  honey: THREE.MeshStandardMaterial;
  terracotta: THREE.MeshStandardMaterial;
  redstoneBlock: THREE.MeshStandardMaterial;
  target: THREE.MeshStandardMaterial;
  lampOff: THREE.MeshStandardMaterial;
  lampOn: THREE.MeshStandardMaterial;
  copperOff: THREE.MeshStandardMaterial;
  copperOn: THREE.MeshStandardMaterial;
  noteBlock: THREE.MeshStandardMaterial;
  pistonSide: THREE.MeshStandardMaterial;
  pistonWood: THREE.MeshStandardMaterial;
  pistonSticky: THREE.MeshStandardMaterial;
  chest: THREE.MeshStandardMaterial;
  barrel: THREE.MeshStandardMaterial;
  hopper: THREE.MeshStandardMaterial;
  dropper: THREE.MeshStandardMaterial;
  observerFace: THREE.MeshStandardMaterial;
  observerBack: THREE.MeshStandardMaterial;
  chipShell: THREE.MeshStandardMaterial;
  portRedstone: THREE.MeshStandardMaterial;
  portItem: THREE.MeshStandardMaterial;
  woodStick: THREE.MeshStandardMaterial;
  torchLit: THREE.MeshStandardMaterial;
  torchDim: THREE.MeshStandardMaterial;
  plateBase: THREE.MeshStandardMaterial;
  diodeLock: THREE.MeshStandardMaterial;
  brass: THREE.MeshStandardMaterial;
  wirePowers: THREE.MeshStandardMaterial[];
}

function createMaterialBank(tex: VoxelTextures): MaterialBank {
  const wirePowers: THREE.MeshStandardMaterial[] = [];
  for (let p = 0; p <= 15; p++) {
    const col = wirePowerColor(p);
    wirePowers.push(
      new THREE.MeshStandardMaterial({
        color: col,
        emissive: col,
        emissiveIntensity: p === 0 ? 0.04 : 0.25 + (p / 15) * 0.85,
        roughness: 0.55,
      }),
    );
  }

  return {
    stone: new THREE.MeshStandardMaterial({ map: tex.stone, roughness: 0.88 }),
    glass: new THREE.MeshStandardMaterial({
      map: tex.glass,
      transparent: true,
      opacity: 0.58,
      roughness: 0.2,
    }),
    obsidian: new THREE.MeshStandardMaterial({ map: tex.obsidian, roughness: 0.72 }),
    slime: new THREE.MeshStandardMaterial({
      map: tex.slime,
      transparent: true,
      opacity: 0.82,
      roughness: 0.35,
    }),
    honey: new THREE.MeshStandardMaterial({
      map: tex.honey,
      transparent: true,
      opacity: 0.85,
      roughness: 0.32,
    }),
    terracotta: new THREE.MeshStandardMaterial({ map: tex.terracotta, roughness: 0.55 }),
    redstoneBlock: new THREE.MeshStandardMaterial({
      map: tex.redstoneBlock,
      emissive: new THREE.Color('#c8281e'),
      emissiveIntensity: 0.35,
      roughness: 0.45,
    }),
    target: new THREE.MeshStandardMaterial({ map: tex.target, roughness: 0.82 }),
    lampOff: new THREE.MeshStandardMaterial({ map: tex.lampOff, roughness: 0.78 }),
    lampOn: new THREE.MeshStandardMaterial({
      map: tex.lampOn,
      emissive: new THREE.Color('#ffbe45'),
      emissiveIntensity: 0.75,
      roughness: 0.35,
    }),
    copperOff: new THREE.MeshStandardMaterial({ map: tex.copperOff, roughness: 0.52, metalness: 0.22 }),
    copperOn: new THREE.MeshStandardMaterial({
      map: tex.copperOn,
      emissive: new THREE.Color('#ffb838'),
      emissiveIntensity: 0.65,
      roughness: 0.42,
      metalness: 0.2,
    }),
    noteBlock: new THREE.MeshStandardMaterial({ map: tex.noteBlock, roughness: 0.8 }),
    pistonSide: new THREE.MeshStandardMaterial({ map: tex.pistonSide, roughness: 0.78 }),
    pistonWood: new THREE.MeshStandardMaterial({ map: tex.pistonTopWood, roughness: 0.72 }),
    pistonSticky: new THREE.MeshStandardMaterial({ map: tex.pistonTopSticky, roughness: 0.58 }),
    chest: new THREE.MeshStandardMaterial({ map: tex.chestSide, roughness: 0.76 }),
    barrel: new THREE.MeshStandardMaterial({ map: tex.barrelSide, roughness: 0.78 }),
    hopper: new THREE.MeshStandardMaterial({ map: tex.hopperIron, roughness: 0.48, metalness: 0.38 }),
    dropper: new THREE.MeshStandardMaterial({ map: tex.dropperFront, roughness: 0.82 }),
    observerFace: new THREE.MeshStandardMaterial({ map: tex.observerFace, roughness: 0.76 }),
    observerBack: new THREE.MeshStandardMaterial({ map: tex.observerBack, roughness: 0.76 }),
    chipShell: new THREE.MeshStandardMaterial({ map: tex.chipShell, roughness: 0.46, metalness: 0.16 }),
    portRedstone: new THREE.MeshStandardMaterial({
      map: tex.portRedstone,
      emissive: new THREE.Color('#b8241c'),
      emissiveIntensity: 0.28,
      roughness: 0.5,
    }),
    portItem: new THREE.MeshStandardMaterial({ map: tex.portItem, roughness: 0.45, metalness: 0.3 }),
    woodStick: new THREE.MeshStandardMaterial({ color: '#825e3c', roughness: 0.85 }),
    torchLit: new THREE.MeshStandardMaterial({
      color: '#ff4b3a',
      emissive: new THREE.Color('#ff2d1f'),
      emissiveIntensity: 0.95,
      roughness: 0.3,
    }),
    torchDim: new THREE.MeshStandardMaterial({ color: '#5c2620', roughness: 0.85 }),
    plateBase: new THREE.MeshStandardMaterial({ color: '#c4bdb0', roughness: 0.85 }),
    diodeLock: new THREE.MeshStandardMaterial({ color: '#2b2533', roughness: 0.6 }),
    brass: new THREE.MeshStandardMaterial({ color: '#d4a656', roughness: 0.36, metalness: 0.5 }),
    wirePowers,
  };
}

function buildBlockObject(
  state: BlockState,
  pos: [number, number, number],
  mats: MaterialBank,
  tagUserData: { blockPos: [number, number, number] },
): THREE.Object3D | null {
  const group = new THREE.Group();
  group.position.set(pos[0], pos[1], pos[2]);

  const addMesh = (
    geo: THREE.BufferGeometry,
    mat: THREE.Material | THREE.Material[],
    ox = 0,
    oy = 0,
    oz = 0,
  ) => {
    const m = new THREE.Mesh(geo, mat);
    m.position.set(ox, oy, oz);
    m.castShadow = true;
    m.receiveShadow = true;
    m.userData = tagUserData;
    group.add(m);
    return m;
  };

  if (state === 'Air' || state === 'MovingPiston') return null;
  if (state === 'Solid') {
    addMesh(GEO_CUBE, mats.stone);
    return group;
  }
  if (state === 'Glass') {
    const m = addMesh(GEO_CUBE, mats.glass);
    m.castShadow = false;
    return group;
  }
  if (state === 'Obsidian') {
    addMesh(GEO_CUBE, mats.obsidian);
    return group;
  }
  if (state === 'Slime') {
    addMesh(GEO_CUBE, mats.slime);
    return group;
  }
  if (state === 'Honey') {
    addMesh(GEO_CUBE, mats.honey);
    return group;
  }
  if (state === 'RedstoneBlock') {
    addMesh(GEO_CUBE, mats.redstoneBlock);
    return group;
  }

  if ('Slab' in state) {
    const half = state.Slab.half;
    if (half === 'Double') {
      addMesh(GEO_CUBE, mats.stone);
    } else {
      addMesh(GEO_SLAB, mats.stone, 0, half === 'Top' ? 0.25 : -0.25, 0);
    }
    return group;
  }

  if ('GlazedTerracotta' in state) {
    const m = addMesh(GEO_CUBE, mats.terracotta);
    m.rotation.y = horizYaw(state.GlazedTerracotta.facing);
    return group;
  }

  if ('Target' in state) {
    addMesh(GEO_CUBE, mats.target);
    return group;
  }

  if ('RedstoneLamp' in state) {
    addMesh(GEO_CUBE, state.RedstoneLamp.lit ? mats.lampOn : mats.lampOff);
    return group;
  }

  if ('CopperBulb' in state) {
    addMesh(GEO_CUBE, state.CopperBulb.lit ? mats.copperOn : mats.copperOff);
    return group;
  }

  if ('NoteBlock' in state) {
    addMesh(GEO_CUBE, mats.noteBlock);
    return group;
  }

  if ('Chest' in state) {
    const m = addMesh(GEO_CUBE, mats.chest);
    m.scale.set(0.88, 0.88, 0.88);
    m.position.y = -0.06;
    m.rotation.y = horizYaw(state.Chest.facing);
    return group;
  }

  if ('Barrel' in state) {
    addMesh(GEO_CUBE, mats.barrel);
    return group;
  }

  if ('Dropper' in state) {
    const m = addMesh(GEO_CUBE, mats.dropper);
    m.quaternion.copy(dirToQuatFromUp(state.Dropper.facing));
    return group;
  }

  if ('Observer' in state) {
    const sideMat = mats.pistonSide;
    const backMat = state.Observer.powered ? mats.torchLit : mats.observerBack;
    // BoxGeometry faces: +X, -X, +Y, -Y, +Z, -Z -> orient +Y as facing!
    const faceMats = [sideMat, sideMat, mats.observerFace, backMat, sideMat, sideMat];
    const m = addMesh(GEO_CUBE, faceMats);
    m.quaternion.copy(dirToQuatFromUp(state.Observer.facing));
    return group;
  }

  if ('RedstoneWire' in state) {
    const { power, mask } = state.RedstoneWire;
    const wmat = mats.wirePowers[Math.max(0, Math.min(15, power))];
    const conn = decodeWireMask(mask);
    const yBase = -0.475;
    addMesh(GEO_WIRE_CENTER, wmat, 0, yBase, 0);
    if (conn.north > 0) addMesh(GEO_WIRE_ARM_Z, wmat, 0, yBase, -0.29);
    if (conn.south > 0) addMesh(GEO_WIRE_ARM_Z, wmat, 0, yBase, 0.29);
    if (conn.east > 0) addMesh(GEO_WIRE_ARM_X, wmat, 0.29, yBase, 0);
    if (conn.west > 0) addMesh(GEO_WIRE_ARM_X, wmat, -0.29, yBase, 0);
    if (conn.north === 2) addMesh(GEO_WIRE_CLIMB, wmat, 0, 0, -0.48);
    if (conn.south === 2) addMesh(GEO_WIRE_CLIMB, wmat, 0, 0, 0.48);
    if (conn.east === 2) {
      const m = addMesh(GEO_WIRE_CLIMB, wmat, 0.48, 0, 0);
      m.rotation.y = Math.PI / 2;
    }
    if (conn.west === 2) {
      const m = addMesh(GEO_WIRE_CLIMB, wmat, -0.48, 0, 0);
      m.rotation.y = Math.PI / 2;
    }
    return group;
  }

  if ('RedstoneTorch' in state) {
    const { mount, lit } = state.RedstoneTorch;
    const holder = new THREE.Group();
    const stick = new THREE.Mesh(GEO_TORCH_STICK, mats.woodStick);
    stick.position.y = -0.23;
    stick.userData = tagUserData;
    const head = new THREE.Mesh(GEO_TORCH_HEAD, lit ? mats.torchLit : mats.torchDim);
    head.position.y = 0.08;
    head.userData = tagUserData;
    holder.add(stick, head);

    if (mount !== 'Floor') {
      const tilt = 0.42;
      if (mount === 'WallNorth') {
        holder.position.set(0, 0.14, 0.34);
        holder.rotation.x = -tilt;
      } else if (mount === 'WallSouth') {
        holder.position.set(0, 0.14, -0.34);
        holder.rotation.x = tilt;
      } else if (mount === 'WallEast') {
        holder.position.set(-0.34, 0.14, 0);
        holder.rotation.z = -tilt;
      } else if (mount === 'WallWest') {
        holder.position.set(0.34, 0.14, 0);
        holder.rotation.z = tilt;
      }
    }
    group.add(holder);
    return group;
  }

  if ('Repeater' in state) {
    const { facing, delay, powered, locked } = state.Repeater;
    const sub = new THREE.Group();
    sub.rotation.y = horizYaw(facing);
    const base = new THREE.Mesh(GEO_BASE_PLATE, mats.plateBase);
    base.position.y = -0.43;
    base.receiveShadow = true;
    base.userData = tagUserData;
    sub.add(base);

    const tMat = powered ? mats.torchLit : mats.torchDim;
    // 前方固定火把 (-Z 为输出朝向 North)
    const front = new THREE.Mesh(GEO_TORCH_HEAD, tMat);
    front.position.set(0, -0.24, -0.32);
    front.userData = tagUserData;
    sub.add(front);

    // 后方可调档位火把 (delay 1..=4)
    const zOffset = -0.08 + (delay - 1) * 0.14;
    if (locked) {
      const bar = new THREE.Mesh(GEO_LOCK_BAR, mats.diodeLock);
      bar.position.set(0, -0.28, zOffset);
      bar.userData = tagUserData;
      sub.add(bar);
    } else {
      const back = new THREE.Mesh(GEO_TORCH_HEAD, tMat);
      back.position.set(0, -0.24, zOffset);
      back.userData = tagUserData;
      sub.add(back);
    }

    group.add(sub);
    return group;
  }

  if ('Comparator' in state) {
    const { facing, mode, output } = state.Comparator;
    const sub = new THREE.Group();
    sub.rotation.y = horizYaw(facing);
    const base = new THREE.Mesh(GEO_BASE_PLATE, mats.plateBase);
    base.position.y = -0.43;
    base.receiveShadow = true;
    base.userData = tagUserData;
    sub.add(base);

    const rearMat = output > 0 ? mats.torchLit : mats.torchDim;
    for (const x of [-0.24, 0.24]) {
      const t = new THREE.Mesh(GEO_TORCH_HEAD, rearMat);
      t.position.set(x, -0.24, 0.25);
      t.userData = tagUserData;
      sub.add(t);
    }
    const frontMat = mode === 'Subtract' ? mats.torchLit : mats.torchDim;
    const front = new THREE.Mesh(GEO_TORCH_HEAD, frontMat);
    front.position.set(0, -0.24, -0.3);
    front.userData = tagUserData;
    sub.add(front);

    group.add(sub);
    return group;
  }

  if ('Lever' in state) {
    const { attach, facing, powered } = state.Lever;
    const sub = new THREE.Group();
    sub.rotation.y = horizYaw(facing);
    const base = new THREE.Mesh(GEO_LEVER_BASE, mats.stone);
    base.position.y = -0.43;
    base.userData = tagUserData;
    const arm = new THREE.Mesh(GEO_LEVER_ARM, powered ? mats.torchLit : mats.woodStick);
    arm.position.set(0, -0.2, powered ? -0.1 : 0.1);
    arm.rotation.x = powered ? -0.58 : 0.58;
    arm.userData = tagUserData;
    sub.add(base, arm);
    if (attach === 'Wall') {
      sub.position.set(0, 0.15, 0.28);
      sub.rotation.x = -Math.PI / 2;
    } else if (attach === 'Ceiling') {
      sub.rotation.x = Math.PI;
    }
    group.add(sub);
    return group;
  }

  if ('Button' in state) {
    const { facing, powered } = state.Button;
    const m = addMesh(GEO_BUTTON, powered ? mats.torchLit : mats.stone, 0, powered ? -0.46 : -0.43, 0);
    m.rotation.y = horizYaw(facing);
    return group;
  }

  if ('PressurePlate' in state) {
    const { kind, power } = state.PressurePlate;
    const mat =
      power > 0
        ? mats.torchLit
        : kind === 'Wood'
          ? mats.pistonWood
          : kind === 'LightWeighted'
            ? mats.brass
            : mats.stone;
    addMesh(GEO_PLATE, mat, 0, power > 0 ? -0.48 : -0.46, 0);
    return group;
  }

  if ('Piston' in state) {
    const { sticky, facing, extended } = state.Piston;
    const sub = new THREE.Group();
    sub.quaternion.copy(dirToQuatFromUp(facing));
    if (extended) {
      const base = new THREE.Mesh(GEO_PISTON_BASE, mats.pistonSide);
      base.position.y = -0.13;
      base.castShadow = true;
      base.receiveShadow = true;
      base.userData = tagUserData;
      sub.add(base);
    } else {
      const topMat = sticky ? mats.pistonSticky : mats.pistonWood;
      const cube = new THREE.Mesh(GEO_CUBE, [
        mats.pistonSide,
        mats.pistonSide,
        topMat,
        mats.pistonSide,
        mats.pistonSide,
        mats.pistonSide,
      ]);
      cube.castShadow = true;
      cube.receiveShadow = true;
      cube.userData = tagUserData;
      sub.add(cube);
    }
    group.add(sub);
    return group;
  }

  if ('PistonHead' in state) {
    const { sticky, facing } = state.PistonHead;
    const sub = new THREE.Group();
    sub.quaternion.copy(dirToQuatFromUp(facing));
    const head = new THREE.Mesh(GEO_PISTON_HEAD, sticky ? mats.pistonSticky : mats.pistonWood);
    head.position.y = 0.37;
    head.castShadow = true;
    head.userData = tagUserData;
    const rod = new THREE.Mesh(GEO_PISTON_ROD, mats.pistonWood);
    rod.position.y = -0.12;
    rod.userData = tagUserData;
    sub.add(head, rod);
    group.add(sub);
    return group;
  }

  if ('Hopper' in state) {
    const { facing, enabled } = state.Hopper;
    const hMat = enabled ? mats.hopper : mats.diodeLock;
    addMesh(GEO_HOPPER_TOP, hMat, 0, 0.32, 0);
    addMesh(GEO_HOPPER_MID, hMat, 0, -0.02, 0);
    const spout = addMesh(GEO_HOPPER_SPOUT, hMat, 0, -0.32, 0);
    if (facing === 'North') spout.position.set(0, -0.24, -0.32);
    else if (facing === 'South') spout.position.set(0, -0.24, 0.32);
    else if (facing === 'East') spout.position.set(0.32, -0.24, 0);
    else if (facing === 'West') spout.position.set(-0.32, -0.24, 0);
    return group;
  }

  if ('RedstonePort' in state) {
    const p = state.RedstonePort.power;
    addMesh(GEO_CUBE, p > 0 ? mats.wirePowers[p] : mats.portRedstone);
    return group;
  }

  if ('ItemPort' in state) {
    addMesh(GEO_CUBE, mats.portItem);
    return group;
  }

  return null;
}

function buildChipObject(
  chip: ChipView,
  mats: MaterialBank,
  isSelected: boolean,
  labelTexCache: Map<string, THREE.CanvasTexture>,
): THREE.Group {
  const group = new THREE.Group();
  const [rw, rh, rd] = chip.rotated_size;
  const cx = chip.origin[0] + (rw - 1) / 2;
  const cy = chip.origin[1] + (rh - 1) / 2;
  const cz = chip.origin[2] + (rd - 1) / 2;

  const labelKey = `${chip.module_id}|${chip.label}`;
  let topTex = labelTexCache.get(labelKey);
  if (!topTex) {
    topTex = makeChipLabelTexture(chip.label, `${chip.shell_size.join('×')} · ${chip.ports.length}P`);
    labelTexCache.set(labelKey, topTex);
  }
  const topMat = new THREE.MeshStandardMaterial({
    map: topTex,
    roughness: 0.4,
    metalness: 0.14,
  });

  const bodyGeo = new THREE.BoxGeometry(rw - 0.04, rh - 0.04, rd - 0.04);
  const body = new THREE.Mesh(bodyGeo, [
    mats.chipShell,
    mats.chipShell,
    topMat,
    mats.chipShell,
    mats.chipShell,
    mats.chipShell,
  ]);
  body.position.set(cx, cy, cz);
  body.castShadow = true;
  body.receiveShadow = true;
  body.userData = { chipId: chip.id, blockPos: chip.origin };
  group.add(body);

  if (isSelected) {
    const edges = new THREE.EdgesGeometry(new THREE.BoxGeometry(rw + 0.03, rh + 0.03, rd + 0.03));
    const line = new THREE.LineSegments(
      edges,
      new THREE.LineBasicMaterial({ color: '#d4a656' }),
    );
    line.position.set(cx, cy, cz);
    // 装饰性选中线框绝不拦截射线拾取（否则双击第 2 下会命中线框导致无法钻入）
    line.raycast = () => {};
    group.add(line);
  }

  // 渲染芯片 6 个外表面上的所有红石/物品引脚焊盘
  for (const port of chip.ports) {
    const [dx, dy, dz] = DIR_VEC[port.outer_face];
    const px = port.world_pos[0] + dx * 0.49;
    const py = port.world_pos[1] + dy * 0.49;
    const pz = port.world_pos[2] + dz * 0.49;
    const padMat =
      port.kind === 'Item'
        ? mats.brass
        : port.power > 0
          ? mats.wirePowers[Math.min(15, port.power)]
          : mats.portRedstone;
    const pad = new THREE.Mesh(GEO_PIN_PAD, padMat);
    pad.position.set(px, py, pz);
    pad.quaternion.copy(dirToQuatFromUp(port.outer_face));
    pad.userData = { chipId: chip.id, blockPos: port.world_pos };
    group.add(pad);
  }

  return group;
}

export const SceneCanvas: React.FC<SceneCanvasProps> = ({
  viewState,
  mode,
  placement,
  facing,
  chipRotation,
  chipMirrorX,
  maxLayerY,
  selectedPos,
  selectedChipId,
  encapStage,
  encapsulateBox,
  encapPorts,
  highlightedPortIdx,
  cameraResetNonce,
  onBlockInteract,
  onBlockPlace,
  onBlockDelete,
  onBlockSelect,
  onChipDrillIn,
  onChipRemove,
  onBoxSelectChange,
  onPickPortBlock,
}) => {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const sceneRef = useRef<THREE.Scene | null>(null);
  const cameraRef = useRef<THREE.PerspectiveCamera | null>(null);
  const controlsRef = useRef<OrbitControls | null>(null);
  const worldGroupRef = useRef<THREE.Group | null>(null);
  const overlayGroupRef = useRef<THREE.Group | null>(null);
  const ghostMeshRef = useRef<THREE.Mesh | null>(null);
  const matsRef = useRef<MaterialBank | null>(null);
  const labelTexCacheRef = useRef<Map<string, THREE.CanvasTexture>>(new Map());
  const hoveredCellRef = useRef<{ hitPos: [number, number, number]; placePos: [number, number, number]; chipId: number | null } | null>(null);

  // 最新回调函数与状态存入 ref 避免重绑指针事件
  const propsRef = useRef({
    viewState,
    mode,
    placement,
    facing,
    chipRotation,
    chipMirrorX,
    encapStage,
    encapsulateBox,
    onBlockInteract,
    onBlockPlace,
    onBlockDelete,
    onBlockSelect,
    onChipDrillIn,
    onChipRemove,
    onBoxSelectChange,
    onPickPortBlock,
  });
  propsRef.current = {
    viewState,
    mode,
    placement,
    facing,
    chipRotation,
    chipMirrorX,
    encapStage,
    encapsulateBox,
    onBlockInteract,
    onBlockPlace,
    onBlockDelete,
    onBlockSelect,
    onChipDrillIn,
    onChipRemove,
    onBoxSelectChange,
    onPickPortBlock,
  };

  // 进入 3D 框选阶段时把左键让给框选拖拽，右键无缝负责旋转镜头
  useEffect(() => {
    const ctrl = controlsRef.current;
    if (!ctrl) return;
    if (encapStage === 'selecting') {
      ctrl.mouseButtons = {
        LEFT: null as unknown as THREE.MOUSE,
        MIDDLE: THREE.MOUSE.DOLLY,
        RIGHT: THREE.MOUSE.ROTATE,
      };
    } else {
      ctrl.mouseButtons = {
        LEFT: THREE.MOUSE.ROTATE,
        MIDDLE: THREE.MOUSE.DOLLY,
        RIGHT: THREE.MOUSE.PAN,
      };
    }
  }, [encapStage]);

  // 初始化 Three.js 场景与日光工坊环境
  useEffect(() => {
    const container = containerRef.current;
    if (!container) return;

    const scene = new THREE.Scene();
    scene.background = new THREE.Color('#e8edf0');
    scene.fog = new THREE.Fog('#e8edf0', 52, 130);
    sceneRef.current = scene;

    const camera = new THREE.PerspectiveCamera(
      40,
      container.clientWidth / Math.max(1, container.clientHeight),
      0.1,
      260,
    );
    camera.position.set(16, 17, 19);
    cameraRef.current = camera;

    const renderer = new THREE.WebGLRenderer({ antialias: true });
    renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
    renderer.setSize(container.clientWidth, container.clientHeight);
    renderer.shadowMap.enabled = true;
    renderer.shadowMap.type = THREE.PCFSoftShadowMap;
    renderer.toneMapping = THREE.ACESFilmicToneMapping;
    renderer.toneMappingExposure = 1.06;
    container.appendChild(renderer.domElement);

    const controls = new OrbitControls(camera, renderer.domElement);
    controls.enableDamping = true;
    controls.dampingFactor = 0.08;
    controls.maxPolarAngle = Math.PI / 2 - 0.04;
    controls.minDistance = 4;
    controls.maxDistance = 85;
    controls.target.set(6, 1, 2);
    controls.update();
    controlsRef.current = controls;

    // 柔和日光工坊三点布光
    const hemi = new THREE.HemisphereLight('#f8fbff', '#d4cab8', 0.85);
    scene.add(hemi);

    const sun = new THREE.DirectionalLight('#fffaf0', 1.35);
    sun.position.set(22, 34, 18);
    sun.castShadow = true;
    sun.shadow.mapSize.set(2048, 2048);
    sun.shadow.camera.near = 2;
    sun.shadow.camera.far = 110;
    const d = 32;
    sun.shadow.camera.left = -d;
    sun.shadow.camera.right = d;
    sun.shadow.camera.top = d;
    sun.shadow.camera.bottom = -d;
    sun.shadow.bias = -0.0005;
    scene.add(sun);

    const rim = new THREE.DirectionalLight('#c9e4de', 0.35);
    rim.position.set(-18, 14, -20);
    scene.add(rim);

    // 淡色制图桌面底座网格
    const grid = new THREE.GridHelper(64, 64, '#bfb6a6', '#d6cfc2');
    grid.position.y = -0.505;
    scene.add(grid);

    const groundPlane = new THREE.Mesh(
      new THREE.PlaneGeometry(128, 128),
      new THREE.ShadowMaterial({ opacity: 0.14 }),
    );
    groundPlane.rotation.x = -Math.PI / 2;
    groundPlane.position.y = -0.504;
    groundPlane.receiveShadow = true;
    groundPlane.userData = { isGround: true };
    scene.add(groundPlane);

    const worldGroup = new THREE.Group();
    scene.add(worldGroup);
    worldGroupRef.current = worldGroup;

    const overlayGroup = new THREE.Group();
    scene.add(overlayGroup);
    overlayGroupRef.current = overlayGroup;

    const ghost = new THREE.Mesh(
      new THREE.BoxGeometry(1.02, 1.02, 1.02),
      new THREE.MeshBasicMaterial({
        color: '#256f5e',
        transparent: true,
        opacity: 0.28,
        depthWrite: false,
      }),
    );
    ghost.visible = false;
    scene.add(ghost);
    ghostMeshRef.current = ghost;

    matsRef.current = createMaterialBank(getVoxelTextures());

    // 射线拾取与鼠标交互（含 3D 拖拽框选与引脚点选）
    const raycaster = new THREE.Raycaster();
    const pointer = new THREE.Vector2();
    let pointerDownPos = { x: 0, y: 0 };
    let dragAnchor: [number, number, number] | null = null;
    let dragPlaneY = 0;
    let lastChipClick: { chipId: number; time: number; x: number; y: number } | null = null;
    let lastDrillTime = 0;

    const raycastPlaneAtY = (clientX: number, clientY: number, yLevel: number): [number, number, number] | null => {
      const rect = renderer.domElement.getBoundingClientRect();
      pointer.x = ((clientX - rect.left) / rect.width) * 2 - 1;
      pointer.y = -((clientY - rect.top) / rect.height) * 2 + 1;
      raycaster.setFromCamera(pointer, camera);
      const plane = new THREE.Plane(new THREE.Vector3(0, 1, 0), -yLevel);
      const hitPt = new THREE.Vector3();
      if (!raycaster.ray.intersectPlane(plane, hitPt)) return null;
      return [Math.round(hitPt.x), Math.round(yLevel), Math.round(hitPt.z)];
    };

    const computeAutoYBox = (
      a: [number, number, number],
      b: [number, number, number],
    ): { min: [number, number, number]; max: [number, number, number] } => {
      const minX = Math.min(a[0], b[0]);
      const maxX = Math.max(a[0], b[0]);
      const minZ = Math.min(a[2], b[2]);
      const maxZ = Math.max(a[2], b[2]);
      let minY = Math.min(a[1], b[1]);
      let maxY = Math.max(a[1], b[1]);

      const vs = propsRef.current.viewState;
      if (vs) {
        let foundAny = false;
        let lo = Infinity;
        let hi = -Infinity;
        for (const blk of vs.blocks) {
          const [x, y, z] = blk.pos;
          if (x >= minX && x <= maxX && z >= minZ && z <= maxZ) {
            foundAny = true;
            if (y < lo) lo = y;
            if (y > hi) hi = y;
          }
        }
        for (const chip of vs.chips) {
          const [ox, oy, oz] = chip.origin;
          const [rw, rh, rd] = chip.rotated_size;
          if (ox + rw - 1 >= minX && ox <= maxX && oz + rd - 1 >= minZ && oz <= maxZ) {
            foundAny = true;
            if (oy < lo) lo = oy;
            if (oy + rh - 1 > hi) hi = oy + rh - 1;
          }
        }
        if (foundAny) {
          minY = lo;
          maxY = Math.max(hi, lo);
        }
      }
      return { min: [minX, Math.max(0, minY), minZ], max: [maxX, Math.max(1, maxY), maxZ] };
    };

    const pickTarget = (clientX: number, clientY: number) => {
      const rect = renderer.domElement.getBoundingClientRect();
      pointer.x = ((clientX - rect.left) / rect.width) * 2 - 1;
      pointer.y = -((clientY - rect.top) / rect.height) * 2 + 1;
      raycaster.setFromCamera(pointer, camera);

      const candidates: THREE.Object3D[] = [...worldGroup.children, groundPlane];
      const hits = raycaster.intersectObjects(candidates, true);
      const hit = hits.find((h) => {
        if (!(h.object instanceof THREE.Mesh)) return false;
        const ud = h.object.userData as { blockPos?: [number, number, number]; isGround?: boolean };
        return Boolean(ud.blockPos || ud.isGround);
      });
      if (!hit) return null;

      const ud = hit.object.userData as {
        blockPos?: [number, number, number];
        chipId?: number;
        isGround?: boolean;
      };
      if (ud.isGround) {
        const gx = Math.round(hit.point.x);
        const gz = Math.round(hit.point.z);
        return {
          hitPos: [gx, -1, gz] as [number, number, number],
          placePos: [gx, 0, gz] as [number, number, number],
          chipId: null,
        };
      }
      if (!ud.blockPos) return null;
      const n = hit.face?.normal
        ? hit.face.normal.clone().transformDirection(hit.object.matrixWorld)
        : new THREE.Vector3(0, 1, 0);
      const nx = Math.round(n.x);
      const ny = Math.round(n.y);
      const nz = Math.round(n.z);
      return {
        hitPos: ud.blockPos,
        placePos: [
          ud.blockPos[0] + nx,
          ud.blockPos[1] + ny,
          ud.blockPos[2] + nz,
        ] as [number, number, number],
        chipId: ud.chipId ?? null,
      };
    };

    const handlePointerMove = (e: PointerEvent) => {
      const p = propsRef.current;

      // 3D 框选拖拽中：实时更新选区包围盒
      if (p.encapStage === 'selecting' && dragAnchor) {
        const picked = pickTarget(e.clientX, e.clientY);
        const cur =
          picked && picked.hitPos[1] >= 0
            ? picked.hitPos
            : raycastPlaneAtY(e.clientX, e.clientY, dragPlaneY);
        if (cur) {
          p.onBoxSelectChange(computeAutoYBox(dragAnchor, cur));
        }
        return;
      }

      const picked = pickTarget(e.clientX, e.clientY);
      hoveredCellRef.current = picked;
      const g = ghostMeshRef.current;
      if (!g) return;
      if (!picked) {
        g.visible = false;
        return;
      }

      if (p.encapStage === 'selecting') {
        const cell = picked.hitPos[1] >= 0 ? picked.hitPos : picked.placePos;
        g.visible = true;
        g.scale.set(1.04, 1.04, 1.04);
        g.position.set(cell[0], cell[1], cell[2]);
        (g.material as THREE.MeshBasicMaterial).color.set('#256f5e');
        return;
      }

      if (p.encapStage === 'picking_ports') {
        const box = p.encapsulateBox;
        const hp = picked.hitPos;
        if (
          box &&
          picked.chipId === null &&
          hp[1] >= 0 &&
          hp[0] >= box.min[0] &&
          hp[0] <= box.max[0] &&
          hp[1] >= box.min[1] &&
          hp[1] <= box.max[1] &&
          hp[2] >= box.min[2] &&
          hp[2] <= box.max[2]
        ) {
          g.visible = true;
          g.scale.set(1.08, 1.08, 1.08);
          g.position.set(hp[0], hp[1], hp[2]);
          (g.material as THREE.MeshBasicMaterial).color.set('#d4a656');
        } else {
          g.visible = false;
        }
        return;
      }

      if (p.mode === 'build') {
        g.visible = true;
        const mat = g.material as THREE.MeshBasicMaterial;
        if (p.placement.kind === 'chip') {
          const [w, h, dSize] = p.placement.module.shell_size;
          const swapped = p.chipRotation % 2 === 1;
          const rw = swapped ? dSize : w;
          const rd = swapped ? w : dSize;
          g.scale.set(rw, h, rd);
          g.position.set(
            picked.placePos[0] + (rw - 1) / 2,
            picked.placePos[1] + (h - 1) / 2,
            picked.placePos[2] + (rd - 1) / 2,
          );
          mat.color.set('#256f5e');
        } else {
          g.scale.set(1, 1, 1);
          g.position.set(picked.placePos[0], picked.placePos[1], picked.placePos[2]);
          mat.color.set('#256f5e');
        }
      } else if (p.mode === 'delete' && picked.hitPos[1] >= 0) {
        g.visible = true;
        g.scale.set(1.04, 1.04, 1.04);
        g.position.set(picked.hitPos[0], picked.hitPos[1], picked.hitPos[2]);
        (g.material as THREE.MeshBasicMaterial).color.set('#c8281e');
      } else {
        g.visible = false;
      }
    };

    const handlePointerDown = (e: PointerEvent) => {
      pointerDownPos = { x: e.clientX, y: e.clientY };
      const p = propsRef.current;
      if (p.encapStage === 'selecting' && e.button === 0) {
        const picked = pickTarget(e.clientX, e.clientY);
        const startCell =
          picked && picked.hitPos[1] >= 0
            ? picked.hitPos
            : picked
              ? picked.placePos
              : raycastPlaneAtY(e.clientX, e.clientY, 0);
        if (startCell) {
          dragAnchor = startCell;
          dragPlaneY = startCell[1];
          try {
            renderer.domElement.setPointerCapture(e.pointerId);
          } catch {
            // 部分合成鼠标事件无有效 pointerId，忽略即可
          }
          p.onBoxSelectChange(computeAutoYBox(startCell, startCell));
        }
      }
    };

    const handlePointerCancel = () => {
      dragAnchor = null;
    };

    const handlePointerUp = (e: PointerEvent) => {
      const p = propsRef.current;
      if (p.encapStage === 'selecting' && e.button === 0 && dragAnchor) {
        try {
          if (renderer.domElement.hasPointerCapture(e.pointerId)) {
            renderer.domElement.releasePointerCapture(e.pointerId);
          }
        } catch {
          // 忽略释放失败
        }
        const picked = pickTarget(e.clientX, e.clientY);
        const endCell =
          picked && picked.hitPos[1] >= 0
            ? picked.hitPos
            : raycastPlaneAtY(e.clientX, e.clientY, dragPlaneY);
        if (endCell) {
          p.onBoxSelectChange(computeAutoYBox(dragAnchor, endCell));
        }
        dragAnchor = null;
        return;
      }

      const dist = Math.hypot(e.clientX - pointerDownPos.x, e.clientY - pointerDownPos.y);
      if (dist > 6 || e.button !== 0) return;
      const picked = pickTarget(e.clientX, e.clientY);

      if (p.encapStage === 'picking_ports') {
        if (picked && picked.hitPos[1] >= 0) {
          p.onPickPortBlock(picked.hitPos);
        }
        return;
      }

      if (!picked) {
        p.onBlockSelect(null, null);
        return;
      }

      if (p.mode === 'interact') {
        if (picked.chipId !== null) {
          const now = performance.now();
          if (
            lastChipClick &&
            lastChipClick.chipId === picked.chipId &&
            now - lastChipClick.time < 420 &&
            Math.hypot(e.clientX - lastChipClick.x, e.clientY - lastChipClick.y) < 18
          ) {
            lastChipClick = null;
            lastDrillTime = now;
            p.onChipDrillIn(picked.chipId);
            return;
          }
          lastChipClick = { chipId: picked.chipId, time: now, x: e.clientX, y: e.clientY };
          p.onBlockSelect(picked.hitPos, picked.chipId);
        } else if (picked.hitPos[1] >= 0) {
          lastChipClick = null;
          p.onBlockSelect(picked.hitPos, null);
          p.onBlockInteract(picked.hitPos);
        }
      } else if (p.mode === 'build') {
        lastChipClick = null;
        p.onBlockPlace(picked.placePos);
      } else if (p.mode === 'delete') {
        lastChipClick = null;
        if (picked.chipId !== null) {
          p.onChipRemove(picked.chipId);
        } else if (picked.hitPos[1] >= 0) {
          p.onBlockDelete(picked.hitPos);
        }
      }
    };

    const handleDblClick = (e: MouseEvent) => {
      if (propsRef.current.encapStage !== 'idle') return;
      if (performance.now() - lastDrillTime < 450) return;
      const picked = pickTarget(e.clientX, e.clientY);
      if (picked && picked.chipId !== null) {
        lastChipClick = null;
        lastDrillTime = performance.now();
        propsRef.current.onChipDrillIn(picked.chipId);
      }
    };

    const dom = renderer.domElement;
    dom.addEventListener('pointermove', handlePointerMove);
    dom.addEventListener('pointerdown', handlePointerDown);
    dom.addEventListener('pointerup', handlePointerUp);
    dom.addEventListener('pointercancel', handlePointerCancel);
    dom.addEventListener('dblclick', handleDblClick);

    const onResize = () => {
      if (!container) return;
      camera.aspect = container.clientWidth / Math.max(1, container.clientHeight);
      camera.updateProjectionMatrix();
      renderer.setSize(container.clientWidth, container.clientHeight);
    };
    window.addEventListener('resize', onResize);

    let raf = 0;
    const animate = () => {
      raf = requestAnimationFrame(animate);
      controls.update();
      renderer.render(scene, camera);
    };
    animate();

    return () => {
      cancelAnimationFrame(raf);
      window.removeEventListener('resize', onResize);
      dom.removeEventListener('pointermove', handlePointerMove);
      dom.removeEventListener('pointerdown', handlePointerDown);
      dom.removeEventListener('pointerup', handlePointerUp);
      dom.removeEventListener('pointercancel', handlePointerCancel);
      dom.removeEventListener('dblclick', handleDblClick);
      controls.dispose();
      renderer.dispose();
      container.removeChild(dom);
    };
  }, []);

  // 切换预设或钻入/退出芯片子世界时自动居中对焦镜头
  useEffect(() => {
    const cam = cameraRef.current;
    const ctrl = controlsRef.current;
    if (!cam || !ctrl || !viewState) return;
    const pts: Array<[number, number, number]> = [
      ...viewState.blocks.map((b) => b.pos),
      ...viewState.chips.map((c) => c.origin),
    ];
    if (pts.length === 0) {
      ctrl.target.set(0, 0.5, 0);
      cam.position.set(12, 13, 14);
      ctrl.update();
      return;
    }
    let minX = Infinity,
      maxX = -Infinity,
      minY = Infinity,
      maxY = -Infinity,
      minZ = Infinity,
      maxZ = -Infinity;
    for (const [x, y, z] of pts) {
      if (x < minX) minX = x;
      if (x > maxX) maxX = x;
      if (y < minY) minY = y;
      if (y > maxY) maxY = y;
      if (z < minZ) minZ = z;
      if (z > maxZ) maxZ = z;
    }
    const cx = (minX + maxX) / 2;
    const cy = (minY + maxY) / 2;
    const cz = (minZ + maxZ) / 2;
    const span = Math.max(maxX - minX, maxZ - minZ, maxY - minY, 6);
    ctrl.target.set(cx, cy, cz);
    cam.position.set(cx + span * 0.42, cy + span * 0.78 + 4.5, cz + span * 0.68);
    ctrl.update();
  }, [cameraResetNonce]);

  // 根据最新的 Rust WASM ViewState 同步 3D 体素与封装芯片场景
  useEffect(() => {
    const wg = worldGroupRef.current;
    const og = overlayGroupRef.current;
    const mats = matsRef.current;
    if (!wg || !og || !mats || !viewState) return;

    while (wg.children.length > 0) {
      wg.remove(wg.children[0]);
    }
    while (og.children.length > 0) {
      og.remove(og.children[0]);
    }

    // 1. 普通体素方块
    for (const entry of viewState.blocks) {
      if (maxLayerY !== null && entry.pos[1] > maxLayerY) continue;
      const obj = buildBlockObject(entry.state, entry.pos, mats, { blockPos: entry.pos });
      if (obj) wg.add(obj);
    }

    // 2. 平滑插值中的移动活塞方块
    for (const mb of viewState.moving_blocks) {
      if (maxLayerY !== null && mb.pos[1] > maxLayerY) continue;
      const frac = Math.min(1, mb.progress / 2);
      const [dx, dy, dz] = DIR_VEC[mb.dir];
      const interp: [number, number, number] = [
        mb.pos[0] - dx * (1 - frac),
        mb.pos[1] - dy * (1 - frac),
        mb.pos[2] - dz * (1 - frac),
      ];
      const obj = buildBlockObject(mb.payload, interp, mats, { blockPos: mb.pos });
      if (obj) wg.add(obj);
    }

    // 3. 紧凑黑盒封装芯片与 6 面引脚焊盘
    for (const chip of viewState.chips) {
      if (maxLayerY !== null && chip.origin[1] > maxLayerY) continue;
      const chipObj = buildChipObject(
        chip,
        mats,
        selectedChipId === chip.id,
        labelTexCacheRef.current,
      );
      wg.add(chipObj);
    }

    // 4. 轻量离散掉落物可视化
    for (const drop of viewState.dropped_items) {
      if (maxLayerY !== null && drop.pos[1] > maxLayerY) continue;
      const m = new THREE.Mesh(GEO_DROPPED, mats.brass);
      m.position.set(drop.pos[0], drop.pos[1] - 0.3, drop.pos[2]);
      m.rotation.y = Math.PI / 4;
      m.castShadow = true;
      wg.add(m);
    }

    // 5. 当前选中方块边框
    if (selectedPos && selectedChipId === null) {
      const box = new THREE.LineSegments(
        new THREE.EdgesGeometry(new THREE.BoxGeometry(1.05, 1.05, 1.05)),
        new THREE.LineBasicMaterial({ color: '#c8281e' }),
      );
      box.position.set(selectedPos[0], selectedPos[1], selectedPos[2]);
      og.add(box);
    }

    // 6. 封装选区 3D 铜色半透明体 + 边框高亮
    if (encapsulateBox) {
      const minX = Math.min(encapsulateBox.min[0], encapsulateBox.max[0]);
      const maxX = Math.max(encapsulateBox.min[0], encapsulateBox.max[0]);
      const minY = Math.min(encapsulateBox.min[1], encapsulateBox.max[1]);
      const maxY = Math.max(encapsulateBox.min[1], encapsulateBox.max[1]);
      const minZ = Math.min(encapsulateBox.min[2], encapsulateBox.max[2]);
      const maxZ = Math.max(encapsulateBox.min[2], encapsulateBox.max[2]);
      const w = maxX - minX + 1.06;
      const h = maxY - minY + 1.06;
      const d = maxZ - minZ + 1.06;
      const cx = (minX + maxX) / 2;
      const cy = (minY + maxY) / 2;
      const cz = (minZ + maxZ) / 2;

      const fill = new THREE.Mesh(
        new THREE.BoxGeometry(w, h, d),
        new THREE.MeshBasicMaterial({
          color: '#256f5e',
          transparent: true,
          opacity: encapStage === 'selecting' ? 0.16 : 0.08,
          depthWrite: false,
        }),
      );
      fill.position.set(cx, cy, cz);
      og.add(fill);

      const wire = new THREE.LineSegments(
        new THREE.EdgesGeometry(new THREE.BoxGeometry(w, h, d)),
        new THREE.LineBasicMaterial({ color: '#256f5e' }),
      );
      wire.position.set(cx, cy, cz);
      og.add(wire);
    }

    // 7. 封装引脚 3D 标点信标（在场景里直观标识每个已点选的内部接口方块）
    if (encapStage === 'picking_ports' && encapPorts.length > 0) {
      encapPorts.forEach((port, idx) => {
        const [px, py, pz] = port.internal_pos;
        const isHi = highlightedPortIdx === idx;
        const color =
          port.kind === 'Item'
            ? '#d4942a'
            : port.dir === 'Input'
              ? '#256f5e'
              : port.dir === 'Output'
                ? '#c8281e'
                : '#7c4dff';

        const frame = new THREE.LineSegments(
          new THREE.EdgesGeometry(new THREE.BoxGeometry(1.12, 1.12, 1.12)),
          new THREE.LineBasicMaterial({ color: isHi ? '#ffd166' : color }),
        );
        frame.position.set(px, py, pz);
        og.add(frame);

        const beacon = new THREE.Mesh(
          new THREE.OctahedronGeometry(isHi ? 0.28 : 0.2),
          new THREE.MeshBasicMaterial({ color: isHi ? '#ffd166' : color }),
        );
        beacon.position.set(px, py + 0.85, pz);
        og.add(beacon);
      });
    }
  }, [viewState, maxLayerY, selectedPos, selectedChipId, encapStage, encapsulateBox, encapPorts, highlightedPortIdx]);

  return (
    <div
      ref={containerRef}
      className={`w-full h-full ${
        encapStage === 'selecting'
          ? 'cursor-cell'
          : encapStage === 'picking_ports'
            ? 'cursor-pointer'
            : 'cursor-crosshair'
      }`}
    />
  );
};
