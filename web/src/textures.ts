import * as THREE from 'three';

/**
 * 16×16 程序化像素风体素贴图集（NearestFilter 保持锐利像素边缘），
 * 视觉基调呼应温润石灰石工坊、暗红宝石红石与氧化铜封装芯片。
 */
export interface VoxelTextures {
  stone: THREE.CanvasTexture;
  glass: THREE.CanvasTexture;
  obsidian: THREE.CanvasTexture;
  slime: THREE.CanvasTexture;
  honey: THREE.CanvasTexture;
  terracotta: THREE.CanvasTexture;
  redstoneBlock: THREE.CanvasTexture;
  target: THREE.CanvasTexture;
  lampOff: THREE.CanvasTexture;
  lampOn: THREE.CanvasTexture;
  copperOff: THREE.CanvasTexture;
  copperOn: THREE.CanvasTexture;
  noteBlock: THREE.CanvasTexture;
  pistonSide: THREE.CanvasTexture;
  pistonTopWood: THREE.CanvasTexture;
  pistonTopSticky: THREE.CanvasTexture;
  chestSide: THREE.CanvasTexture;
  barrelSide: THREE.CanvasTexture;
  hopperIron: THREE.CanvasTexture;
  dropperFront: THREE.CanvasTexture;
  observerFace: THREE.CanvasTexture;
  observerBack: THREE.CanvasTexture;
  chipShell: THREE.CanvasTexture;
  chipTop: THREE.CanvasTexture;
  portRedstone: THREE.CanvasTexture;
  portItem: THREE.CanvasTexture;
}

function makePixelTex(draw: (ctx: CanvasRenderingContext2D) => void): THREE.CanvasTexture {
  const canvas = document.createElement('canvas');
  canvas.width = 16;
  canvas.height = 16;
  const ctx = canvas.getContext('2d')!;
  ctx.imageSmoothingEnabled = false;
  draw(ctx);
  const tex = new THREE.CanvasTexture(canvas);
  tex.magFilter = THREE.NearestFilter;
  tex.minFilter = THREE.NearestFilter;
  tex.colorSpace = THREE.SRGBColorSpace;
  tex.needsUpdate = true;
  return tex;
}

function hash2d(x: number, y: number, seed: number): number {
  let n = x * 374761393 + y * 668265263 + seed * 1442695041;
  n = (n ^ (n >> 13)) * 1274126177;
  return ((n ^ (n >> 16)) >>> 0) / 4294967295;
}

function fillNoisy(
  ctx: CanvasRenderingContext2D,
  palette: string[],
  seed: number,
  border?: string,
) {
  for (let y = 0; y < 16; y++) {
    for (let x = 0; x < 16; x++) {
      const idx = Math.floor(hash2d(x, y, seed) * palette.length);
      ctx.fillStyle = palette[idx];
      ctx.fillRect(x, y, 1, 1);
    }
  }
  if (border) {
    ctx.fillStyle = border;
    ctx.fillRect(0, 0, 16, 1);
    ctx.fillRect(0, 15, 16, 1);
    ctx.fillRect(0, 0, 1, 16);
    ctx.fillRect(15, 0, 1, 16);
  }
}

let cachedTextures: VoxelTextures | null = null;

export function getVoxelTextures(): VoxelTextures {
  if (cachedTextures) return cachedTextures;

  cachedTextures = {
    stone: makePixelTex((ctx) => {
      fillNoisy(ctx, ['#d5cfc4', '#cec7ba', '#dad4ca', '#c7bfb1'], 11, '#bdb4a4');
      ctx.fillStyle = '#e3ded4';
      ctx.fillRect(1, 1, 14, 1);
    }),
    glass: makePixelTex((ctx) => {
      ctx.clearRect(0, 0, 16, 16);
      ctx.fillStyle = 'rgba(182, 224, 236, 0.28)';
      ctx.fillRect(1, 1, 14, 14);
      ctx.fillStyle = '#9ac8d8';
      ctx.fillRect(0, 0, 16, 1);
      ctx.fillRect(0, 15, 16, 1);
      ctx.fillRect(0, 0, 1, 16);
      ctx.fillRect(15, 0, 1, 16);
      ctx.fillStyle = 'rgba(255,255,255,0.75)';
      ctx.fillRect(3, 3, 2, 1);
      ctx.fillRect(2, 4, 2, 1);
      ctx.fillRect(11, 11, 2, 1);
    }),
    obsidian: makePixelTex((ctx) => {
      fillNoisy(ctx, ['#1d1828', '#251e34', '#161220', '#31254a'], 23, '#120e1a');
      ctx.fillStyle = '#4c3873';
      ctx.fillRect(3, 4, 2, 1);
      ctx.fillRect(10, 11, 2, 1);
    }),
    slime: makePixelTex((ctx) => {
      fillNoisy(ctx, ['#7bc950', '#6db843', '#8ad65e'], 31, '#5ca335');
      ctx.fillStyle = '#4e912a';
      ctx.fillRect(4, 4, 8, 8);
      ctx.fillStyle = '#8ce05e';
      ctx.fillRect(5, 5, 6, 6);
    }),
    honey: makePixelTex((ctx) => {
      fillNoisy(ctx, ['#e8a530', '#df9620', '#f2b749'], 37, '#c77f16');
      ctx.fillStyle = '#ffd275';
      ctx.fillRect(3, 3, 10, 10);
      ctx.fillStyle = '#df9620';
      ctx.fillRect(5, 5, 6, 6);
    }),
    terracotta: makePixelTex((ctx) => {
      fillNoisy(ctx, ['#c97856', '#d98c68', '#b86442'], 41, '#8c4429');
      ctx.fillStyle = '#f2dec2';
      ctx.fillRect(3, 3, 10, 2);
      ctx.fillRect(3, 11, 10, 2);
      ctx.fillStyle = '#336b75';
      ctx.fillRect(6, 6, 4, 4);
    }),
    redstoneBlock: makePixelTex((ctx) => {
      fillNoisy(ctx, ['#b8231a', '#d42c21', '#9c1a12', '#e63b2e'], 53, '#7d140e');
      ctx.fillStyle = '#ff6b57';
      ctx.fillRect(4, 4, 3, 2);
      ctx.fillRect(9, 10, 3, 2);
    }),
    target: makePixelTex((ctx) => {
      ctx.fillStyle = '#efe5d1';
      ctx.fillRect(0, 0, 16, 16);
      ctx.fillStyle = '#c8281e';
      ctx.fillRect(0, 0, 16, 2);
      ctx.fillRect(0, 14, 16, 2);
      ctx.fillRect(0, 0, 2, 16);
      ctx.fillRect(14, 0, 2, 16);
      ctx.fillRect(4, 4, 8, 8);
      ctx.fillStyle = '#efe5d1';
      ctx.fillRect(6, 6, 4, 4);
      ctx.fillStyle = '#c8281e';
      ctx.fillRect(7, 7, 2, 2);
    }),
    lampOff: makePixelTex((ctx) => {
      fillNoisy(ctx, ['#72533c', '#634631', '#826045'], 61, '#3d2a1d');
      ctx.fillStyle = '#3d2a1d';
      ctx.fillRect(7, 0, 2, 16);
      ctx.fillRect(0, 7, 16, 2);
    }),
    lampOn: makePixelTex((ctx) => {
      fillNoisy(ctx, ['#ffe394', '#ffd166', '#fff0bf'], 67, '#b57b28');
      ctx.fillStyle = '#c4862d';
      ctx.fillRect(7, 0, 2, 16);
      ctx.fillRect(0, 7, 16, 2);
    }),
    copperOff: makePixelTex((ctx) => {
      fillNoisy(ctx, ['#4a8a78', '#3e7a69', '#569986'], 71, '#2d5c4e');
      ctx.fillStyle = '#9c5a3c';
      ctx.fillRect(3, 3, 10, 10);
      ctx.fillStyle = '#473024';
      ctx.fillRect(5, 5, 6, 6);
    }),
    copperOn: makePixelTex((ctx) => {
      fillNoisy(ctx, ['#4a8a78', '#3e7a69', '#569986'], 73, '#2d5c4e');
      ctx.fillStyle = '#c2704a';
      ctx.fillRect(3, 3, 10, 10);
      ctx.fillStyle = '#ffd978';
      ctx.fillRect(5, 5, 6, 6);
      ctx.fillStyle = '#fff5cc';
      ctx.fillRect(6, 6, 4, 4);
    }),
    noteBlock: makePixelTex((ctx) => {
      fillNoisy(ctx, ['#8c5b3b', '#7d4f32', '#996644'], 79, '#54331e');
      ctx.fillStyle = '#3a2214';
      ctx.fillRect(6, 4, 2, 7);
      ctx.fillRect(8, 4, 3, 2);
      ctx.fillRect(4, 10, 3, 2);
    }),
    pistonSide: makePixelTex((ctx) => {
      fillNoisy(ctx, ['#9e9a92', '#8f8b83', '#aaa59c'], 83, '#6e6a63');
      ctx.fillStyle = '#c9a36b';
      ctx.fillRect(0, 0, 16, 4);
      ctx.fillStyle = '#524f4a';
      ctx.fillRect(0, 4, 16, 2);
    }),
    pistonTopWood: makePixelTex((ctx) => {
      fillNoisy(ctx, ['#c9a36b', '#bc955d', '#d4b078'], 89, '#8c6b3d');
      ctx.fillStyle = '#9e7c4b';
      ctx.fillRect(4, 4, 8, 8);
    }),
    pistonTopSticky: makePixelTex((ctx) => {
      fillNoisy(ctx, ['#c9a36b', '#bc955d', '#d4b078'], 97, '#8c6b3d');
      fillNoisy(ctx, ['#7bc950', '#68b53e', '#8cd962'], 101);
      ctx.fillStyle = '#c9a36b';
      ctx.fillRect(0, 0, 16, 2);
      ctx.fillRect(0, 14, 16, 2);
      ctx.fillRect(0, 0, 2, 16);
      ctx.fillRect(14, 0, 2, 16);
    }),
    chestSide: makePixelTex((ctx) => {
      fillNoisy(ctx, ['#b88242', '#a87437', '#c48e4d'], 103, '#6e491f');
      ctx.fillStyle = '#4f3314';
      ctx.fillRect(0, 5, 16, 1);
      ctx.fillStyle = '#d9d9d9';
      ctx.fillRect(7, 4, 2, 3);
    }),
    barrelSide: makePixelTex((ctx) => {
      fillNoisy(ctx, ['#8f6942', '#805c38', '#9c754b'], 107, '#593e24');
      ctx.fillStyle = '#47433e';
      ctx.fillRect(0, 3, 16, 2);
      ctx.fillRect(0, 11, 16, 2);
    }),
    hopperIron: makePixelTex((ctx) => {
      fillNoisy(ctx, ['#63666a', '#55585c', '#707478'], 109, '#3d3f42');
    }),
    dropperFront: makePixelTex((ctx) => {
      fillNoisy(ctx, ['#a39f98', '#96928b', '#b0aba4'], 113, '#6e6a64');
      ctx.fillStyle = '#292725';
      ctx.fillRect(5, 5, 6, 4);
      ctx.fillRect(6, 9, 4, 2);
    }),
    observerFace: makePixelTex((ctx) => {
      fillNoisy(ctx, ['#73706a', '#66635d', '#807c75'], 127, '#4a4742');
      ctx.fillStyle = '#e8e4dc';
      ctx.fillRect(3, 5, 3, 3);
      ctx.fillRect(10, 5, 3, 3);
      ctx.fillStyle = '#242220';
      ctx.fillRect(4, 6, 2, 2);
      ctx.fillRect(10, 6, 2, 2);
      ctx.fillRect(5, 11, 6, 2);
    }),
    observerBack: makePixelTex((ctx) => {
      fillNoisy(ctx, ['#73706a', '#66635d', '#807c75'], 131, '#4a4742');
      ctx.fillStyle = '#c8281e';
      ctx.fillRect(6, 6, 4, 4);
    }),
    chipShell: makePixelTex((ctx) => {
      fillNoisy(ctx, ['#274942', '#22403a', '#2d524a'], 137, '#19302c');
      // 蚀刻铜走线装饰
      ctx.fillStyle = '#3b6b60';
      ctx.fillRect(2, 7, 12, 1);
      ctx.fillRect(7, 2, 1, 12);
      ctx.fillStyle = '#cfa052';
      ctx.fillRect(2, 2, 2, 2);
    }),
    chipTop: makePixelTex((ctx) => {
      fillNoisy(ctx, ['#2e574e', '#284d45', '#346157'], 139, '#19302c');
      ctx.fillStyle = '#d4a656';
      ctx.fillRect(2, 2, 12, 1);
      ctx.fillRect(2, 13, 12, 1);
      ctx.fillRect(2, 2, 1, 12);
      ctx.fillRect(13, 2, 1, 12);
      ctx.fillStyle = '#e8c47a';
      ctx.fillRect(3, 3, 2, 2); // 方向定位角标
    }),
    portRedstone: makePixelTex((ctx) => {
      fillNoisy(ctx, ['#8c2520', '#7a1f1a', '#9e2b25'], 149, '#4a120f');
      ctx.fillStyle = '#ffb3a7';
      ctx.fillRect(5, 5, 6, 6);
    }),
    portItem: makePixelTex((ctx) => {
      fillNoisy(ctx, ['#b5853b', '#a3752f', '#c79648'], 151, '#634517');
      ctx.fillStyle = '#382a16';
      ctx.fillRect(5, 5, 6, 6);
    }),
  };

  return cachedTextures;
}
