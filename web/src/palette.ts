import type { HorizontalDir, PaletteItem } from './types';

export const BLOCK_PALETTE: PaletteItem[] = [
  // 核心信号与红石元件 (Hotbar 1-9)
  {
    id: 'wire',
    label: '红石粉',
    short: '红石粉',
    category: 'signal',
    swatch: '#c8281e',
    makeState: () => ({ RedstoneWire: { power: 0, mask: 0b01010101 } }),
  },
  {
    id: 'repeater',
    label: '红石中继器',
    short: '中继器',
    category: 'logic',
    swatch: '#b85042',
    makeState: (facing: HorizontalDir) => ({
      Repeater: { facing, delay: 1, powered: false, locked: false },
    }),
  },
  {
    id: 'comparator',
    label: '红石比较器',
    short: '比较器',
    category: 'logic',
    swatch: '#9c4b41',
    makeState: (facing: HorizontalDir) => ({
      Comparator: { facing, mode: 'Compare', output: 0 },
    }),
  },
  {
    id: 'torch_floor',
    label: '红石火把（立）',
    short: '火把',
    category: 'signal',
    swatch: '#e0422d',
    makeState: () => ({ RedstoneTorch: { mount: 'Floor', lit: true } }),
  },
  {
    id: 'torch_wall',
    label: '红石火把（壁挂）',
    short: '壁火把',
    category: 'signal',
    swatch: '#c43a27',
    makeState: (facing: HorizontalDir) => ({
      RedstoneTorch: {
        mount:
          facing === 'North'
            ? 'WallNorth'
            : facing === 'East'
              ? 'WallEast'
              : facing === 'South'
                ? 'WallSouth'
                : 'WallWest',
        lit: true,
      },
    }),
  },
  {
    id: 'lever',
    label: '拉杆',
    short: '拉杆',
    category: 'signal',
    swatch: '#7d6b57',
    makeState: (facing: HorizontalDir) => ({
      Lever: { attach: 'Floor', facing, powered: false },
    }),
  },
  {
    id: 'button',
    label: '石头按钮',
    short: '按钮',
    category: 'signal',
    swatch: '#9c968d',
    makeState: (facing: HorizontalDir) => ({
      Button: { kind: 'Stone', attach: 'Floor', facing, powered: false },
    }),
  },
  {
    id: 'lamp',
    label: '红石灯',
    short: '红石灯',
    category: 'signal',
    swatch: '#d6a447',
    makeState: () => ({ RedstoneLamp: { lit: false } }),
  },
  {
    id: 'solid',
    label: '石灰实心块',
    short: '实心块',
    category: 'struct',
    swatch: '#cfc8bc',
    makeState: () => 'Solid',
  },
  // 进阶元件
  {
    id: 'observer',
    label: '侦测器',
    short: '侦测器',
    category: 'logic',
    swatch: '#6b6862',
    makeState: (facing: HorizontalDir) => ({ Observer: { facing, powered: false } }),
  },
  {
    id: 'copper_bulb',
    label: '铜灯 (T 触发)',
    short: '铜灯',
    category: 'logic',
    swatch: '#3e806e',
    makeState: () => ({ CopperBulb: { lit: false, powered: false } }),
  },
  {
    id: 'redstone_block',
    label: '红石块',
    short: '红石块',
    category: 'signal',
    swatch: '#b8231a',
    makeState: () => 'RedstoneBlock',
  },
  {
    id: 'target',
    label: '目标方块',
    short: '目标块',
    category: 'logic',
    swatch: '#e0ccb0',
    makeState: () => ({ Target: { power: 0 } }),
  },
  {
    id: 'noteblock',
    label: '音符盒',
    short: '音符盒',
    category: 'signal',
    swatch: '#8c5b3b',
    makeState: () => ({ NoteBlock: { note: 12, powered: false } }),
  },
  // 机械与物品流
  {
    id: 'sticky_piston',
    label: '粘性活塞',
    short: '粘活塞',
    category: 'mech',
    swatch: '#7bc950',
    makeState: (facing: HorizontalDir) => ({
      Piston: { sticky: true, facing, extended: false },
    }),
  },
  {
    id: 'piston',
    label: '普通活塞',
    short: '活塞',
    category: 'mech',
    swatch: '#c49d64',
    makeState: (facing: HorizontalDir) => ({
      Piston: { sticky: false, facing, extended: false },
    }),
  },
  {
    id: 'slime',
    label: '粘液块',
    short: '粘液块',
    category: 'mech',
    swatch: '#6ec443',
    makeState: () => 'Slime',
  },
  {
    id: 'honey',
    label: '蜂蜜块',
    short: '蜂蜜块',
    category: 'mech',
    swatch: '#e39e29',
    makeState: () => 'Honey',
  },
  {
    id: 'hopper',
    label: '漏斗',
    short: '漏斗',
    category: 'mech',
    swatch: '#5e6266',
    makeState: (facing: HorizontalDir) => ({
      Hopper: { facing, enabled: true },
    }),
  },
  {
    id: 'chest',
    label: '箱子',
    short: '箱子',
    category: 'mech',
    swatch: '#b57e3f',
    makeState: (facing: HorizontalDir) => ({ Chest: { facing } }),
  },
  {
    id: 'dropper',
    label: '投掷器',
    short: '投掷器',
    category: 'mech',
    swatch: '#9c9891',
    makeState: (facing: HorizontalDir) => ({ Dropper: { facing, triggered: false } }),
  },
  // 结构方块
  {
    id: 'glass',
    label: '玻璃（单向上电）',
    short: '玻璃',
    category: 'struct',
    swatch: '#a6d2e0',
    makeState: () => 'Glass',
  },
  {
    id: 'slab_top',
    label: '上半砖',
    short: '上半砖',
    category: 'struct',
    swatch: '#c4bcb0',
    makeState: () => ({ Slab: { half: 'Top' } }),
  },
  {
    id: 'obsidian',
    label: '黑曜石（不可推）',
    short: '黑曜石',
    category: 'struct',
    swatch: '#271e38',
    makeState: () => 'Obsidian',
  },
  {
    id: 'terracotta',
    label: '釉面陶瓦',
    short: '陶瓦',
    category: 'struct',
    swatch: '#c97856',
    makeState: (facing: HorizontalDir) => ({ GlazedTerracotta: { facing } }),
  },
];

export const HORIZ_CYCLE: HorizontalDir[] = ['North', 'East', 'South', 'West'];

export function nextFacing(f: HorizontalDir): HorizontalDir {
  const i = HORIZ_CYCLE.indexOf(f);
  return HORIZ_CYCLE[(i + 1) % 4];
}
