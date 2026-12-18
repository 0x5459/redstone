import React from 'react';
import { Check, Compass, X } from 'lucide-react';
import type { PresetInfo } from '../types';
import { drawChipIcon, getBlockIconUrl } from '../voxelIcons';

interface WorldVisualMeta {
  tag: string;
  group: 'play' | 'lab';
  iconId: string;
  isChipIcon?: boolean;
  accent: string;
}

const WORLD_META: Record<string, WorldVisualMeta> = {
  arcade_cyclone: {
    tag: '街机小游戏',
    group: 'play',
    iconId: 'target',
    accent: '#c8281e',
  },
  music_box: {
    tag: '音乐编曲',
    group: 'play',
    iconId: 'noteblock',
    accent: '#cc7d18',
  },
  adder8: {
    tag: '多层嵌套',
    group: 'play',
    iconId: 'chip',
    isChipIcon: true,
    accent: '#226b5a',
  },
  chip_lab: {
    tag: '芯片图鉴',
    group: 'lab',
    iconId: 'copper_bulb',
    accent: '#226b5a',
  },
  mechanical: {
    tag: '机械红石',
    group: 'lab',
    iconId: 'sticky_piston',
    accent: '#5d9e38',
  },
  sorter: {
    tag: '物流仓库',
    group: 'lab',
    iconId: 'hopper',
    accent: '#59636b',
  },
  sandbox: {
    tag: '自由沙盒',
    group: 'lab',
    iconId: 'wire',
    accent: '#8c6943',
  },
};

export function getWorldIconUrl(presetId: string): string {
  const meta = WORLD_META[presetId];
  if (!meta) return drawChipIcon('#226b5a');
  if (meta.isChipIcon) return drawChipIcon(meta.accent);
  return getBlockIconUrl(meta.iconId);
}

interface WorldPickerModalProps {
  presets: PresetInfo[];
  activePreset: string;
  onSelect: (presetId: string) => void;
  onClose: () => void;
}

export const WorldPickerModal: React.FC<WorldPickerModalProps> = ({
  presets,
  activePreset,
  onSelect,
  onClose,
}) => {
  const playWorlds = presets.filter((p) => (WORLD_META[p.id]?.group ?? 'lab') === 'play');
  const labWorlds = presets.filter((p) => (WORLD_META[p.id]?.group ?? 'lab') === 'lab');

  const renderCard = (preset: PresetInfo) => {
    const meta = WORLD_META[preset.id] ?? {
      tag: '工坊世界',
      group: 'lab',
      iconId: 'solid',
      accent: '#226b5a',
    };
    const active = activePreset === preset.id;
    return (
      <button
        key={preset.id}
        type="button"
        onClick={() => {
          onSelect(preset.id);
          onClose();
        }}
        className={`group flex items-start gap-3 rounded-xl border-2 p-3 text-left transition ${
          active
            ? 'border-[var(--accent-copper)] bg-[var(--accent-copper-soft)] shadow-[0_3px_0_var(--accent-copper-lip)]'
            : 'border-[var(--border-hairline)] bg-[var(--surface-elevated)] shadow-[0_3px_0_var(--border-lip)] hover:border-[var(--border-strong)] active:translate-y-[2px]'
        }`}
      >
        <div className="flex h-12 w-12 shrink-0 items-center justify-center rounded-lg border-2 border-[var(--border-hairline)] bg-[var(--surface-inset)]">
          <img
            src={getWorldIconUrl(preset.id)}
            alt={preset.title}
            className="pixel-art h-9 w-9"
          />
        </div>
        <div className="min-w-0 flex-1 space-y-1">
          <div className="flex items-center justify-between gap-2">
            <span className="truncate text-sm font-semibold text-[var(--ink-primary)]">
              {preset.title}
            </span>
            <span
              className="shrink-0 rounded-md px-1.5 py-0.5 text-[10px] font-semibold text-white"
              style={{ background: meta.accent }}
            >
              {meta.tag}
            </span>
          </div>
          <p className="line-clamp-2 text-xs leading-snug text-[var(--ink-secondary)]">
            {preset.subtitle}
          </p>
          {active && (
            <div className="flex items-center gap-1 text-[11px] font-semibold text-[var(--accent-copper)]">
              <Check className="h-3.5 w-3.5" />
              当前所在世界
            </div>
          )}
        </div>
      </button>
    );
  };

  return (
    <div
      className="fixed inset-0 z-40 flex items-center justify-center bg-[#14232d]/45 p-4"
      onClick={onClose}
    >
      <div
        className="game-panel w-full max-w-2xl rounded-2xl p-5 space-y-4 max-h-[86vh] flex flex-col"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b-2 border-[var(--border-hairline)] pb-3">
          <div className="flex items-center gap-2.5">
            <div className="flex h-9 w-9 items-center justify-center rounded-xl border-2 border-[#195345] bg-[var(--accent-copper)] text-white shadow-[0_2px_0_var(--accent-copper-lip)]">
              <Compass className="h-5 w-5" />
            </div>
            <div>
              <h2 className="text-base font-semibold leading-tight text-[var(--ink-primary)]">
                选择红石浮空工坊
              </h2>
              <p className="text-xs text-[var(--ink-secondary)]">
                全套 19 款标准封装芯片在每个世界中通用，随时可双击任意芯片钻入内部
              </p>
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="game-btn game-btn-stone rounded-xl p-1.5"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="overflow-y-auto space-y-4 pr-1">
          <div className="space-y-2">
            <div className="text-xs font-semibold text-[var(--ink-secondary)]">互动游乐作品</div>
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
              {playWorlds.map(renderCard)}
            </div>
          </div>

          <div className="space-y-2">
            <div className="text-xs font-semibold text-[var(--ink-secondary)]">实验室与自由沙盒</div>
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
              {labWorlds.map(renderCard)}
            </div>
          </div>
        </div>
      </div>
    </div>
  );
};
