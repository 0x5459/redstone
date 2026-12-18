import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  ArrowUpLeft,
  Backpack,
  Box,
  Camera,
  ChevronDown,
  ChevronRight,
  Cpu,
  FastForward,
  FlipHorizontal2,
  Hammer,
  Hand,
  Layers,
  Pause,
  Play,
  Redo2,
  RotateCcw,
  RotateCw,
  Share2,
  SkipForward,
  SlidersHorizontal,
  Trash2,
  Undo2,
  Volume2,
  VolumeX,
  X,
} from 'lucide-react';
import initWasm, { WasmWorkbench } from './wasm/redstone_wasm';
import { redstoneAudio } from './audio';
import { BLOCK_PALETTE, nextFacing } from './palette';
import { SceneCanvas, type EncapStage, type FeedbackBatch } from './SceneCanvas';
import { decodeShareCode } from './share';
import {
  autoDiscoverPorts,
  EncapsulatePanel,
  inferPortFromBlock,
  isPosInBox,
  isPosInsideAnyChip,
  normalizePortsForShell,
  type EncapBox,
  type EncapsulatePayload,
  type EncapsulatePortDraft,
} from './components/EncapsulateModal';
import {
  ChipLibraryDrawer,
  formatChipPinsCompact,
  getChipShortName,
} from './components/ChipLibraryDrawer';
import { ShareModal } from './components/ShareModal';
import { getWorldIconUrl, WorldPickerModal } from './components/WorldPickerModal';
import { drawChipIcon, getBlockIconUrl } from './voxelIcons';
import {
  blockKindName,
  type BlockState,
  type FeedbackKind,
  type HorizontalDir,
  type InteractionMode,
  type PresetInfo,
  type ScopedDelta,
  type SelectedPlacement,
  type StepPayload,
  type ViewState,
} from './types';

const SPEED_STEPS = [
  { label: '0.25×', tps: 5, hint: '5 TPS · 慢速细看' },
  { label: '1×', tps: 20, hint: '20 TPS · 原版标准' },
  { label: '3×', tps: 60, hint: '60 TPS · 高速挑战' },
  { label: '10×', tps: 200, hint: '200 TPS · 极速演算' },
];

const NOTE_NAMES = [
  'F#3', 'G3', 'G#3', 'A3', 'A#3', 'B3',
  'C4', 'C#4', 'D4', 'D#4', 'E4', 'F4',
  'F#4', 'G4', 'G#4', 'A4', 'A#4', 'B4',
  'C5', 'C#5', 'D5', 'D#5', 'E5', 'F5', 'F#5',
];

const ITEM_CN: Record<string, string> = {
  diamond: '钻石',
  gold_ingot: '金锭',
  cobblestone: '圆石',
  stone: '石头',
  emerald: '绿宝石',
};

const DIR_CN: Record<string, string> = {
  North: '北',
  East: '东',
  South: '南',
  West: '西',
  Up: '顶',
  Down: '底',
};

function describeBlock(state: BlockState): {
  title: string;
  badge?: string;
  power?: number;
  isInteractive: boolean;
} {
  if (typeof state === 'string') {
    const map: Record<string, string> = {
      Solid: '石灰石方块',
      Glass: '玻璃',
      Obsidian: '黑曜石',
      Slime: '粘液块',
      Honey: '蜂蜜块',
      RedstoneBlock: '红石块',
    };
    return {
      title: map[state] ?? state,
      power: state === 'RedstoneBlock' ? 15 : undefined,
      isInteractive: state === 'RedstoneBlock',
    };
  }
  if ('RedstoneWire' in state) {
    return { title: '红石粉', power: state.RedstoneWire.power, isInteractive: true };
  }
  if ('Repeater' in state) {
    const { delay, powered, locked } = state.Repeater;
    return {
      title: '红石中继器',
      badge: `${delay} 档${locked ? ' · 已锁存' : ''}`,
      power: powered ? 15 : 0,
      isInteractive: true,
    };
  }
  if ('Comparator' in state) {
    const { mode, output } = state.Comparator;
    return {
      title: '红石比较器',
      badge: mode === 'Subtract' ? '减法模式' : '比较模式',
      power: output,
      isInteractive: true,
    };
  }
  if ('RedstoneTorch' in state) {
    return {
      title: '红石火把',
      badge: state.RedstoneTorch.lit ? '点亮' : '熄灭',
      power: state.RedstoneTorch.lit ? 15 : 0,
      isInteractive: true,
    };
  }
  if ('RedstoneLamp' in state) {
    return {
      title: '红石灯',
      badge: state.RedstoneLamp.lit ? '点亮' : '熄灭',
      power: state.RedstoneLamp.lit ? 15 : 0,
      isInteractive: true,
    };
  }
  if ('CopperBulb' in state) {
    return {
      title: '铜灯',
      badge: state.CopperBulb.lit ? '亮灯锁存' : '熄灭',
      power: state.CopperBulb.lit ? 15 : 0,
      isInteractive: true,
    };
  }
  if ('NoteBlock' in state) {
    const n = state.NoteBlock.note;
    return {
      title: '音符盒',
      badge: `${NOTE_NAMES[n] ?? `#${n}`} · 点击调音`,
      isInteractive: true,
    };
  }
  if ('Lever' in state) {
    return {
      title: '拉杆',
      badge: state.Lever.powered ? '已开启' : '已关闭',
      power: state.Lever.powered ? 15 : 0,
      isInteractive: true,
    };
  }
  if ('Button' in state) {
    return {
      title: state.Button.kind === 'Wood' ? '木质按钮' : '石头按钮',
      badge: state.Button.powered ? '按下中' : '待触发',
      power: state.Button.powered ? 15 : 0,
      isInteractive: true,
    };
  }
  if ('PressurePlate' in state) {
    return { title: '压力板', power: state.PressurePlate.power, isInteractive: true };
  }
  if ('Observer' in state) {
    return {
      title: '侦测器',
      badge: `朝${DIR_CN[state.Observer.facing] ?? state.Observer.facing}`,
      power: state.Observer.powered ? 15 : 0,
      isInteractive: true,
    };
  }
  if ('Piston' in state) {
    return {
      title: state.Piston.sticky ? '粘性活塞' : '普通活塞',
      badge: state.Piston.extended ? '已推出' : '缩回',
      isInteractive: true,
    };
  }
  if ('Chest' in state) return { title: '储物箱', isInteractive: true };
  if ('Barrel' in state) return { title: '木桶', isInteractive: true };
  if ('Hopper' in state) {
    return {
      title: '漏斗',
      badge: state.Hopper.enabled ? `朝${DIR_CN[state.Hopper.facing] ?? ''}` : '已锁止',
      isInteractive: true,
    };
  }
  if ('Dropper' in state) return { title: '投掷器', isInteractive: true };
  if ('Target' in state) return { title: '目标方块', power: state.Target.power, isInteractive: true };
  if ('RedstonePort' in state) {
    return {
      title: `芯片红石接口 #${state.RedstonePort.port_id}`,
      power: state.RedstonePort.power,
      isInteractive: true,
    };
  }
  if ('ItemPort' in state) {
    return { title: `芯片物品接口 #${state.ItemPort.port_id}`, isInteractive: true };
  }
  return { title: blockKindName(state), isInteractive: false };
}

export const App: React.FC = () => {
  const wbRef = useRef<WasmWorkbench | null>(null);
  const [ready, setReady] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);

  const [presets, setPresets] = useState<PresetInfo[]>([]);
  const [activePreset, setActivePreset] = useState('arcade_cyclone');
  const [path, setPath] = useState<number[]>([]);
  const [viewState, setViewState] = useState<ViewState | null>(null);

  const [running, setRunning] = useState(true);
  const [speedIdx, setSpeedIdx] = useState(1); // 默认 1× (20 TPS)
  const tps = SPEED_STEPS[speedIdx].tps;

  const [mode, setMode] = useState<InteractionMode>('interact');
  const [placement, setPlacement] = useState<SelectedPlacement>({
    kind: 'block',
    item: BLOCK_PALETTE[0],
  });
  const [facing, setFacing] = useState<HorizontalDir>('East');
  const [chipRotation, setChipRotation] = useState(0);
  const [chipMirrorX, setChipMirrorX] = useState(false);
  const [maxLayerY, setMaxLayerY] = useState<number | null>(null);
  const [muted, setMuted] = useState(false);

  const [selectedPos, setSelectedPos] = useState<[number, number, number] | null>(null);
  const [selectedChipId, setSelectedChipId] = useState<number | null>(null);
  const [cameraResetNonce, setCameraResetNonce] = useState(0);
  const [toast, setToast] = useState<string | null>(null);

  const [feedbackBatch, setFeedbackBatch] = useState<FeedbackBatch | null>(null);
  const [drillRequest, setDrillRequest] = useState<{ nonce: number; chipId: number } | null>(null);
  const [lastPlacedEvent, setLastPlacedEvent] = useState<{
    nonce: number;
    pos: [number, number, number];
  } | null>(null);

  const [encapStage, setEncapStage] = useState<EncapStage>('idle');
  const [encapSessionNonce, setEncapSessionNonce] = useState(0);
  const [encapsulateError, setEncapsulateError] = useState<string | null>(null);
  const [encapBox, setEncapBox] = useState<EncapBox | null>(null);
  const [encapPorts, setEncapPorts] = useState<EncapsulatePortDraft[]>([]);
  const [encapShellSize, setEncapShellSize] = useState<[number, number, number]>([1, 1, 1]);
  const [highlightedPortIdx, setHighlightedPortIdx] = useState<number | null>(null);

  const [showWorldPicker, setShowWorldPicker] = useState(false);
  const [showToolbox, setShowToolbox] = useState(false);
  const [shareModal, setShareModal] = useState<{ open: boolean; moduleId: string | null }>({
    open: false,
    moduleId: null,
  });
  const [savedSnapshot, setSavedSnapshot] = useState<string | null>(null);
  const [showAllBlocks, setShowAllBlocks] = useState(false);
  const [showChipLibrary, setShowChipLibrary] = useState(false);

  const pathRef = useRef<number[]>(path);
  pathRef.current = path;
  const vfxNonceRef = useRef(0);

  const flashToast = useCallback((msg: string) => {
    setToast(msg);
    setTimeout(() => {
      setToast((cur) => (cur === msg ? null : cur));
    }, 2400);
  }, []);

  const forwardFeedback = useCallback((deltas: ScopedDelta[]) => {
    if (deltas.length === 0) return;
    const curPath = pathRef.current;
    const events: Array<{ pos: [number, number, number]; kind: FeedbackKind }> = [];
    for (const d of deltas) {
      if (
        d.path.length === curPath.length &&
        d.path.every((v, i) => v === curPath[i]) &&
        'Feedback' in d.event &&
        d.event.Feedback
      ) {
        const fb = d.event.Feedback as { pos: [number, number, number]; kind: FeedbackKind };
        events.push({ pos: fb.pos, kind: fb.kind });
      }
    }
    if (events.length > 0) {
      vfxNonceRef.current += 1;
      setFeedbackBatch({ nonce: vfxNonceRef.current, events });
    }
  }, []);

  const refreshView = useCallback((targetPath?: number[]) => {
    const wb = wbRef.current;
    if (!wb) return;
    const p = targetPath ?? pathRef.current;
    try {
      const json = wb.get_view_state(JSON.stringify(p));
      setViewState(JSON.parse(json) as ViewState);
    } catch {
      const json = wb.get_view_state('[]');
      setPath([]);
      setViewState(JSON.parse(json) as ViewState);
    }
  }, []);

  const exitEncapsulation = useCallback(() => {
    setEncapStage('idle');
    setEncapBox(null);
    setEncapPorts([]);
    setEncapShellSize([1, 1, 1]);
    setHighlightedPortIdx(null);
    setEncapsulateError(null);
  }, []);

  const loadPreset = useCallback(
    (presetId: string) => {
      try {
        wbRef.current?.free();
        const wb = new WasmWorkbench(presetId);
        if (presetId === 'adder8') {
          wb.run_until_stable(80);
        } else if (presetId === 'chip_lab') {
          wb.step(14);
        }
        wbRef.current = wb;
        setActivePreset(presetId);
        setPath([]);
        setSelectedPos(null);
        setSelectedChipId(null);
        setMaxLayerY(null);
        setSavedSnapshot(null);
        setShowChipLibrary(false);
        setShowAllBlocks(false);
        setShowToolbox(false);
        setMode('interact');
        exitEncapsulation();
        const view = JSON.parse(wb.get_view_state('[]')) as ViewState;
        setViewState(view);
        setCameraResetNonce((n) => n + 1);
      } catch (err) {
        flashToast(`载入世界失败: ${String(err)}`);
      }
    },
    [flashToast, exitEncapsulation],
  );

  // 初始化 Rust WASM 内核：默认直入「红石抓拍街机」，同时支持 URL `#bp=RSP1:...` 直达
  useEffect(() => {
    let alive = true;
    const boot = async () => {
      try {
        await initWasm();
        if (!alive) return;
        const catalog = JSON.parse(WasmWorkbench.list_presets()) as PresetInfo[];
        setPresets(catalog);

        const hash = window.location.hash;
        if (hash.startsWith('#bp=')) {
          try {
            const decoded = await decodeShareCode(hash.slice(4));
            if (decoded.kind === 'project') {
              const wb = WasmWorkbench.from_project_json(decoded.json);
              wbRef.current = wb;
              setActivePreset('shared');
              setViewState(JSON.parse(wb.get_view_state('[]')) as ViewState);
              setReady(true);
              setCameraResetNonce((n) => n + 1);
              flashToast('已从分享链接自动载入蓝图');
              return;
            }
          } catch {
            // 链接损坏时回退至默认世界
          }
        }

        const wb = new WasmWorkbench('arcade_cyclone');
        wbRef.current = wb;
        setViewState(JSON.parse(wb.get_view_state('[]')) as ViewState);
        setReady(true);
        setCameraResetNonce((n) => n + 1);
      } catch (err) {
        if (alive) setLoadError(String(err));
      }
    };
    void boot();
    return () => {
      alive = false;
      wbRef.current?.free();
      wbRef.current = null;
    };
  }, [flashToast]);

  // 20Hz / 可调倍速实时驱动仿真循环
  useEffect(() => {
    if (!ready || !running) return;
    let raf = 0;
    let last = performance.now();
    let acc = 0;
    const tickMs = 1000 / tps;

    const frame = (now: number) => {
      raf = requestAnimationFrame(frame);
      const dt = Math.min(now - last, 120);
      last = now;
      acc += dt;
      const steps = Math.min(Math.floor(acc / tickMs), 12);
      if (steps <= 0) return;
      acc -= steps * tickMs;

      const wb = wbRef.current;
      if (!wb) return;
      const payload = JSON.parse(wb.step(steps)) as StepPayload;
      if (payload.deltas.length > 0) {
        redstoneAudio.playDeltas(payload.deltas);
        forwardFeedback(payload.deltas);
      }
      if (!payload.quiescent || payload.deltas.length > 0) {
        refreshView();
      }
    };

    raf = requestAnimationFrame(frame);
    return () => cancelAnimationFrame(raf);
  }, [ready, running, tps, refreshView, forwardFeedback]);

  // 快捷键支持
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (
        e.target instanceof HTMLInputElement ||
        e.target instanceof HTMLTextAreaElement ||
        e.target instanceof HTMLSelectElement
      ) {
        return;
      }
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'z') {
        e.preventDefault();
        if (e.shiftKey) handleRedo();
        else handleUndo();
        return;
      }
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'y') {
        e.preventDefault();
        handleRedo();
        return;
      }
      if (e.code === 'Space') {
        e.preventDefault();
        setRunning((r) => !r);
      } else if (e.key.toLowerCase() === 'r') {
        setFacing((f) => nextFacing(f));
        setChipRotation((r) => (r + 1) % 4);
      } else if (e.key.toLowerCase() === 'f') {
        setChipMirrorX((m) => !m);
      } else if (e.key === 'Escape') {
        if (showWorldPicker) {
          setShowWorldPicker(false);
        } else if (showChipLibrary || showAllBlocks || showToolbox) {
          setShowChipLibrary(false);
          setShowAllBlocks(false);
          setShowToolbox(false);
        } else if (encapStage !== 'idle') {
          exitEncapsulation();
        } else if (pathRef.current.length > 0) {
          navigateToPath(pathRef.current.slice(0, -1));
        } else {
          setSelectedPos(null);
          setSelectedChipId(null);
        }
      } else if (encapStage === 'idle' && e.key >= '1' && e.key <= '8') {
        const idx = Number(e.key) - 1;
        if (BLOCK_PALETTE[idx]) {
          setPlacement({ kind: 'block', item: BLOCK_PALETTE[idx] });
          setMode('build');
          setShowAllBlocks(false);
          setShowChipLibrary(false);
        }
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  });

  const navigateToPath = useCallback(
    (nextPath: number[]) => {
      const wb = wbRef.current;
      if (!wb) return;
      try {
        wb.set_active_path(JSON.stringify(nextPath));
        setPath(nextPath);
        setSelectedPos(null);
        setSelectedChipId(null);
        setMaxLayerY(null);
        setShowToolbox(false);
        exitEncapsulation();
        refreshView(nextPath);
        setCameraResetNonce((n) => n + 1);
      } catch (err) {
        flashToast(`无法切换子世界: ${String(err)}`);
      }
    },
    [refreshView, flashToast, exitEncapsulation],
  );

  const handleDrillIntoChip = useCallback(
    (chipId: number) => {
      const chip = viewState?.chips.find((c) => c.id === chipId);
      if (!chip) return;
      if (chip.is_native) {
        flashToast(`「${chip.label}」为原生行为芯片，无 3D 内部电路`);
        return;
      }
      navigateToPath([...pathRef.current, chipId]);
      flashToast(`已进入芯片「${chip.label}」内部电路`);
    },
    [viewState, navigateToPath, flashToast],
  );

  const triggerAnimatedDrill = useCallback((chipId: number) => {
    vfxNonceRef.current += 1;
    setDrillRequest({ nonce: vfxNonceRef.current, chipId });
  }, []);

  const handleStepOnce = () => {
    const wb = wbRef.current;
    if (!wb) return;
    const payload = JSON.parse(wb.step(1)) as StepPayload;
    redstoneAudio.playDeltas(payload.deltas);
    forwardFeedback(payload.deltas);
    refreshView();
  };

  const handleRunStable = () => {
    const wb = wbRef.current;
    if (!wb) return;
    const payload = JSON.parse(wb.run_until_stable(200)) as StepPayload;
    redstoneAudio.playDeltas(payload.deltas);
    forwardFeedback(payload.deltas);
    refreshView();
    flashToast(payload.quiescent ? `已于第 ${payload.tick} 刻进入稳态` : '电路仍在持续震荡中');
  };

  const handleReset = () => {
    const wb = wbRef.current;
    if (!wb) return;
    try {
      const json = wb.reset();
      setViewState(JSON.parse(json) as ViewState);
      flashToast('已重置当前世界到初始状态');
    } catch (err) {
      flashToast(`重置失败: ${String(err)}`);
    }
  };

  const handleUndo = () => {
    const wb = wbRef.current;
    if (!wb) return;
    try {
      const json = wb.undo();
      setViewState(JSON.parse(json) as ViewState);
    } catch (err) {
      flashToast(String(err));
    }
  };

  const handleRedo = () => {
    const wb = wbRef.current;
    if (!wb) return;
    try {
      const json = wb.redo();
      setViewState(JSON.parse(json) as ViewState);
    } catch (err) {
      flashToast(String(err));
    }
  };

  const handleBlockInteract = useCallback(
    (pos: [number, number, number]) => {
      const wb = wbRef.current;
      if (!wb) return;
      try {
        const res = JSON.parse(
          wb.interact_at(JSON.stringify(pathRef.current), pos[0], pos[1], pos[2]),
        ) as StepPayload;
        redstoneAudio.playDeltas(res.deltas);
        forwardFeedback(res.deltas);
        refreshView();
      } catch (err) {
        flashToast(String(err));
      }
    },
    [refreshView, flashToast, forwardFeedback],
  );

  const handleBlockPlace = useCallback(
    (pos: [number, number, number]) => {
      const wb = wbRef.current;
      if (!wb) return;
      try {
        if (placement.kind === 'chip') {
          if (pathRef.current.length > 0) {
            flashToast('请先返回顶层工坊再摆放新的封装芯片');
            return;
          }
          const json = wb.place_chip(
            placement.module.id,
            pos[0],
            pos[1],
            pos[2],
            chipRotation,
            chipMirrorX,
          );
          setViewState(JSON.parse(json) as ViewState);
          redstoneAudio.playPlace();
        } else {
          const state = placement.item.makeState(facing);
          wb.set_block(
            JSON.stringify(pathRef.current),
            pos[0],
            pos[1],
            pos[2],
            JSON.stringify(state),
          );
          redstoneAudio.playPlace();
          refreshView();
        }
        vfxNonceRef.current += 1;
        setLastPlacedEvent({ nonce: vfxNonceRef.current, pos });
      } catch (err) {
        flashToast(`摆放失败: ${String(err)}`);
      }
    },
    [placement, facing, chipRotation, chipMirrorX, refreshView, flashToast],
  );

  const handleBlockDelete = useCallback(
    (pos: [number, number, number]) => {
      const wb = wbRef.current;
      if (!wb) return;
      try {
        wb.set_block(JSON.stringify(pathRef.current), pos[0], pos[1], pos[2], '"Air"');
        redstoneAudio.playDelete();
        refreshView();
      } catch (err) {
        flashToast(String(err));
      }
    },
    [refreshView, flashToast],
  );

  const handleChipRemove = useCallback(
    (chipId: number) => {
      const wb = wbRef.current;
      if (!wb || pathRef.current.length > 0) return;
      try {
        const json = wb.remove_chip(chipId);
        setViewState(JSON.parse(json) as ViewState);
        setSelectedChipId(null);
        redstoneAudio.playDelete();
      } catch (err) {
        flashToast(String(err));
      }
    },
    [flashToast],
  );

  const startEncapsulation = () => {
    if (encapStage !== 'idle') {
      exitEncapsulation();
      return;
    }
    setSelectedPos(null);
    setSelectedChipId(null);
    setShowAllBlocks(false);
    setShowChipLibrary(false);
    setShowToolbox(false);
    setEncapBox(null);
    setEncapPorts([]);
    setEncapShellSize([1, 1, 1]);
    setHighlightedPortIdx(null);
    setEncapsulateError(null);
    setEncapSessionNonce((n) => n + 1);
    setEncapStage('selecting');
    flashToast('按住左键在 3D 场景拖拽框选电路，右键可旋转镜头');
  };

  const handleProceedToPorts = useCallback(() => {
    if (!viewState || !encapBox) return;
    setEncapsulateError(null);
    const kept = encapPorts.filter(
      (p) => isPosInBox(p.internal_pos, encapBox) && !isPosInsideAnyChip(viewState, p.internal_pos),
    );
    if (kept.length > 0) {
      setEncapPorts(normalizePortsForShell(kept, encapShellSize));
    } else {
      const discovered = autoDiscoverPorts(viewState, encapBox, [1, 1, 1]);
      setEncapShellSize(discovered.shellSize);
      setEncapPorts(discovered.ports);
      if (discovered.ports.length > 0) {
        flashToast(`已自动识别 ${discovered.ports.length} 个候选引脚，点击 3D 方块可增删`);
      } else {
        flashToast('直接左键点击 3D 铜框内的方块添加芯片引脚');
      }
    }
    setEncapStage('picking_ports');
  }, [viewState, encapBox, encapPorts, encapShellSize, flashToast]);

  const handlePickPortBlock = useCallback(
    (pos: [number, number, number]) => {
      if (!viewState || !encapBox) return;
      if (!isPosInBox(pos, encapBox)) {
        flashToast('请点击 3D 铜色选区框内的方块来绑定引脚');
        return;
      }
      if (isPosInsideAnyChip(viewState, pos)) {
        flashToast('不能直接把子芯片外壳设为引脚，请点选旁边的红石或容器方块');
        return;
      }
      setEncapsulateError(null);
      const existingIdx = encapPorts.findIndex(
        (p) =>
          p.internal_pos[0] === pos[0] &&
          p.internal_pos[1] === pos[1] &&
          p.internal_pos[2] === pos[2],
      );
      if (existingIdx >= 0) {
        const removed = encapPorts[existingIdx];
        setEncapPorts((prev) => prev.filter((_, i) => i !== existingIdx));
        setHighlightedPortIdx(null);
        flashToast(`已取消引脚「${removed.name}」`);
        return;
      }
      const { port, nextShellSize } = inferPortFromBlock(
        viewState,
        pos,
        encapPorts,
        encapShellSize,
      );
      if (
        nextShellSize[0] !== encapShellSize[0] ||
        nextShellSize[1] !== encapShellSize[1] ||
        nextShellSize[2] !== encapShellSize[2]
      ) {
        setEncapShellSize(nextShellSize);
        setEncapPorts((prev) => normalizePortsForShell([...prev, port], nextShellSize));
      } else {
        setEncapPorts((prev) => [...prev, port]);
      }
      redstoneAudio.playPlace();
      flashToast(`已绑定引脚「${port.name}」`);
    },
    [viewState, encapBox, encapPorts, encapShellSize, flashToast],
  );

  const handleShellSizeChange = useCallback((next: [number, number, number]) => {
    setEncapShellSize(next);
    setEncapPorts((prev) => normalizePortsForShell(prev, next));
  }, []);

  const handleEncapsulate = (payload: EncapsulatePayload) => {
    const wb = wbRef.current;
    if (!wb) return;
    setEncapsulateError(null);
    try {
      const json = wb.encapsulate_region(JSON.stringify(payload));
      const nextView = JSON.parse(json) as ViewState;
      setViewState(nextView);
      const created = nextView.modules.find((m) => m.id === payload.module_id);
      if (created) {
        setPlacement({ kind: 'chip', module: created });
        setMode('build');
      }
      exitEncapsulation();
      flashToast(`芯片「${payload.name}」封装完成，已加入芯片背包`);
    } catch (err) {
      setEncapsulateError(String(err));
    }
  };

  const getProjectJson = useCallback(() => wbRef.current?.export_project_json(false) ?? '', []);
  const getModuleBundleJson = useCallback(
    (mid: string) => wbRef.current?.export_module_bundle_json(mid) ?? '',
    [],
  );

  // 各互动作品实时读数
  const adderReadout = useMemo(() => {
    if (activePreset !== 'adder8' || path.length > 0 || !viewState) return null;
    const map = new Map(viewState.blocks.map((b) => [b.pos.join(','), b.state]));
    let a = 0;
    let b = 0;
    let sum = 0;
    for (let bit = 0; bit < 8; bit++) {
      const ox = bit * 3;
      const sa = map.get(`${ox},1,-1`);
      const sb = map.get(`${ox + 2},1,-1`);
      const ss = map.get(`${ox + 1},1,1`);
      if (typeof sa === 'object' && sa && 'Lever' in sa && sa.Lever.powered) a |= 1 << bit;
      if (typeof sb === 'object' && sb && 'Lever' in sb && sb.Lever.powered) b |= 1 << bit;
      if (typeof ss === 'object' && ss && 'RedstoneLamp' in ss && ss.RedstoneLamp.lit) sum |= 1 << bit;
    }
    const scout = map.get('24,1,0');
    if (typeof scout === 'object' && scout && 'RedstoneLamp' in scout && scout.RedstoneLamp.lit) {
      sum |= 1 << 8;
    }
    return { a, b, sum };
  }, [activePreset, path.length, viewState]);

  const chipLabCounter = useMemo(() => {
    if (activePreset !== 'chip_lab' || path.length > 0 || !viewState) return null;
    const map = new Map(viewState.blocks.map((b) => [b.pos.join(','), b.state]));
    const lampCoords = ['2,1,2', '3,1,3', '4,1,2', '5,1,3'];
    let val = 0;
    lampCoords.forEach((key, bit) => {
      const s = map.get(key);
      if (typeof s === 'object' && s && 'RedstoneLamp' in s && s.RedstoneLamp.lit) {
        val |= 1 << bit;
      }
    });
    return val;
  }, [activePreset, path.length, viewState]);

  const musicBoxReadout = useMemo(() => {
    if (activePreset !== 'music_box' || path.length > 0 || !viewState) return null;
    const map = new Map(viewState.blocks.map((b) => [b.pos.join(','), b.state]));
    const lever = map.get('-1,1,0');
    const playing = typeof lever === 'object' && lever && 'Lever' in lever && lever.Lever.powered;
    const steps: boolean[] = [];
    for (let s = 0; s < 8; s++) {
      const key = s % 2 === 0 ? `${s},1,8` : `${s},1,9`;
      const st = map.get(key);
      steps.push(typeof st === 'object' && st !== null && 'RedstoneLamp' in st && st.RedstoneLamp.lit);
    }
    return { playing: Boolean(playing), steps };
  }, [activePreset, path.length, viewState]);

  const arcadeReadout = useMemo(() => {
    if (activePreset !== 'arcade_cyclone' || path.length > 0 || !viewState) return null;
    const map = new Map(viewState.blocks.map((b) => [b.pos.join(','), b.state]));
    const scoreCoords = ['8,1,7', '9,1,8', '10,1,7', '11,1,8'];
    let score = 0;
    scoreCoords.forEach((key, bit) => {
      const s = map.get(key);
      if (typeof s === 'object' && s && 'RedstoneLamp' in s && s.RedstoneLamp.lit) {
        score |= 1 << bit;
      }
    });
    const bullseyeState = map.get('3,1,3');
    const bullseyeLit =
      typeof bullseyeState === 'object' &&
      bullseyeState !== null &&
      'RedstoneLamp' in bullseyeState &&
      bullseyeState.RedstoneLamp.lit;
    const prizeChest = viewState.inventories.find(
      (inv) => inv.pos[0] === 7 && inv.pos[1] === 1 && inv.pos[2] === 9,
    );
    return {
      score,
      diamonds: prizeChest?.total ?? 0,
      bullseyeLit,
    };
  }, [activePreset, path.length, viewState]);

  const maxYInWorld = useMemo(() => {
    if (!viewState || viewState.blocks.length === 0) return 5;
    return Math.max(2, ...viewState.blocks.map((b) => b.pos[1]));
  }, [viewState]);

  const selectedChip = useMemo(
    () => (selectedChipId !== null ? viewState?.chips.find((c) => c.id === selectedChipId) ?? null : null),
    [selectedChipId, viewState],
  );

  const selectedBlock = useMemo(() => {
    if (!selectedPos || selectedChipId !== null || !viewState) return null;
    return (
      viewState.blocks.find(
        (b) => b.pos[0] === selectedPos[0] && b.pos[1] === selectedPos[1] && b.pos[2] === selectedPos[2],
      ) ?? null
    );
  }, [selectedPos, selectedChipId, viewState]);

  const selectedBlockMeta = useMemo(() => {
    if (!selectedBlock) return null;
    const info = describeBlock(selectedBlock.state);
    return info.isInteractive ? info : null;
  }, [selectedBlock]);

  const selectedInventory = useMemo(() => {
    if (!selectedPos || !viewState) return null;
    return (
      viewState.inventories.find(
        (inv) => inv.pos[0] === selectedPos[0] && inv.pos[1] === selectedPos[1] && inv.pos[2] === selectedPos[2],
      ) ?? null
    );
  }, [selectedPos, viewState]);

  const activeWorldTitle = useMemo(() => {
    if (activePreset === 'shared') return '分享蓝图世界';
    return presets.find((p) => p.id === activePreset)?.title ?? '红石浮空工坊';
  }, [presets, activePreset]);

  const chipIconUrl = useMemo(() => drawChipIcon('#226b5a'), []);

  if (loadError) {
    return (
      <div className="flex h-full w-full items-center justify-center p-6">
        <div className="game-panel max-w-md rounded-2xl p-6 space-y-2">
          <h1 className="text-base font-semibold text-[var(--accent-redstone)]">WASM 内核加载失败</h1>
          <p className="font-mono-num text-xs text-[var(--ink-secondary)]">{loadError}</p>
        </div>
      </div>
    );
  }

  const showInspectorCard =
    encapStage === 'idle' && (selectedChip !== null || selectedBlockMeta !== null || selectedInventory !== null);

  return (
    <div className="relative h-full w-full overflow-hidden">
      {/* 全视口 3D 暖阳浮空红石工坊 */}
      <SceneCanvas
        viewState={viewState}
        mode={mode}
        placement={placement}
        facing={facing}
        chipRotation={chipRotation}
        chipMirrorX={chipMirrorX}
        maxLayerY={maxLayerY}
        selectedPos={selectedPos}
        selectedChipId={selectedChipId}
        encapStage={encapStage}
        encapsulateBox={encapBox}
        encapPorts={encapPorts}
        highlightedPortIdx={highlightedPortIdx}
        cameraResetNonce={cameraResetNonce}
        feedbackBatch={feedbackBatch}
        drillRequest={drillRequest}
        lastPlacedEvent={lastPlacedEvent}
        onBlockInteract={handleBlockInteract}
        onBlockPlace={handleBlockPlace}
        onBlockDelete={handleBlockDelete}
        onBlockSelect={(pos, chipId) => {
          setSelectedPos(pos);
          setSelectedChipId(chipId);
        }}
        onChipDrillIn={handleDrillIntoChip}
        onChipRemove={handleChipRemove}
        onSkyExitChip={() => {
          if (pathRef.current.length > 0) {
            navigateToPath(pathRef.current.slice(0, -1));
          }
        }}
        onBoxSelectChange={setEncapBox}
        onPickPortBlock={handlePickPortBlock}
      />

      {/* 顶部极简游戏 HUD：左世界切换/面包屑 · 中运行倍速胶囊 · 右框选封装与图标工具组 */}
      <header className="pointer-events-none fixed top-3 left-3 right-3 z-20 flex flex-wrap items-center justify-between gap-2">
        {/* 左侧：游戏世界卡片切换按钮 + 芯片钻入面包屑 */}
        <div className="pointer-events-auto flex items-center gap-2">
          <button
            type="button"
            onClick={() => {
              setShowWorldPicker(true);
              setShowToolbox(false);
            }}
            className="game-btn game-btn-stone rounded-xl px-2.5 py-1.5 text-xs"
            title="切换红石浮空世界"
          >
            <img
              src={getWorldIconUrl(activePreset)}
              alt=""
              className="pixel-art h-6 w-6 shrink-0"
            />
            <span className="max-w-[140px] truncate text-[13px] font-semibold">
              {activeWorldTitle}
            </span>
            <ChevronDown className="h-3.5 w-3.5 text-[var(--ink-muted)]" />
          </button>

          {path.length > 0 && viewState && (
            <div className="game-panel flex items-center gap-1 rounded-xl px-2.5 py-1.5 text-xs">
              <button
                type="button"
                onClick={() => navigateToPath(path.slice(0, -1))}
                className="game-btn game-btn-copper rounded-lg px-2 py-0.5 text-[11px]"
                title="返回上一层 (Esc 或双击芯片外侧)"
              >
                <ArrowUpLeft className="h-3.5 w-3.5" />
                返回上层
              </button>
              <button
                type="button"
                onClick={() => navigateToPath([])}
                className="rounded px-1.5 py-0.5 font-medium text-[var(--ink-secondary)] hover:bg-[var(--surface-inset)]"
              >
                顶层
              </button>
              {viewState.breadcrumbs.map((crumb, idx) => (
                <React.Fragment key={crumb.instance_id}>
                  <ChevronRight className="h-3.5 w-3.5 text-[var(--ink-muted)]" />
                  <button
                    type="button"
                    onClick={() => navigateToPath(path.slice(0, idx + 1))}
                    className={`rounded px-1.5 py-0.5 font-mono-num text-[11px] font-semibold ${
                      idx === viewState.breadcrumbs.length - 1
                        ? 'bg-[var(--accent-copper-soft)] text-[var(--accent-copper)]'
                        : 'text-[var(--ink-secondary)] hover:bg-[var(--surface-inset)]'
                    }`}
                  >
                    {crumb.label}
                  </button>
                </React.Fragment>
              ))}
            </div>
          )}
        </div>

        {/* 中央：极简立体播放 + 单步 + 倍速胶囊 */}
        <div className="pointer-events-auto game-panel flex items-center gap-1.5 rounded-xl px-2 py-1.5 text-xs">
          <button
            type="button"
            onClick={() => setRunning((r) => !r)}
            className={`game-btn rounded-lg px-3 py-1 text-xs ${
              running ? 'game-btn-ruby' : 'game-btn-stone'
            }`}
            title="运行 / 暂停 (Space)"
          >
            {running ? <Pause className="h-3.5 w-3.5" /> : <Play className="h-3.5 w-3.5" />}
            {running ? '运行中' : '已暂停'}
          </button>

          <button
            type="button"
            onClick={handleStepOnce}
            title="单步前进 +1 刻"
            className="game-btn game-btn-stone rounded-lg p-1.5"
          >
            <SkipForward className="h-3.5 w-3.5" />
          </button>

          <button
            type="button"
            onClick={() => setSpeedIdx((i) => (i + 1) % SPEED_STEPS.length)}
            title={`切换速度（当前 ${SPEED_STEPS[speedIdx].hint}）`}
            className="game-btn game-btn-stone font-mono-num min-w-[54px] rounded-lg px-2 py-1 text-[11px]"
          >
            {SPEED_STEPS[speedIdx].label}
          </button>
        </div>

        {/* 右侧：框选封装主按钮（顶层可见）+ 紧凑图标组 + 进阶工具箱 */}
        <div className="pointer-events-auto flex items-center gap-1.5">
          {path.length === 0 && (
            <button
              type="button"
              onClick={startEncapsulation}
              className={`game-btn rounded-xl px-3 py-1.5 text-xs ${
                encapStage !== 'idle' ? 'game-btn-ruby' : 'game-btn-copper'
              }`}
            >
              <Box className="h-3.5 w-3.5" />
              {encapStage !== 'idle' ? '退出封装' : '框选封装'}
            </button>
          )}

          <div className="game-panel flex items-center gap-1 rounded-xl px-1.5 py-1">
            <button
              type="button"
              onClick={handleUndo}
              disabled={!viewState?.can_undo}
              title="撤销 (Ctrl+Z)"
              className="rounded-lg p-1.5 text-[var(--ink-primary)] hover:bg-[var(--surface-inset)] disabled:opacity-30"
            >
              <Undo2 className="h-4 w-4" />
            </button>
            <button
              type="button"
              onClick={handleRedo}
              disabled={!viewState?.can_redo}
              title="重做 (Ctrl+Y)"
              className="rounded-lg p-1.5 text-[var(--ink-primary)] hover:bg-[var(--surface-inset)] disabled:opacity-30"
            >
              <Redo2 className="h-4 w-4" />
            </button>
            <button
              type="button"
              onClick={() => setShareModal({ open: true, moduleId: null })}
              title="蓝图分享与导入"
              className="rounded-lg p-1.5 text-[var(--ink-primary)] hover:bg-[var(--surface-inset)]"
            >
              <Share2 className="h-4 w-4" />
            </button>
            <button
              type="button"
              onClick={() => {
                redstoneAudio.muted = !muted;
                setMuted(!muted);
              }}
              title={muted ? '开启音效' : '静音'}
              className="rounded-lg p-1.5 text-[var(--ink-primary)] hover:bg-[var(--surface-inset)]"
            >
              {muted ? (
                <VolumeX className="h-4 w-4 text-[var(--ink-muted)]" />
              ) : (
                <Volume2 className="h-4 w-4" />
              )}
            </button>
            <button
              type="button"
              onClick={() => setShowToolbox((s) => !s)}
              title="更多工坊工具（重置、快照、切层）"
              className={`rounded-lg p-1.5 transition ${
                showToolbox
                  ? 'bg-[var(--accent-copper)] text-white'
                  : 'text-[var(--ink-primary)] hover:bg-[var(--surface-inset)]'
              }`}
            >
              <SlidersHorizontal className="h-4 w-4" />
            </button>
          </div>
        </div>
      </header>

      {/* 右上角进阶工具收纳菜单（保持主游戏界面清爽） */}
      {showToolbox && encapStage === 'idle' && (
        <div className="game-panel fixed top-16 right-3 z-30 w-60 rounded-2xl p-3 text-xs space-y-2.5">
          <div className="flex items-center justify-between border-b-2 border-[var(--border-hairline)] pb-1.5">
            <span className="font-semibold text-[var(--ink-primary)]">工坊工具箱</span>
            <span className="font-mono-num text-[11px] text-[var(--ink-muted)]">
              {viewState?.tick ?? 0} gt
            </span>
          </div>

          <div className="grid grid-cols-2 gap-1.5">
            <button
              type="button"
              onClick={() => {
                handleRunStable();
                setShowToolbox(false);
              }}
              className="game-btn game-btn-stone rounded-lg px-2 py-1.5 text-[11px]"
            >
              <FastForward className="h-3.5 w-3.5" />
              快进稳态
            </button>
            <button
              type="button"
              onClick={() => {
                handleReset();
                setShowToolbox(false);
              }}
              className="game-btn game-btn-stone rounded-lg px-2 py-1.5 text-[11px]"
            >
              <RotateCcw className="h-3.5 w-3.5" />
              重置场景
            </button>
          </div>

          <button
            type="button"
            onClick={() => {
              const wb = wbRef.current;
              if (!wb) return;
              if (savedSnapshot) {
                try {
                  const json = wb.restore_snapshot_json(savedSnapshot);
                  setViewState(JSON.parse(json) as ViewState);
                  flashToast('已回滚至保存的运行态快照');
                } catch (err) {
                  flashToast(String(err));
                }
              } else {
                setSavedSnapshot(wb.snapshot_json());
                flashToast(`已保存第 ${viewState?.tick ?? 0} 刻快照`);
              }
            }}
            onContextMenu={(e) => {
              e.preventDefault();
              if (wbRef.current) {
                setSavedSnapshot(wbRef.current.snapshot_json());
                flashToast(`已覆盖保存第 ${viewState?.tick ?? 0} 刻快照`);
              }
            }}
            className={`game-btn w-full rounded-lg px-2.5 py-1.5 text-[11px] ${
              savedSnapshot ? 'game-btn-copper' : 'game-btn-stone'
            }`}
          >
            <Camera className="h-3.5 w-3.5" />
            {savedSnapshot ? '回滚运行快照（右键重拍）' : '保存运行态快照'}
          </button>

          {/* 水平切层剖面控制 */}
          <div className="rounded-xl bg-[var(--surface-inset)] p-2 space-y-1.5">
            <div className="flex items-center justify-between text-[11px]">
              <span className="flex items-center gap-1 font-medium text-[var(--ink-secondary)]">
                <Layers className="h-3.5 w-3.5" />
                Y 轴切层剖面
              </span>
              <button
                type="button"
                onClick={() => setMaxLayerY(null)}
                className="font-mono-num rounded px-1.5 py-0.5 text-[10px] font-semibold text-[var(--accent-copper)] hover:bg-[var(--surface-elevated)]"
              >
                {maxLayerY === null ? '全部层' : `Y ≤ ${maxLayerY} · 恢复`}
              </button>
            </div>
            <input
              type="range"
              min={0}
              max={maxYInWorld}
              value={maxLayerY ?? maxYInWorld}
              onChange={(e) => setMaxLayerY(Number(e.target.value))}
              className="w-full cursor-pointer accent-[var(--accent-copper)]"
            />
          </div>
        </div>
      )}

      {/* 左上角互动作品专属游戏仪表牌 */}
      {arcadeReadout && encapStage === 'idle' && (
        <div className="pointer-events-none fixed top-24 left-3 z-10 lg:top-16">
          <div className="pointer-events-auto game-panel rounded-2xl px-3.5 py-2.5 text-xs space-y-2">
            <div className="flex items-center justify-between gap-4">
              <div className="space-y-0.5">
                <div className="text-[13px] font-semibold text-[var(--ink-primary)]">
                  Cyclone 光速靶机
                </div>
                <div className="text-[11px] text-[var(--ink-secondary)]">
                  玻璃框黄金靶心亮起时按下抓拍，双击任意芯片可钻入看原理
                </div>
              </div>
              <button
                type="button"
                onClick={() => handleBlockInteract([3, 1, 10])}
                className={`game-btn shrink-0 rounded-xl px-4 py-2 text-xs ${
                  arcadeReadout.bullseyeLit ? 'game-btn-gold' : 'game-btn-ruby'
                }`}
              >
                {arcadeReadout.bullseyeLit ? '靶心亮起 · 抓拍' : '按下抓拍'}
              </button>
            </div>
            <div className="font-mono-num flex items-center gap-3 text-xs">
              <span>
                得分{' '}
                <strong className="text-sm text-[var(--accent-redstone)]">
                  {arcadeReadout.score}
                </strong>
              </span>
              <span className="text-[var(--border-strong)]">·</span>
              <span>
                奖品箱钻石{' '}
                <strong className="text-sm text-[var(--accent-copper)]">
                  {arcadeReadout.diamonds}
                </strong>{' '}
                颗
              </span>
              {arcadeReadout.bullseyeLit && (
                <span className="rounded-md bg-[#fde9bd] px-2 py-0.5 text-[10px] font-semibold text-[#9e5c0a]">
                  命中窗口
                </span>
              )}
            </div>
          </div>
        </div>
      )}

      {musicBoxReadout && encapStage === 'idle' && (
        <div className="pointer-events-none fixed top-24 left-3 z-10 lg:top-16">
          <div className="pointer-events-auto game-panel rounded-2xl px-3.5 py-2.5 text-xs space-y-2">
            <div className="flex items-center justify-between gap-3">
              <span className="text-[13px] font-semibold text-[var(--ink-primary)]">
                C 大调五声八音盒
              </span>
              <button
                type="button"
                onClick={() => handleBlockInteract([-1, 1, 0])}
                className={`game-btn rounded-lg px-2.5 py-0.5 text-[11px] ${
                  musicBoxReadout.playing ? 'game-btn-copper' : 'game-btn-stone'
                }`}
              >
                {musicBoxReadout.playing ? '演奏中 · 暂停' : '已暂停 · 演奏'}
              </button>
            </div>
            <div className="flex items-center gap-1.5">
              {musicBoxReadout.steps.map((lit, idx) => (
                <span
                  key={idx}
                  className={`font-mono-num flex h-6 w-6 items-center justify-center rounded-md border text-[11px] font-semibold transition ${
                    lit
                      ? 'border-[#8d1912] bg-[var(--accent-redstone)] text-white shadow-[0_2px_0_#8d1912]'
                      : 'border-[var(--border-hairline)] bg-[var(--surface-inset)] text-[var(--ink-muted)]'
                  }`}
                >
                  {idx + 1}
                </span>
              ))}
            </div>
            <div className="text-[11px] text-[var(--ink-secondary)]">
              直接点击 3D 矩阵拉杆实时改谱（北→南：C5 / A4 / G4 / E4 / C4）
            </div>
          </div>
        </div>
      )}

      {adderReadout && encapStage === 'idle' && (
        <div className="pointer-events-none fixed top-24 left-3 z-10 lg:top-16">
          <div className="game-panel rounded-2xl px-3.5 py-2 text-xs">
            <div className="text-[11px] text-[var(--ink-secondary)]">
              拨动北排拉杆输入二进制 A / B，双击任意全加器芯片可钻入两层内部电路
            </div>
            <div className="font-mono-num mt-1 flex items-baseline gap-2 text-sm font-semibold">
              <span>A = {adderReadout.a}</span>
              <span className="text-[var(--ink-muted)]">+</span>
              <span>B = {adderReadout.b}</span>
              <span className="text-[var(--ink-muted)]">=</span>
              <span className="text-[var(--accent-redstone)]">{adderReadout.sum}</span>
              <span className="ml-1 text-[11px] font-normal text-[var(--ink-muted)]">
                ({adderReadout.sum.toString(2).padStart(9, '0')})
              </span>
            </div>
          </div>
        </div>
      )}

      {chipLabCounter !== null && encapStage === 'idle' && (
        <div className="pointer-events-none fixed top-24 left-3 z-10 lg:top-16">
          <div className="game-panel rounded-2xl px-3.5 py-2 text-xs">
            <div className="text-[11px] text-[var(--ink-secondary)]">
              拨动各站拉杆体验标准芯片，双击任意芯片平滑进入内部 3D 电路
            </div>
            <div className="font-mono-num mt-1 flex items-baseline gap-2 text-sm font-semibold">
              <span>4 位计数器</span>
              <span className="text-[var(--accent-redstone)]">{chipLabCounter}</span>
              <span className="text-[11px] font-normal text-[var(--ink-muted)]">
                ({chipLabCounter.toString(2).padStart(4, '0')})
              </span>
            </div>
          </div>
        </div>
      )}

      {/* 芯片内部透视状态卡（简洁不遮挡，提示双击空白处或按 Esc 返回） */}
      {path.length > 0 && viewState && viewState.breadcrumbs.length > 0 && encapStage === 'idle' && (
        <div className="pointer-events-none fixed top-24 left-3 z-10 lg:top-16">
          <div className="game-panel rounded-2xl px-3.5 py-2 text-xs space-y-0.5">
            <div className="flex items-center gap-1.5 font-semibold text-[var(--accent-copper)]">
              <Cpu className="h-3.5 w-3.5" />
              芯片内部：{viewState.breadcrumbs[viewState.breadcrumbs.length - 1].label}
            </div>
            <div className="text-[11px] text-[var(--ink-secondary)]">
              可自由观察或实验红石信号 · 双击芯片外侧或按 Esc 退回父世界
            </div>
          </div>
        </div>
      )}

      {/* 右侧紧凑游戏化状态卡（彻底告别原始 JSON 调试框） */}
      {showInspectorCard && (
        <aside className="game-panel fixed top-16 right-3 z-20 w-68 rounded-2xl p-3.5 text-xs space-y-3">
          {selectedChip ? (
            <>
              <div className="flex items-start justify-between gap-2">
                <div className="flex items-center gap-2 min-w-0">
                  <img src={chipIconUrl} alt="" className="pixel-art h-8 w-8 shrink-0" />
                  <div className="min-w-0">
                    <div className="truncate text-sm font-semibold">{selectedChip.label}</div>
                    <div className="font-mono-num text-[11px] text-[var(--ink-muted)]">
                      {selectedChip.module_name}
                    </div>
                  </div>
                </div>
                <button
                  type="button"
                  onClick={() => {
                    setSelectedChipId(null);
                    setSelectedPos(null);
                  }}
                  className="rounded-lg p-1 text-[var(--ink-muted)] hover:bg-[var(--surface-inset)]"
                >
                  <X className="h-3.5 w-3.5" />
                </button>
              </div>

              <div className="space-y-1">
                <div className="text-[11px] font-medium text-[var(--ink-secondary)]">
                  引脚实时电平
                </div>
                <div className="max-h-40 overflow-y-auto space-y-1 pr-0.5">
                  {selectedChip.ports.map((p) => (
                    <div
                      key={p.id}
                      className="flex items-center justify-between rounded-lg bg-[var(--surface-inset)] px-2 py-1"
                    >
                      <div className="flex items-center gap-1.5">
                        <span
                          className={`h-2.5 w-2.5 rounded-full ${
                            p.kind === 'Item'
                              ? 'bg-[var(--accent-amber)]'
                              : p.power > 0
                                ? 'bg-[var(--accent-redstone)]'
                                : 'bg-[var(--border-strong)]'
                          }`}
                        />
                        <span className="font-mono-num font-semibold">{p.name}</span>
                        <span className="text-[10px] text-[var(--ink-muted)]">
                          {DIR_CN[p.outer_face] ?? p.outer_face}
                        </span>
                      </div>
                      <span className="font-mono-num font-semibold">
                        {p.kind === 'Item' ? '物品' : p.power}
                      </span>
                    </div>
                  ))}
                </div>
              </div>

              <div className="flex gap-1.5 pt-0.5">
                {!selectedChip.is_native && (
                  <button
                    type="button"
                    onClick={() => triggerAnimatedDrill(selectedChip.id)}
                    className="game-btn game-btn-copper flex-1 rounded-xl py-1.5 text-xs"
                  >
                    打开内部电路
                  </button>
                )}
                <button
                  type="button"
                  onClick={() => setShareModal({ open: true, moduleId: selectedChip.module_id })}
                  className="game-btn game-btn-stone rounded-xl px-2.5 py-1.5 text-xs"
                  title="导出该芯片分享码"
                >
                  <Share2 className="h-3.5 w-3.5" />
                </button>
                {path.length === 0 && (
                  <button
                    type="button"
                    onClick={() => handleChipRemove(selectedChip.id)}
                    className="game-btn game-btn-stone rounded-xl px-2 py-1.5 text-[var(--accent-redstone)]"
                    title="移除该芯片"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                  </button>
                )}
              </div>
            </>
          ) : (
            <>
              <div className="flex items-center justify-between gap-2">
                <div>
                  <div className="text-sm font-semibold">
                    {selectedBlockMeta?.title ?? '容器库存'}
                  </div>
                  {selectedBlockMeta?.badge && (
                    <div className="text-[11px] text-[var(--ink-secondary)]">
                      {selectedBlockMeta.badge}
                    </div>
                  )}
                </div>
                <button
                  type="button"
                  onClick={() => setSelectedPos(null)}
                  className="rounded-lg p-1 text-[var(--ink-muted)] hover:bg-[var(--surface-inset)]"
                >
                  <X className="h-3.5 w-3.5" />
                </button>
              </div>

              {/* 15 格红石信号强度条 */}
              {selectedBlockMeta?.power !== undefined && (
                <div className="space-y-1">
                  <div className="flex items-center justify-between text-[11px]">
                    <span className="text-[var(--ink-secondary)]">红石信号强度</span>
                    <span className="font-mono-num font-semibold text-[var(--accent-redstone)]">
                      {selectedBlockMeta.power} / 15
                    </span>
                  </div>
                  <div className="grid grid-cols-15 gap-0.5 rounded-md bg-[var(--surface-inset)] p-1">
                    {Array.from({ length: 15 }, (_, i) => (
                      <span
                        key={i}
                        className={`h-2.5 rounded-[2px] ${
                          i < (selectedBlockMeta.power ?? 0)
                            ? 'bg-[var(--accent-redstone)]'
                            : 'bg-[var(--border-hairline)]'
                        }`}
                      />
                    ))}
                  </div>
                </div>
              )}

              {/* 容器库存图鉴卡片 */}
              {selectedInventory && (
                <div className="space-y-1.5">
                  <div className="flex items-center justify-between text-[11px]">
                    <span className="font-medium text-[var(--ink-secondary)]">
                      库存共 {selectedInventory.total} 件
                    </span>
                    <span className="font-mono-num font-semibold text-[var(--accent-copper)]">
                      比较器 {selectedInventory.comparator}
                    </span>
                  </div>
                  <div className="max-h-36 overflow-y-auto space-y-1">
                    {selectedInventory.slots.map((slot, idx) => {
                      if (!slot) return null;
                      const rawName = slot[0].replace('minecraft:', '');
                      const cn = ITEM_CN[rawName] ?? rawName;
                      return (
                        <div
                          key={idx}
                          className="flex items-center justify-between rounded-lg bg-[var(--surface-inset)] px-2.5 py-1 text-xs"
                        >
                          <span className="truncate font-medium">{cn}</span>
                          <span className="font-mono-num font-semibold">×{slot[1]}</span>
                        </div>
                      );
                    })}
                    {selectedInventory.total === 0 && (
                      <div className="rounded-lg bg-[var(--surface-inset)] px-2.5 py-2 text-center text-[11px] text-[var(--ink-muted)]">
                        容器当前为空
                      </div>
                    )}
                  </div>
                </div>
              )}
            </>
          )}
        </aside>
      )}

      {/* 封装点选引脚阶段的左下角切层器（不遮挡右侧抽屉） */}
      {encapStage === 'picking_ports' && (
        <div className="game-panel fixed bottom-4 left-3 z-20 flex flex-col items-center gap-1.5 rounded-xl px-2.5 py-2 text-xs">
          <div className="flex items-center gap-1 text-[11px] font-semibold text-[var(--ink-secondary)]">
            <Layers className="h-3.5 w-3.5" />
            切层
          </div>
          <button
            type="button"
            onClick={() => setMaxLayerY(null)}
            className={`rounded px-1.5 py-0.5 font-mono-num text-[11px] font-semibold ${
              maxLayerY === null
                ? 'bg-[var(--accent-copper-soft)] text-[var(--accent-copper)]'
                : 'hover:bg-[var(--surface-inset)]'
            }`}
          >
            全部
          </button>
          <input
            type="range"
            min={0}
            max={maxYInWorld}
            value={maxLayerY ?? maxYInWorld}
            onChange={(e) => setMaxLayerY(Number(e.target.value))}
            className="h-20 cursor-pointer accent-[var(--accent-copper)] [writing-mode:vertical-lr] [direction:rtl]"
          />
          <span className="font-mono-num text-[11px] text-[var(--ink-muted)]">
            Y≤{maxLayerY ?? maxYInWorld}
          </span>
        </div>
      )}

      {/* 底部 Minecraft 风格立体热键栏 + 方块背包 + 芯片背包 */}
      {encapStage === 'idle' && (
        <footer className="pointer-events-none fixed right-3 bottom-3 left-3 z-20 flex flex-col items-center gap-2">
          {/* 展开后的分类封装芯片背包 */}
          {showChipLibrary && viewState && (
            <ChipLibraryDrawer
              modules={viewState.modules}
              activeModuleId={
                mode === 'build' && placement.kind === 'chip' ? placement.module.id : null
              }
              onSelect={(mod) => {
                setPlacement({ kind: 'chip', module: mod });
                setMode('build');
                setShowChipLibrary(false);
              }}
              onClose={() => setShowChipLibrary(false)}
            />
          )}

          {/* 展开后的全量方块背包 */}
          {showAllBlocks && (
            <div className="pointer-events-auto game-panel w-[min(94vw,44rem)] rounded-2xl p-3 space-y-2">
              <div className="flex items-center justify-between border-b-2 border-[var(--border-hairline)] pb-2">
                <span className="flex items-center gap-1.5 text-xs font-semibold text-[var(--ink-primary)]">
                  <Backpack className="h-4 w-4 text-[var(--accent-amber)]" />
                  红石方块背包 ({BLOCK_PALETTE.length})
                </span>
                <button
                  type="button"
                  onClick={() => setShowAllBlocks(false)}
                  className="game-btn game-btn-stone rounded-lg p-1"
                >
                  <X className="h-3.5 w-3.5" />
                </button>
              </div>
              <div className="grid max-h-60 grid-cols-5 sm:grid-cols-7 gap-1.5 overflow-y-auto pr-1">
                {BLOCK_PALETTE.map((item) => {
                  const active =
                    mode === 'build' && placement.kind === 'block' && placement.item.id === item.id;
                  return (
                    <button
                      key={item.id}
                      type="button"
                      onClick={() => {
                        setPlacement({ kind: 'block', item });
                        setMode('build');
                        setShowAllBlocks(false);
                      }}
                      className={`flex flex-col items-center gap-1 rounded-xl border-2 p-2 text-center transition ${
                        active
                          ? 'border-[#d98e1e] bg-[#fff9eb] shadow-[0_2px_0_#a3650d]'
                          : 'border-[var(--border-hairline)] bg-[var(--surface-elevated)] hover:border-[var(--border-strong)]'
                      }`}
                    >
                      <img
                        src={getBlockIconUrl(item.id)}
                        alt={item.label}
                        className="pixel-art h-8 w-8"
                      />
                      <span className="w-full truncate text-[11px] font-medium">{item.short}</span>
                    </button>
                  );
                })}
              </div>
            </div>
          )}

          {/* 搭建模式引脚与朝向提示条 */}
          {!showChipLibrary && !showAllBlocks && mode === 'build' && (
            <div className="pointer-events-auto game-panel flex items-center gap-2 rounded-xl px-3 py-1 text-[11px]">
              {placement.kind === 'chip' ? (
                <>
                  <img src={chipIconUrl} alt="" className="pixel-art h-5 w-5" />
                  <span className="font-semibold text-[var(--ink-primary)]">
                    {getChipShortName(placement.module)}
                  </span>
                  <span className="font-mono-num font-medium text-[var(--accent-copper)]">
                    {formatChipPinsCompact(placement.module)}
                  </span>
                </>
              ) : (
                <>
                  <img
                    src={getBlockIconUrl(placement.item.id)}
                    alt=""
                    className="pixel-art h-5 w-5"
                  />
                  <span className="font-semibold text-[var(--ink-primary)]">
                    {placement.item.label}
                  </span>
                </>
              )}
              <span className="text-[var(--border-strong)]">|</span>
              <button
                type="button"
                onClick={() => {
                  setFacing((f) => nextFacing(f));
                  setChipRotation((r) => (r + 1) % 4);
                }}
                className="flex items-center gap-1 rounded bg-[var(--surface-inset)] px-1.5 py-0.5 font-mono-num font-semibold hover:bg-[var(--border-hairline)]"
                title="旋转朝向 (R)"
              >
                <RotateCw className="h-3 w-3" />
                朝{DIR_CN[facing]} <span className="keycap">R</span>
              </button>
              {placement.kind === 'chip' && (
                <button
                  type="button"
                  onClick={() => setChipMirrorX((m) => !m)}
                  className={`flex items-center gap-1 rounded px-1.5 py-0.5 font-semibold ${
                    chipMirrorX
                      ? 'bg-[var(--accent-copper)] text-white'
                      : 'bg-[var(--surface-inset)] text-[var(--ink-secondary)]'
                  }`}
                  title="镜像翻转芯片 (F)"
                >
                  <FlipHorizontal2 className="h-3 w-3" />
                  镜像 <span className="keycap">F</span>
                </button>
              )}
            </div>
          )}

          {/* 主热键栏底座 */}
          <div className="pointer-events-auto game-panel flex max-w-full items-center gap-2 rounded-2xl px-2.5 py-2">
            {/* 三态动作开关：交互 / 搭建 / 拆除 */}
            <div className="flex flex-col sm:flex-row gap-1">
              <button
                type="button"
                onClick={() => setMode('interact')}
                className={`game-btn rounded-xl px-2.5 py-2 text-xs ${
                  mode === 'interact' ? 'game-btn-gold' : 'game-btn-stone'
                }`}
                title="左键拨动拉杆/按钮，双击芯片钻入内部"
              >
                <Hand className="h-4 w-4" />
                <span className="hidden md:inline">交互</span>
              </button>
              <button
                type="button"
                onClick={() => setMode('build')}
                className={`game-btn rounded-xl px-2.5 py-2 text-xs ${
                  mode === 'build' ? 'game-btn-copper' : 'game-btn-stone'
                }`}
                title="左键放置选中的方块或芯片"
              >
                <Hammer className="h-4 w-4" />
                <span className="hidden md:inline">搭建</span>
              </button>
              <button
                type="button"
                onClick={() => setMode('delete')}
                className={`game-btn rounded-xl px-2.5 py-2 text-xs ${
                  mode === 'delete' ? 'game-btn-ruby' : 'game-btn-stone'
                }`}
                title="左键拆除方块或芯片"
              >
                <Trash2 className="h-4 w-4" />
                <span className="hidden md:inline">拆除</span>
              </button>
            </div>

            <div className="h-9 w-[2px] rounded-full bg-[var(--border-hairline)]" />

            {/* 8 格 Minecraft 视觉热键槽（1-8 快捷键） */}
            <div className="flex items-center gap-1.5">
              {BLOCK_PALETTE.slice(0, 8).map((item, idx) => {
                const active =
                  mode === 'build' && placement.kind === 'block' && placement.item.id === item.id;
                return (
                  <button
                    key={item.id}
                    type="button"
                    onClick={() => {
                      setPlacement({ kind: 'block', item });
                      setMode('build');
                      setShowAllBlocks(false);
                      setShowChipLibrary(false);
                    }}
                    title={`${item.label} (快捷键 ${idx + 1})`}
                    className={`hotbar-slot ${active ? 'hotbar-slot-active' : ''}`}
                  >
                    <span className="keycap absolute top-0.5 left-1">{idx + 1}</span>
                    <img
                      src={getBlockIconUrl(item.id)}
                      alt={item.short}
                      className="pixel-art h-7 w-7 mt-0.5"
                    />
                    <span className="text-[10px] font-semibold leading-none text-[var(--ink-secondary)]">
                      {item.short}
                    </span>
                  </button>
                );
              })}
            </div>

            <div className="h-9 w-[2px] rounded-full bg-[var(--border-hairline)]" />

            {/* 方块背包 + 芯片背包 */}
            <div className="flex items-center gap-1.5">
              <button
                type="button"
                onClick={() => {
                  setShowAllBlocks((s) => !s);
                  setShowChipLibrary(false);
                }}
                title="打开全部 25 种红石方块背包"
                className={`hotbar-slot ${showAllBlocks ? 'hotbar-slot-active' : ''}`}
              >
                <Backpack className="h-5 w-5 text-[var(--accent-amber)]" />
                <span className="mt-0.5 text-[10px] font-semibold leading-none text-[var(--ink-secondary)]">
                  方块
                </span>
              </button>

              {viewState && viewState.modules.length > 0 && (
                <button
                  type="button"
                  onClick={() => {
                    setShowChipLibrary((s) => !s);
                    setShowAllBlocks(false);
                  }}
                  title={`打开封装芯片背包（共 ${viewState.modules.length} 款标准与自定义芯片）`}
                  className={`hotbar-slot relative ${
                    showChipLibrary || (mode === 'build' && placement.kind === 'chip')
                      ? 'hotbar-slot-chip-active'
                      : 'hotbar-slot-chip'
                  }`}
                >
                  <span className="font-mono-num absolute top-0.5 right-1 rounded bg-black/20 px-1 text-[9px] font-bold leading-tight text-current">
                    {viewState.modules.length}
                  </span>
                  <img src={chipIconUrl} alt="芯片背包" className="pixel-art h-7 w-7 mt-0.5" />
                  <span className="text-[10px] font-semibold leading-none">
                    {mode === 'build' && placement.kind === 'chip'
                      ? getChipShortName(placement.module).slice(0, 4)
                      : '芯片包'}
                  </span>
                </button>
              )}
            </div>
          </div>
        </footer>
      )}

      {/* 轻量通知条 */}
      {toast && (
        <div
          className={`pointer-events-none fixed left-1/2 z-40 -translate-x-1/2 ${
            encapStage === 'idle' ? 'bottom-24' : 'bottom-5'
          }`}
        >
          <div className="rounded-xl border-2 border-[#3c342b] bg-[#252019] px-4 py-1.5 text-xs font-medium text-[#f8f2e7] shadow-lg">
            {toast}
          </div>
        </div>
      )}

      {/* 游戏世界卡片选择弹窗 */}
      {showWorldPicker && (
        <WorldPickerModal
          presets={presets}
          activePreset={activePreset}
          onSelect={loadPreset}
          onClose={() => setShowWorldPicker(false)}
        />
      )}

      {/* 非遮挡 3D 框选引导条 & 交互式引脚配置抽屉 */}
      {encapStage !== 'idle' && viewState && (
        <EncapsulatePanel
          key={encapSessionNonce}
          stage={encapStage}
          viewState={viewState}
          box={encapBox}
          ports={encapPorts}
          shellSize={encapShellSize}
          highlightedPortIdx={highlightedPortIdx}
          error={encapsulateError}
          onBoxChange={setEncapBox}
          onProceedToPorts={handleProceedToPorts}
          onBackToSelecting={() => {
            setEncapsulateError(null);
            setEncapStage('selecting');
          }}
          onPortsChange={setEncapPorts}
          onShellSizeChange={handleShellSizeChange}
          onHighlightPort={setHighlightedPortIdx}
          onConfirm={handleEncapsulate}
          onCancel={exitEncapsulation}
        />
      )}

      {/* 蓝图分享与模块导入弹窗 */}
      {shareModal.open && viewState && wbRef.current && (
        <ShareModal
          modules={viewState.modules}
          initialModuleId={shareModal.moduleId}
          getProjectJson={getProjectJson}
          getModuleBundleJson={getModuleBundleJson}
          onImportProjectJson={(json) => {
            const next = WasmWorkbench.from_project_json(json);
            wbRef.current?.free();
            wbRef.current = next;
            setActivePreset('shared');
            setPath([]);
            exitEncapsulation();
            setViewState(JSON.parse(next.get_view_state('[]')) as ViewState);
            setCameraResetNonce((n) => n + 1);
          }}
          onImportModuleBundleJson={(json, overwrite) => {
            wbRef.current?.import_module_bundle_json(json, overwrite);
            refreshView();
          }}
          onClose={() => setShareModal({ open: false, moduleId: null })}
        />
      )}
    </div>
  );
};
