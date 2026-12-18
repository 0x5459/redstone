import React, { useEffect, useRef } from 'react';
import * as THREE from 'three';
import { OrbitControls } from 'three/examples/jsm/controls/OrbitControls.js';
import { redstoneAudio } from './audio';
import { getVoxelTextures, type VoxelTextures } from './textures';
import {
  decodeWireMask,
  type BlockState,
  type ChipView,
  type Dir,
  type FeedbackKind,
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

export interface FeedbackBatch {
  nonce: number;
  events: Array<{ pos: [number, number, number]; kind: FeedbackKind }>;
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
  feedbackBatch?: FeedbackBatch | null;
  drillRequest?: { nonce: number; chipId: number } | null;
  lastPlacedEvent?: { nonce: number; pos: [number, number, number] } | null;
  onBlockInteract: (pos: [number, number, number]) => void;
  onBlockPlace: (pos: [number, number, number]) => void;
  onBlockDelete: (pos: [number, number, number]) => void;
  onBlockSelect: (pos: [number, number, number] | null, chipId: number | null) => void;
  onChipDrillIn: (chipId: number) => void;
  onChipRemove: (chipId: number) => void;
  onSkyExitChip?: () => void;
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

const DIR_CN_SHORT: Record<Dir, string> = {
  West: '西',
  East: '东',
  North: '北',
  South: '南',
  Up: '顶',
  Down: '底',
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

function easeOutCubic(t: number): number {
  return 1 - Math.pow(1 - t, 3);
}

function easeInCubic(t: number): number {
  return t * t * t;
}

function easeOutBack(t: number): number {
  const c1 = 1.35;
  const c3 = c1 + 1;
  return 1 + c3 * Math.pow(t - 1, 3) + c1 * Math.pow(t - 1, 2);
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
  ctx.font = 'bold 28px "Space Grotesk", "PingFang SC", sans-serif';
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

function makePortPlaqueTexture(
  label: string,
  bg: string,
  border: string,
  textColor: string,
): THREE.CanvasTexture {
  const canvas = document.createElement('canvas');
  canvas.width = 256;
  canvas.height = 68;
  const ctx = canvas.getContext('2d')!;
  ctx.clearRect(0, 0, 256, 68);

  const r = 14;
  ctx.fillStyle = border;
  ctx.beginPath();
  ctx.roundRect(4, 8, 248, 56, r);
  ctx.fill();

  ctx.fillStyle = bg;
  ctx.beginPath();
  ctx.roundRect(4, 4, 248, 54, r);
  ctx.fill();

  ctx.strokeStyle = border;
  ctx.lineWidth = 3;
  ctx.stroke();

  ctx.fillStyle = textColor;
  ctx.font = 'bold 24px "JetBrains Mono", "PingFang SC", sans-serif';
  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
  ctx.fillText(label.slice(0, 16), 128, 32);

  const tex = new THREE.CanvasTexture(canvas);
  tex.colorSpace = THREE.SRGBColorSpace;
  tex.needsUpdate = true;
  return tex;
}

function makeNoteSpriteTexture(note: number): THREE.CanvasTexture {
  const canvas = document.createElement('canvas');
  canvas.width = 64;
  canvas.height = 64;
  const ctx = canvas.getContext('2d')!;
  ctx.imageSmoothingEnabled = false;
  // 标准 Minecraft 音符盒按音高从青绿 -> 蓝 -> 紫 -> 红 -> 金黄循环着色
  const hue = (120 + (note / 24) * 280) % 360;
  const fill = `hsl(${hue}, 86%, 58%)`;
  const stroke = `hsl(${hue}, 70%, 26%)`;

  // 像素八分音符图形
  const px = 4;
  const drawRect = (gx: number, gy: number, gw: number, gh: number, col: string) => {
    ctx.fillStyle = col;
    ctx.fillRect(gx * px, gy * px, gw * px, gh * px);
  };
  // 描边阴影
  drawRect(4, 9, 5, 4, stroke);
  drawRect(8, 2, 2, 10, stroke);
  drawRect(9, 2, 4, 3, stroke);
  // 主体高光色
  drawRect(4, 10, 4, 3, fill);
  drawRect(8, 3, 1.5, 8, fill);
  drawRect(9, 3, 3.5, 2, fill);

  const tex = new THREE.CanvasTexture(canvas);
  tex.magFilter = THREE.NearestFilter;
  tex.minFilter = THREE.NearestFilter;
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
const GEO_PARTICLE_CUBE = new THREE.BoxGeometry(0.14, 0.14, 0.14);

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
      emissiveIntensity: 0.78,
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
    const front = new THREE.Mesh(GEO_TORCH_HEAD, tMat);
    front.position.set(0, -0.24, -0.32);
    front.userData = tagUserData;
    sub.add(front);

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
    const edges = new THREE.EdgesGeometry(new THREE.BoxGeometry(rw + 0.05, rh + 0.05, rd + 0.05));
    const line = new THREE.LineSegments(
      edges,
      new THREE.LineBasicMaterial({ color: '#f3b749' }),
    );
    line.position.set(cx, cy, cz);
    line.raycast = () => {};
    group.add(line);
  }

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

interface ActiveParticle {
  obj: THREE.Object3D;
  vx: number;
  vy: number;
  vz: number;
  age: number;
  life: number;
  swayPhase: number;
  swayAmp: number;
  baseScale: number;
  isSprite: boolean;
}

interface LidBurstVfx {
  lidMesh: THREE.Mesh;
  haloLine: THREE.LineSegments;
  startY: number;
  startTime: number;
  duration: number;
}

interface CameraTween {
  startPos: THREE.Vector3;
  endPos: THREE.Vector3;
  startTarget: THREE.Vector3;
  endTarget: THREE.Vector3;
  startTime: number;
  duration: number;
  easing: 'out' | 'in';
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
  feedbackBatch,
  drillRequest,
  lastPlacedEvent,
  onBlockInteract,
  onBlockPlace,
  onBlockDelete,
  onBlockSelect,
  onChipDrillIn,
  onChipRemove,
  onSkyExitChip,
  onBoxSelectChange,
  onPickPortBlock,
}) => {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const sceneRef = useRef<THREE.Scene | null>(null);
  const cameraRef = useRef<THREE.PerspectiveCamera | null>(null);
  const controlsRef = useRef<OrbitControls | null>(null);
  const stagePivotRef = useRef<THREE.Group | null>(null);
  const islandGroupRef = useRef<THREE.Group | null>(null);
  const worldGroupRef = useRef<THREE.Group | null>(null);
  const overlayGroupRef = useRef<THREE.Group | null>(null);
  const vfxGroupRef = useRef<THREE.Group | null>(null);
  const cloudsGroupRef = useRef<THREE.Group | null>(null);
  const ghostMeshRef = useRef<THREE.Mesh | null>(null);
  const chipHoverWireRef = useRef<THREE.LineSegments | null>(null);
  const matsRef = useRef<MaterialBank | null>(null);
  const skyUniformsRef = useRef<{
    uTop: { value: THREE.Color };
    uMid: { value: THREE.Color };
    uBottom: { value: THREE.Color };
  } | null>(null);

  const labelTexCacheRef = useRef<Map<string, THREE.CanvasTexture>>(new Map());
  const plaqueTexCacheRef = useRef<Map<string, THREE.CanvasTexture>>(new Map());
  const noteTexCacheRef = useRef<Map<number, THREE.CanvasTexture>>(new Map());
  const islandKeyRef = useRef<string>('');

  const particlesRef = useRef<ActiveParticle[]>([]);
  const lidVfxRef = useRef<LidBurstVfx[]>([]);
  const camTweenRef = useRef<CameraTween | null>(null);
  const cameraHistoryRef = useRef<Array<{ pos: THREE.Vector3; target: THREE.Vector3 }>>([]);
  const stageUnfoldRef = useRef<{ startTime: number; duration: number; fromScale: number } | null>(
    null,
  );
  const popInBlockRef = useRef<{ posKey: string; startTime: number; obj: THREE.Object3D | null }>({
    posKey: '',
    startTime: 0,
    obj: null,
  });
  const pendingDrillTimerRef = useRef<number | null>(null);
  const prevPathLenRef = useRef<number>(0);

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
    onSkyExitChip,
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
    onSkyExitChip,
    onBoxSelectChange,
    onPickPortBlock,
  };

  // 启动丝滑芯片开盖 + 镜头俯冲钻入转场
  const startAnimatedDrillRef = useRef<(chipId: number) => void>(() => {});
  startAnimatedDrillRef.current = (chipId: number) => {
    const p = propsRef.current;
    const vs = p.viewState;
    const cam = cameraRef.current;
    const ctrl = controlsRef.current;
    const vfxGroup = vfxGroupRef.current;
    if (!vs || !cam || !ctrl) {
      p.onChipDrillIn(chipId);
      return;
    }
    const chip = vs.chips.find((c) => c.id === chipId);
    if (!chip || chip.is_native) {
      p.onChipDrillIn(chipId);
      return;
    }

    // 取消可能重叠的待定钻入
    if (pendingDrillTimerRef.current !== null) {
      window.clearTimeout(pendingDrillTimerRef.current);
      pendingDrillTimerRef.current = null;
    }

    // 保存父世界镜头，退出芯片时无缝拉回原视角
    cameraHistoryRef.current.push({
      pos: cam.position.clone(),
      target: ctrl.target.clone(),
    });

    const [rw, rh, rd] = chip.rotated_size;
    const cx = chip.origin[0] + (rw - 1) / 2;
    const cy = chip.origin[1] + (rh - 1) / 2;
    const cz = chip.origin[2] + (rd - 1) / 2;

    redstoneAudio.playChipOpen();

    // 生成 3D 芯片铜盖上浮开盖 + 金框扩散特效
    if (vfxGroup) {
      const lidMat = new THREE.MeshBasicMaterial({
        color: '#e2b660',
        transparent: true,
        opacity: 0.9,
        depthWrite: false,
      });
      const lidMesh = new THREE.Mesh(new THREE.BoxGeometry(rw, 0.14, rd), lidMat);
      lidMesh.position.set(cx, cy + rh / 2 + 0.04, cz);
      lidMesh.raycast = () => {};
      vfxGroup.add(lidMesh);

      const haloMat = new THREE.LineBasicMaterial({
        color: '#f7c865',
        transparent: true,
        opacity: 0.95,
      });
      const haloLine = new THREE.LineSegments(
        new THREE.EdgesGeometry(new THREE.BoxGeometry(rw + 0.12, rh + 0.12, rd + 0.12)),
        haloMat,
      );
      haloLine.position.set(cx, cy, cz);
      haloLine.raycast = () => {};
      vfxGroup.add(haloLine);

      lidVfxRef.current.push({
        lidMesh,
        haloLine,
        startY: cy + rh / 2 + 0.04,
        startTime: performance.now(),
        duration: 320,
      });
    }

    // 镜头沿当前视线方向平滑俯冲进芯片中心
    const chipCenter = new THREE.Vector3(cx, cy, cz);
    const dirToCam = cam.position.clone().sub(chipCenter).normalize();
    const divePos = chipCenter
      .clone()
      .addScaledVector(dirToCam, Math.max(2.6, Math.max(rw, rd) * 1.15))
      .add(new THREE.Vector3(0, 1.3, 0));

    camTweenRef.current = {
      startPos: cam.position.clone(),
      endPos: divePos,
      startTarget: ctrl.target.clone(),
      endTarget: chipCenter,
      startTime: performance.now(),
      duration: 240,
      easing: 'in',
    };

    pendingDrillTimerRef.current = window.setTimeout(() => {
      pendingDrillTimerRef.current = null;
      stageUnfoldRef.current = {
        startTime: performance.now(),
        duration: 340,
        fromScale: 0.45,
      };
      propsRef.current.onChipDrillIn(chipId);
    }, 210);
  };

  // 响应右侧检视器「钻入芯片内部」按钮，复用同一套丝滑开盖俯冲动画
  useEffect(() => {
    if (!drillRequest) return;
    startAnimatedDrillRef.current(drillRequest.chipId);
  }, [drillRequest]);

  // 响应摆放方块事件，触发短促弹性弹出动效
  useEffect(() => {
    if (!lastPlacedEvent) return;
    popInBlockRef.current = {
      posKey: lastPlacedEvent.pos.join(','),
      startTime: performance.now(),
      obj: null,
    };
  }, [lastPlacedEvent]);

  // 响应实时反馈事件流，发射 3D 音符 / 活塞尘埃 / 红石火花粒子
  useEffect(() => {
    if (!feedbackBatch || feedbackBatch.events.length === 0) return;
    const vfx = vfxGroupRef.current;
    if (!vfx) return;

    const spawnNote = (pos: [number, number, number], note: number) => {
      if (particlesRef.current.length >= 64) return;
      let tex = noteTexCacheRef.current.get(note);
      if (!tex) {
        tex = makeNoteSpriteTexture(note);
        noteTexCacheRef.current.set(note, tex);
      }
      const mat = new THREE.SpriteMaterial({
        map: tex,
        transparent: true,
        opacity: 1,
        depthWrite: false,
      });
      const sprite = new THREE.Sprite(mat);
      sprite.position.set(
        pos[0] + (Math.random() - 0.5) * 0.28,
        pos[1] + 0.8,
        pos[2] + (Math.random() - 0.5) * 0.28,
      );
      sprite.scale.set(0.86, 0.86, 1);
      sprite.raycast = () => {};
      vfx.add(sprite);
      particlesRef.current.push({
        obj: sprite,
        vx: (Math.random() - 0.5) * 0.26,
        vy: 1.75 + Math.random() * 0.4,
        vz: (Math.random() - 0.5) * 0.26,
        age: 0,
        life: 1.05,
        swayPhase: Math.random() * Math.PI * 2,
        swayAmp: 0.26,
        baseScale: 0.86,
        isSprite: true,
      });
    };

    const spawnVoxelSparks = (
      pos: [number, number, number],
      color: string,
      count: number,
      speed: number,
      life: number,
      scale = 1,
    ) => {
      for (let i = 0; i < count; i++) {
        if (particlesRef.current.length >= 64) break;
        const mat = new THREE.MeshBasicMaterial({
          color,
          transparent: true,
          opacity: 0.92,
        });
        const m = new THREE.Mesh(GEO_PARTICLE_CUBE, mat);
        m.position.set(
          pos[0] + (Math.random() - 0.5) * 0.6,
          pos[1] + 0.25 + Math.random() * 0.3,
          pos[2] + (Math.random() - 0.5) * 0.6,
        );
        m.scale.setScalar(scale);
        m.raycast = () => {};
        vfx.add(m);
        particlesRef.current.push({
          obj: m,
          vx: (Math.random() - 0.5) * speed,
          vy: 0.7 + Math.random() * speed,
          vz: (Math.random() - 0.5) * speed,
          age: 0,
          life,
          swayPhase: 0,
          swayAmp: 0,
          baseScale: scale,
          isSprite: false,
        });
      }
    };

    for (const ev of feedbackBatch.events) {
      const k = ev.kind;
      if (k === 'TorchBurnedOut') {
        spawnVoxelSparks(ev.pos, '#4c4944', 5, 1.0, 0.55, 1.1);
      } else if ('NotePlayed' in k) {
        spawnNote(ev.pos, k.NotePlayed.note);
      } else if ('PistonExtended' in k || 'PistonRetracted' in k) {
        spawnVoxelSparks(ev.pos, '#f1e7d5', 4, 1.3, 0.42, 0.95);
      } else if ('SwitchToggled' in k) {
        spawnVoxelSparks(ev.pos, k.SwitchToggled.on ? '#ff4a3b' : '#b8b0a3', 3, 1.0, 0.32, 0.68);
      } else if ('DropperFired' in k) {
        spawnVoxelSparks(ev.pos, k.DropperFired.empty ? '#8c867c' : '#f4c552', 4, 1.1, 0.42, 0.85);
      }
    }
  }, [feedbackBatch]);

  // 框选阶段切换左键拖拽 / 右键旋转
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

  // 初始化 Three.js 暖阳浮空工坊世界
  useEffect(() => {
    const container = containerRef.current;
    if (!container) return;

    const scene = new THREE.Scene();
    scene.fog = new THREE.Fog('#c6e5f8', 70, 175);
    sceneRef.current = scene;

    // 浮空岛晴空渐变穹顶（俯瞰岛屿四周呈通透天蓝至云海薄雾，进入芯片切青铜腔体氛围）
    const skyUniforms = {
      uTop: { value: new THREE.Color('#4a9be3') },
      uMid: { value: new THREE.Color('#9cd4f7') },
      uBottom: { value: new THREE.Color('#d8eefb') },
    };
    skyUniformsRef.current = skyUniforms;

    const skyMat = new THREE.ShaderMaterial({
      side: THREE.BackSide,
      depthWrite: false,
      uniforms: skyUniforms,
      vertexShader: `
        varying vec3 vWorldPos;
        void main() {
          vec4 wp = modelMatrix * vec4(position, 1.0);
          vWorldPos = wp.xyz;
          gl_Position = projectionMatrix * viewMatrix * wp;
        }
      `,
      fragmentShader: `
        uniform vec3 uTop;
        uniform vec3 uMid;
        uniform vec3 uBottom;
        varying vec3 vWorldPos;
        void main() {
          float h = normalize(vWorldPos).y;
          vec3 col = h >= -0.15
            ? mix(uMid, uTop, pow(clamp((h + 0.15) / 1.15, 0.0, 1.0), 0.7))
            : mix(uMid, uBottom, clamp((-h - 0.15) * 1.4, 0.0, 1.0));
          gl_FragColor = vec4(col, 1.0);
        }
      `,
    });
    const skyDome = new THREE.Mesh(new THREE.SphereGeometry(180, 24, 16), skyMat);
    skyDome.raycast = () => {};
    scene.add(skyDome);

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
    renderer.toneMappingExposure = 1.08;
    container.appendChild(renderer.domElement);

    const controls = new OrbitControls(camera, renderer.domElement);
    controls.enableDamping = true;
    controls.dampingFactor = 0.085;
    controls.maxPolarAngle = Math.PI / 2 - 0.04;
    controls.minDistance = 4;
    controls.maxDistance = 85;
    controls.target.set(6, 1, 2);
    controls.update();
    controlsRef.current = controls;

    // 玩家手动拖动镜头时立即让出控制权，绝不跟手抢镜头
    const onControlStart = () => {
      camTweenRef.current = null;
    };
    controls.addEventListener('start', onControlStart);

    // 暖阳浮空工坊三点布光
    const hemi = new THREE.HemisphereLight('#f2f9ff', '#c9baa0', 0.92);
    scene.add(hemi);

    const sun = new THREE.DirectionalLight('#fff7e6', 1.42);
    sun.position.set(24, 38, 20);
    sun.castShadow = true;
    sun.shadow.mapSize.set(2048, 2048);
    sun.shadow.camera.near = 2;
    sun.shadow.camera.far = 115;
    const d = 34;
    sun.shadow.camera.left = -d;
    sun.shadow.camera.right = d;
    sun.shadow.camera.top = d;
    sun.shadow.camera.bottom = -d;
    sun.shadow.bias = -0.0005;
    scene.add(sun);

    const rim = new THREE.DirectionalLight('#b9e4f0', 0.4);
    rim.position.set(-20, 14, -22);
    scene.add(rim);

    // 环绕浮空岛的飘动体素云海（含低空云层，默认俯视角也能清晰看到白云从浮岛旁飘过）
    const cloudsGroup = new THREE.Group();
    const cloudMat = new THREE.MeshStandardMaterial({
      color: '#ffffff',
      roughness: 0.92,
      metalness: 0,
      transparent: true,
      opacity: 0.92,
    });
    const cloudSpecs = [
      // 环绕浮岛周围与下方的云海层（俯视角开屏即可见）
      { x: -18, y: -4.5, z: -14, s: 1.05 },
      { x: 24, y: -5.5, z: -12, s: 1.15 },
      { x: -14, y: -6.0, z: 22, s: 1.1 },
      { x: 22, y: -4.2, z: 20, s: 0.95 },
      { x: 4, y: -7.5, z: -24, s: 1.3 },
      { x: -28, y: -3.5, z: 4, s: 1.15 },
      // 远空高层白云
      { x: -34, y: 12, z: -28, s: 1.25 },
      { x: 22, y: 14, z: -34, s: 1.4 },
      { x: 42, y: 10, z: -8, s: 1.1 },
      { x: -32, y: 11, z: 28, s: 1.3 },
    ];
    for (const spec of cloudSpecs) {
      const c = new THREE.Group();
      const b1 = new THREE.Mesh(new THREE.BoxGeometry(6.5, 1.3, 3.6), cloudMat);
      const b2 = new THREE.Mesh(new THREE.BoxGeometry(3.8, 1.4, 2.8), cloudMat);
      b2.position.set(1.2, 0.75, 0.2);
      const b3 = new THREE.Mesh(new THREE.BoxGeometry(3.2, 1.0, 2.5), cloudMat);
      b3.position.set(-2.1, 0.35, -0.4);
      b1.raycast = () => {};
      b2.raycast = () => {};
      b3.raycast = () => {};
      c.add(b1, b2, b3);
      c.position.set(spec.x, spec.y, spec.z);
      c.scale.setScalar(spec.s);
      cloudsGroup.add(c);
    }
    scene.add(cloudsGroup);
    cloudsGroupRef.current = cloudsGroup;

    // 不可见地面拾取平面（仅用于建筑摆放与拖拽框选射线检测，不再渲染冰冷网格）
    const groundPlane = new THREE.Mesh(
      new THREE.PlaneGeometry(128, 128),
      new THREE.MeshBasicMaterial({ visible: false }),
    );
    groundPlane.rotation.x = -Math.PI / 2;
    groundPlane.position.y = -0.504;
    groundPlane.userData = { isGround: true };
    scene.add(groundPlane);

    // 舞台根容器（用于芯片展开/收缩平滑缩放动效）
    const stagePivot = new THREE.Group();
    scene.add(stagePivot);
    stagePivotRef.current = stagePivot;

    const islandGroup = new THREE.Group();
    stagePivot.add(islandGroup);
    islandGroupRef.current = islandGroup;

    const worldGroup = new THREE.Group();
    stagePivot.add(worldGroup);
    worldGroupRef.current = worldGroup;

    const overlayGroup = new THREE.Group();
    stagePivot.add(overlayGroup);
    overlayGroupRef.current = overlayGroup;

    const vfxGroup = new THREE.Group();
    scene.add(vfxGroup);
    vfxGroupRef.current = vfxGroup;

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
    ghost.raycast = () => {};
    scene.add(ghost);
    ghostMeshRef.current = ghost;

    // 悬停封装芯片时的柔和暖金外框提示（可双击钻入）
    const hoverWire = new THREE.LineSegments(
      new THREE.EdgesGeometry(new THREE.BoxGeometry(1.06, 1.06, 1.06)),
      new THREE.LineBasicMaterial({ color: '#ffcf66', transparent: true, opacity: 0.92 }),
    );
    hoverWire.visible = false;
    hoverWire.raycast = () => {};
    scene.add(hoverWire);
    chipHoverWireRef.current = hoverWire;

    matsRef.current = createMaterialBank(getVoxelTextures());

    // 射线拾取与鼠标交互
    const raycaster = new THREE.Raycaster();
    const pointer = new THREE.Vector2();
    let pointerDownPos = { x: 0, y: 0 };
    let dragAnchor: [number, number, number] | null = null;
    let dragPlaneY = 0;
    let lastChipClick: { chipId: number; time: number; x: number; y: number } | null = null;
    let lastSkyClick: { time: number; x: number; y: number } | null = null;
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

    const pickTarget = (clientX: number, clientY: number, includeGround = true) => {
      const rect = renderer.domElement.getBoundingClientRect();
      pointer.x = ((clientX - rect.left) / rect.width) * 2 - 1;
      pointer.y = -((clientY - rect.top) / rect.height) * 2 + 1;
      raycaster.setFromCamera(pointer, camera);

      const candidates: THREE.Object3D[] = includeGround
        ? [...worldGroup.children, groundPlane]
        : [...worldGroup.children];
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
      const g = ghostMeshRef.current;
      const hw = chipHoverWireRef.current;
      if (!g || !hw) return;

      // 悬停芯片时渲染暖金呼吸边框提示可双击进入
      if (p.encapStage === 'idle' && p.mode === 'interact' && picked?.chipId != null && p.viewState) {
        const chip = p.viewState.chips.find((c) => c.id === picked.chipId);
        if (chip) {
          const [rw, rh, rd] = chip.rotated_size;
          hw.visible = true;
          hw.scale.set(rw, rh, rd);
          hw.position.set(
            chip.origin[0] + (rw - 1) / 2,
            chip.origin[1] + (rh - 1) / 2,
            chip.origin[2] + (rd - 1) / 2,
          );
          renderer.domElement.style.cursor = 'pointer';
        } else {
          hw.visible = false;
          renderer.domElement.style.cursor = '';
        }
      } else {
        hw.visible = false;
        renderer.domElement.style.cursor = '';
      }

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
            // 忽略合成鼠标事件无 pointerId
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

      const worldHit = pickTarget(e.clientX, e.clientY, false);
      const picked = worldHit ?? pickTarget(e.clientX, e.clientY, true);

      if (p.encapStage === 'picking_ports') {
        if (picked && picked.hitPos[1] >= 0) {
          p.onPickPortBlock(picked.hitPos);
        }
        return;
      }

      // 在芯片内部视角中，双击芯片外侧空白处/天空可丝滑退回父世界
      if (p.mode === 'interact' && !worldHit) {
        lastChipClick = null;
        const now = performance.now();
        if (
          p.viewState &&
          p.viewState.path.length > 0 &&
          p.onSkyExitChip &&
          lastSkyClick &&
          now - lastSkyClick.time < 420 &&
          Math.hypot(e.clientX - lastSkyClick.x, e.clientY - lastSkyClick.y) < 22
        ) {
          lastSkyClick = null;
          lastDrillTime = now;
          p.onSkyExitChip();
          return;
        }
        lastSkyClick = { time: now, x: e.clientX, y: e.clientY };
        p.onBlockSelect(null, null);
        return;
      }

      lastSkyClick = null;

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
            startAnimatedDrillRef.current(picked.chipId);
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
      const p = propsRef.current;
      if (p.encapStage !== 'idle') return;
      if (performance.now() - lastDrillTime < 480) return;
      const worldHit = pickTarget(e.clientX, e.clientY, false);
      if (worldHit && worldHit.chipId !== null) {
        lastChipClick = null;
        lastDrillTime = performance.now();
        startAnimatedDrillRef.current(worldHit.chipId);
        return;
      }
      if (!worldHit && p.mode === 'interact' && p.viewState && p.viewState.path.length > 0 && p.onSkyExitChip) {
        lastSkyClick = null;
        lastDrillTime = performance.now();
        p.onSkyExitChip();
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

    // 预分配目标天空色，用于 60fps 平滑渐变切换（顶层晴空云海 <-> 芯片腔体青铜夜光）
    const outTop = new THREE.Color('#4a9be3');
    const outMid = new THREE.Color('#9cd4f7');
    const outBot = new THREE.Color('#d8eefb');
    const outFog = new THREE.Color('#c6e5f8');

    const inTop = new THREE.Color('#18302c');
    const inMid = new THREE.Color('#274a44');
    const inBot = new THREE.Color('#3f6e64');
    const inFog = new THREE.Color('#2b4f48');

    let raf = 0;
    let lastFrameMs = performance.now();
    let ambientTimer = 0;

    const animate = () => {
      raf = requestAnimationFrame(animate);
      const now = performance.now();
      const dt = Math.min((now - lastFrameMs) / 1000, 0.06);
      lastFrameMs = now;

      const vs = propsRef.current.viewState;
      const isInsideChip = (vs?.path.length ?? 0) > 0;

      // 1. 天空与雾效平滑过渡
      if (skyUniformsRef.current) {
        skyUniformsRef.current.uTop.value.lerp(isInsideChip ? inTop : outTop, 0.08);
        skyUniformsRef.current.uMid.value.lerp(isInsideChip ? inMid : outMid, 0.08);
        skyUniformsRef.current.uBottom.value.lerp(isInsideChip ? inBot : outBot, 0.08);
      }
      if (scene.fog instanceof THREE.Fog) {
        scene.fog.color.lerp(isInsideChip ? inFog : outFog, 0.08);
      }

      // 2. 蓝天白云缓慢飘动（芯片内部自动隐去）
      if (cloudsGroupRef.current) {
        cloudsGroupRef.current.visible = !isInsideChip;
        if (!isInsideChip) {
          for (const child of cloudsGroupRef.current.children) {
            child.position.x += dt * 0.48;
            if (child.position.x > 64) child.position.x = -64;
          }
        }
      }

      // 3. 镜头丝滑补间动画
      const tween = camTweenRef.current;
      if (tween) {
        const rawT = Math.min(1, (now - tween.startTime) / tween.duration);
        const k = tween.easing === 'in' ? easeInCubic(rawT) : easeOutCubic(rawT);
        camera.position.lerpVectors(tween.startPos, tween.endPos, k);
        controls.target.lerpVectors(tween.startTarget, tween.endTarget, k);
        if (rawT >= 1) camTweenRef.current = null;
      }

      // 4. 芯片内部展开 / 退回缩放动效
      const unfold = stageUnfoldRef.current;
      if (unfold && stagePivotRef.current) {
        const rawT = Math.min(1, (now - unfold.startTime) / unfold.duration);
        const s = unfold.fromScale + (1 - unfold.fromScale) * easeOutBack(rawT);
        stagePivotRef.current.scale.setScalar(s);
        if (rawT >= 1) {
          stagePivotRef.current.scale.setScalar(1);
          stageUnfoldRef.current = null;
        }
      }

      // 5. 新摆放方块弹性 pop-in 动效
      const pop = popInBlockRef.current;
      if (pop.obj) {
        const rawT = Math.min(1, (now - pop.startTime) / 180);
        const s = 0.45 + 0.55 * easeOutBack(rawT);
        pop.obj.scale.setScalar(s);
        if (rawT >= 1) {
          pop.obj.scale.setScalar(1);
          pop.obj = null;
        }
      }

      // 6. 芯片开盖顶板与金框扩散特效更新
      if (lidVfxRef.current.length > 0) {
        const alive: LidBurstVfx[] = [];
        for (const lv of lidVfxRef.current) {
          const t = Math.min(1, (now - lv.startTime) / lv.duration);
          const e = easeOutCubic(t);
          lv.lidMesh.position.y = lv.startY + e * 1.8;
          lv.lidMesh.rotation.x = e * 0.22;
          (lv.lidMesh.material as THREE.MeshBasicMaterial).opacity = (1 - t) * 0.88;
          lv.haloLine.scale.setScalar(1 + e * 0.48);
          (lv.haloLine.material as THREE.LineBasicMaterial).opacity = (1 - t) * 0.9;
          if (t < 1) {
            alive.push(lv);
          } else {
            vfxGroup.remove(lv.lidMesh);
            vfxGroup.remove(lv.haloLine);
            lv.lidMesh.geometry.dispose();
            (lv.lidMesh.material as THREE.Material).dispose();
            lv.haloLine.geometry.dispose();
            (lv.haloLine.material as THREE.Material).dispose();
          }
        }
        lidVfxRef.current = alive;
      }

      // 7. 粒子更新（彩色像素音符、红石微光、活塞尘埃）
      if (particlesRef.current.length > 0) {
        const nextParticles: ActiveParticle[] = [];
        for (const pt of particlesRef.current) {
          pt.age += dt;
          if (pt.age >= pt.life) {
            vfxGroup.remove(pt.obj);
            if (pt.obj instanceof THREE.Sprite) {
              pt.obj.material.dispose();
            } else if (pt.obj instanceof THREE.Mesh) {
              (pt.obj.material as THREE.Material).dispose();
            }
            continue;
          }
          const t = pt.age / pt.life;
          pt.obj.position.x += (pt.vx + Math.sin(pt.age * 7 + pt.swayPhase) * pt.swayAmp) * dt;
          pt.obj.position.y += pt.vy * dt;
          pt.obj.position.z += pt.vz * dt;
          pt.vy *= pt.isSprite ? 0.985 : 0.95;

          const fade = t < 0.15 ? t / 0.15 : 1 - (t - 0.15) / 0.85;
          if (pt.obj instanceof THREE.Sprite) {
            pt.obj.material.opacity = Math.max(0, fade);
            const s = pt.baseScale * (0.85 + Math.sin(Math.min(1, t * 2) * Math.PI * 0.5) * 0.3);
            pt.obj.scale.set(s, s, 1);
          } else if (pt.obj instanceof THREE.Mesh) {
            (pt.obj.material as THREE.MeshBasicMaterial).opacity = Math.max(0, fade);
            pt.obj.rotation.y += dt * 3;
            pt.obj.scale.setScalar(pt.baseScale * (1 - t * 0.45));
          }
          nextParticles.push(pt);
        }
        particlesRef.current = nextParticles;
      }

      // 8. 柔和的活体红石微尘（每秒仅 2~3 颗，让亮起的火把与红石灯微微呼吸）
      ambientTimer += dt;
      if (ambientTimer > 0.36 && vs && particlesRef.current.length < 28) {
        ambientTimer = 0;
        const litSources = vs.blocks.filter(
          (b) =>
            typeof b.state === 'object' &&
            (('RedstoneTorch' in b.state && b.state.RedstoneTorch.lit) ||
              ('RedstoneLamp' in b.state && b.state.RedstoneLamp.lit)),
        );
        if (litSources.length > 0) {
          const pick = litSources[Math.floor(Math.random() * litSources.length)];
          const isLamp = typeof pick.state === 'object' && 'RedstoneLamp' in pick.state;
          const mat = new THREE.MeshBasicMaterial({
            color: isLamp ? '#ffe182' : '#ff4d3d',
            transparent: true,
            opacity: 0.75,
          });
          const m = new THREE.Mesh(GEO_PARTICLE_CUBE, mat);
          m.position.set(
            pick.pos[0] + (Math.random() - 0.5) * 0.5,
            pick.pos[1] + 0.58,
            pick.pos[2] + (Math.random() - 0.5) * 0.5,
          );
          m.scale.setScalar(0.55);
          m.raycast = () => {};
          vfxGroup.add(m);
          particlesRef.current.push({
            obj: m,
            vx: (Math.random() - 0.5) * 0.14,
            vy: 0.45 + Math.random() * 0.25,
            vz: (Math.random() - 0.5) * 0.14,
            age: 0,
            life: 0.85,
            swayPhase: 0,
            swayAmp: 0,
            baseScale: 0.55,
            isSprite: false,
          });
        }
      }

      controls.update();
      renderer.render(scene, camera);
    };
    animate();

    return () => {
      cancelAnimationFrame(raf);
      if (pendingDrillTimerRef.current !== null) {
        window.clearTimeout(pendingDrillTimerRef.current);
      }
      controls.removeEventListener('start', onControlStart);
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

  // 切换预设或钻入/退出芯片子世界时丝滑缓动对焦镜头（告别生硬瞬切！）
  useEffect(() => {
    const cam = cameraRef.current;
    const ctrl = controlsRef.current;
    if (!cam || !ctrl || !viewState) return;

    const curPathLen = viewState.path.length;
    const prevPathLen = prevPathLenRef.current;
    prevPathLenRef.current = curPathLen;

    // 退出芯片返回父世界：丝滑拉回进入前保存的精确镜头位置
    if (curPathLen < prevPathLen) {
      redstoneAudio.playChipClose();
      const pops = prevPathLen - curPathLen;
      let restored: { pos: THREE.Vector3; target: THREE.Vector3 } | undefined;
      for (let i = 0; i < pops; i++) {
        restored = cameraHistoryRef.current.pop();
      }
      stageUnfoldRef.current = {
        startTime: performance.now(),
        duration: 240,
        fromScale: 1.07,
      };
      if (restored) {
        camTweenRef.current = {
          startPos: cam.position.clone(),
          endPos: restored.pos,
          startTarget: ctrl.target.clone(),
          endTarget: restored.target,
          startTime: performance.now(),
          duration: 380,
          easing: 'out',
        };
        return;
      }
    }

    // 切预设时清空历史镜头栈
    if (curPathLen === 0 && prevPathLen === 0) {
      cameraHistoryRef.current = [];
    }

    const pts: Array<[number, number, number]> = [
      ...viewState.blocks.map((b) => b.pos),
      ...viewState.chips.map((c) => c.origin),
    ];
    let targetVec: THREE.Vector3;
    let posVec: THREE.Vector3;

    if (pts.length === 0) {
      targetVec = new THREE.Vector3(0, 0.5, 0);
      posVec = new THREE.Vector3(12, 13, 14);
    } else {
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
      targetVec = new THREE.Vector3(cx, cy - 0.3, cz);
      posVec = new THREE.Vector3(cx + span * 0.62, cy + span * 0.68 + 4.2, cz + span * 0.94);
    }

    // 初次加载直接对焦，其余切换一律平滑缓动
    if (cameraResetNonce <= 1) {
      ctrl.target.copy(targetVec);
      cam.position.copy(posVec);
      ctrl.update();
    } else {
      camTweenRef.current = {
        startPos: cam.position.clone(),
        endPos: posVec,
        startTarget: ctrl.target.clone(),
        endTarget: targetVec,
        startTime: performance.now(),
        duration: 420,
        easing: 'out',
      };
    }
  }, [cameraResetNonce]);

  // 同步 3D 场景：浮空岛底座 + 体素方块 + 封装芯片 + 芯片内部 3D 引脚浮标 + 框选与信标
  useEffect(() => {
    const ig = islandGroupRef.current;
    const wg = worldGroupRef.current;
    const og = overlayGroupRef.current;
    const mats = matsRef.current;
    if (!ig || !wg || !og || !mats || !viewState) return;

    const isInsideChip = viewState.path.length > 0;

    // 0. 仅当世界范围或层级变化时重建浮空岛 / 芯片青铜腔体底座
    const floorPts = viewState.blocks.filter((b) => b.pos[1] === 0).map((b) => b.pos);
    const refPts =
      floorPts.length > 0
        ? floorPts
        : [
            ...viewState.blocks.map((b) => b.pos),
            ...viewState.chips.map((c) => c.origin),
          ];
    let fMinX = -4,
      fMaxX = 4,
      fMinZ = -4,
      fMaxZ = 4;
    if (refPts.length > 0) {
      fMinX = Math.min(...refPts.map((p) => p[0]));
      fMaxX = Math.max(...refPts.map((p) => p[0]));
      fMinZ = Math.min(...refPts.map((p) => p[2]));
      fMaxZ = Math.max(...refPts.map((p) => p[2]));
    }
    const islandKey = `${isInsideChip ? 'chip' : 'world'}|${fMinX},${fMaxX},${fMinZ},${fMaxZ}`;
    if (islandKeyRef.current !== islandKey) {
      islandKeyRef.current = islandKey;
      while (ig.children.length > 0) {
        const ch = ig.children[0];
        ig.remove(ch);
        if (ch instanceof THREE.Mesh) {
          ch.geometry.dispose();
          if (Array.isArray(ch.material)) ch.material.forEach((m) => m.dispose());
          else ch.material.dispose();
        }
      }

      const spanX = Math.max(5, fMaxX - fMinX + 1);
      const spanZ = Math.max(5, fMaxZ - fMinZ + 1);
      const midX = (fMinX + fMaxX) / 2;
      const midZ = (fMinZ + fMaxZ) / 2;

      const addSlab = (
        w: number,
        h: number,
        d: number,
        y: number,
        color: string,
        roughness = 0.86,
        metalness = 0,
      ) => {
        const mesh = new THREE.Mesh(
          new THREE.BoxGeometry(Math.max(1.5, w), h, Math.max(1.5, d)),
          new THREE.MeshStandardMaterial({ color, roughness, metalness }),
        );
        mesh.position.set(midX, y, midZ);
        mesh.receiveShadow = true;
        mesh.castShadow = true;
        mesh.raycast = () => {};
        ig.add(mesh);
      };

      if (isInsideChip) {
        // 芯片内部：氧化铜青铜边框 + 深绿 PCB 底座，清晰区分内部子世界
        addSlab(spanX + 0.8, 0.24, spanZ + 0.8, -0.63, '#cfa052', 0.42, 0.35);
        addSlab(spanX + 0.45, 0.88, spanZ + 0.45, -1.19, '#1e3e38', 0.65, 0.12);
        addSlab(spanX - 0.8, 0.56, spanZ - 0.8, -1.91, '#142b27', 0.72, 0.08);
      } else {
        // 顶层世界：暖阳浮空工坊草石底座
        addSlab(spanX + 1.1, 0.34, spanZ + 1.1, -0.68, '#73b34f', 0.9);
        addSlab(spanX + 0.7, 1.05, spanZ + 0.7, -1.37, '#9e7450', 0.92);
        addSlab(spanX - 0.8, 1.1, spanZ - 0.8, -2.44, '#746f67', 0.9);
        addSlab(spanX - 2.6, 0.75, spanZ - 2.6, -3.36, '#5c5852', 0.92);
      }
    }

    while (wg.children.length > 0) {
      wg.remove(wg.children[0]);
    }
    while (og.children.length > 0) {
      og.remove(og.children[0]);
    }

    // 查当前所在芯片定义的端口元数据（用于内部 3D 引脚浮标名牌）
    const activeCrumb =
      isInsideChip && viewState.breadcrumbs.length > 0
        ? viewState.breadcrumbs[viewState.breadcrumbs.length - 1]
        : null;
    const activeModuleDef = activeCrumb
      ? viewState.modules.find((m) => m.id === activeCrumb.module_id) ?? null
      : null;

    const popKey = popInBlockRef.current.posKey;
    const popRecent = popKey && performance.now() - popInBlockRef.current.startTime < 220;

    // 1. 普通体素方块 + 芯片内部端口浮标
    for (const entry of viewState.blocks) {
      if (maxLayerY !== null && entry.pos[1] > maxLayerY) continue;
      const obj = buildBlockObject(entry.state, entry.pos, mats, { blockPos: entry.pos });
      if (obj) {
        if (popRecent && entry.pos.join(',') === popKey) {
          popInBlockRef.current.obj = obj;
        }
        wg.add(obj);
      }

      // 在芯片内部为每个 RedstonePort / ItemPort 挂上清晰的 3D 实时名牌浮标
      if (isInsideChip && typeof entry.state === 'object') {
        if ('RedstonePort' in entry.state) {
          const { port_id, power } = entry.state.RedstonePort;
          const pdef = activeModuleDef?.ports.find((p) => p.id === port_id);
          const faceTag = pdef ? `${DIR_CN_SHORT[pdef.outer_face]} · ` : '';
          const nameTag = pdef ? pdef.name : `P${port_id}`;
          const text = `${faceTag}${nameTag} · ${power}`;
          const bg = power > 0 ? '#c8281e' : pdef?.dir === 'Input' ? '#246f5d' : '#354844';
          const border = power > 0 ? '#7e140e' : pdef?.dir === 'Input' ? '#16493d' : '#1f2c29';
          const cacheKey = `${text}|${bg}`;
          let tex = plaqueTexCacheRef.current.get(cacheKey);
          if (!tex) {
            tex = makePortPlaqueTexture(text, bg, border, '#fffdf7');
            plaqueTexCacheRef.current.set(cacheKey, tex);
          }
          const sp = new THREE.Sprite(
            new THREE.SpriteMaterial({ map: tex, transparent: true, depthTest: false }),
          );
          sp.position.set(entry.pos[0], entry.pos[1] + 1.08, entry.pos[2]);
          sp.scale.set(1.95, 0.52, 1);
          sp.renderOrder = 10;
          sp.raycast = () => {};
          og.add(sp);
        } else if ('ItemPort' in entry.state) {
          const { port_id } = entry.state.ItemPort;
          const pdef = activeModuleDef?.ports.find((p) => p.id === port_id);
          const faceTag = pdef ? `${DIR_CN_SHORT[pdef.outer_face]} · ` : '';
          const nameTag = pdef ? pdef.name : `ITEM${port_id}`;
          const text = `${faceTag}${nameTag}`;
          const cacheKey = `${text}|item`;
          let tex = plaqueTexCacheRef.current.get(cacheKey);
          if (!tex) {
            tex = makePortPlaqueTexture(text, '#c97e1c', '#7d4a0c', '#fffdf7');
            plaqueTexCacheRef.current.set(cacheKey, tex);
          }
          const sp = new THREE.Sprite(
            new THREE.SpriteMaterial({ map: tex, transparent: true, depthTest: false }),
          );
          sp.position.set(entry.pos[0], entry.pos[1] + 1.08, entry.pos[2]);
          sp.scale.set(1.8, 0.5, 1);
          sp.renderOrder = 10;
          sp.raycast = () => {};
          og.add(sp);
        }
      }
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
      if (popRecent && chip.origin.join(',') === popKey) {
        popInBlockRef.current.obj = chipObj;
      }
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
        new THREE.EdgesGeometry(new THREE.BoxGeometry(1.06, 1.06, 1.06)),
        new THREE.LineBasicMaterial({ color: '#f3b749' }),
      );
      box.position.set(selectedPos[0], selectedPos[1], selectedPos[2]);
      box.raycast = () => {};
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
      fill.raycast = () => {};
      og.add(fill);

      const wire = new THREE.LineSegments(
        new THREE.EdgesGeometry(new THREE.BoxGeometry(w, h, d)),
        new THREE.LineBasicMaterial({ color: '#256f5e' }),
      );
      wire.position.set(cx, cy, cz);
      wire.raycast = () => {};
      og.add(wire);
    }

    // 7. 封装引脚 3D 标点信标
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
        frame.raycast = () => {};
        og.add(frame);

        const beacon = new THREE.Mesh(
          new THREE.OctahedronGeometry(isHi ? 0.28 : 0.2),
          new THREE.MeshBasicMaterial({ color: isHi ? '#ffd166' : color }),
        );
        beacon.position.set(px, py + 0.85, pz);
        beacon.raycast = () => {};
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
            : mode === 'build'
              ? 'cursor-crosshair'
              : ''
      }`}
    />
  );
};
