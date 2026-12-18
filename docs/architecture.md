# 红石模拟器内核架构与核心数据结构设计文档

本文档定义 3D 我的世界（Minecraft）红石模拟器内核的系统架构、核心数据结构、20Hz 确定性仿真管线、电路封装与跨界传输语义，以及面向未来 UI 的增量观测接口。本文档面向内核开发与后续 UI 接入，范围覆盖纯 Rust 仿真内核与轻量调试 CLI，不包含图形界面实现。

## 1. 设计目标与范围边界

### 1.1 核心目标

1. **高保真 3D 洁净红石仿真**：基于 3D 体素网格，采用 Java 版 20Hz 游戏刻分阶段调度与确定性更新顺序，完整支持强/弱充能、红石粉立交与爬坡、粘性活塞 1 红石刻吐方块、粘液块/蜂蜜块多块推送以及漏斗/投掷器物品流。
2. **一等公民的电路封装能力**：任意 3D 红石电路均可封装为紧凑刚性黑盒芯片，对外暴露 0–15 红石信号引脚与物品流引脚，支持 0 刻零衰减透传、双向总线、多层嵌套、活引用同步与实例初态覆写。
3. **3D 子世界与原生代码模块混插**：用户封装的 3D 模块运行真实独立子世界，同时通过统一模块接口原生支持用 Rust 编写行为级芯片（例如高速 RAM、信号发生器），与 3D 模块无缝互联。
4. **纯计算、跨端可嵌入的 Rust 内核**：核心 Crate 不依赖文件系统与平台 IO，天然兼容 `wasm32` 与 FFI/Tauri，通过蓝图/运行态分离、全量快照与按路径订阅的增量 `Delta` 事件流，为任意技术栈的未来 UI 提供稳定契约。

### 1.2 明确排除的范围（Non-Goals）

- **Java 版历史特性**：刻意不实现准连接（Quasi-Connectivity / BUD）与 0-tick 活塞瞬移。
- **连续实体与流体物理**：不模拟连续 3D 抛物线掉落物物理、水流/冰道运输、铁轨矿车、生物实体及发射器特殊实体行为（放水、射箭、点燃 TNT 等）。
- **子电路静态编译加速**：首版不做类似 Redpiler 的子电路降维编译，但通过统一的 `ChipBackend` 抽象预留扩展接缝。
- **MC 原版投影格式**：首版序列化使用版本化 JSON，`.litematic` 与 `.schem` 作为后续独立 Adapter Crate 扩展。

---

## 2. 系统总体架构与 Workspace 分层

遵循「深模块、窄接口、清晰接缝」原则，产品定位为**网页即玩 + 蓝图分享**的 3D 红石游戏（桌面端未来可通过 Tauri 复用同一套前端）。Workspace 首版拆分为两个 Crate：纯计算核心 `redstone-core` 与轻量调试壳 `redstone-cli`；未来前端阶段在 `crates/` 下平级新增 `redstone-wasm`（`wasm-bindgen` 胶水与可选 `block-mesh-rs` 构面输出）对接 Three.js / React Three Fiber 与 React UI，无需修改 `redstone-core`。

```text
redstone/
├── Cargo.toml                  # Workspace 清单
├── docs/
│   └── architecture.md         # 本设计文档
└── crates/
    ├── redstone-core/          # 纯计算无 IO 核心引擎（wasm32-unknown-unknown 一等目标）
    │   └── src/
    │       ├── math/           # BlockPos, ChunkPos, Dir, Rotation90, Transform
    │       ├── item/           # ItemId, ItemStack, Inventory, 比较器满度算法
    │       ├── block/          # BlockState (<= 8B Copy), BlockKind, 充能与物理属性
    │       ├── world/          # Chunk (8×8×8), ChunkMap, SubWorld, Bounds
    │       ├── module/         # ModuleDef, PortDef, ConfigSlot, NativeModule, Validator
    │       ├── design/         # Project, ModuleLibrary, 可逆 EditAction 与撤销/重做栈
    │       ├── sim/            # Simulation, 4阶段 Tick 管线, 跨界信号求解, 活塞, 漏斗, Snapshot
    │       ├── observe/        # InstancePath, Delta, 音效/粒子反馈事件, Probe, Waveform
    │       └── codec/          # 版本化 JSON & 分享蓝图编码（纯内存，无 fs）
    ├── redstone-cli/           # 轻量调试 CLI（文件读写、加载项目、步进/稳态运行、波形输出）
    └── [规划] redstone-wasm/   # 未来阶段：wasm-bindgen 绑定 + 面向 Three.js 的缓冲输出
```

### 2.0 选定依赖栈（`redstone-core`）

- **序列化与蓝图分享**：`serde`、`serde_json`（版本化 JSON 项目与模块库，后续可叠加压缩 + Base64URL 作为可复制分享的蓝图码）。
- **确定性随机数**：`rand_chacha`（跨原生与 `wasm32` 位级一致，用于投掷器确定性随机选槽）。
- **轻量容器与错误处理**：`thiserror`（结构化校验与仿真错误）、`smallvec`（减少邻域与引脚集合热路径堆分配）。
- **未来前端衔接预留**：核心结构避免平台相关时间戳、线程、文件系统与随机哈希遍历；所有句柄与事件均支持稳定序列化，便于通过 WASM 传递至前端。

### 2.1 核心模块关系图

```mermaid
flowchart TD
    CLI["redstone-cli / 未来 UI (WASM / FFI)"]
    Codec["codec (版本化 JSON)"]
    Design["design (编辑态 Project & ModuleLibrary)"]
    Validator["module::Validator (DAG 环检测 & 端口校验)"]
    Sim["sim::Simulation (运行态引擎)"]
    Arena["SubWorld Arena (扁平子世界池)"]
    Native["NativeModule 池 (Rust 行为芯片)"]
    Solver["跨世界 0-tick 信号求解器 & 物品路由"]
    Observe["observe (按路径 Delta 过滤 & Probe 波形)"]

    CLI --> Codec
    CLI --> Design
    CLI --> Sim
    Codec --> Design
    Design --> Validator
    Validator -->|"instantiate()"| Sim
    Sim --> Arena
    Sim --> Native
    Sim --> Solver
    Solver --> Arena
    Solver --> Native
    Sim --> Observe
    Observe --> CLI
```

### 2.2 关键架构不变量

1. **扁平化子世界 Arena**：所有活跃子世界不采用嵌套 `Box<SubWorld>` 树，而是统一存放在 `Simulation` 的扁平数组 `subworlds: Vec<SubWorld>` 中（`SubWorldId(0)` 恒为顶层主世界）。这种布局消除跨父子边界传递信号与物品时的 Rust 借用冲突，同时便于统一调度与全量序列化。
2. **严格确定性**：仿真热路径禁止遍历随机哈希顺序的 `HashMap`。所有会影响执行结果的集合遍历统一采用确定性顺序（固定 6 邻域顺序、`BTreeMap`、按 `(priority, seq)` 排序的队列，以及按确定性种子派生的伪随机数）。
3. **无静默错误**：任何非法蓝图、循环模块引用、外壳越界或端口破坏均在 `validate()` / `instantiate()` 阶段返回结构化错误，不隐式丢弃方块或静默降级语义。

---

## 3. 核心数据结构设计

### 3.1 空间坐标与几何变换（`math`）

```rust
/// 3D 体素整数坐标（右手系，对齐 MC：+X 东，+Y 上，+Z 南）
#[derive(Copy, Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
pub struct BlockPos {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

/// 8×8×8 Chunk 坐标，使用算术右移 pos.x.div_euclid(8) 保证负坐标正确对齐
#[derive(Copy, Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
pub struct ChunkPos {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

/// 6 向枚举（顺序即固定确定性邻域更新顺序：West, East, Down, Up, North, South）
#[repr(u8)]
#[derive(Copy, Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
pub enum Dir {
    West = 0,  // -X
    East = 1,  // +X
    Down = 2,  // -Y
    Up = 3,    // +Y
    North = 4, // -Z
    South = 5, // +Z
}

#[repr(u8)]
#[derive(Copy, Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
pub enum HorizontalDir {
    North = 0, // -Z
    East = 1,  // +X
    South = 2, // +Z
    West = 3,  // -X
}

/// 芯片摆放变换：先按局部 X 轴镜像，再绕 Y 轴顺时针旋转，最后平移至 origin
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct Transform {
    pub rotation: Rotation90, // R0 | R90 | R180 | R270
    pub mirror_x: bool,
}
```

**旋转与镜像不变量**：对于外壳尺寸为 `(w, h, d)` 的封装芯片，变换仅作用于外壳格位 `(lx, ly, lz)` 与外表面法向 `outer_face` 到父世界 `(parent_pos, parent_face)` 的映射。芯片内部子世界坐标系永不旋转或镜像，确保内部活塞方向、比较器朝向与穿透调试坐标完全不变。

局部坐标变换规则如下（保证变换后包围盒原点仍对齐 `(0, 0, 0)`）：

1. 镜像：`x1 = if mirror_x { w - 1 - lx } else { lx }`，`y1 = ly`，`z1 = lz`；水平方向交换 `East <-> West`。
2. 顺时针绕 Y 轴旋转（俯视从 `+Y` 向下看，`North -> East -> South -> West`）：
   - `R0`: `(x1, y1, z1)`，外框尺寸 `(w, h, d)`
   - `R90`: `(d - 1 - z1, y1, x1)`，外框尺寸 `(d, h, w)`
   - `R180`: `(w - 1 - x1, y1, d - 1 - z1)`，外框尺寸 `(w, h, d)`
   - `R270`: `(z1, y1, w - 1 - x1)`，外框尺寸 `(d, h, w)`
3. 加上父世界 `origin` 得到父世界 `BlockPos`。逆变换用于由父世界 `ChipShell` 坐标 O(1) 反算局部格位 `(lx, ly, lz)`。

### 3.2 紧凑方块状态（`block`）

`Chunk` 内部每个体素存放一个 `Copy` 的 `BlockState`，严格控制体积在 **8 字节以内**（`size_of::<BlockState>() <= 8`），使单个 `8×8×8` Chunk 仅占 `4 KiB`，具备极高缓存局部性。

```rust
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct SubWorldId(pub u32);

#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct InstanceId(pub u32);

#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct PortId(pub u16);

#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum BlockState {
    // 1. 基础与结构方块
    Air,
    Solid,
    Glass,
    Slab { half: SlabHalf }, // Bottom | Top | Double
    Obsidian,
    Slime,
    Honey,
    GlazedTerracotta { facing: HorizontalDir },

    // 2. 红石信号与逻辑方块
    RedstoneWire {
        power: u8,         // 0..=15
        conn_mask: u16,    // 4向 × 2bit (None | Side | Up) + 手动点状切换标记
    },
    RedstoneTorch {
        mount: TorchMount, // Floor | Wall(HorizontalDir)
        lit: bool,
    },
    RedstoneBlock,
    Repeater {
        facing: HorizontalDir, // 输出朝向（输入在反方向）
        delay: u8,             // 1..=4 (对应 2/4/6/8 gt)
        powered: bool,
        locked: bool,
    },
    Comparator {
        facing: HorizontalDir,
        mode: ComparatorMode,  // Compare | Subtract
        output: u8,            // 0..=15，内联存储以 O(1) 读取
    },
    Observer {
        facing: Dir,           // 检测面朝向（输出面在 facing.opposite()）
        powered: bool,
    },
    Target { power: u8 },      // 自动重定向相邻红石粉
    CopperBulb { lit: bool, powered: bool },
    Lever { attach: AttachFace, facing: HorizontalDir, powered: bool },
    Button { kind: ButtonKind, attach: AttachFace, facing: HorizontalDir, powered: bool },
    PressurePlate { kind: PlateKind, power: u8 },
    RedstoneLamp { lit: bool },
    NoteBlock { note: u8, powered: bool },

    // 3. 机械与物品流方块
    Piston { sticky: bool, facing: Dir, extended: bool },
    PistonHead { sticky: bool, facing: Dir },
    MovingPiston,              // 详细运动状态存于 SubWorld.moving_blocks
    Chest { facing: HorizontalDir },
    Barrel { facing: Dir },
    Hopper { facing: HopperDir, enabled: bool },
    Dropper { facing: Dir, triggered: bool },

    // 4. 电路封装专用方块
    RedstonePort { port_id: PortId, power: u8 },       // 子世界内部红石端口锚点
    ItemPort { port_id: PortId, inner_face: Dir },     // 子世界内部物品端口锚点
    ChipShell { instance_id: InstanceId },             // 父世界芯片多方块占位壳
}
```

**附加方块实体（稀疏边表）**：仅在方块需要重状态时分配，不污染常规网格存储：

- `inventories: BTreeMap<BlockPos, Inventory>`：供箱子（27 格）、木桶（27 格）、漏斗（5 格）、投掷器（9 格）使用。
- `hopper_states: BTreeMap<BlockPos, HopperRuntime>`：记录 8gt 冷却计数器 `cooldown: u8` 与本刻是否已传输标记。
- `moving_blocks: BTreeMap<BlockPos, MovingBlockState>`：记录被推动的原 `BlockState`、运动方向 `dir`、推动/拉回类型 `extending: bool`、进度 `progress: u8`（`0 -> 1 -> 2`，每刻递增，到达 2 落地）。
- `torch_burnouts: BTreeMap<BlockPos, TorchBurnoutWindow>`：定长环形队列记录最近 60gt 内最多 8 次翻转时刻。
- `dropped_items: BTreeMap<BlockPos, Vec<DroppedItemStack>>`：轻量离散掉落物列表。

### 3.3 物品与容器模型（`item`）

```rust
/// 物品定义（例如 "minecraft:redstone" / "filter_token_a"）
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
pub struct ItemType {
    pub id: String,
    pub max_stack: u8, // 仅允许 1 | 16 | 64
}

#[derive(Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct ItemStack {
    pub item: ItemType,
    pub count: u8,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Inventory {
    pub slots: Vec<Option<ItemStack>>,
}
```

**比较器容器满度公式（严格对齐 Java 版）**：

对于槽位总数为 $N$ 的容器，先累加所有非空槽位的占比和：

$$
S = \sum_{i=0}^{N-1} \frac{\text{count}_i}{\text{max\_stack}_i}
$$

- 若容器完全为空（所有槽位均为空），输出 `0`。
- 否则输出：

$$
\text{signal} = \left\lfloor \frac{S}{N} \times 14 \right\rfloor + 1
$$

为避免浮点精度差异，内核全部采用有理数整数运算实现（将分母统一缩放到 `64 * N` 进行精确整数除法），保证 `1 / 16 / 64` 混合堆叠在所有平台结果完全一致。

### 3.4 稀疏 Chunk 与子世界（`world`）

```rust
pub const CHUNK_SIZE: i32 = 8;
pub const CHUNK_VOLUME: usize = 512; // 8 * 8 * 8

#[derive(Clone, Debug)]
pub struct Chunk {
    blocks: [BlockState; CHUNK_VOLUME], // 线性下标 (y << 6) | (z << 3) | x
    non_air_count: u16,                 // 归零时自动从 ChunkMap 回收空 Chunk
}

#[derive(Clone, Debug, Default)]
pub struct ChunkMap {
    chunks: BTreeMap<ChunkPos, Chunk>,  // BTreeMap 保证序列化与遍历严格确定
}

/// 可选逻辑边界（主世界通常为 None；子世界可配置 AABB 防止活塞推飞）
#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct WorldBounds {
    pub min: BlockPos,
    pub max: BlockPos, // 闭区间 [min, max]
}
```

每个 `SubWorld` 持有：

- `id: SubWorldId` 与父级关系 `parent: Option<(SubWorldId, InstanceId)>`
- `grid: ChunkMap` 与 `bounds: Option<WorldBounds>`
- 稀疏实体表：`inventories`、`hopper_states`、`moving_blocks`、`torch_burnouts`、`dropped_items`
- 芯片实例表：`chip_instances: BTreeMap<InstanceId, ChipPlacement>`（记录放置在本子世界中的下一级子芯片）
- 内部端口索引：`port_anchors: BTreeMap<PortId, BlockPos>`（O(1) 定位子世界内部的 `RedstonePort` / `ItemPort` 方块）
- 休眠标记：`awake: bool`（当计划刻、方块事件、活跃漏斗、移动方块、未落定掉落物及脏端口全为空时自动置 `false`，实现大规模嵌套电路的零开销空闲休眠）

---

## 4. 电路封装机制设计（`module` & `design`）

### 4.1 蓝图定义（`ModuleDef`）与活引用模型

系统严格区分 **编辑态（`Design` / `ModuleDef`）** 与 **运行态（`Simulation` / `SubWorld`）**。

```rust
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
pub struct ModuleId(pub String);

#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum PortKind {
    Redstone, // 0..=15 模拟红石信号
    Item,     // 零延迟透明物品流代理
}

#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum PortDir {
    Input,  // 仅外部 -> 内部
    Output, // 仅内部 -> 外部
    Inout,  // 双向透传
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct PortDef {
    pub id: PortId,
    pub name: String,
    pub kind: PortKind,
    pub dir: PortDir,
    /// 引脚绑定在芯片外壳的局部坐标，必须在 [0..shell_size) 内且位于外表面
    pub local_pos: [u8; 3],
    /// 外表面法向：local_pos + outer_face 必须落在外壳范围之外
    pub outer_face: Dir,
}

/// 轻量级实例初态配置插槽（Config Slot）
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ConfigSlotDef {
    pub key: String,
    pub target: ConfigTarget,
    pub default_value: ConfigValue,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ConfigTarget {
    BlockAt(BlockPos), // 3D 子世界内部某个容器/拉杆/中继器/比较器坐标
    NativeParam,       // 原生行为芯片的命名参数
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ConfigValue {
    Inventory(Inventory),
    Bool(bool),                  // 拉杆初态 / 铜灯初态
    RepeaterDelay(u8),           // 1..=4
    ComparatorMode(ComparatorMode),
    Integer(i64),                // 原生模块数值参数（如内存容量、时钟周期）
    Bytes(Vec<u8>),              // 原生模块初始 ROM/RAM 镜像
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ModuleDef {
    pub id: ModuleId,
    pub name: String,
    pub shell_size: [u8; 3],           // (W, H, D)，每维 >= 1
    pub ports: Vec<PortDef>,
    pub config_slots: Vec<ConfigSlotDef>,
    pub body: ModuleBody,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum ModuleBody {
    /// 真实 3D 红石子世界蓝图
    SubWorld(WorldBlueprint),
    /// Rust 原生行为模块，通过工厂注册表按 native_type_id 创建实例
    Native { native_type_id: String },
}
```

父蓝图中的芯片摆放节点（`InstanceSpec`）仅保存引用与差异化配置，不拷贝子模块内部方块：

```rust
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InstanceSpec {
    pub id: InstanceId,
    pub label: Option<String>,                        // 便于路径探针阅读，如 "adder_0"
    pub module_id: ModuleId,
    pub origin: BlockPos,
    pub transform: Transform,
    pub config_overrides: BTreeMap<String, ConfigValue>, // 覆写 ConfigSlot
}
```

### 4.2 静态校验规则（`Validator`）

在将 `Project` 实例化为 `Simulation` 之前，以及模块库发生修改后，`Validator` 执行全量静态校验并返回全部 `ValidationError`：

1. **无环依赖检查**：对 `ModuleLibrary` 中的引用关系做三色 DFS，发现循环引用（例如 `A -> B -> A`）立即报告完整环路径。
2. **外壳与引脚合法性**：检查 `shell_size` 每维至少为 1；每个 `PortDef` 的 `local_pos` 位于外壳内部且 `local_pos + outer_face` 位于外壳外部；同一 `(local_pos, outer_face)` 不允许绑定多个端口；同一模块内 `PortId` 与 `name` 唯一。
3. **内外端口一致性**：对于 `ModuleBody::SubWorld`，每个声明的 `PortDef` 必须在子世界蓝图中存在且仅存在一个类型匹配的内部锚点方块（`RedstonePort` 或 `ItemPort`），不存在悬空锚点。
4. **空间占用冲突检查**：每个 `InstanceSpec` 经 `Transform` 后的父世界包围盒必须无重叠，且不与父世界已有非空气方块冲突；若父世界配置了 `WorldBounds`，包围盒必须完全落在边界内。
5. **配置覆写校验**：每个 `config_overrides` 的键必须在目标 `ModuleDef::config_slots` 中存在，值类型与目标方块兼容（例如 `Inventory` 槽位数不超过目标容器上限）。
6. **原生工厂存在性检查**：对于 `ModuleBody::Native`，`native_type_id` 必须在当前 `NativeRegistry` 中已注册。

### 4.3 跨引脚边界的物理与传输语义

#### A. 红石信号引脚（0 刻、0 衰减）

设外部世界引脚位置为 `(shell_pos, outer_face)`，其紧邻外部方块坐标为 `ext = shell_pos + outer_face`，内部锚点方块位于 `(child_world, inner_pos)`：

| 引脚方向 | 外部表现（位于父世界 `shell_pos` 的 `outer_face` 面） | 内部表现（位于子世界 `inner_pos`） |
| :--- | :--- | :--- |
| `Input` | 类比较器/中继器输入面：自动连接相邻红石粉，读取 `ext` 的直连输出、红石粉强度、实心方块强充能与弱充能（`0..=15`） | 类 0 刻比较器输出块：将读取到的 `0..=15` 信号输出到子世界，连接红石粉并可强充能紧邻实心方块 |
| `Output` | 类 0 刻比较器输出面：输出内部采集到的 `0..=15` 信号，连接外部红石粉，可强充能 `ext` 处的实心方块并驱动中继器/活塞/红石灯等 | 采集紧邻内部方块对其的输入信号（规则同 `Input` 的外部侧） |
| `Inout` | 类 0 衰减导线端点：与内部 `inner_pos` 构成无向 0 代价网络边；由全局多源 Dijkstra 求解器统一计算，外部与内部均表现为弱充能（同红石粉），彻底杜绝双向环路自锁 | 与外部对称，属于同一跨世界红石信号网络节点 |

未绑定引脚的 `ChipShell` 外表面表现为**绝缘不可推实心外壳**：不连接红石粉、不被强/弱充能、不响应且不阻断非相关方块之外的信号传导。

#### B. 物品流引脚（0 刻透明代理）

当漏斗或投掷器执行物品推入（`Push`）、抽取（`Pull`）或比较器读取容器满度时，调用统一的跨世界路由函数 `resolve_inventory_target(world, target_pos, approach_dir, mode)`：

```mermaid
flowchart LR
    ExtHopper["父世界漏斗 (推入 Down)"] --> Shell["Chip A 外壳 Top ItemPort(Input)"]
    Shell -->|"0刻穿透"| InnerAnchorA["Chip A 内部 ItemPortBlock (inner_face=Down)"]
    InnerAnchorA --> ShellB["Chip B 外壳 Top ItemPort(Input)"]
    ShellB -->|"0刻穿透"| InnerAnchorB["Chip B 内部 ItemPortBlock (inner_face=Down)"]
    InnerAnchorB --> Chest["Chip B 内部箱子 (真实 Inventory)"]
```

1. 若目标为普通容器，直接返回 `InventoryEndpoint::Block(world, pos)`。
2. 若目标为父世界的 `ChipShell`：根据 `approach_dir.opposite()` 查询对应外部面的 `ItemPort`。校验方向兼容（`Push` 需 `Input | Inout`，`Pull` 需 `Output | Inout`）。
   - 若为 `SubWorld` 芯片：定位到子世界锚点 `inner_pos`，沿 `inner_face` 前进一步并递归解析。
   - 若为 `Native` 芯片：直接返回 `InventoryEndpoint::NativePort(native_id, port_id)`。
3. 若目标为子世界内部的 `ItemPort` 锚点（内部漏斗/投掷器向外推拉）：校验方向兼容（向外 `Push` 需 `Output | Inout`，向外 `Pull` 需 `Input | Inout`），经 `Transform` 映射回父世界 `ext = shell_pos + outer_face`，沿 `outer_face` 递归解析。
4. 递归深度受限于已校验无环的模块嵌套深度；若最终落地为空气或非容器，则返回 `None`（对于投掷器向外推入空气，则在对应世界紧邻空气格生成轻量离散掉落物）。

### 4.4 Rust 原生行为模块接口（`NativeModule`）

原生模块与 3D 封装模块共享完全相同的 `ModuleDef` 外壳、引脚定义与 `ConfigSlot`，通过窄接口 Trait 接入仿真引擎：

```rust
/// 引擎提供给原生模块的受控上下文（窄接口）
pub struct NativeCtx<'a> {
    pub tick: u64,
    pub redstone_inputs: &'a BTreeMap<PortId, u8>, // 外部驱动的输入信号（Inout 仅含外部贡献，防自锁）
    pub redstone_outputs: &'a mut BTreeMap<PortId, u8>,
    pub next_wakeup: &'a mut Option<u64>,          // 请求在指定未来 tick 唤醒
}

pub trait NativeModule: Send {
    /// 当任一输入红石引脚变化，或到达预定的 next_wakeup 时调用
    fn on_tick(&mut self, ctx: &mut NativeCtx<'_>);

    /// 当外部漏斗/投掷器尝试向物品引脚推入 1 个物品时调用，返回实际接收数量（0 或 1）
    fn push_item(&mut self, _port: PortId, _item: &ItemType) -> bool { false }

    /// 当外部漏斗尝试从物品引脚抽取 1 个物品时调用
    fn pull_item(&mut self, _port: PortId) -> Option<ItemType> { None }

    /// 当外部比较器读取物品引脚满度时调用（返回 0..=15）
    fn comparator_level(&self, _port: PortId) -> u8 { 0 }

    /// 快照序列化与恢复（确保原生模块同样支持全量 Snapshot / 回滚）
    fn save_state(&self) -> serde_json::Value;
    fn load_state(&mut self, state: &serde_json::Value) -> Result<(), CodecError>;
}

pub trait NativeFactory: Send + Sync {
    fn type_id(&self) -> &str;
    fn create(
        &self,
        def: &ModuleDef,
        config: &BTreeMap<String, ConfigValue>,
    ) -> Result<Box<dyn NativeModule>, ModuleError>;
}
```

---

## 5. 20Hz 确定性仿真引擎管线（`sim`）

### 5.1 全局仿真状态容器

```rust
pub struct Simulation {
    pub tick: u64,
    pub rules: WorldRules,                       // 火把烧毁开关、掉落物消失时长、随机种子等
    pub subworlds: Vec<SubWorld>,                // SubWorldId(0) 为 Root
    pub native_instances: Vec<NativeRuntime>,    // 原生模块实例池
    pub tile_ticks: BinaryHeap<Reverse<ScheduledTileTick>>,
    pub block_events: VecDeque<BlockEvent>,
    pub next_seq: u64,                           // 单调递增序号，保证同优先级 FIFO 确定性
    pub subscriptions: DeltaSubscriptions,       // 按路径过滤 Delta
    pub probes: Vec<ProbeRuntime>,               // 多层级探针与波形缓存
}
```

### 5.2 单游戏刻（1 gt = 50ms 逻辑步长）四阶段执行流程

```mermaid
sequenceDiagram
    participant Caller as 调用方 / CLI / UI
    participant Sim as Simulation
    participant P1 as Phase 1 计划刻队列
    participant P2 as Phase 2 方块事件队列
    participant P3 as Phase 3 方块实体与原生芯片
    participant Net as 跨世界红石网络求解器
    participant Obs as Delta & Probe

    Caller->>Sim: step(1) / apply(SimCommand)
    Sim->>Net: 应用交互指令并刷新脏红石网络
    Sim->>P1: 取出当前 tick 所有计划刻，按 (priority, seq) 依次执行
    P1->>Net: 状态变更触发邻域更新与红石重算（可入队新 BlockEvent）
    Sim->>P2: FIFO 执行全部 BlockEvent（活塞伸出/收回、音符盒）
    P2->>Net: 活塞启动/瞬时吐方块触发邻域更新与红石重算
    Sim->>P3: 推进 MovingBlock 落地 → 漏斗冷却与传输 → 离散掉落物 → NativeModule
    P3->>Net: 落地与物品变化触发比较器/侦测器/压力板更新
    Sim->>Obs: 更新子世界休眠状态，汇总订阅 Delta 与 Probe 采样点
    Obs-->>Caller: 返回 StepReport
```

### 5.3 核心机制执行细节

#### 1. 计划刻优先级与延迟表（Java 洁净基准）

| 元件 | 触发延迟（gt） | 计划刻优先级（数值越小越先执行） | 关键语义 |
| :--- | :--- | :--- | :--- |
| 中继器（Repeater） | `delay * 2`（2/4/6/8） | 朝向另一中继/比较器 `-3`；关断 `-2`；常规 `-1` | 侧方中继器/比较器指向时置 `locked = true` 冻结输出 |
| 比较器（Comparator） | `2` | 朝向另一中继/比较器 `-1`；常规 `0` | 比较模式 `rear >= side ? rear : 0`；减法模式 `saturating_sub(rear, side)` |
| 红石火把（Torch） | `2` | `0` | 附着实心方块被充能时熄灭；若 `rules.torch_burnout` 开启，60gt 内翻转达 8 次进入烧毁状态 |
| 侦测器（Observer） | 检测到变化后 `2` gt 亮，持续 `2` gt | `0` | 监测 `facing` 格的 `BlockState` 变化，向反方向发出强度 15 的 2gt 脉冲 |
| 铜灯（Copper Bulb） | `0`（立即切换） | — | 接收红石上升沿立即翻转 `lit`；比较器读 `lit ? 15 : 0` |
| 红石灯（Lamp） | 开启 `0`；关闭 `4` | `0` | 亮起无延迟，断电后延迟 4gt 熄灭 |
| 按钮（Button） | 石 `20`；木 `30` | `0` | 按下立即输出 15，到期归 0 |
| 压力板（Pressure Plate） | 触发 `0`；释放 `20` | `0` | 离散掉落物压在木/轻/重压力板上触发对应强度，离去后至少保持 20gt |
| 投掷器（Dropper） | `4` | `0` | 接收上升沿后经 `resolve_inventory_target` 向朝向容器传输 1 物品，朝向空气则在前方格生成掉落物；多非空槽位按 `rules.dropper_mode` 选择确定性种子随机或首个非空槽位 |

#### 2. 跨世界 0-tick 红石网络求解算法

当某个位置发生方块放置、破坏、电源变化或端口变更时，将受影响的红石连通分量标记为脏，并执行一次**多源最大堆 Dijkstra 求解**：

1. **收集连通分量**：从脏节点出发，在当前及通过 `RedstonePort` 相连的父/子世界中，沿着相邻红石粉连接与端口边收集本次受影响的导线与端口节点集合 $V$。
2. **源初始化**：对 $V$ 中每个节点，计算所有**外部真实电源**（红石块、点亮火把、激活中继器/比较器/侦测器/拉杆/按钮/压力板、强充能实心方块、原生芯片输出驱动）对其直接提供的最大信号强度 $s_0 \in [0, 15]$；若 $s_0 > 0$，压入最大堆 `(s_0, node)`。
3. **松弛传播**：每次弹出当前最大强度 `(p, u)`：
   - 沿普通红石粉边（包含爬坡与半砖/玻璃单向向上爬坡规则）：若 `p > 1`，以 `p - 1` 松弛相邻红石粉。
   - 沿端口边（`Input` 仅外→内，`Output` 仅内→外，`Inout` 双向）：以 **0 衰减（即 `p`）** 松弛对端节点。
4. **回写与确定性通知**：比较 $V$ 中每个节点的旧值与新值；仅对值发生变化的节点写入新强度，并按固定 `NEIGHBOR_ORDER` 触发相邻方块的红石响应（入队中继器/比较器/火把/活塞等更新）。

该算法在单次求解内天然处理任意深度的嵌套 `Inout` 0 衰减环路，且时间复杂度仅与发生变化的局部连通分量大小成正比。

#### 3. 活塞推送、粘液/蜂蜜块求解与 1 红石刻吐方块

- **洁净触发规则**：活塞仅检测自身 5 个非朝向相邻格的直接充能与强/弱充能，**不做 `pos + Up` 的 QC 检测**。
- **结构推送求解器（BFS，上限 12 格）**：
  - 粘液块黏附相邻可移动非蜂蜜块；蜂蜜块黏附相邻可移动非粘液块；釉面陶瓦可被推动但不被拉动，也不粘连粘液/蜂蜜块。
  - 黑曜石、所有容器方块、已伸出的活塞、`MovingPiston`、`ChipShell`、内部端口锚点与越界位置均视为不可推动。
  - 若需推动方块总数超过 `12` 或遇到不可推方块，整个活塞动作取消。
- **1 红石刻（2gt）粘性活塞吐方块实现机制**：
  - 第 `T` 刻：粘性活塞收到充能，在 Phase 2 执行 `PistonExtend`，将被推方块和活塞头替换为 `MovingPiston`（`progress = 0`）。
  - 第 `T+1` 刻：Phase 3 将 `MovingPiston` 推进到 `progress = 1`。
  - 第 `T+2` 刻：若电源在 Phase 1 撤回，活塞立即入队 `PistonRetract`；随后在 **Phase 2（早于 Phase 3 的落地阶段）** 执行 `PistonRetract` 时，引擎检测到目标格仍是本活塞正在伸出的 `MovingPiston`，于是**立刻将正在移动的方块就地完成放置，并只将活塞头收回**，精准还原 Java 版 1 红石刻吐方块，且全程不依赖 QC 或 0-tick。

#### 4. 漏斗 8gt 传输与冷却守恒

在 Phase 3 按 `(SubWorldId, BlockPos)` 确定性顺序处理所有未休眠的漏斗：

1. 冷却递减：若 `cooldown > 0`，先减 1。
2. 若 `cooldown == 0` 且 `enabled == true`（未被红石锁存）：
   - 先尝试 **Push**：通过 `resolve_inventory_target(facing, Push)` 查找目标容器或原生物品口，推入首个可接收槽位的 1 个物品。若目标恰好是另一个处于 `cooldown == 0` 且本刻尚未处理的漏斗，则将其冷却置为 `8`（防止同刻连续链式瞬移，维持标准 2.5 物品/秒的速率）。
   - 再尝试 **Pull**：通过 `resolve_inventory_target(Up, Pull)` 从上方容器抽取 1 个物品；若上方无容器，则尝试吸取 `pos + Up` 处的轻量离散掉落物。
   - 若 Push 或 Pull 任一成功，将自身冷却设为 `8`。

#### 5. 稳态运行与震荡保护

`Simulation` 提供三种步进模式：

- `step(n: u64) -> StepReport`：精确推进 `n` 个游戏刻。
- `run_until_stable(max_ticks: u64) -> StableReport`：连续推进直至所有子世界与原生模块全部休眠（或达到 `max_ticks` 上限，返回 `StableOutcome::Stabilized { ticks }` 或 `StableOutcome::MaxTicksReached`，避免高频时钟或死循环卡死）。
- `snapshot() -> SimSnapshot` / `restore(snapshot: &SimSnapshot)`：支持全量运行态零损克隆与序列化回滚，以及 `reset_from_design()` 一键回到蓝图初始状态。

---

## 6. 分层观测、Delta 事件流与探针系统（`observe`）

### 6.1 层级路径寻址

```rust
/// 从 Root 到任意嵌套子世界的唯一路径，例如 [InstanceId(3), InstanceId(1)]
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
pub struct InstancePath(pub Vec<InstanceId>);

impl InstancePath {
    pub fn root() -> Self { Self(Vec::new()) }
}
```

### 6.2 按路径订阅的增量 Delta

为防止数百个折叠封装芯片的内部高频变化淹没未来 UI，引擎默认仅发射 `InstancePath::root()` 的 `Delta`；调用方（如未来 UI 双击钻入某颗芯片内部时）可动态调用 `subscribe(path)` / `unsubscribe(path)` 按需订阅任意子世界。

```rust
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScopedDelta {
    pub path: InstancePath,
    pub event: DeltaEvent,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum DeltaEvent {
    BlockChanged { pos: BlockPos, state: BlockState },
    MovingBlockUpdated { pos: BlockPos, dir: Dir, progress: u8, payload: BlockState },
    MovingBlockFinished { pos: BlockPos },
    ChipPortSignalChanged { instance_id: InstanceId, port_id: PortId, power: u8 },
    InventoryChanged { pos: BlockPos, comparator_level: u8, total_items: u32 },
    DroppedItemsChanged { pos: BlockPos, total_count: u32 },
    /// 面向游戏音效与粒子反馈的轻量语义事件
    Feedback { pos: BlockPos, kind: FeedbackKind },
}

#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum FeedbackKind {
    NotePlayed { note: u8 },
    PistonExtended { sticky: bool },
    PistonRetracted { sticky: bool },
    SwitchToggled { on: bool },
    TorchBurnedOut,
    DropperFired { empty: bool },
}
```

### 6.3 多层级探针（Probe）与波形采集

探针独立于 Delta 订阅运行，可直接挂载到任意嵌套深度的引脚或内部方块上，用于无 UI 阶段的 CLI 调试与自动化集成测试：

```rust
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ProbeTarget {
    BlockPower { path: InstancePath, pos: BlockPos },
    ChipPortRedstone { path: InstancePath, instance_id: InstanceId, port_id: PortId },
    InventorySummary { path: InstancePath, pos: BlockPos },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WaveformSample {
    pub tick: u64,
    pub value: ProbeValue, // Redstone(u8) | Inventory { comparator: u8, total: u32 }
}
```

探针仅在采样值发生变化时记录边沿点（VCD 风格的稀疏变更记录），既节省内存，又可直接由 `redstone-cli` 渲染成 ASCII 时序波形或导出 JSON。

---

## 7. 持久化格式（`codec`）

项目与模块库采用**版本化 JSON** 存储在单一自包含文档（或拆分为主电路文件 + 可复用模块库文件），顶层结构如下：

```json
{
  "schema_version": 1,
  "rules": {
    "torch_burnout": true,
    "dropper_mode": "deterministic_rng",
    "rng_seed": 42,
    "item_despawn_ticks": 6000
  },
  "modules": {
    "half_adder": {
      "name": "Half Adder",
      "shell_size": [3, 1, 3],
      "ports": [
        { "id": 0, "name": "A", "kind": "Redstone", "dir": "Input", "local_pos": [0, 0, 1], "outer_face": "West" },
        { "id": 1, "name": "B", "kind": "Redstone", "dir": "Input", "local_pos": [2, 0, 1], "outer_face": "East" },
        { "id": 2, "name": "S", "kind": "Redstone", "dir": "Output", "local_pos": [1, 0, 0], "outer_face": "North" },
        { "id": 3, "name": "C", "kind": "Redstone", "dir": "Output", "local_pos": [1, 0, 2], "outer_face": "South" }
      ],
      "config_slots": [],
      "body": { "SubWorld": { "bounds": null, "blocks": [], "inventories": [], "instances": [] } }
    }
  },
  "root": {
    "bounds": null,
    "blocks": [],
    "inventories": [],
    "instances": []
  }
}
```

- **版本兼容**：所有持久化结构携带 `schema_version`，由 `codec` 层负责版本校验与未来迁移，不侵入仿真核心数据结构。
- **紧凑编码**：稀疏 `blocks` 列表仅保存非空气方块，天然保持 JSON 体积小且适合 Git diff 审查。
- **单模块与整图蓝图分享**：`codec` 同时支持导出「自包含模块包（ModuleBundle）」，自动收集某封装模块及其递归依赖的所有子模块定义，供网页端一键复制/导入蓝图码分享。
- **面向游戏编辑器的撤销/重做与关卡验收**：
  - `design` 层提供可逆 `EditAction` 与 `EditHistory`（放/删方块、修改方块属性、放置/移除/配置芯片实例），游戏端可直接绑定 `Ctrl+Z / Ctrl+Y`。
  - 解谜与教学关卡验收直接复用 `NativeModule`（关卡激励输入发生器）与 `Probe`（输出波形断言），无需额外构建平行仿真逻辑。

---

## 8. `redstone-core` 对外公共接口一览

保持内核接口极小、极深，便于 CLI、测试与未来 WASM/FFI 绑定：

| 模块 | 核心入口类型 | 职责与主要操作 |
| :--- | :--- | :--- |
| `design` | `Project`, `WorldBuilder` | 编程式或 JSON 构建主世界与模块库；编辑方块、模块定义、芯片实例与 `ConfigSlot`；调用 `validate()` |
| `module` | `NativeRegistry`, `NativeModule` | 注册自定义 Rust 行为芯片工厂 |
| `sim` | `Simulation` | `from_project(&Project, &NativeRegistry)` 实例化；`apply(SimCommand)` 交互输入；`step(n)` / `run_until_stable(max)`；`snapshot()` / `restore()` / `reset()` |
| `observe` | `StepReport`, `ProbeHandle` | 订阅/取消订阅子世界路径的 `Delta`；增删探针并读取波形历史；按路径查询任意层级方块与容器状态 |
| `codec` | `encode_project` / `decode_project` / `encode_snapshot` / `decode_snapshot` | 纯内存 JSON 序列化与反序列化 |

---

## 9. 分阶段实现与验证路线图

每个阶段均配套端到端红石集成测试，保证上一层物理与时序完全稳固后再进入下一层：

1. **阶段 1 — 基础体素世界与纯信号逻辑引擎**
   - 搭建 Cargo Workspace（`redstone-core` + `redstone-cli`）、`math`、`ChunkMap`、`BlockState`、`WorldBuilder`。
   - 实现 20Hz 计划刻队列、多源红石网络求解器、强/弱充能、透明方块（玻璃/半砖单向传电）、火把（含可配置烧毁）、中继器（含锁存）、比较器（比较/减法）、侦测器、目标方块、铜灯、拉杆/按钮/红石灯/音符盒。
   - 验收基准：非门、与/或/异或门、中继器锁存器、4 位波纹进位加法器、铜灯二进制计数器、火把高频烧毁测试全部通过。
2. **阶段 2 — 活塞机械与粘液/蜂蜜块系统**
   - 实现 Phase 2 `BlockEvent` 队列、BFS 推送求解器（12 格上限、粘液/蜂蜜互不粘连、釉面陶瓦只推不拉、不可推方块）与 Phase 3 `MovingBlock` 状态机。
   - 验收基准：粘性活塞 1 红石刻短脉冲吐方块（T 触发器）、2×2 隐藏门、粘液/蜂蜜双轨推拉机测试通过。
3. **阶段 3 — 物品流、容器与轻量离散掉落物**
   - 实现 `ItemStack`、`Inventory`、精确整数比较器满度公式、漏斗 8gt 推拉与冷却守恒、投掷器、箱子/木桶、轻量离散掉落物与压力板联动。
   - 验收基准：Etho 漏斗时钟、投掷器-漏斗 T 触发器、投掷器物品电梯、标准物品分类机切片测试通过。
4. **阶段 4 — 电路封装系统与原生行为模块**
   - 实现 `ModuleDef`、`ModuleLibrary`、`Validator`（DAG 环检测与接口校验）、`Transform`（4 向旋转+镜像）、`ConfigSlot` 初态覆写、跨世界 0 刻红石求解、跨世界 0 刻物品路由与 `NativeModule` 混插。
   - 验收基准：逐层封装 `XOR -> 半加器 -> 全加器 -> 8 位加法器` 与多实例可配置物品分类机；3D 封装加法器与 Rust 原生 RAM/时钟芯片混插协同运行测试通过；双向 `Inout` 0 衰减总线环路无自锁测试通过。
5. **阶段 5 — 快照、分层 Delta 观测、JSON 序列化与 CLI 调试工具**
   - 完善全量 `SimSnapshot` 序列化与回滚、按路径订阅 `ScopedDelta`、跨层级 `Probe` 与波形采集、版本化 JSON 编解码与 `redstone-cli` 交互命令（加载、步进、稳态运行、ASCII 波形渲染）。
   - 验收基准：复杂嵌套电路跑 100 刻 → 保存快照 → 再跑 100 刻 → 恢复快照重跑，所有状态与波形逐比特一致；验证 `redstone-core` 可无警告交叉编译检查（无 OS/IO 依赖）。
