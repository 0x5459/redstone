import React, { useMemo, useState } from 'react';
import { Cpu, X } from 'lucide-react';
import type { Dir, ModuleSummaryView } from '../types';
import { drawChipIcon } from '../voxelIcons';

export type ChipCategory = 'custom' | 'logic' | 'timing' | 'arith' | 'logistics';

export interface BuiltinChipMeta {
  category: Exclude<ChipCategory, 'custom'>;
  shortName: string;
  summary: string;
}

export const BUILTIN_CHIP_META: Record<string, BuiltinChipMeta> = {
  // 1. 基础逻辑门
  not_gate: {
    category: 'logic',
    shortName: '非门 NOT',
    summary: '信号反相器（红石火把经典反相）',
  },
  and_gate: {
    category: 'logic',
    shortName: '与门 AND',
    summary: '双输入同高才输出高电平',
  },
  or_gate: {
    category: 'logic',
    shortName: '或门 OR',
    summary: '任一输入高电平即输出，双路防串扰',
  },
  nand_gate: {
    category: 'logic',
    shortName: '与非门 NAND',
    summary: '双输入同高时熄灭，逻辑完备门',
  },
  xor_gate: {
    category: 'logic',
    shortName: '异或门 XOR',
    summary: '两输入不同时输出，无跨线减法比较器实现',
  },
  // 2. 时序、锁存与脉冲
  t_flip_flop: {
    category: 'timing',
    shortName: 'T 触发器',
    summary: '每次上升沿翻转输出（铜灯 1.21 实现）',
  },
  sr_latch: {
    category: 'timing',
    shortName: 'RS 锁存器',
    summary: 'S 置位 / R 复位，掉电前保持 Q 与 QN',
  },
  d_latch: {
    category: 'timing',
    shortName: 'D 锁存器',
    summary: 'EN=1 写入 D，EN=0 中继器侧锁保持 1bit',
  },
  rising_edge: {
    category: 'timing',
    shortName: '上升沿脉冲',
    summary: '仅在输入上升沿输出 4gt 干净短脉冲',
  },
  pulse_extender: {
    category: 'timing',
    shortName: '脉冲延长器',
    summary: '双比较器衰减环，短脉冲延展为 ~1.5s 高电平',
  },
  clock_gen: {
    category: 'timing',
    shortName: '可控时钟',
    summary: 'EN=1 输出稳定方波（不烧毁），EN=0 静默休眠',
  },
  sequencer_8: {
    category: 'timing',
    shortName: '8步步进器',
    summary: '8 路单热环形跑马核心，EN=0 同步侧锁原位冻结',
  },
  seq_node: {
    category: 'timing',
    shortName: '音序节点',
    summary: '可平铺编曲矩阵节点：0 刻传拍 + 顶拉杆 + 水平总线',
  },
  // 3. 算术、路由与计数
  mux_2to1: {
    category: 'arith',
    shortName: '2选1选择器',
    summary: 'SEL 切换 A/B 通道，支持 0..15 模拟强度零衰减',
  },
  half_adder: {
    category: 'arith',
    shortName: '半加器 HA',
    summary: '1 位二进制加法，输出本位和 S 与进位 C',
  },
  full_adder: {
    category: 'arith',
    shortName: '全加器 FA',
    summary: '双半加器嵌套封装，贴面直连即可组成 N 位加法器',
  },
  counter_4bit: {
    category: 'arith',
    shortName: '4位计数器',
    summary: '0..15 递增计数，COUT 贴面级联可扩 8 位',
  },
  // 4. 物流与自动化
  sorter_slice: {
    category: 'logistics',
    shortName: '物品分类芯片',
    summary: 'ImpulseSV 溢出防串扰分类单元（物品引脚）',
  },
  auto_dropper: {
    category: 'logistics',
    shortName: '自动投掷器',
    summary: '有货自动高频喷射不卡满箱，带计数脉冲',
  },
};

const CATEGORY_TABS: Array<{ id: 'all' | ChipCategory; label: string }> = [
  { id: 'all', label: '全部' },
  { id: 'custom', label: '自定义' },
  { id: 'logic', label: '逻辑门' },
  { id: 'timing', label: '时序记忆' },
  { id: 'arith', label: '算术计数' },
  { id: 'logistics', label: '物流自动' },
];

const DIR_CN_SHORT: Record<Dir, string> = {
  North: '北',
  South: '南',
  East: '东',
  West: '西',
  Up: '顶',
  Down: '底',
};

export function getChipCategory(mod: ModuleSummaryView): ChipCategory {
  return BUILTIN_CHIP_META[mod.id]?.category ?? 'custom';
}

export function getChipShortName(mod: ModuleSummaryView): string {
  return BUILTIN_CHIP_META[mod.id]?.shortName ?? mod.name.split(' ')[0];
}

export function formatChipPinsCompact(mod: ModuleSummaryView): string {
  return mod.ports.map((p) => `${DIR_CN_SHORT[p.outer_face]}:${p.name}`).join(' · ');
}

interface ChipLibraryDrawerProps {
  modules: ModuleSummaryView[];
  activeModuleId: string | null;
  onSelect: (mod: ModuleSummaryView) => void;
  onClose: () => void;
}

export const ChipLibraryDrawer: React.FC<ChipLibraryDrawerProps> = ({
  modules,
  activeModuleId,
  onSelect,
  onClose,
}) => {
  const [activeTab, setActiveTab] = useState<'all' | ChipCategory>('all');

  const sortedModules = useMemo(() => {
    const order: Record<ChipCategory, number> = {
      custom: 0,
      logic: 1,
      timing: 2,
      arith: 3,
      logistics: 4,
    };
    const builtinOrder = Object.keys(BUILTIN_CHIP_META);
    return [...modules].sort((a, b) => {
      const ca = order[getChipCategory(a)];
      const cb = order[getChipCategory(b)];
      if (ca !== cb) return ca - cb;
      const ia = builtinOrder.indexOf(a.id);
      const ib = builtinOrder.indexOf(b.id);
      if (ia !== -1 && ib !== -1) return ia - ib;
      return a.name.localeCompare(b.name);
    });
  }, [modules]);

  const hasCustom = useMemo(
    () => sortedModules.some((m) => getChipCategory(m) === 'custom'),
    [sortedModules],
  );

  const visibleModules = useMemo(() => {
    if (activeTab === 'all') return sortedModules;
    return sortedModules.filter((m) => getChipCategory(m) === activeTab);
  }, [sortedModules, activeTab]);

  return (
    <div className="pointer-events-auto game-panel w-[min(94vw,54rem)] rounded-2xl p-3.5 space-y-3">
      <div className="flex flex-wrap items-center justify-between gap-2 border-b-2 border-[var(--border-hairline)] pb-2.5">
        <div className="flex items-center gap-2">
          <span className="inline-flex items-center gap-1.5 rounded-lg border-2 border-[#195345] bg-[var(--accent-copper)] px-2.5 py-0.5 text-xs font-semibold text-white shadow-[0_2px_0_var(--accent-copper-lip)]">
            <Cpu className="h-3.5 w-3.5" />
            芯片背包 ({modules.length})
          </span>
          <div className="flex flex-wrap gap-1 text-[11px]">
            {CATEGORY_TABS.filter((t) => t.id !== 'custom' || hasCustom).map((tab) => {
              const count =
                tab.id === 'all'
                  ? sortedModules.length
                  : sortedModules.filter((m) => getChipCategory(m) === tab.id).length;
              const selected = activeTab === tab.id;
              return (
                <button
                  key={tab.id}
                  type="button"
                  onClick={() => setActiveTab(tab.id)}
                  className={`rounded-lg border px-2 py-0.5 font-semibold transition ${
                    selected
                      ? 'border-[#195345] bg-[var(--accent-copper)] text-white'
                      : 'border-[var(--border-hairline)] bg-[var(--surface-inset)] text-[var(--ink-secondary)] hover:text-[var(--ink-primary)]'
                  }`}
                >
                  {tab.label} ({count})
                </button>
              );
            })}
          </div>
        </div>

        <button
          type="button"
          onClick={onClose}
          className="game-btn game-btn-stone rounded-lg p-1"
          title="收起芯片背包"
        >
          <X className="h-4 w-4" />
        </button>
      </div>

      <div className="grid max-h-64 grid-cols-2 sm:grid-cols-3 md:grid-cols-4 gap-2 overflow-y-auto pr-1">
        {visibleModules.map((mod) => {
          const meta = BUILTIN_CHIP_META[mod.id];
          const isCustom = !meta;
          const active = activeModuleId === mod.id;
          const chipThumb = drawChipIcon(isCustom ? '#c97d1c' : '#246f5d');
          return (
            <button
              key={mod.id}
              type="button"
              onClick={() => onSelect(mod)}
              className={`flex flex-col justify-between gap-1.5 rounded-xl border-2 p-2.5 text-left transition ${
                active
                  ? 'border-[var(--accent-copper)] bg-[var(--accent-copper-soft)] shadow-[0_2px_0_var(--accent-copper-lip)]'
                  : 'border-[var(--border-hairline)] bg-[var(--surface-elevated)] shadow-[0_2px_0_var(--border-lip)] hover:border-[var(--accent-copper)]/70 active:translate-y-[1px]'
              }`}
            >
              <div className="space-y-1">
                <div className="flex items-center justify-between gap-1.5">
                  <span className="flex items-center gap-1.5 truncate text-xs font-semibold text-[var(--ink-primary)]">
                    <img src={chipThumb} alt="" className="pixel-art h-6 w-6 shrink-0" />
                    <span className="truncate">{getChipShortName(mod)}</span>
                  </span>
                  <span className="font-mono-num shrink-0 rounded bg-[var(--surface-inset)] px-1 py-0.5 text-[10px] font-medium text-[var(--ink-muted)]">
                    {mod.shell_size.join('×')}
                  </span>
                </div>
                <p className="line-clamp-2 text-[11px] leading-snug text-[var(--ink-secondary)]">
                  {meta?.summary ?? '玩家封装的自定义 3D 红石子世界芯片'}
                </p>
              </div>

              <div className="flex flex-wrap gap-1 pt-0.5">
                {mod.ports.map((p) => {
                  const badgeStyle =
                    p.kind === 'Item'
                      ? 'bg-[#f6ecd9] text-[#9b6114]'
                      : p.dir === 'Input'
                        ? 'bg-[var(--accent-copper-soft)] text-[var(--accent-copper)]'
                        : p.dir === 'Output'
                          ? 'bg-[var(--accent-redstone-soft)] text-[var(--accent-redstone)]'
                          : 'bg-[#ede9fe] text-[#6d28d9]';
                  return (
                    <span
                      key={p.id}
                      className={`font-mono-num rounded px-1 py-0.5 text-[10px] font-medium ${badgeStyle}`}
                    >
                      {DIR_CN_SHORT[p.outer_face]}:{p.name}
                    </span>
                  );
                })}
              </div>
            </button>
          );
        })}
      </div>
    </div>
  );
};
