# 红石工坊 · 3D Redstone Workbench

一个基于 **Rust + WebAssembly + Three.js** 的 3D 我的世界红石模拟器游戏，主打**真 3D 嵌套电路封装**、**网页即玩**与**蓝图一键分享**。

- 在线试玩：**https://0x5459.github.io/redstone/**
- 架构与核心设计文档：[docs/architecture.md](docs/architecture.md)

## 核心特性

- **Java 1.21 洁净红石物理内核（`crates/redstone-core`）**：20Hz 确定性四阶段 Tick 管线、跨世界 0 刻信号网络求解、粘性活塞 1 红石刻吐方块、12 格推拉上限与粘液/蜂蜜平行不粘连、8gt 方向无关漏斗与比较器整数满度算法、可配置火把防烧毁。
- **一等公民级 3D 电路封装**：任意 3D 框选电路并直接点选引脚方块，打包为紧凑黑盒芯片（支持 6 面自由引脚、4 向旋转 + 镜像、ConfigSlot 实例覆写、多层无限嵌套与**双击芯片钻入内部 3D 红石子世界**）。
- **内置 19 款标准封装芯片**：涵盖逻辑门（NOT/AND/OR/NAND/XOR）、时序记忆（T-FF/RS/D 锁存/上升沿脉冲/脉冲延长器/可控时钟/8 步步进器/音序节点）、算术计数（2 选 1 MUX/半加器/全加器/4 位计数器）与物品物流（ImpulseSV 分类芯片/自动投掷器）。
- **开箱即玩预设**：
  - **3D 红石八音盒**：8 步 × 5 音阶可编曲步进音乐机（多复音 Web Audio 合成音，随手拨拉杆改谱）。
  - **红石抓拍街机（Cyclone）**：纯红石光速靶机 + 4 位得分计数器 + 胜利琶音 + 钻石发奖箱 + 活塞奖杯。
  - **8 位封装加法器**：25 个嵌套 3D 子世界贴面直连。
  - **标准芯片实验台 / 红石机械工坊 / 双级封装分类仓库 / 空白红石工坊**。
- **蓝图分享码**：浏览器原生 `deflate-raw` + Base64URL 编解码，支持整图分享（`RSP1:` + `#bp=` 链接直达）与自包含递归模块包（`RSM1:`）。

## 本地开发

```bash
# 1. 运行 Rust 引擎与内置芯片测试
cargo test --workspace

# 2. 编译 Rust WASM 内核与绑定
cargo build -p redstone-wasm --target wasm32-unknown-unknown --release
wasm-bindgen --target web --out-dir web/src/wasm target/wasm32-unknown-unknown/release/redstone_wasm.wasm

# 3. 启动 3D Web 工作台
npm --prefix web install
npm --prefix web run dev
```
