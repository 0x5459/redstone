/**
 * 程序化 48×48 像素体素缩略图生成器：
 * 为热键栏方块、背包面板、芯片包与世界关卡卡片绘制带顶面/左面/右面三向明暗的立体体素小图标。
 */

const iconCache = new Map<string, string>();

function makeCanvas(draw: (ctx: CanvasRenderingContext2D) => void): string {
  const c = document.createElement('canvas');
  c.width = 48;
  c.height = 48;
  const ctx = c.getContext('2d')!;
  ctx.imageSmoothingEnabled = false;
  draw(ctx);
  return c.toDataURL('image/png');
}

/** 绘制标准 3 面体素等轴立方体（支持全高或半砖高度） */
function drawIsoCube(
  ctx: CanvasRenderingContext2D,
  top: string,
  left: string,
  right: string,
  outline = '#2f2922',
  heightScale = 1,
  topDetail?: (ctx: CanvasRenderingContext2D) => void,
) {
  const cx = 24;
  const topY = heightScale < 1 ? 15 : 8;
  const rx = 16;
  const ry = 8;
  const h = Math.round(18 * heightScale);

  // 顶面
  ctx.beginPath();
  ctx.moveTo(cx, topY);
  ctx.lineTo(cx + rx, topY + ry);
  ctx.lineTo(cx, topY + ry * 2);
  ctx.lineTo(cx - rx, topY + ry);
  ctx.closePath();
  ctx.fillStyle = top;
  ctx.fill();

  // 左面
  ctx.beginPath();
  ctx.moveTo(cx - rx, topY + ry);
  ctx.lineTo(cx, topY + ry * 2);
  ctx.lineTo(cx, topY + ry * 2 + h);
  ctx.lineTo(cx - rx, topY + ry + h);
  ctx.closePath();
  ctx.fillStyle = left;
  ctx.fill();

  // 右面
  ctx.beginPath();
  ctx.moveTo(cx + rx, topY + ry);
  ctx.lineTo(cx, topY + ry * 2);
  ctx.lineTo(cx, topY + ry * 2 + h);
  ctx.lineTo(cx + rx, topY + ry + h);
  ctx.closePath();
  ctx.fillStyle = right;
  ctx.fill();

  if (topDetail) topDetail(ctx);

  // 外轮廓描边
  ctx.strokeStyle = outline;
  ctx.lineWidth = 2;
  ctx.lineJoin = 'round';
  ctx.beginPath();
  ctx.moveTo(cx, topY);
  ctx.lineTo(cx + rx, topY + ry);
  ctx.lineTo(cx + rx, topY + ry + h);
  ctx.lineTo(cx, topY + ry * 2 + h);
  ctx.lineTo(cx - rx, topY + ry + h);
  ctx.lineTo(cx - rx, topY + ry);
  ctx.closePath();
  ctx.stroke();

  // 内部高光棱线
  ctx.strokeStyle = 'rgba(255,255,255,0.22)';
  ctx.lineWidth = 1.5;
  ctx.beginPath();
  ctx.moveTo(cx - rx + 1, topY + ry);
  ctx.lineTo(cx, topY + ry * 2);
  ctx.lineTo(cx + rx - 1, topY + ry);
  ctx.moveTo(cx, topY + ry * 2);
  ctx.lineTo(cx, topY + ry * 2 + h - 1);
  ctx.stroke();
}

function drawRedstoneDust(ctx: CanvasRenderingContext2D) {
  const dots: Array<[number, number, number, string]> = [
    [24, 24, 6, '#e63327'],
    [13, 24, 4, '#c8281e'],
    [35, 24, 4, '#c8281e'],
    [24, 14, 4, '#c8281e'],
    [24, 34, 4, '#c8281e'],
    [18, 19, 3, '#ff6d5e'],
    [30, 29, 3, '#ff6d5e'],
    [18, 29, 3, '#9c1710'],
    [30, 19, 3, '#9c1710'],
  ];
  for (const [x, y, r, col] of dots) {
    ctx.fillStyle = '#5e110c';
    ctx.fillRect(x - r - 1, y - r - 1, r * 2 + 2, r * 2 + 2);
    ctx.fillStyle = col;
    ctx.fillRect(x - r, y - r, r * 2, r * 2);
  }
  ctx.fillStyle = '#ffb3a7';
  ctx.fillRect(22, 22, 4, 4);
}

function drawTorch(ctx: CanvasRenderingContext2D, wall: boolean) {
  ctx.save();
  if (wall) {
    ctx.translate(26, 36);
    ctx.rotate(-0.34);
    ctx.translate(-24, -36);
  }
  // 木棍
  ctx.fillStyle = '#47301b';
  ctx.fillRect(20, 18, 8, 22);
  ctx.fillStyle = '#996d44';
  ctx.fillRect(21, 19, 6, 20);
  // 火把红石头部
  ctx.fillStyle = '#66120c';
  ctx.fillRect(17, 9, 14, 12);
  ctx.fillStyle = '#e8382a';
  ctx.fillRect(19, 11, 10, 8);
  ctx.fillStyle = '#ffb499';
  ctx.fillRect(21, 12, 4, 4);
  ctx.restore();
}

function drawRepeater(ctx: CanvasRenderingContext2D) {
  drawIsoCube(ctx, '#cfc9be', '#b2aba0', '#969086', '#3d3730', 0.32);
  // 两根红石小火把
  for (const [tx, ty] of [
    [18, 15],
    [30, 19],
  ]) {
    ctx.fillStyle = '#5c120d';
    ctx.fillRect(tx - 3, ty - 7, 6, 10);
    ctx.fillStyle = '#eb3b2d';
    ctx.fillRect(tx - 2, ty - 6, 4, 5);
    ctx.fillStyle = '#ffb39c';
    ctx.fillRect(tx - 1, ty - 5, 2, 2);
  }
  // 中央红石槽
  ctx.strokeStyle = '#c8281e';
  ctx.lineWidth = 2.5;
  ctx.beginPath();
  ctx.moveTo(18, 22);
  ctx.lineTo(30, 25);
  ctx.stroke();
}

function drawComparator(ctx: CanvasRenderingContext2D) {
  drawIsoCube(ctx, '#cfc9be', '#b2aba0', '#969086', '#3d3730', 0.32);
  for (const [tx, ty, lit] of [
    [15, 20, true],
    [25, 25, true],
    [30, 14, false],
  ] as const) {
    ctx.fillStyle = '#4f1410';
    ctx.fillRect(tx - 3, ty - 7, 6, 9);
    ctx.fillStyle = lit ? '#eb3b2d' : '#732924';
    ctx.fillRect(tx - 2, ty - 6, 4, 5);
  }
}

function drawLever(ctx: CanvasRenderingContext2D) {
  drawIsoCube(ctx, '#bdb7ac', '#9c968b', '#7d786f', '#38332d', 0.34);
  ctx.strokeStyle = '#3d2817';
  ctx.lineWidth = 7;
  ctx.lineCap = 'square';
  ctx.beginPath();
  ctx.moveTo(24, 24);
  ctx.lineTo(32, 10);
  ctx.stroke();
  ctx.strokeStyle = '#a87c4f';
  ctx.lineWidth = 4;
  ctx.beginPath();
  ctx.moveTo(24, 24);
  ctx.lineTo(32, 10);
  ctx.stroke();
}

function drawButton(ctx: CanvasRenderingContext2D) {
  ctx.fillStyle = '#524d46';
  ctx.fillRect(10, 19, 28, 14);
  ctx.fillStyle = '#b8b2a6';
  ctx.fillRect(12, 17, 24, 12);
  ctx.fillStyle = '#d9d3c7';
  ctx.fillRect(12, 17, 24, 4);
}

function drawHopper(ctx: CanvasRenderingContext2D) {
  ctx.fillStyle = '#2d2f33';
  ctx.fillRect(7, 10, 34, 11);
  ctx.fillRect(14, 20, 20, 9);
  ctx.fillRect(19, 28, 10, 10);
  ctx.fillStyle = '#6c7075';
  ctx.fillRect(9, 12, 30, 7);
  ctx.fillRect(16, 21, 16, 6);
  ctx.fillRect(21, 29, 6, 7);
  ctx.fillStyle = '#474a4f';
  ctx.fillRect(12, 13, 24, 4);
}

export function drawChipIcon(accent = '#246f5d'): string {
  const key = `chip:${accent}`;
  const cached = iconCache.get(key);
  if (cached) return cached;
  const url = makeCanvas((ctx) => {
    drawIsoCube(ctx, accent, '#1c5447', '#143d34', '#102923', 0.86, (c) => {
      // 顶部金框与引脚焊点
      c.strokeStyle = '#e5b85c';
      c.lineWidth = 2;
      c.beginPath();
      c.moveTo(24, 13);
      c.lineTo(34, 18);
      c.lineTo(24, 23);
      c.lineTo(14, 18);
      c.closePath();
      c.stroke();
      // 侧面红石引脚焊盘
      c.fillStyle = '#ff5747';
      c.fillRect(13, 27, 4, 4);
      c.fillRect(31, 27, 4, 4);
    });
  });
  iconCache.set(key, url);
  return url;
}

export function getBlockIconUrl(id: string): string {
  const cached = iconCache.get(id);
  if (cached) return cached;

  const url = makeCanvas((ctx) => {
    switch (id) {
      case 'wire':
        drawRedstoneDust(ctx);
        break;
      case 'repeater':
        drawRepeater(ctx);
        break;
      case 'comparator':
        drawComparator(ctx);
        break;
      case 'torch_floor':
        drawTorch(ctx, false);
        break;
      case 'torch_wall':
        drawTorch(ctx, true);
        break;
      case 'lever':
        drawLever(ctx);
        break;
      case 'button':
        drawButton(ctx);
        break;
      case 'lamp':
        drawIsoCube(ctx, '#ffdf85', '#d9a441', '#b07b25', '#4f3314', 1, (c) => {
          c.strokeStyle = '#7a4f1b';
          c.lineWidth = 1.5;
          c.beginPath();
          c.moveTo(16, 12);
          c.lineTo(32, 20);
          c.moveTo(32, 12);
          c.lineTo(16, 20);
          c.stroke();
        });
        break;
      case 'solid':
        drawIsoCube(ctx, '#ded8cd', '#c4bdb0', '#a8a093', '#4a443b');
        break;
      case 'observer':
        drawIsoCube(ctx, '#87837c', '#696660', '#54514c', '#292724', 1, (c) => {
          c.fillStyle = '#f0ece4';
          c.fillRect(13, 24, 4, 4);
          c.fillRect(20, 27, 4, 4);
          c.fillStyle = '#c8281e';
          c.fillRect(30, 26, 4, 4);
        });
        break;
      case 'copper_bulb':
        drawIsoCube(ctx, '#58a38d', '#3e7f6d', '#2b5e50', '#1c3b32', 1, (c) => {
          c.fillStyle = '#ffd978';
          c.fillRect(21, 14, 6, 4);
          c.fillRect(14, 25, 4, 4);
          c.fillRect(30, 25, 4, 4);
        });
        break;
      case 'redstone_block':
        drawIsoCube(ctx, '#e83c2e', '#c4261a', '#961910', '#4d0c07', 1, (c) => {
          c.fillStyle = '#ff8578';
          c.fillRect(21, 13, 6, 3);
        });
        break;
      case 'target':
        drawIsoCube(ctx, '#f2e8d5', '#e0d4be', '#c9bca5', '#523225', 1, (c) => {
          c.strokeStyle = '#c8281e';
          c.lineWidth = 2;
          c.beginPath();
          c.moveTo(24, 12);
          c.lineTo(32, 16);
          c.lineTo(24, 20);
          c.lineTo(16, 16);
          c.closePath();
          c.stroke();
          c.fillStyle = '#c8281e';
          c.fillRect(23, 15, 3, 3);
        });
        break;
      case 'noteblock':
        drawIsoCube(ctx, '#a66d46', '#8a5836', '#6e4326', '#382010', 1, (c) => {
          c.fillStyle = '#ffd166';
          c.fillRect(22, 12, 2, 6);
          c.fillRect(24, 12, 4, 2);
          c.fillRect(20, 16, 3, 2);
        });
        break;
      case 'sticky_piston':
        drawIsoCube(ctx, '#7fd152', '#9e9a92', '#827e77', '#383632', 1, (c) => {
          c.strokeStyle = '#c9a36b';
          c.lineWidth = 2;
          c.beginPath();
          c.moveTo(24, 10);
          c.lineTo(37, 16);
          c.lineTo(24, 22);
          c.lineTo(11, 16);
          c.closePath();
          c.stroke();
        });
        break;
      case 'piston':
        drawIsoCube(ctx, '#d4b078', '#9e9a92', '#827e77', '#383632');
        break;
      case 'slime':
        drawIsoCube(ctx, '#8ee060', '#6ec443', '#52a12d', '#2c5e15');
        break;
      case 'honey':
        drawIsoCube(ctx, '#f7c454', '#e39e29', '#bf7c15', '#6e4406');
        break;
      case 'hopper':
        drawHopper(ctx);
        break;
      case 'chest':
        drawIsoCube(ctx, '#cc954e', '#b37d3b', '#91622a', '#4a2f10', 0.92, (c) => {
          c.fillStyle = '#e8e4dc';
          c.fillRect(15, 25, 3, 5);
        });
        break;
      case 'dropper':
        drawIsoCube(ctx, '#b3afa8', '#99958e', '#7d7a74', '#383632', 1, (c) => {
          c.fillStyle = '#242220';
          c.fillRect(14, 25, 5, 4);
        });
        break;
      case 'glass':
        drawIsoCube(ctx, 'rgba(186,232,245,0.65)', 'rgba(154,210,228,0.55)', 'rgba(128,188,210,0.55)', '#5c93a8', 1, (c) => {
          c.fillStyle = '#ffffff';
          c.fillRect(21, 13, 4, 2);
          c.fillRect(19, 15, 3, 2);
        });
        break;
      case 'slab_top':
        drawIsoCube(ctx, '#ded8cd', '#c4bdb0', '#a8a093', '#4a443b', 0.5);
        break;
      case 'obsidian':
        drawIsoCube(ctx, '#33254d', '#241a38', '#171124', '#0d0914');
        break;
      case 'terracotta':
        drawIsoCube(ctx, '#d98c68', '#c4714d', '#9e5334', '#4d2312', 1, (c) => {
          c.fillStyle = '#336b75';
          c.fillRect(22, 14, 4, 4);
        });
        break;
      default:
        drawIsoCube(ctx, '#d5cfc4', '#b8b1a4', '#9e978a');
    }
  });

  iconCache.set(id, url);
  return url;
}
