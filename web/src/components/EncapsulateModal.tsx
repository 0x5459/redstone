import React, { useMemo, useState } from 'react';
import {
  ArrowLeft,
  ArrowRight,
  Box,
  Check,
  Crosshair,
  Maximize2,
  Minus,
  MousePointerClick,
  Plus,
  Trash2,
  X,
} from 'lucide-react';
import type { EncapStage } from '../SceneCanvas';
import { blockKindName, type BlockState, type Dir, type PortDir, type PortKind, type ViewState } from '../types';

export interface EncapBox {
  min: [number, number, number];
  max: [number, number, number];
}

export interface EncapsulatePortDraft {
  internal_pos: [number, number, number];
  name: string;
  kind: PortKind;
  dir: PortDir;
  local_pos: [number, number, number];
  outer_face: Dir;
  inner_face?: Dir;
}

export interface EncapsulatePayload {
  module_id: string;
  name: string;
  min: [number, number, number];
  max: [number, number, number];
  shell_size: [number, number, number];
  ports: EncapsulatePortDraft[];
}

export interface SurfaceSlot {
  key: string;
  local_pos: [number, number, number];
  outer_face: Dir;
  label: string;
}

const ORDERED_DIRS: Dir[] = ['West', 'East', 'North', 'South', 'Up', 'Down'];

const DIR_CN: Record<Dir, string> = {
  West: '西面',
  East: '东面',
  North: '北面',
  South: '南面',
  Up: '顶面',
  Down: '底面',
};

const DIR_SHORT: Record<Dir, string> = {
  West: 'W',
  East: 'E',
  North: 'N',
  South: 'S',
  Up: 'U',
  Down: 'D',
};

const DIR_DELTA: Record<Dir, [number, number, number]> = {
  West: [-1, 0, 0],
  East: [1, 0, 0],
  Down: [0, -1, 0],
  Up: [0, 1, 0],
  North: [0, 0, -1],
  South: [0, 0, 1],
};

const SHELL_PRESETS: Array<[number, number, number]> = [
  [1, 1, 1],
  [2, 1, 1],
  [3, 1, 1],
  [2, 1, 2],
];

export function slotKey(localPos: [number, number, number], outerFace: Dir): string {
  return `${localPos[0]},${localPos[1]},${localPos[2]}:${outerFace}`;
}

export function isPosInBox(pos: [number, number, number], box: EncapBox): boolean {
  const minX = Math.min(box.min[0], box.max[0]);
  const maxX = Math.max(box.min[0], box.max[0]);
  const minY = Math.min(box.min[1], box.max[1]);
  const maxY = Math.max(box.min[1], box.max[1]);
  const minZ = Math.min(box.min[2], box.max[2]);
  const maxZ = Math.max(box.min[2], box.max[2]);
  return (
    pos[0] >= minX &&
    pos[0] <= maxX &&
    pos[1] >= minY &&
    pos[1] <= maxY &&
    pos[2] >= minZ &&
    pos[2] <= maxZ
  );
}

export function isPosInsideAnyChip(viewState: ViewState, pos: [number, number, number]): boolean {
  for (const chip of viewState.chips) {
    const [ox, oy, oz] = chip.origin;
    const [rw, rh, rd] = chip.rotated_size;
    if (
      pos[0] >= ox &&
      pos[0] < ox + rw &&
      pos[1] >= oy &&
      pos[1] < oy + rh &&
      pos[2] >= oz &&
      pos[2] < oz + rd
    ) {
      return true;
    }
  }
  return false;
}

/** 枚举芯片外壳所有合法外表面引脚槽位，保证不会触发 PortNotOnOuterSurface 校验错误。 */
export function allValidSurfaceSlots(shellSize: [number, number, number]): SurfaceSlot[] {
  const [w, h, d] = shellSize;
  const slots: SurfaceSlot[] = [];
  const isUnit = w === 1 && h === 1 && d === 1;

  for (const face of ORDERED_DIRS) {
    const [dx, dy, dz] = DIR_DELTA[face];
    for (let y = 0; y < h; y++) {
      for (let z = 0; z < d; z++) {
        for (let x = 0; x < w; x++) {
          const nx = x + dx;
          const ny = y + dy;
          const nz = z + dz;
          const outside = nx < 0 || nx >= w || ny < 0 || ny >= h || nz < 0 || nz >= d;
          if (!outside) continue;
          const local_pos: [number, number, number] = [x, y, z];
          const label = isUnit
            ? `${DIR_CN[face]} (${DIR_SHORT[face]})`
            : `${DIR_CN[face]} (${x},${y},${z})`;
          slots.push({
            key: slotKey(local_pos, face),
            local_pos,
            outer_face: face,
            label,
          });
        }
      }
    }
  }
  return slots;
}

/** 当引脚数超过当前外壳可用外表面槽位时，自动扩展外壳尺寸。 */
export function minimalShellForPortCount(
  current: [number, number, number],
  portCount: number,
): [number, number, number] {
  const next: [number, number, number] = [...current];
  while (allValidSurfaceSlots(next).length < portCount) {
    if (next[0] <= next[2] && next[0] < 16) {
      next[0] += 1;
    } else if (next[2] < 16) {
      next[2] += 1;
    } else if (next[1] < 16) {
      next[1] += 1;
    } else {
      break;
    }
  }
  return next;
}

/** 尺寸变动后自动修复无效或冲突的引脚槽位，保证始终满足静态校验。 */
export function normalizePortsForShell(
  ports: EncapsulatePortDraft[],
  shellSize: [number, number, number],
): EncapsulatePortDraft[] {
  const slots = allValidSurfaceSlots(shellSize);
  const validMap = new Map(slots.map((s) => [s.key, s]));
  const used = new Set<string>();

  return ports.map((p) => {
    const k = slotKey(p.local_pos, p.outer_face);
    if (validMap.has(k) && !used.has(k)) {
      used.add(k);
      return p;
    }
    const free = slots.find((s) => !used.has(s.key)) ?? slots[0];
    if (free) {
      used.add(free.key);
      return { ...p, local_pos: free.local_pos, outer_face: free.outer_face };
    }
    return p;
  });
}

function uniquePortName(base: string, existing: EncapsulatePortDraft[]): string {
  const taken = new Set(existing.map((p) => p.name));
  let idx = 1;
  while (taken.has(`${base}${idx}`)) {
    idx += 1;
  }
  return `${base}${idx}`;
}

function isContainerState(state: BlockState): boolean {
  return (
    typeof state === 'object' &&
    ('Chest' in state || 'Barrel' in state || 'Hopper' in state || 'Dropper' in state)
  );
}

function inferItemInnerFace(
  viewState: ViewState,
  pos: [number, number, number],
  state: BlockState | undefined,
): Dir {
  if (state && typeof state === 'object' && 'Hopper' in state) {
    return state.Hopper.facing;
  }
  const blockMap = new Map(viewState.blocks.map((b) => [b.pos.join(','), b.state]));
  for (const dir of ORDERED_DIRS) {
    const [dx, dy, dz] = DIR_DELTA[dir];
    const neighbor = blockMap.get(`${pos[0] + dx},${pos[1] + dy},${pos[2] + dz}`);
    if (neighbor && isContainerState(neighbor)) {
      return dir;
    }
  }
  return 'Down';
}

/** 根据 3D 场景中点选的方块类型智能推断引脚类型、方向与名称。 */
export function inferPortFromBlock(
  viewState: ViewState,
  pos: [number, number, number],
  existingPorts: EncapsulatePortDraft[],
  shellSize: [number, number, number],
): { port: EncapsulatePortDraft; nextShellSize: [number, number, number] } {
  const entry = viewState.blocks.find(
    (b) => b.pos[0] === pos[0] && b.pos[1] === pos[1] && b.pos[2] === pos[2],
  );
  const state = entry?.state;

  let kind: PortKind = 'Redstone';
  let dir: PortDir = 'Input';
  let base = 'IN';
  let inner_face: Dir | undefined;

  if (state && typeof state === 'object') {
    if ('Lever' in state || 'Button' in state || 'PressurePlate' in state) {
      kind = 'Redstone';
      dir = 'Input';
      base = 'IN';
    } else if ('RedstoneLamp' in state || 'CopperBulb' in state || 'NoteBlock' in state) {
      kind = 'Redstone';
      dir = 'Output';
      base = 'OUT';
    } else if (isContainerState(state)) {
      kind = 'Item';
      dir = 'Hopper' in state ? 'Input' : 'Output';
      base = 'ITEM';
      inner_face = inferItemInnerFace(viewState, pos, state);
    } else {
      const hasInput = existingPorts.some((p) => p.kind === 'Redstone' && p.dir === 'Input');
      const hasOutput = existingPorts.some((p) => p.kind === 'Redstone' && p.dir === 'Output');
      kind = 'Redstone';
      if (!hasInput) {
        dir = 'Input';
        base = 'IN';
      } else if (!hasOutput) {
        dir = 'Output';
        base = 'OUT';
      } else {
        dir = 'Inout';
        base = 'IO';
      }
    }
  }

  const nextShellSize = minimalShellForPortCount(shellSize, existingPorts.length + 1);
  const slots = allValidSurfaceSlots(nextShellSize);
  const used = new Set(existingPorts.map((p) => slotKey(p.local_pos, p.outer_face)));
  const freeSlot = slots.find((s) => !used.has(s.key)) ?? slots[0];

  const port: EncapsulatePortDraft = {
    internal_pos: [pos[0], pos[1], pos[2]],
    name: uniquePortName(base, existingPorts),
    kind,
    dir,
    local_pos: freeSlot ? freeSlot.local_pos : [0, 0, 0],
    outer_face: freeSlot ? freeSlot.outer_face : 'West',
    ...(inner_face ? { inner_face } : {}),
  };

  return { port, nextShellSize };
}

/** 扫描选区内的常见输入/输出方块（拉杆/按钮/压力板、红石灯/铜灯），自动预选候选引脚。 */
export function autoDiscoverPorts(
  viewState: ViewState,
  box: EncapBox,
  initialShell: [number, number, number],
): { ports: EncapsulatePortDraft[]; shellSize: [number, number, number] } {
  const ports: EncapsulatePortDraft[] = [];
  let shellSize: [number, number, number] = [...initialShell];

  const candidates = viewState.blocks
    .filter((b) => isPosInBox(b.pos, box) && !isPosInsideAnyChip(viewState, b.pos))
    .filter((b) => {
      if (typeof b.state !== 'object') return false;
      return (
        'Lever' in b.state ||
        'Button' in b.state ||
        'PressurePlate' in b.state ||
        'RedstoneLamp' in b.state ||
        'CopperBulb' in b.state
      );
    })
    .slice(0, 8);

  for (const b of candidates) {
    const inferred = inferPortFromBlock(viewState, b.pos, ports, shellSize);
    shellSize = inferred.nextShellSize;
    ports.push(inferred.port);
  }

  return { ports, shellSize };
}

/** 一键计算当前电路（所有 y>=1 的方块及芯片，连同 y=0 支撑层）的紧凑包围盒。 */
export function computeWholeCircuitBox(viewState: ViewState): EncapBox | null {
  const pts: Array<[number, number, number]> = [];
  for (const b of viewState.blocks) {
    if (b.pos[1] >= 1) pts.push(b.pos);
  }
  for (const c of viewState.chips) {
    pts.push(c.origin);
    pts.push([
      c.origin[0] + c.rotated_size[0] - 1,
      c.origin[1] + c.rotated_size[1] - 1,
      c.origin[2] + c.rotated_size[2] - 1,
    ]);
  }
  if (pts.length === 0) {
    for (const b of viewState.blocks) pts.push(b.pos);
  }
  if (pts.length === 0) return null;

  const minX = Math.min(...pts.map((p) => p[0]));
  const maxX = Math.max(...pts.map((p) => p[0]));
  const minZ = Math.min(...pts.map((p) => p[2]));
  const maxZ = Math.max(...pts.map((p) => p[2]));
  const maxY = Math.max(1, ...pts.map((p) => p[1]));
  const hasFloor = viewState.blocks.some(
    (b) => b.pos[1] === 0 && b.pos[0] >= minX && b.pos[0] <= maxX && b.pos[2] >= minZ && b.pos[2] <= maxZ,
  );
  const minY = hasFloor ? 0 : Math.min(...pts.map((p) => p[1]));

  return {
    min: [minX, Math.max(0, minY), minZ],
    max: [maxX, maxY, maxZ],
  };
}

function blockLabelAt(viewState: ViewState, pos: [number, number, number]): string {
  const found = viewState.blocks.find(
    (b) => b.pos[0] === pos[0] && b.pos[1] === pos[1] && b.pos[2] === pos[2],
  );
  if (!found) return '空气格';
  const kind = blockKindName(found.state);
  const map: Record<string, string> = {
    Lever: '拉杆',
    Button: '按钮',
    PressurePlate: '压力板',
    RedstoneLamp: '红石灯',
    CopperBulb: '铜灯',
    RedstoneWire: '红石粉',
    RedstoneTorch: '红石火把',
    Repeater: '中继器',
    Comparator: '比较器',
    Observer: '侦测器',
    Hopper: '漏斗',
    Chest: '箱子',
    Barrel: '木桶',
    Dropper: '投掷器',
    NoteBlock: '音符盒',
    Solid: '实体方块',
    Target: '标靶',
    Piston: '活塞',
  };
  return map[kind] ?? kind;
}

function slugifyModuleId(raw: string, fallbackIdx: number): string {
  const ascii = raw
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '_')
    .replace(/^_+|_+$/g, '');
  return ascii.length >= 2 ? ascii : `custom_chip_${fallbackIdx}`;
}

interface EncapsulatePanelProps {
  stage: EncapStage;
  viewState: ViewState;
  box: EncapBox | null;
  ports: EncapsulatePortDraft[];
  shellSize: [number, number, number];
  highlightedPortIdx: number | null;
  error: string | null;
  onBoxChange: (box: EncapBox) => void;
  onProceedToPorts: () => void;
  onBackToSelecting: () => void;
  onPortsChange: (ports: EncapsulatePortDraft[]) => void;
  onShellSizeChange: (next: [number, number, number]) => void;
  onHighlightPort: (idx: number | null) => void;
  onConfirm: (payload: EncapsulatePayload) => void;
  onCancel: () => void;
}

export const EncapsulatePanel: React.FC<EncapsulatePanelProps> = ({
  stage,
  viewState,
  box,
  ports,
  shellSize,
  highlightedPortIdx,
  error,
  onBoxChange,
  onProceedToPorts,
  onBackToSelecting,
  onPortsChange,
  onShellSizeChange,
  onHighlightPort,
  onConfirm,
  onCancel,
}) => {
  const defaultIdx = viewState.modules.length + 1;
  const [name, setName] = useState(`自定义芯片 #${defaultIdx}`);
  const [moduleId, setModuleId] = useState(`custom_chip_${defaultIdx}`);
  const [idTouched, setIdTouched] = useState(false);

  const boxStats = useMemo(() => {
    if (!box) return null;
    const minX = Math.min(box.min[0], box.max[0]);
    const maxX = Math.max(box.min[0], box.max[0]);
    const minY = Math.min(box.min[1], box.max[1]);
    const maxY = Math.max(box.min[1], box.max[1]);
    const minZ = Math.min(box.min[2], box.max[2]);
    const maxZ = Math.max(box.min[2], box.max[2]);

    let blocks = 0;
    for (const b of viewState.blocks) {
      if (isPosInBox(b.pos, box)) blocks += 1;
    }
    let chips = 0;
    for (const c of viewState.chips) {
      if (isPosInBox(c.origin, box)) chips += 1;
    }
    return {
      minX,
      maxX,
      minY,
      maxY,
      minZ,
      maxZ,
      w: maxX - minX + 1,
      h: maxY - minY + 1,
      d: maxZ - minZ + 1,
      blocks,
      chips,
    };
  }, [box, viewState]);

  const validSlots = useMemo(() => allValidSurfaceSlots(shellSize), [shellSize]);

  if (stage === 'idle') return null;

  const adjustBoxY = (which: 'min' | 'max', delta: number) => {
    if (!box || !boxStats) return;
    let nextMinY = boxStats.minY;
    let nextMaxY = boxStats.maxY;
    if (which === 'min') {
      nextMinY = Math.max(0, Math.min(nextMaxY, nextMinY + delta));
    } else {
      nextMaxY = Math.max(nextMinY, Math.min(32, nextMaxY + delta));
    }
    onBoxChange({
      min: [boxStats.minX, nextMinY, boxStats.minZ],
      max: [boxStats.maxX, nextMaxY, boxStats.maxZ],
    });
  };

  const handleSelectWholeCircuit = () => {
    const whole = computeWholeCircuitBox(viewState);
    if (whole) onBoxChange(whole);
  };

  const updatePort = (idx: number, patch: Partial<EncapsulatePortDraft>) => {
    onPortsChange(ports.map((p, i) => (i === idx ? { ...p, ...patch } : p)));
  };

  const handleSlotSelect = (idx: number, targetKey: string) => {
    const target = validSlots.find((s) => s.key === targetKey);
    if (!target) return;
    const current = ports[idx];
    // 若目标槽位已被另一引脚占用，直接互换二者槽位，避免任何冲突报错
    const occupantIdx = ports.findIndex(
      (p, i) => i !== idx && slotKey(p.local_pos, p.outer_face) === targetKey,
    );
    const next = ports.map((p, i) => {
      if (i === idx) {
        return { ...p, local_pos: target.local_pos, outer_face: target.outer_face };
      }
      if (i === occupantIdx) {
        return { ...p, local_pos: current.local_pos, outer_face: current.outer_face };
      }
      return p;
    });
    onPortsChange(next);
  };

  const adjustShellAxis = (axis: 0 | 1 | 2, delta: number) => {
    const next: [number, number, number] = [...shellSize];
    next[axis] = Math.max(1, Math.min(16, next[axis] + delta));
    if (allValidSurfaceSlots(next).length < ports.length) return;
    onShellSizeChange(next);
  };

  const applyShellPreset = (preset: [number, number, number]) => {
    const safe = minimalShellForPortCount(preset, ports.length);
    onShellSizeChange(safe);
  };

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    if (!box) return;
    const cleanName = name.trim() || `自定义芯片 #${defaultIdx}`;
    const cleanId = moduleId.trim() || slugifyModuleId(cleanName, defaultIdx);
    onConfirm({
      module_id: cleanId,
      name: cleanName,
      min: box.min,
      max: box.max,
      shell_size: shellSize,
      ports,
    });
  };

  // 阶段 1：顶部非遮挡 3D 框选引导浮条
  if (stage === 'selecting') {
    const hasContent = !!boxStats && (boxStats.blocks > 0 || boxStats.chips > 0);
    return (
      <div className="pointer-events-none fixed top-16 left-1/2 z-30 w-max max-w-[94vw] -translate-x-1/2">
        <div className="pointer-events-auto panel-card rounded-2xl border border-[var(--accent-copper)]/45 px-4 py-2.5 text-xs shadow-lg space-y-2">
          <div className="flex flex-wrap items-center gap-3">
            <div className="flex items-center gap-2">
              <span className="inline-flex items-center gap-1 rounded-full bg-[var(--accent-copper)] px-2.5 py-0.5 text-[11px] font-semibold text-white">
                <Crosshair className="h-3 w-3" />
                步骤 1/2 · 3D 框选电路
              </span>
              <span className="text-[var(--ink-primary)] font-medium">
                按住左键在场景中拖拽框选
              </span>
              <span className="text-[var(--ink-muted)]">· 右键旋转镜头 · 滚轮缩放</span>
            </div>

            <div className="ml-auto flex items-center gap-1.5">
              <button
                type="button"
                onClick={handleSelectWholeCircuit}
                className="flex items-center gap-1 rounded-lg border border-[var(--border-hairline)] bg-[var(--surface-elevated)] px-2.5 py-1 font-medium text-[var(--ink-primary)] hover:border-[var(--accent-copper)]"
              >
                <Maximize2 className="h-3 w-3 text-[var(--accent-copper)]" />
                全选电路
              </button>
              <button
                type="button"
                onClick={onCancel}
                className="flex items-center gap-1 rounded-lg border border-[var(--border-hairline)] px-2 py-1 text-[var(--ink-secondary)] hover:bg-[var(--surface-inset)]"
              >
                <X className="h-3.5 w-3.5" />
                取消
              </button>
            </div>
          </div>

          {boxStats && (
            <div className="flex flex-wrap items-center gap-3 border-t border-[var(--border-hairline)] pt-2">
              <div className="flex items-center gap-2">
                <span className="font-mono-num rounded-md bg-[var(--accent-copper-soft)] px-2 py-0.5 font-semibold text-[var(--accent-copper)]">
                  选区 {boxStats.w}×{boxStats.h}×{boxStats.d}
                </span>
                <span className="text-[var(--ink-secondary)]">
                  含 <strong className="font-mono-num text-[var(--ink-primary)]">{boxStats.blocks}</strong> 个方块
                  {boxStats.chips > 0 && (
                    <>
                      {' '}
                      + <strong className="font-mono-num text-[var(--ink-primary)]">{boxStats.chips}</strong> 颗子芯片
                    </>
                  )}
                </span>
              </div>

              {/* 高度层微调步进器（无需输入任何坐标） */}
              <div className="flex items-center gap-2 rounded-lg bg-[var(--surface-inset)] px-2 py-0.5">
                <span className="text-[11px] text-[var(--ink-secondary)]">底 Y</span>
                <button
                  type="button"
                  onClick={() => adjustBoxY('min', -1)}
                  disabled={boxStats.minY <= 0}
                  className="rounded p-0.5 hover:bg-[var(--surface-elevated)] disabled:opacity-30"
                  title="向下扩展选区底面"
                >
                  <Minus className="h-3 w-3" />
                </button>
                <span className="font-mono-num min-w-[16px] text-center font-medium">{boxStats.minY}</span>
                <button
                  type="button"
                  onClick={() => adjustBoxY('min', 1)}
                  disabled={boxStats.minY >= boxStats.maxY}
                  className="rounded p-0.5 hover:bg-[var(--surface-elevated)] disabled:opacity-30"
                  title="向上收缩选区底面"
                >
                  <Plus className="h-3 w-3" />
                </button>

                <div className="h-3 w-px bg-[var(--border-hairline)]" />

                <span className="text-[11px] text-[var(--ink-secondary)]">顶 Y</span>
                <button
                  type="button"
                  onClick={() => adjustBoxY('max', -1)}
                  disabled={boxStats.maxY <= boxStats.minY}
                  className="rounded p-0.5 hover:bg-[var(--surface-elevated)] disabled:opacity-30"
                  title="向下收缩选区顶面"
                >
                  <Minus className="h-3 w-3" />
                </button>
                <span className="font-mono-num min-w-[16px] text-center font-medium">{boxStats.maxY}</span>
                <button
                  type="button"
                  onClick={() => adjustBoxY('max', 1)}
                  className="rounded p-0.5 hover:bg-[var(--surface-elevated)]"
                  title="向上扩展选区顶面"
                >
                  <Plus className="h-3 w-3" />
                </button>
              </div>

              <button
                type="button"
                disabled={!hasContent}
                onClick={onProceedToPorts}
                className="ml-auto flex items-center gap-1.5 rounded-lg bg-[var(--accent-copper)] px-3.5 py-1.5 font-semibold text-white hover:opacity-95 disabled:opacity-40"
              >
                下一步：点选引脚
                <ArrowRight className="h-3.5 w-3.5" />
              </button>
            </div>
          )}
        </div>
      </div>
    );
  }

  // 阶段 2：顶部轻提示条 + 右侧非遮挡引脚配置抽屉（左侧 3D 视口全程可旋转、可点选方块）
  return (
    <>
      <div className="pointer-events-none fixed top-16 left-1/2 z-30 -translate-x-1/2">
        <div className="pointer-events-auto panel-card flex items-center gap-2.5 rounded-full border border-[var(--accent-copper)]/40 px-3.5 py-1.5 text-xs shadow-md">
          <span className="inline-flex items-center gap-1 rounded-full bg-[var(--accent-copper)] px-2 py-0.5 text-[11px] font-semibold text-white">
            <MousePointerClick className="h-3 w-3" />
            步骤 2/2
          </span>
          <span className="font-medium text-[var(--ink-primary)]">
            直接左键点击 3D 铜框内的方块添加 / 取消引脚
          </span>
          <button
            type="button"
            onClick={onBackToSelecting}
            className="flex items-center gap-1 rounded-full border border-[var(--border-hairline)] bg-[var(--surface-elevated)] px-2.5 py-0.5 text-[11px] hover:border-[var(--accent-copper)]"
          >
            <ArrowLeft className="h-3 w-3" />
            重新框选
          </button>
        </div>
      </div>

      <form
        onSubmit={handleSubmit}
        className="panel-card fixed top-16 right-3 bottom-4 z-30 flex w-80 flex-col rounded-2xl border border-[var(--accent-copper)]/35 text-xs text-[var(--ink-primary)] shadow-xl"
      >
        {/* 抽屉头部 */}
        <div className="flex items-center justify-between border-b border-[var(--border-hairline)] px-3.5 py-2.5">
          <div className="flex items-center gap-2">
            <div className="flex h-7 w-7 items-center justify-center rounded-lg bg-[var(--accent-copper-soft)] text-[var(--accent-copper)]">
              <Box className="h-4 w-4" />
            </div>
            <div>
              <div className="font-semibold text-sm leading-tight">配置芯片与引脚</div>
              {boxStats && (
                <div className="font-mono-num text-[11px] text-[var(--ink-muted)]">
                  选区 {boxStats.w}×{boxStats.h}×{boxStats.d} · {boxStats.blocks} 方块
                </div>
              )}
            </div>
          </div>
          <button
            type="button"
            onClick={onCancel}
            className="rounded-lg p-1 text-[var(--ink-secondary)] hover:bg-[var(--surface-inset)]"
            title="退出封装 (Esc)"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        {/* 主体内容区 */}
        <div className="flex-1 overflow-y-auto px-3.5 py-3 space-y-3">
          {/* 名称与 ID */}
          <div className="space-y-2">
            <label className="block">
              <span className="text-[11px] font-medium text-[var(--ink-secondary)]">芯片名称</span>
              <input
                value={name}
                onChange={(e) => {
                  const val = e.target.value;
                  setName(val);
                  if (!idTouched) {
                    setModuleId(slugifyModuleId(val, defaultIdx));
                  }
                }}
                required
                placeholder="例如：半加器 / 脉冲发生器"
                className="mt-1 w-full rounded-lg border border-[var(--border-hairline)] bg-[var(--surface-elevated)] px-2.5 py-1.5 text-xs outline-none focus:border-[var(--accent-copper)]"
              />
            </label>
            <label className="block">
              <span className="text-[11px] text-[var(--ink-muted)]">模块 ID（唯一标识）</span>
              <input
                value={moduleId}
                onChange={(e) => {
                  setIdTouched(true);
                  setModuleId(e.target.value);
                }}
                required
                className="font-mono-num mt-0.5 w-full rounded-lg border border-[var(--border-hairline)] bg-[var(--surface-inset)] px-2.5 py-1 text-[11px] outline-none focus:border-[var(--accent-copper)]"
              />
            </label>
          </div>

          {/* 外壳尺寸（快捷预设 + 步进微调） */}
          <div className="rounded-xl bg-[var(--surface-inset)] p-2.5 space-y-2">
            <div className="flex items-center justify-between">
              <span className="font-medium text-[var(--ink-secondary)]">芯片外壳尺寸</span>
              <span className="font-mono-num text-[11px] text-[var(--ink-muted)]">
                引脚槽位 {ports.length} / {validSlots.length}
              </span>
            </div>

            <div className="flex gap-1">
              {SHELL_PRESETS.map((preset) => {
                const active =
                  shellSize[0] === preset[0] &&
                  shellSize[1] === preset[1] &&
                  shellSize[2] === preset[2];
                return (
                  <button
                    key={preset.join('x')}
                    type="button"
                    onClick={() => applyShellPreset(preset)}
                    className={`flex-1 font-mono-num rounded-md py-1 text-[11px] font-medium transition ${
                      active
                        ? 'bg-[var(--accent-copper)] text-white'
                        : 'bg-[var(--surface-elevated)] text-[var(--ink-secondary)] hover:text-[var(--ink-primary)]'
                    }`}
                  >
                    {preset.join('×')}
                  </button>
                );
              })}
            </div>

            <div className="grid grid-cols-3 gap-1.5">
              {(['宽 W', '高 H', '深 D'] as const).map((label, axis) => (
                <div
                  key={label}
                  className="flex items-center justify-between rounded-lg bg-[var(--surface-elevated)] px-1.5 py-1"
                >
                  <button
                    type="button"
                    onClick={() => adjustShellAxis(axis as 0 | 1 | 2, -1)}
                    disabled={shellSize[axis] <= 1}
                    className="rounded p-0.5 hover:bg-[var(--surface-inset)] disabled:opacity-30"
                  >
                    <Minus className="h-3 w-3" />
                  </button>
                  <span className="font-mono-num text-[11px] font-medium">
                    {label.split(' ')[1]}:{shellSize[axis]}
                  </span>
                  <button
                    type="button"
                    onClick={() => adjustShellAxis(axis as 0 | 1 | 2, 1)}
                    disabled={shellSize[axis] >= 16}
                    className="rounded p-0.5 hover:bg-[var(--surface-inset)] disabled:opacity-30"
                  >
                    <Plus className="h-3 w-3" />
                  </button>
                </div>
              ))}
            </div>
          </div>

          {/* 3D 点选的引脚列表 */}
          <div className="space-y-2">
            <div className="flex items-center justify-between">
              <span className="font-medium text-[var(--ink-secondary)]">
                已点选引脚 ({ports.length})
              </span>
              <div className="flex items-center gap-2 text-[10px] text-[var(--ink-muted)]">
                <span className="flex items-center gap-0.5">
                  <i className="inline-block h-2 w-2 rounded-full bg-[#256f5e]" />
                  输入
                </span>
                <span className="flex items-center gap-0.5">
                  <i className="inline-block h-2 w-2 rounded-full bg-[#c8281e]" />
                  输出
                </span>
                <span className="flex items-center gap-0.5">
                  <i className="inline-block h-2 w-2 rounded-full bg-[#d4942a]" />
                  物品
                </span>
              </div>
            </div>

            {ports.length === 0 ? (
              <div className="rounded-xl border border-dashed border-[var(--border-strong)] bg-[var(--surface-inset)]/60 p-3.5 text-center leading-relaxed text-[var(--ink-secondary)]">
                直接左键点击左侧 3D 铜框内的任意方块（拉杆、红石粉、红石灯、漏斗等），即可设为芯片对外引脚。
              </div>
            ) : (
              <div className="space-y-2">
                {ports.map((p, idx) => {
                  const isHi = highlightedPortIdx === idx;
                  const dotColor =
                    p.kind === 'Item'
                      ? '#d4942a'
                      : p.dir === 'Input'
                        ? '#256f5e'
                        : p.dir === 'Output'
                          ? '#c8281e'
                          : '#7c4dff';
                  const currentKey = slotKey(p.local_pos, p.outer_face);
                  const srcLabel = blockLabelAt(viewState, p.internal_pos);

                  return (
                    <div
                      key={`${p.internal_pos.join(',')}-${idx}`}
                      onMouseEnter={() => onHighlightPort(idx)}
                      onMouseLeave={() => onHighlightPort(null)}
                      className={`rounded-xl border p-2 space-y-1.5 transition ${
                        isHi
                          ? 'border-[#d4a656] bg-[#fffaf0] shadow-xs'
                          : 'border-[var(--border-hairline)] bg-[var(--surface-elevated)]'
                      }`}
                    >
                      <div className="flex items-center gap-1.5">
                        <span
                          className="h-2.5 w-2.5 shrink-0 rounded-full"
                          style={{ background: dotColor }}
                        />
                        <input
                          value={p.name}
                          onChange={(e) => updatePort(idx, { name: e.target.value })}
                          placeholder="引脚名"
                          className="font-mono-num min-w-0 flex-1 rounded border border-[var(--border-hairline)] bg-[var(--surface-inset)]/50 px-1.5 py-0.5 text-xs font-semibold outline-none focus:border-[var(--accent-copper)]"
                        />
                        <span className="shrink-0 rounded bg-[var(--surface-inset)] px-1.5 py-0.5 text-[10px] text-[var(--ink-muted)]">
                          {srcLabel}
                        </span>
                        <button
                          type="button"
                          onClick={() => {
                            onHighlightPort(null);
                            onPortsChange(ports.filter((_, i) => i !== idx));
                          }}
                          className="rounded p-1 text-[var(--ink-muted)] hover:bg-[var(--accent-redstone-soft)] hover:text-[var(--accent-redstone)]"
                          title="移除该引脚"
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                        </button>
                      </div>

                      <div className="grid grid-cols-12 gap-1 text-[11px]">
                        <select
                          value={p.kind}
                          onChange={(e) => {
                            const nextKind = e.target.value as PortKind;
                            updatePort(idx, {
                              kind: nextKind,
                              inner_face: nextKind === 'Item' ? p.inner_face ?? 'Down' : undefined,
                            });
                          }}
                          className="col-span-3 rounded border border-[var(--border-hairline)] bg-[var(--surface-elevated)] px-1 py-1 outline-none"
                        >
                          <option value="Redstone">红石</option>
                          <option value="Item">物品</option>
                        </select>

                        <select
                          value={p.dir}
                          onChange={(e) => updatePort(idx, { dir: e.target.value as PortDir })}
                          className="col-span-4 rounded border border-[var(--border-hairline)] bg-[var(--surface-elevated)] px-1 py-1 outline-none"
                        >
                          <option value="Input">输入 (In)</option>
                          <option value="Output">输出 (Out)</option>
                          <option value="Inout">双向 (IO)</option>
                        </select>

                        <select
                          value={currentKey}
                          onChange={(e) => handleSlotSelect(idx, e.target.value)}
                          title="引脚在芯片外表面的位置与朝向"
                          className="col-span-5 font-mono-num rounded border border-[var(--border-hairline)] bg-[var(--surface-elevated)] px-1 py-1 outline-none"
                        >
                          {validSlots.map((slot) => {
                            const holder = ports.find(
                              (other, oi) =>
                                oi !== idx && slotKey(other.local_pos, other.outer_face) === slot.key,
                            );
                            return (
                              <option key={slot.key} value={slot.key}>
                                {slot.label}
                                {holder ? ` (换 ${holder.name})` : ''}
                              </option>
                            );
                          })}
                        </select>
                      </div>

                      {p.kind === 'Item' && (
                        <div className="flex items-center justify-between pt-0.5 text-[11px] text-[var(--ink-secondary)]">
                          <span>内部容器接口方向</span>
                          <select
                            value={p.inner_face ?? 'Down'}
                            onChange={(e) =>
                              updatePort(idx, { inner_face: e.target.value as Dir })
                            }
                            className="rounded border border-[var(--border-hairline)] bg-[var(--surface-elevated)] px-1.5 py-0.5 text-[11px] outline-none"
                          >
                            {ORDERED_DIRS.map((d) => (
                              <option key={d} value={d}>
                                {DIR_CN[d]} ({DIR_SHORT[d]})
                              </option>
                            ))}
                          </select>
                        </div>
                      )}
                    </div>
                  );
                })}
              </div>
            )}
          </div>

          {error && (
            <div className="rounded-lg border border-[var(--accent-redstone)] bg-[var(--accent-redstone-soft)] px-2.5 py-2 text-[11px] leading-snug text-[var(--accent-redstone)]">
              {error}
            </div>
          )}
        </div>

        {/* 抽屉底部操作栏 */}
        <div className="flex items-center gap-2 border-t border-[var(--border-hairline)] px-3.5 py-2.5">
          <button
            type="button"
            onClick={onBackToSelecting}
            className="flex items-center gap-1 rounded-lg border border-[var(--border-hairline)] px-2.5 py-1.5 font-medium hover:bg-[var(--surface-inset)]"
          >
            <ArrowLeft className="h-3.5 w-3.5" />
            调选区
          </button>
          <button
            type="submit"
            className="flex flex-1 items-center justify-center gap-1.5 rounded-lg bg-[var(--accent-copper)] px-3 py-1.5 font-semibold text-white hover:opacity-95"
          >
            <Check className="h-3.5 w-3.5" />
            完成封装并加入芯片栏
          </button>
        </div>
      </form>
    </>
  );
};
