/**
 * 网页蓝图分享码编解码工具：
 * 使用浏览器原生 CompressionStream('deflate-raw') + Base64URL，零额外依赖。
 * - `RSP1:<payload>` 表示整图项目分享码
 * - `RSM1:<payload>` 表示单个自包含模块包（含递归子模块依赖）
 */

function toBase64Url(bytes: Uint8Array): string {
  let binary = '';
  const chunk = 0x8000;
  for (let i = 0; i < bytes.length; i += chunk) {
    binary += String.fromCharCode(...bytes.subarray(i, i + chunk));
  }
  return btoa(binary).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/g, '');
}

function fromBase64Url(b64: string): Uint8Array {
  const padded = b64.replace(/-/g, '+').replace(/_/g, '/') + '==='.slice((b64.length + 3) % 4);
  const bin = atob(padded);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) {
    out[i] = bin.charCodeAt(i);
  }
  return out;
}

async function compressRaw(text: string): Promise<Uint8Array> {
  const raw = new TextEncoder().encode(text);
  if (typeof CompressionStream === 'undefined') {
    return raw;
  }
  const stream = new Blob([raw]).stream().pipeThrough(new CompressionStream('deflate-raw'));
  const buf = await new Response(stream).arrayBuffer();
  return new Uint8Array(buf);
}

async function decompressRaw(bytes: Uint8Array): Promise<string> {
  if (typeof DecompressionStream === 'undefined') {
    return new TextDecoder().decode(bytes);
  }
  const copy = new Uint8Array(bytes.byteLength);
  copy.set(bytes);
  const stream = new Blob([copy]).stream().pipeThrough(new DecompressionStream('deflate-raw'));
  const buf = await new Response(stream).arrayBuffer();
  return new TextDecoder().decode(buf);
}

export async function encodeShareCode(kind: 'project' | 'module', json: string): Promise<string> {
  const prefix = kind === 'project' ? 'RSP1:' : 'RSM1:';
  const compressed = await compressRaw(json);
  return prefix + toBase64Url(compressed);
}

export async function decodeShareCode(
  input: string,
): Promise<{ kind: 'project' | 'module'; json: string }> {
  const trimmed = input.trim();
  if (trimmed.startsWith('RSP1:')) {
    const json = await decompressRaw(fromBase64Url(trimmed.slice(5)));
    return { kind: 'project', json };
  }
  if (trimmed.startsWith('RSM1:')) {
    const json = await decompressRaw(fromBase64Url(trimmed.slice(5)));
    return { kind: 'module', json };
  }
  if (trimmed.startsWith('{')) {
    const parsed = JSON.parse(trimmed) as Record<string, unknown>;
    if ('entry_module' in parsed) {
      return { kind: 'module', json: trimmed };
    }
    return { kind: 'project', json: trimmed };
  }
  throw new Error('无法识别的蓝图格式：请输入 RSP1:/RSM1: 分享码或合法 JSON');
}
