import React, { useEffect, useState } from 'react';
import { Check, Copy, Download, Link2, Share2, Upload, X } from 'lucide-react';
import { decodeShareCode, encodeShareCode } from '../share';
import type { ModuleSummaryView } from '../types';

interface ShareModalProps {
  modules: ModuleSummaryView[];
  initialModuleId?: string | null;
  getProjectJson: () => string;
  getModuleBundleJson: (moduleId: string) => string;
  onImportProjectJson: (json: string) => void;
  onImportModuleBundleJson: (json: string, overwrite: boolean) => void;
  onClose: () => void;
}

export const ShareModal: React.FC<ShareModalProps> = ({
  modules,
  initialModuleId,
  getProjectJson,
  getModuleBundleJson,
  onImportProjectJson,
  onImportModuleBundleJson,
  onClose,
}) => {
  const [tab, setTab] = useState<'export' | 'import'>('export');
  const [exportScope, setExportScope] = useState<'project' | 'module'>(
    initialModuleId ? 'module' : 'project',
  );
  const [selectedModule, setSelectedModule] = useState<string>(
    initialModuleId ?? modules[0]?.id ?? '',
  );
  const [shareCode, setShareCode] = useState('');
  const [copied, setCopied] = useState<'code' | 'link' | null>(null);
  const [importInput, setImportInput] = useState('');
  const [overwrite, setOverwrite] = useState(true);
  const [statusMsg, setStatusMsg] = useState<{ ok: boolean; text: string } | null>(null);

  useEffect(() => {
    let active = true;
    const generate = async () => {
      try {
        const json =
          exportScope === 'project'
            ? getProjectJson()
            : selectedModule
              ? getModuleBundleJson(selectedModule)
              : '';
        if (!json) {
          if (active) setShareCode('');
          return;
        }
        const code = await encodeShareCode(exportScope, json);
        if (active) setShareCode(code);
      } catch (err) {
        if (active) setShareCode(`导出失败: ${String(err)}`);
      }
    };
    void generate();
    return () => {
      active = false;
    };
  }, [exportScope, selectedModule, getProjectJson, getModuleBundleJson]);

  const copyText = async (text: string, kind: 'code' | 'link') => {
    await navigator.clipboard.writeText(text);
    setCopied(kind);
    setTimeout(() => setCopied(null), 1600);
  };

  const handleImport = async () => {
    setStatusMsg(null);
    try {
      const decoded = await decodeShareCode(importInput);
      if (decoded.kind === 'project') {
        onImportProjectJson(decoded.json);
        setStatusMsg({ ok: true, text: '整图项目蓝图已载入当前工作台。' });
      } else {
        onImportModuleBundleJson(decoded.json, overwrite);
        setStatusMsg({ ok: true, text: '模块分享包（含全部子依赖）已导入底部芯片栏。' });
      }
    } catch (err) {
      setStatusMsg({ ok: false, text: String(err) });
    }
  };

  const shareUrl =
    typeof window !== 'undefined' && shareCode.startsWith('RSP1:')
      ? `${window.location.origin}${window.location.pathname}#bp=${shareCode}`
      : '';

  return (
    <div className="fixed inset-0 z-40 flex items-center justify-center bg-black/25 backdrop-blur-[2px] p-4">
      <div className="panel-card w-full max-w-xl rounded-xl p-5 text-[var(--ink-primary)] space-y-4">
        <div className="flex items-center justify-between border-b border-[var(--border-hairline)] pb-3">
          <div className="flex items-center gap-2.5">
            <div className="flex h-8 w-8 items-center justify-center rounded-lg bg-[var(--accent-copper-soft)] text-[var(--accent-copper)]">
              <Share2 className="h-4 w-4" />
            </div>
            <div>
              <h2 className="text-base font-semibold leading-tight">蓝图分享与模块导入</h2>
              <p className="text-xs text-[var(--ink-secondary)]">
                支持整图项目（RSP1）或单个封装模块含递归依赖（RSM1）一键复制分享
              </p>
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg p-1.5 text-[var(--ink-secondary)] hover:bg-[var(--surface-inset)]"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="flex gap-1 rounded-lg bg-[var(--surface-inset)] p-1 text-xs font-medium">
          <button
            type="button"
            onClick={() => setTab('export')}
            className={`flex flex-1 items-center justify-center gap-1.5 rounded-md py-1.5 transition ${
              tab === 'export'
                ? 'bg-[var(--surface-elevated)] text-[var(--ink-primary)] shadow-xs'
                : 'text-[var(--ink-secondary)]'
            }`}
          >
            <Download className="h-3.5 w-3.5" />
            导出分享码
          </button>
          <button
            type="button"
            onClick={() => setTab('import')}
            className={`flex flex-1 items-center justify-center gap-1.5 rounded-md py-1.5 transition ${
              tab === 'import'
                ? 'bg-[var(--surface-elevated)] text-[var(--ink-primary)] shadow-xs'
                : 'text-[var(--ink-secondary)]'
            }`}
          >
            <Upload className="h-3.5 w-3.5" />
            粘贴导入
          </button>
        </div>

        {tab === 'export' ? (
          <div className="space-y-3">
            <div className="flex items-center gap-2 text-xs">
              <label className="flex items-center gap-1.5 cursor-pointer">
                <input
                  type="radio"
                  checked={exportScope === 'project'}
                  onChange={() => setExportScope('project')}
                />
                整个红石项目
              </label>
              <label className="flex items-center gap-1.5 cursor-pointer">
                <input
                  type="radio"
                  checked={exportScope === 'module'}
                  disabled={modules.length === 0}
                  onChange={() => setExportScope('module')}
                />
                单个封装模块包（自动附带子依赖）
              </label>
            </div>

            {exportScope === 'module' && (
              <select
                value={selectedModule}
                onChange={(e) => setSelectedModule(e.target.value)}
                className="w-full rounded-lg border border-[var(--border-hairline)] bg-[var(--surface-elevated)] px-2.5 py-1.5 text-sm"
              >
                {modules.map((m) => (
                  <option key={m.id} value={m.id}>
                    {m.name} ({m.id}) · {m.shell_size.join('×')}
                  </option>
                ))}
              </select>
            )}

            <textarea
              readOnly
              value={shareCode}
              rows={5}
              className="selectable-text font-mono-num w-full rounded-lg border border-[var(--border-hairline)] bg-[var(--surface-elevated)] p-2.5 text-xs leading-relaxed outline-none"
            />

            <div className="flex flex-wrap items-center justify-between gap-2">
              <span className="font-mono-num text-[11px] text-[var(--ink-muted)]">
                压缩后长度：{shareCode.length} 字符
              </span>
              <div className="flex gap-2">
                {shareUrl && (
                  <button
                    type="button"
                    onClick={() => void copyText(shareUrl, 'link')}
                    className="flex items-center gap-1.5 rounded-lg border border-[var(--border-hairline)] bg-[var(--surface-elevated)] px-3 py-1.5 text-xs font-medium hover:border-[var(--accent-copper)]"
                  >
                    {copied === 'link' ? <Check className="h-3.5 w-3.5 text-[var(--accent-copper)]" /> : <Link2 className="h-3.5 w-3.5" />}
                    {copied === 'link' ? '已复制分享链接' : '复制网页直达链接'}
                  </button>
                )}
                <button
                  type="button"
                  onClick={() => void copyText(shareCode, 'code')}
                  className="flex items-center gap-1.5 rounded-lg bg-[var(--accent-copper)] px-3.5 py-1.5 text-xs font-medium text-white hover:opacity-95"
                >
                  {copied === 'code' ? <Check className="h-3.5 w-3.5" /> : <Copy className="h-3.5 w-3.5" />}
                  {copied === 'code' ? '已复制分享码' : '复制蓝图分享码'}
                </button>
              </div>
            </div>
          </div>
        ) : (
          <div className="space-y-3">
            <textarea
              value={importInput}
              onChange={(e) => setImportInput(e.target.value)}
              rows={5}
              placeholder="在此粘贴 RSP1:... 整图分享码、RSM1:... 模块分享码，或原始项目 JSON"
              className="selectable-text font-mono-num w-full rounded-lg border border-[var(--border-hairline)] bg-[var(--surface-elevated)] p-2.5 text-xs outline-none focus:border-[var(--accent-copper)]"
            />
            <div className="flex items-center justify-between">
              <label className="flex items-center gap-1.5 text-xs text-[var(--ink-secondary)]">
                <input
                  type="checkbox"
                  checked={overwrite}
                  onChange={(e) => setOverwrite(e.target.checked)}
                />
                同名模块存在时允许覆盖更新
              </label>
              <button
                type="button"
                onClick={() => void handleImport()}
                disabled={!importInput.trim()}
                className="rounded-lg bg-[var(--accent-copper)] px-4 py-1.5 text-xs font-medium text-white disabled:opacity-40"
              >
                立即导入
              </button>
            </div>
            {statusMsg && (
              <div
                className={`rounded-lg px-3 py-2 text-xs ${
                  statusMsg.ok
                    ? 'bg-[var(--accent-copper-soft)] text-[var(--accent-copper)]'
                    : 'bg-[var(--accent-redstone-soft)] text-[var(--accent-redstone)]'
                }`}
              >
                {statusMsg.text}
              </div>
            )}
          </div>
        )}
      </div>
    </div>
  );
};
