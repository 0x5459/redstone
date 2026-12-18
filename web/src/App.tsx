import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  ArrowUpLeft,
  Box,
  Camera,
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
  Trash2,
  Undo2,
  Volume2,
  VolumeX,
} from 'lucide-react';
import initWasm, { WasmWorkbench } from './wasm/redstone_wasm';
import { redstoneAudio } from './audio';
import { BLOCK_PALETTE, nextFacing } from './palette';
import { SceneCanvas, type EncapStage } from './SceneCanvas';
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
  BUILTIN_CHIP_META,
  ChipLibraryDrawer,
  formatChipPinsCompact,
  getChipShortName,
} from './components/ChipLibraryDrawer';
import { ShareModal } from './components/ShareModal';
import {
  blockKindName,
  type HorizontalDir,
  type InteractionMode,
  type PresetInfo,
  type SelectedPlacement,
  type StepPayload,
  type ViewState,
} from './types';

const SPEED_OPTIONS = [
  { label: '5 TPS', tps: 5 },
  { label: '20 TPS', tps: 20 },
  { label: '60 TPS', tps: 60 },
  { label: '200 TPS', tps: 200 },
];

export const App: React.FC = () => {
  const wbRef = useRef<WasmWorkbench | null>(null);
  const [ready, setReady] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);

  const [presets, setPresets] = useState<PresetInfo[]>([]);
  const [activePreset, setActivePreset] = useState('adder8');
  const [path, setPath] = useState<number[]>([]);
  const [viewState, setViewState] = useState<ViewState | null>(null);

  const [running, setRunning] = useState(true);
  const [tps, setTps] = useState(20);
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

  const [encapStage, setEncapStage] = useState<EncapStage>('idle');
  const [encapSessionNonce, setEncapSessionNonce] = useState(0);
  const [encapsulateError, setEncapsulateError] = useState<string | null>(null);
  const [encapBox, setEncapBox] = useState<EncapBox | null>(null);
  const [encapPorts, setEncapPorts] = useState<EncapsulatePortDraft[]>([]);
  const [encapShellSize, setEncapShellSize] = useState<[number, number, number]>([1, 1, 1]);
  const [highlightedPortIdx, setHighlightedPortIdx] = useState<number | null>(null);
  const [shareModal, setShareModal] = useState<{ open: boolean; moduleId: string | null }>({
    open: false,
    moduleId: null,
  });
  const [savedSnapshot, setSavedSnapshot] = useState<string | null>(null);
  const [showAllBlocks, setShowAllBlocks] = useState(false);
  const [showChipLibrary, setShowChipLibrary] = useState(false);

  const pathRef = useRef<number[]>(path);
  pathRef.current = path;

  const flashToast = useCallback((msg: string) => {
    setToast(msg);
    setTimeout(() => {
      setToast((cur) => (cur === msg ? null : cur));
    }, 2400);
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
        // 8 位加法器预跑至初始稳态，开屏即看到 13 + 29 = 42 点亮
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
        exitEncapsulation();
        const view = JSON.parse(wb.get_view_state('[]')) as ViewState;
        setViewState(view);
        setCameraResetNonce((n) => n + 1);
      } catch (err) {
        flashToast(`载入预设失败: ${String(err)}`);
      }
    },
    [flashToast, exitEncapsulation],
  );

  // 初始化 Rust WASM 内核，并支持从 URL `#bp=RSP1:...` 直达打开分享蓝图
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
              flashToast('已从分享链接自动载入红石蓝图');
              return;
            }
          } catch {
            // 链接损坏时回退至默认预设
          }
        }

        const wb = new WasmWorkbench('adder8');
        wb.run_until_stable(80);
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
      }
      // 仅在非休眠或本帧产生变化时同步渲染状态，保证稳态零多余 React 渲染
      if (!payload.quiescent || payload.deltas.length > 0) {
        refreshView();
      }
    };

    raf = requestAnimationFrame(frame);
    return () => cancelAnimationFrame(raf);
  }, [ready, running, tps, refreshView]);

  // 快捷键支持：R 旋转、F 镜像、Space 暂停/运行、Ctrl+Z/Y 撤销重做、1-9 快捷栏、Esc 返回上层
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement || e.target instanceof HTMLSelectElement) {
        return;
      }
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'z') {
        e.preventDefault();
        if (e.shiftKey) {
          handleRedo();
        } else {
          handleUndo();
        }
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
        if (encapStage !== 'idle') {
          exitEncapsulation();
        } else if (pathRef.current.length > 0) {
          navigateToPath(pathRef.current.slice(0, -1));
        } else {
          setSelectedPos(null);
          setSelectedChipId(null);
        }
      } else if (encapStage === 'idle' && e.key >= '1' && e.key <= '9') {
        const idx = Number(e.key) - 1;
        if (BLOCK_PALETTE[idx]) {
          setPlacement({ kind: 'block', item: BLOCK_PALETTE[idx] });
          setMode('build');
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
        flashToast(`「${chip.label}」是原生行为芯片，无 3D 内部子世界`);
        return;
      }
      navigateToPath([...pathRef.current, chipId]);
      flashToast(`已钻入芯片「${chip.label}」内部 3D 子世界`);
    },
    [viewState, navigateToPath, flashToast],
  );

  const handleStepOnce = () => {
    const wb = wbRef.current;
    if (!wb) return;
    const payload = JSON.parse(wb.step(1)) as StepPayload;
    redstoneAudio.playDeltas(payload.deltas);
    refreshView();
  };

  const handleRunStable = () => {
    const wb = wbRef.current;
    if (!wb) return;
    const payload = JSON.parse(wb.run_until_stable(200)) as StepPayload;
    redstoneAudio.playDeltas(payload.deltas);
    refreshView();
    flashToast(payload.quiescent ? `已于第 ${payload.tick} 刻进入稳态` : '达到 200 刻步进上限（电路仍在震荡）');
  };

  const handleReset = () => {
    const wb = wbRef.current;
    if (!wb) return;
    try {
      const json = wb.reset();
      setViewState(JSON.parse(json) as ViewState);
      flashToast('已重置为蓝图初始状态');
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
        refreshView();
      } catch (err) {
        flashToast(String(err));
      }
    },
    [refreshView, flashToast],
  );

  const handleBlockPlace = useCallback(
    (pos: [number, number, number]) => {
      const wb = wbRef.current;
      if (!wb) return;
      try {
        if (placement.kind === 'chip') {
          if (pathRef.current.length > 0) {
            flashToast('请先返回顶层工作台再摆放新的封装芯片');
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
      } catch (err) {
        flashToast(`放置失败: ${String(err)}`);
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
    setEncapBox(null);
    setEncapPorts([]);
    setEncapShellSize([1, 1, 1]);
    setHighlightedPortIdx(null);
    setEncapsulateError(null);
    setEncapSessionNonce((n) => n + 1);
    setEncapStage('selecting');
    flashToast('按住左键在 3D 场景中拖拽框选电路，右键可旋转镜头');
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
        flashToast(`已自动识别 ${discovered.ports.length} 个候选引脚，也可继续左键点击 3D 方块增删`);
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
      flashToast(`模块「${payload.name}」封装成功，已自动选中，左键即可在场景中摆放`);
    } catch (err) {
      setEncapsulateError(String(err));
    }
  };

  const getProjectJson = useCallback(() => wbRef.current?.export_project_json(false) ?? '', []);
  const getModuleBundleJson = useCallback(
    (mid: string) => wbRef.current?.export_module_bundle_json(mid) ?? '',
    [],
  );

  // 8 位加法器实时二进制数值读数器（仅在 adder8 顶层显示，强化可玩反馈）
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

  // 标准芯片实验台 4 位二进制计数器实时读数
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

  // 3D 红石八音盒实时播放头步位与开关状态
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

  // 红石抓拍街机（Cyclone）实时计分、奖品钻石数与靶心高亮状态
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

  // 底部工具栏仅展示 3 颗高频/当前/自定义快捷芯片，其余收纳入分类芯片库抽屉避免拥挤
  const quickChips = useMemo(() => {
    if (!viewState || viewState.modules.length === 0) return [];
    const byId = new Map(viewState.modules.map((m) => [m.id, m]));
    const picked: typeof viewState.modules = [];
    const add = (mod: (typeof viewState.modules)[number] | undefined) => {
      if (!mod || picked.some((x) => x.id === mod.id) || picked.length >= 3) return;
      picked.push(mod);
    };
    if (placement.kind === 'chip') {
      add(byId.get(placement.module.id));
    }
    for (const m of viewState.modules) {
      if (!(m.id in BUILTIN_CHIP_META)) add(m);
    }
    const defaults =
      activePreset === 'adder8'
        ? ['full_adder', 'half_adder', 'xor_gate']
        : activePreset === 'sorter'
          ? ['sorter_slice', 'auto_dropper', 'clock_gen']
          : ['xor_gate', 't_flip_flop', 'clock_gen'];
    for (const id of defaults) add(byId.get(id));
    for (const m of viewState.modules) add(m);
    return picked;
  }, [viewState, placement, activePreset]);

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

  const selectedInventory = useMemo(() => {
    if (!selectedPos || !viewState) return null;
    return (
      viewState.inventories.find(
        (inv) => inv.pos[0] === selectedPos[0] && inv.pos[1] === selectedPos[1] && inv.pos[2] === selectedPos[2],
      ) ?? null
    );
  }, [selectedPos, viewState]);

  if (loadError) {
    return (
      <div className="flex h-full w-full items-center justify-center p-6">
        <div className="panel-card max-w-md rounded-xl p-6 space-y-2">
          <h1 className="text-base font-semibold text-[var(--accent-redstone)]">WASM 内核加载失败</h1>
          <p className="font-mono-num text-xs text-[var(--ink-secondary)]">{loadError}</p>
        </div>
      </div>
    );
  }

  return (
    <div className="relative h-full w-full overflow-hidden">
      {/* 全视口 3D 体素红石工作台 */}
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
        onBlockInteract={handleBlockInteract}
        onBlockPlace={handleBlockPlace}
        onBlockDelete={handleBlockDelete}
        onBlockSelect={(pos, chipId) => {
          setSelectedPos(pos);
          setSelectedChipId(chipId);
        }}
        onChipDrillIn={handleDrillIntoChip}
        onChipRemove={handleChipRemove}
        onBoxSelectChange={setEncapBox}
        onPickPortBlock={handlePickPortBlock}
      />

      {/* 顶部浮动控制台：面包屑导航 + 时钟传输 + 预设与封装分享 */}
      <header className="pointer-events-none fixed top-3 left-3 right-3 z-20 flex flex-wrap items-center justify-between gap-2">
        {/* 左侧：工坊标识与子世界钻入面包屑 */}
        <div className="pointer-events-auto panel-card flex items-center gap-2 rounded-xl px-3 py-1.5">
          <div className="flex items-center gap-1.5 pr-1">
            <span className="inline-block h-2.5 w-2.5 rounded-xs bg-[var(--accent-redstone)]" />
            <span className="text-sm font-semibold tracking-tight">红石工坊</span>
          </div>

          <div className="h-4 w-px bg-[var(--border-hairline)]" />

          <select
            value={activePreset}
            onChange={(e) => loadPreset(e.target.value)}
            className="rounded-md bg-[var(--surface-inset)] px-2 py-1 text-xs font-medium text-[var(--ink-primary)] outline-none cursor-pointer"
          >
            {presets.map((p) => (
              <option key={p.id} value={p.id}>
                {p.title}
              </option>
            ))}
            {activePreset === 'shared' && <option value="shared">已载入分享蓝图</option>}
          </select>

          {/* 层级子世界钻入路径 */}
          <nav className="flex items-center gap-1 pl-1 text-xs">
            <button
              type="button"
              onClick={() => navigateToPath([])}
              className={`rounded px-1.5 py-0.5 font-medium ${
                path.length === 0
                  ? 'bg-[var(--accent-copper-soft)] text-[var(--accent-copper)]'
                  : 'text-[var(--ink-secondary)] hover:bg-[var(--surface-inset)]'
              }`}
            >
              顶层世界
            </button>
            {viewState?.breadcrumbs.map((crumb, idx) => (
              <React.Fragment key={crumb.instance_id}>
                <ChevronRight className="h-3.5 w-3.5 text-[var(--ink-muted)]" />
                <button
                  type="button"
                  onClick={() => navigateToPath(path.slice(0, idx + 1))}
                  className={`rounded px-1.5 py-0.5 font-mono-num text-[11px] font-medium ${
                    idx === viewState.breadcrumbs.length - 1
                      ? 'bg-[var(--accent-copper-soft)] text-[var(--accent-copper)]'
                      : 'text-[var(--ink-secondary)] hover:bg-[var(--surface-inset)]'
                  }`}
                >
                  {crumb.label}
                </button>
              </React.Fragment>
            ))}
            {path.length > 0 && (
              <button
                type="button"
                onClick={() => navigateToPath(path.slice(0, -1))}
                title="返回上一级世界 (Esc)"
                className="ml-1 flex items-center gap-1 rounded-md border border-[var(--border-hairline)] bg-[var(--surface-elevated)] px-2 py-0.5 text-[11px] hover:border-[var(--accent-copper)]"
              >
                <ArrowUpLeft className="h-3 w-3" />
                返回
              </button>
            )}
          </nav>
        </div>

        {/* 中央：20Hz 仿真时钟与撤销/快照 */}
        <div className="pointer-events-auto panel-card flex items-center gap-1.5 rounded-xl px-2.5 py-1.5 text-xs">
          <button
            type="button"
            onClick={() => setRunning((r) => !r)}
            className={`flex items-center gap-1 rounded-lg px-2.5 py-1 font-medium transition ${
              running
                ? 'bg-[var(--accent-redstone)] text-white'
                : 'bg-[var(--surface-inset)] text-[var(--ink-primary)] hover:bg-[var(--border-hairline)]'
            }`}
            title="运行 / 暂停 (Space)"
          >
            {running ? <Pause className="h-3.5 w-3.5" /> : <Play className="h-3.5 w-3.5" />}
            {running ? '运行中' : '已暂停'}
          </button>

          <button
            type="button"
            onClick={handleStepOnce}
            title="单步推进 +1 游戏刻 (50ms)"
            className="rounded-lg p-1.5 hover:bg-[var(--surface-inset)]"
          >
            <SkipForward className="h-3.5 w-3.5" />
          </button>

          <button
            type="button"
            onClick={handleRunStable}
            title="运行直至进入稳态"
            className="rounded-lg p-1.5 hover:bg-[var(--surface-inset)]"
          >
            <FastForward className="h-3.5 w-3.5" />
          </button>

          <select
            value={tps}
            onChange={(e) => setTps(Number(e.target.value))}
            className="font-mono-num rounded-md bg-[var(--surface-inset)] px-1.5 py-1 text-[11px] outline-none"
          >
            {SPEED_OPTIONS.map((opt) => (
              <option key={opt.tps} value={opt.tps}>
                {opt.label}
              </option>
            ))}
          </select>

          <span className="font-mono-num min-w-[66px] text-center text-[11px] text-[var(--ink-secondary)]">
            {viewState?.tick ?? 0} gt
          </span>

          <div className="h-4 w-px bg-[var(--border-hairline)]" />

          <button
            type="button"
            onClick={handleUndo}
            disabled={!viewState?.can_undo}
            title="撤销 (Ctrl+Z)"
            className="rounded-lg p-1.5 hover:bg-[var(--surface-inset)] disabled:opacity-30"
          >
            <Undo2 className="h-3.5 w-3.5" />
          </button>
          <button
            type="button"
            onClick={handleRedo}
            disabled={!viewState?.can_redo}
            title="重做 (Ctrl+Y)"
            className="rounded-lg p-1.5 hover:bg-[var(--surface-inset)] disabled:opacity-30"
          >
            <Redo2 className="h-3.5 w-3.5" />
          </button>
          <button
            type="button"
            onClick={handleReset}
            title="重置运行态到蓝图初始状态"
            className="rounded-lg p-1.5 hover:bg-[var(--surface-inset)]"
          >
            <RotateCcw className="h-3.5 w-3.5" />
          </button>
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
                flashToast(`已捕获第 ${viewState?.tick ?? 0} 刻全量快照（再次点击可回滚）`);
              }
            }}
            onContextMenu={(e) => {
              e.preventDefault();
              if (wbRef.current) {
                setSavedSnapshot(wbRef.current.snapshot_json());
                flashToast(`已覆盖保存第 ${viewState?.tick ?? 0} 刻快照`);
              }
            }}
            title={savedSnapshot ? '左键回滚快照 / 右键重新拍照' : '捕获当前运行态全量快照'}
            className={`rounded-lg p-1.5 ${
              savedSnapshot
                ? 'bg-[var(--accent-copper-soft)] text-[var(--accent-copper)]'
                : 'hover:bg-[var(--surface-inset)]'
            }`}
          >
            <Camera className="h-3.5 w-3.5" />
          </button>
        </div>

        {/* 右侧：电路封装、蓝图分享与音效 */}
        <div className="pointer-events-auto panel-card flex items-center gap-1.5 rounded-xl px-2.5 py-1.5 text-xs">
          <button
            type="button"
            disabled={path.length > 0}
            onClick={startEncapsulation}
            className={`flex items-center gap-1.5 rounded-lg px-3 py-1 font-medium transition disabled:opacity-40 ${
              encapStage !== 'idle'
                ? 'bg-[var(--accent-redstone)] text-white hover:opacity-95'
                : 'bg-[var(--accent-copper)] text-white hover:opacity-95'
            }`}
          >
            <Box className="h-3.5 w-3.5" />
            {encapStage !== 'idle' ? '退出封装' : '封装芯片'}
          </button>

          <button
            type="button"
            onClick={() => setShareModal({ open: true, moduleId: null })}
            className="flex items-center gap-1.5 rounded-lg border border-[var(--border-hairline)] bg-[var(--surface-elevated)] px-2.5 py-1 font-medium hover:border-[var(--accent-copper)]"
          >
            <Share2 className="h-3.5 w-3.5" />
            蓝图分享
          </button>

          <button
            type="button"
            onClick={() => {
              redstoneAudio.muted = !muted;
              setMuted(!muted);
            }}
            title={muted ? '开启红石音效' : '静音'}
            className="rounded-lg p-1.5 hover:bg-[var(--surface-inset)]"
          >
            {muted ? <VolumeX className="h-3.5 w-3.5 text-[var(--ink-muted)]" /> : <Volume2 className="h-3.5 w-3.5" />}
          </button>
        </div>
      </header>

      {/* 8 位加法器实时算式读数牌（交互式教学/游乐反馈） */}
      {adderReadout && encapStage === 'idle' && (
        <div className="pointer-events-none fixed top-28 left-3 z-10 lg:top-16">
          <div className="panel-card rounded-xl px-3.5 py-2 text-xs">
            <div className="text-[11px] text-[var(--ink-secondary)]">
              点击北排拉杆拨动二进制 A / B，双击任意全加器芯片可钻入内部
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

      {/* 3D 红石八音盒实时节拍与演奏控制卡 */}
      {musicBoxReadout && encapStage === 'idle' && (
        <div className="pointer-events-none fixed top-28 left-3 z-10 lg:top-16">
          <div className="pointer-events-auto panel-card rounded-xl px-3.5 py-2.5 text-xs space-y-1.5">
            <div className="flex items-center justify-between gap-3">
              <span className="font-semibold text-[var(--ink-primary)]">
                3D 红石八音盒 · C 大调五声音阶
              </span>
              <button
                type="button"
                onClick={() => handleBlockInteract([-1, 1, 0])}
                className={`rounded-md px-2 py-0.5 text-[11px] font-medium transition ${
                  musicBoxReadout.playing
                    ? 'bg-[var(--accent-copper)] text-white'
                    : 'bg-[var(--surface-inset)] text-[var(--ink-secondary)] hover:text-[var(--ink-primary)]'
                }`}
              >
                {musicBoxReadout.playing ? '演奏中 · 点击暂停' : '已暂停 · 点击演奏'}
              </button>
            </div>
            <div className="flex items-center gap-1.5">
              <span className="text-[11px] text-[var(--ink-secondary)]">节拍</span>
              {musicBoxReadout.steps.map((lit, idx) => (
                <span
                  key={idx}
                  className={`font-mono-num flex h-5 w-5 items-center justify-center rounded-md text-[10px] font-semibold transition ${
                    lit
                      ? 'bg-[var(--accent-redstone)] text-white shadow-xs'
                      : 'bg-[var(--surface-inset)] text-[var(--ink-muted)]'
                  }`}
                >
                  {idx + 1}
                </span>
              ))}
            </div>
            <div className="text-[11px] text-[var(--ink-muted)]">
              直接点击 3D 矩阵拉杆实时改谱（北→南：C5 / A4 / G4 / E4 / C4）· 调 TPS 改速度
            </div>
          </div>
        </div>
      )}

      {/* 红石抓拍街机（Cyclone）计分板与快捷抓拍按键 */}
      {arcadeReadout && encapStage === 'idle' && (
        <div className="pointer-events-none fixed top-28 left-3 z-10 lg:top-16">
          <div className="pointer-events-auto panel-card rounded-xl px-3.5 py-2.5 text-xs space-y-2">
            <div className="flex items-center justify-between gap-4">
              <div className="space-y-0.5">
                <div className="font-semibold text-[var(--ink-primary)]">
                  红石抓拍街机 · Cyclone 光速靶机
                </div>
                <div className="text-[11px] text-[var(--ink-secondary)]">
                  当玻璃框内第 4 盏黄金靶心灯亮起时，按下前方木按钮或点右侧抓拍！
                </div>
              </div>
              <button
                type="button"
                onClick={() => handleBlockInteract([3, 1, 10])}
                className={`shrink-0 rounded-xl px-4 py-2 text-xs font-bold text-white shadow-sm transition active:scale-95 ${
                  arcadeReadout.bullseyeLit
                    ? 'bg-[#d97706] ring-2 ring-[#fbbf24]'
                    : 'bg-[var(--accent-redstone)] hover:opacity-95'
                }`}
              >
                {arcadeReadout.bullseyeLit ? '★ 抓拍命中！' : '按下抓拍'}
              </button>
            </div>
            <div className="font-mono-num flex items-center gap-3 text-xs">
              <span>
                得分：<strong className="text-sm text-[var(--accent-redstone)]">{arcadeReadout.score}</strong>
              </span>
              <span className="text-[var(--border-strong)]">|</span>
              <span>
                奖品箱钻石：<strong className="text-sm text-[var(--accent-copper)]">{arcadeReadout.diamonds}</strong> 颗
              </span>
              {arcadeReadout.bullseyeLit && (
                <span className="rounded-full bg-[#fef3c7] px-2 py-0.5 text-[10px] font-semibold text-[#b45309]">
                  靶心已亮
                </span>
              )}
            </div>
          </div>
        </div>
      )}

      {/* 钻入封装芯片内部子世界时的显微镜状态提示卡 */}
      {path.length > 0 && viewState && viewState.breadcrumbs.length > 0 && encapStage === 'idle' && (
        <div className="pointer-events-none fixed top-28 left-3 z-10 lg:top-16">
          <div className="pointer-events-auto panel-card flex items-center gap-3 rounded-xl border border-[var(--accent-copper)]/40 px-3.5 py-2 text-xs">
            <div>
              <div className="flex items-center gap-1.5 font-semibold text-[var(--accent-copper)]">
                <Cpu className="h-3.5 w-3.5" />
                芯片内部电路：{viewState.breadcrumbs[viewState.breadcrumbs.length - 1].label}
              </div>
              <div className="text-[11px] text-[var(--ink-secondary)]">
                实时透视内部 3D 红石运行 · 双击嵌套子芯片可继续钻入 · 按 Esc 返回上层
              </div>
            </div>
            <button
              type="button"
              onClick={() => navigateToPath(path.slice(0, -1))}
              className="flex shrink-0 items-center gap-1 rounded-lg bg-[var(--accent-copper)] px-2.5 py-1 font-medium text-white hover:opacity-95"
            >
              <ArrowUpLeft className="h-3.5 w-3.5" />
              返回上层
            </button>
          </div>
        </div>
      )}

      {/* 标准芯片实验台 4 位计数器实时读数牌 */}
      {chipLabCounter !== null && encapStage === 'idle' && (
        <div className="pointer-events-none fixed top-28 left-3 z-10 lg:top-16">
          <div className="panel-card rounded-xl px-3.5 py-2 text-xs">
            <div className="text-[11px] text-[var(--ink-secondary)]">
              拨动各站拉杆体验内置芯片，双击任意芯片可钻入查看真实 3D 红石构造
            </div>
            <div className="font-mono-num mt-1 flex items-baseline gap-2 text-sm font-semibold">
              <span>4位计数器 =</span>
              <span className="text-[var(--accent-redstone)]">{chipLabCounter}</span>
              <span className="text-[11px] font-normal text-[var(--ink-muted)]">
                ({chipLabCounter.toString(2).padStart(4, '0')})
              </span>
            </div>
          </div>
        </div>
      )}

      {/* 右侧上下文检视器（选中封装芯片或方块/容器时自动浮现） */}
      {encapStage === 'idle' && (selectedChip || selectedBlock) && (
        <aside className="panel-card fixed top-16 right-3 z-20 w-72 rounded-xl p-3.5 text-xs space-y-3">
          {selectedChip ? (
            <>
              <div className="flex items-start justify-between gap-2">
                <div>
                  <div className="flex items-center gap-1.5 font-semibold text-sm">
                    <Cpu className="h-4 w-4 text-[var(--accent-copper)]" />
                    {selectedChip.label}
                  </div>
                  <div className="font-mono-num text-[11px] text-[var(--ink-muted)]">
                    {selectedChip.module_name} · 外壳 {selectedChip.shell_size.join('×')} · 原点 (
                    {selectedChip.origin.join(', ')})
                  </div>
                </div>
              </div>

              <div className="space-y-1">
                <div className="font-medium text-[var(--ink-secondary)]">引脚实时状态</div>
                <div className="max-h-44 overflow-y-auto space-y-1 pr-1">
                  {selectedChip.ports.map((p) => (
                    <div
                      key={p.id}
                      className="flex items-center justify-between rounded-md bg-[var(--surface-inset)] px-2 py-1"
                    >
                      <div className="flex items-center gap-1.5">
                        <span
                          className={`h-2 w-2 rounded-full ${
                            p.kind === 'Item'
                              ? 'bg-[var(--accent-amber)]'
                              : p.power > 0
                                ? 'bg-[var(--accent-redstone)]'
                                : 'bg-[var(--border-strong)]'
                          }`}
                        />
                        <span className="font-mono-num font-medium">{p.name}</span>
                        <span className="text-[10px] text-[var(--ink-muted)]">
                          {p.dir} · {p.outer_face}
                        </span>
                      </div>
                      <span className="font-mono-num font-semibold">
                        {p.kind === 'Item' ? 'ITEM' : p.power}
                      </span>
                    </div>
                  ))}
                </div>
              </div>

              <div className="flex gap-1.5 pt-1">
                {!selectedChip.is_native && (
                  <button
                    type="button"
                    onClick={() => handleDrillIntoChip(selectedChip.id)}
                    className="flex-1 rounded-lg bg-[var(--accent-copper)] py-1.5 font-medium text-white hover:opacity-95"
                  >
                    钻入芯片内部
                  </button>
                )}
                <button
                  type="button"
                  onClick={() => setShareModal({ open: true, moduleId: selectedChip.module_id })}
                  className="rounded-lg border border-[var(--border-hairline)] bg-[var(--surface-elevated)] px-2.5 py-1.5 hover:border-[var(--accent-copper)]"
                >
                  分享模块
                </button>
                {path.length === 0 && (
                  <button
                    type="button"
                    onClick={() => handleChipRemove(selectedChip.id)}
                    className="rounded-lg border border-[var(--border-hairline)] p-1.5 text-[var(--accent-redstone)] hover:bg-[var(--accent-redstone-soft)]"
                    title="移除该芯片实例"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                  </button>
                )}
              </div>
            </>
          ) : selectedBlock ? (
            <>
              <div>
                <div className="font-semibold text-sm">{blockKindName(selectedBlock.state)}</div>
                <div className="font-mono-num text-[11px] text-[var(--ink-muted)]">
                  坐标 ({selectedBlock.pos.join(', ')})
                </div>
              </div>
              <pre className="font-mono-num overflow-x-auto rounded-lg bg-[var(--surface-inset)] p-2 text-[11px] leading-relaxed">
                {JSON.stringify(selectedBlock.state, null, 2)}
              </pre>
              {selectedInventory && (
                <div className="space-y-1">
                  <div className="flex justify-between font-medium text-[var(--ink-secondary)]">
                    <span>容器库存（共 {selectedInventory.total} 件）</span>
                    <span className="font-mono-num">比较器 = {selectedInventory.comparator}</span>
                  </div>
                  <div className="max-h-36 overflow-y-auto space-y-1">
                    {selectedInventory.slots.map((slot, idx) =>
                      slot ? (
                        <div
                          key={idx}
                          className="flex justify-between rounded bg-[var(--surface-inset)] px-2 py-1 font-mono-num text-[11px]"
                        >
                          <span className="truncate">{slot[0].replace('minecraft:', '')}</span>
                          <span>×{slot[1]}</span>
                        </div>
                      ) : null,
                    )}
                    {selectedInventory.total === 0 && (
                      <div className="text-[var(--ink-muted)]">容器当前为空</div>
                    )}
                  </div>
                </div>
              )}
            </>
          ) : null}
        </aside>
      )}

      {/* Y 轴分层剖面控制器（点选引脚时自动让位至左下角，便于剖切多层电路点选内部引脚） */}
      {encapStage !== 'selecting' && (
        <div
          className={`panel-card fixed z-20 flex flex-col items-center gap-1.5 rounded-xl px-2.5 py-2 text-xs ${
            encapStage === 'picking_ports' ? 'bottom-4 left-3' : 'right-3 bottom-24'
          }`}
        >
        <div className="flex items-center gap-1 text-[11px] font-medium text-[var(--ink-secondary)]">
          <Layers className="h-3.5 w-3.5" />
          切层
        </div>
        <button
          type="button"
          onClick={() => setMaxLayerY(null)}
          className={`rounded px-1.5 py-0.5 font-mono-num text-[11px] ${
            maxLayerY === null
              ? 'bg-[var(--accent-copper-soft)] font-semibold text-[var(--accent-copper)]'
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

      {/* 底部主操作坞：模式切换 + 方块快捷栏 + 可直接使用的封装芯片库 */}
      {encapStage === 'idle' && (
      <footer className="pointer-events-none fixed right-3 bottom-3 left-3 z-20 flex flex-col items-center gap-1.5">
        {/* 展开后的分类封装芯片库抽屉 */}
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

        {/* 摆放芯片时的引脚速查提示条 */}
        {!showChipLibrary && !showAllBlocks && mode === 'build' && placement.kind === 'chip' && (
          <div className="pointer-events-none panel-card flex items-center gap-2 rounded-full border border-[var(--accent-copper)]/35 px-3.5 py-1 text-[11px]">
            <Cpu className="h-3.5 w-3.5 text-[var(--accent-copper)]" />
            <span className="font-semibold text-[var(--ink-primary)]">
              {getChipShortName(placement.module)}
            </span>
            <span className="font-mono-num text-[var(--accent-copper)]">
              {formatChipPinsCompact(placement.module)}
            </span>
            <span className="text-[var(--ink-muted)]">· R 旋转 · F 镜像</span>
          </div>
        )}

        {/* 展开后的全量方块抽屉 */}
        {showAllBlocks && (
          <div className="pointer-events-auto panel-card max-w-3xl rounded-xl p-2.5">
            <div className="grid grid-cols-6 sm:grid-cols-8 gap-1.5">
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
                    className={`flex items-center gap-1.5 rounded-lg border px-2 py-1.5 text-left text-xs transition ${
                      active
                        ? 'border-[var(--accent-copper)] bg-[var(--accent-copper-soft)] font-medium'
                        : 'border-[var(--border-hairline)] bg-[var(--surface-elevated)] hover:border-[var(--border-strong)]'
                    }`}
                  >
                    <span
                      className="h-3 w-3 shrink-0 rounded-xs border border-black/15"
                      style={{ background: item.swatch }}
                    />
                    <span className="truncate">{item.short}</span>
                  </button>
                );
              })}
            </div>
          </div>
        )}

        <div className="pointer-events-auto panel-card flex max-w-full flex-wrap items-center gap-2 rounded-2xl px-3 py-2">
          {/* 工具模式 */}
          <div className="flex gap-1 rounded-lg bg-[var(--surface-inset)] p-0.5 text-xs">
            <button
              type="button"
              onClick={() => setMode('interact')}
              className={`flex items-center gap-1 rounded-md px-2.5 py-1 font-medium ${
                mode === 'interact'
                  ? 'bg-[var(--surface-elevated)] text-[var(--ink-primary)] shadow-xs'
                  : 'text-[var(--ink-secondary)]'
              }`}
              title="左键拨动拉杆/按钮/调中继器，双击钻入封装芯片"
            >
              <Hand className="h-3.5 w-3.5" />
              交互
            </button>
            <button
              type="button"
              onClick={() => setMode('build')}
              className={`flex items-center gap-1 rounded-md px-2.5 py-1 font-medium ${
                mode === 'build'
                  ? 'bg-[var(--surface-elevated)] text-[var(--ink-primary)] shadow-xs'
                  : 'text-[var(--ink-secondary)]'
              }`}
              title="左键放置选中的方块或封装芯片"
            >
              <Hammer className="h-3.5 w-3.5" />
              搭建
            </button>
            <button
              type="button"
              onClick={() => setMode('delete')}
              className={`flex items-center gap-1 rounded-md px-2.5 py-1 font-medium ${
                mode === 'delete'
                  ? 'bg-[var(--accent-redstone)] text-white shadow-xs'
                  : 'text-[var(--ink-secondary)]'
              }`}
              title="左键移除方块或芯片"
            >
              <Trash2 className="h-3.5 w-3.5" />
              拆除
            </button>
          </div>

          {/* 朝向与镜像 */}
          <div className="flex items-center gap-1 text-xs">
            <button
              type="button"
              onClick={() => {
                setFacing((f) => nextFacing(f));
                setChipRotation((r) => (r + 1) % 4);
              }}
              title="旋转朝向 (快捷键 R)"
              className="flex items-center gap-1 rounded-lg border border-[var(--border-hairline)] bg-[var(--surface-elevated)] px-2 py-1 font-mono-num text-[11px] hover:border-[var(--accent-copper)]"
            >
              <RotateCw className="h-3 w-3" />
              {facing[0]}
            </button>
            <button
              type="button"
              onClick={() => setChipMirrorX((m) => !m)}
              title="水平镜像芯片 (快捷键 F)"
              className={`rounded-lg border px-1.5 py-1 ${
                chipMirrorX
                  ? 'border-[var(--accent-copper)] bg-[var(--accent-copper-soft)] text-[var(--accent-copper)]'
                  : 'border-[var(--border-hairline)] bg-[var(--surface-elevated)] text-[var(--ink-secondary)]'
              }`}
            >
              <FlipHorizontal2 className="h-3.5 w-3.5" />
            </button>
          </div>

          <div className="h-5 w-px bg-[var(--border-hairline)]" />

          {/* 常用 1-9 方块快捷槽 */}
          <div className="flex items-center gap-1">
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
                  }}
                  className={`relative flex items-center gap-1 rounded-lg border px-2 py-1 text-xs transition ${
                    active
                      ? 'border-[var(--accent-redstone)] bg-[var(--accent-redstone-soft)] font-medium'
                      : 'border-[var(--border-hairline)] bg-[var(--surface-elevated)] hover:border-[var(--border-strong)]'
                  }`}
                >
                  <span
                    className="h-2.5 w-2.5 rounded-xs border border-black/15"
                    style={{ background: item.swatch }}
                  />
                  <span>{item.short}</span>
                  <span className="font-mono-num text-[9px] text-[var(--ink-muted)]">{idx + 1}</span>
                </button>
              );
            })}
            <button
              type="button"
              onClick={() => {
                setShowAllBlocks((s) => !s);
                setShowChipLibrary(false);
              }}
              className="rounded-lg border border-[var(--border-hairline)] bg-[var(--surface-inset)] px-2 py-1 text-xs font-medium text-[var(--ink-secondary)] hover:text-[var(--ink-primary)]"
            >
              {showAllBlocks ? '收起' : `更多 (${BLOCK_PALETTE.length})`}
            </button>
          </div>

          {/* 封装芯片快捷库 + 分类抽屉入口 */}
          {viewState && viewState.modules.length > 0 && (
            <>
              <div className="h-5 w-px bg-[var(--border-hairline)]" />
              <div className="flex items-center gap-1">
                {quickChips.map((mod) => {
                  const active =
                    mode === 'build' && placement.kind === 'chip' && placement.module.id === mod.id;
                  return (
                    <button
                      key={mod.id}
                      type="button"
                      onClick={() => {
                        setPlacement({ kind: 'chip', module: mod });
                        setMode('build');
                        setShowChipLibrary(false);
                      }}
                      title={`${mod.name} · ${formatChipPinsCompact(mod)}`}
                      className={`flex items-center gap-1 rounded-lg border px-2 py-1 text-xs transition ${
                        active
                          ? 'border-[var(--accent-copper)] bg-[var(--accent-copper)] font-medium text-white'
                          : 'border-[var(--accent-copper)]/40 bg-[var(--accent-copper-soft)] text-[var(--accent-copper)] hover:border-[var(--accent-copper)]'
                      }`}
                    >
                      <Cpu className="h-3 w-3" />
                      <span>{getChipShortName(mod)}</span>
                    </button>
                  );
                })}
                <button
                  type="button"
                  onClick={() => {
                    setShowChipLibrary((s) => !s);
                    setShowAllBlocks(false);
                  }}
                  className={`flex items-center gap-1 rounded-lg border px-2.5 py-1 text-xs font-medium transition ${
                    showChipLibrary
                      ? 'border-[var(--accent-copper)] bg-[var(--accent-copper)] text-white'
                      : 'border-[var(--accent-copper)]/50 bg-[var(--surface-elevated)] text-[var(--accent-copper)] hover:bg-[var(--accent-copper-soft)]'
                  }`}
                >
                  <Cpu className="h-3.5 w-3.5" />
                  {showChipLibrary ? '收起芯片库' : `芯片库 (${viewState.modules.length})`}
                </button>
              </div>
            </>
          )}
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
          <div className="rounded-full bg-[var(--ink-primary)] px-4 py-1.5 text-xs font-medium text-[#f7f4ee] shadow-lg">
            {toast}
          </div>
        </div>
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
