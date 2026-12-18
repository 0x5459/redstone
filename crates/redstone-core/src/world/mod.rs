use crate::block::{BlockState, InstanceId, PortId, SubWorldId};
use crate::item::{Inventory, ItemStack};
use crate::math::{BlockPos, CHUNK_SIZE, ChunkPos, Dir, Transform, WorldBounds};
use crate::module::{ModuleId, PortDir, PortKind};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};

pub const CHUNK_VOLUME: usize = (CHUNK_SIZE * CHUNK_SIZE * CHUNK_SIZE) as usize;

/// 单个 8×8×8 体素块（512 × 8B = 4 KiB），全空时自动回收。
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Chunk {
    blocks: [BlockState; CHUNK_VOLUME],
    non_air_count: u16,
}

impl Default for Chunk {
    fn default() -> Self {
        Self::new()
    }
}

impl Chunk {
    pub const fn new() -> Self {
        Self {
            blocks: [BlockState::Air; CHUNK_VOLUME],
            non_air_count: 0,
        }
    }

    #[inline]
    const fn index(lx: usize, ly: usize, lz: usize) -> usize {
        (ly << 6) | (lz << 3) | lx
    }

    #[inline]
    pub fn get(&self, lx: usize, ly: usize, lz: usize) -> BlockState {
        self.blocks[Self::index(lx, ly, lz)]
    }

    #[inline]
    pub fn set(&mut self, lx: usize, ly: usize, lz: usize, state: BlockState) -> BlockState {
        let idx = Self::index(lx, ly, lz);
        let prev = self.blocks[idx];
        if prev != state {
            if prev.is_air() && !state.is_air() {
                self.non_air_count += 1;
            } else if !prev.is_air() && state.is_air() {
                self.non_air_count -= 1;
            }
            self.blocks[idx] = state;
        }
        prev
    }

    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.non_air_count == 0
    }

    #[inline]
    pub const fn non_air_count(&self) -> u16 {
        self.non_air_count
    }

    pub fn iter_non_air(&self, chunk_pos: ChunkPos) -> impl Iterator<Item = (BlockPos, BlockState)> + '_ {
        let origin = chunk_pos.origin();
        self.blocks.iter().enumerate().filter_map(move |(idx, &state)| {
            if state.is_air() {
                return None;
            }
            let lx = (idx & 0b111) as i32;
            let lz = ((idx >> 3) & 0b111) as i32;
            let ly = ((idx >> 6) & 0b111) as i32;
            Some((
                BlockPos::new(origin.x + lx, origin.y + ly, origin.z + lz),
                state,
            ))
        })
    }
}

/// 基于 `BTreeMap` 的确定性稀疏 3D 体素存储。
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ChunkMap {
    chunks: BTreeMap<ChunkPos, Chunk>,
}

impl ChunkMap {
    pub fn new() -> Self {
        Self::default()
    }

    #[inline]
    pub fn get(&self, pos: BlockPos) -> BlockState {
        let cpos = pos.chunk_pos();
        match self.chunks.get(&cpos) {
            Some(chunk) => {
                let (lx, ly, lz) = pos.chunk_local();
                chunk.get(lx, ly, lz)
            }
            None => BlockState::Air,
        }
    }

    /// 写入方块并返回旧状态；若写入空气导致整个 Chunk 变空，立即释放该 Chunk。
    pub fn set(&mut self, pos: BlockPos, state: BlockState) -> BlockState {
        let cpos = pos.chunk_pos();
        let (lx, ly, lz) = pos.chunk_local();
        if state.is_air() {
            let mut remove_chunk = false;
            let prev = match self.chunks.get_mut(&cpos) {
                Some(chunk) => {
                    let prev = chunk.set(lx, ly, lz, BlockState::Air);
                    if chunk.is_empty() {
                        remove_chunk = true;
                    }
                    prev
                }
                None => BlockState::Air,
            };
            if remove_chunk {
                self.chunks.remove(&cpos);
            }
            prev
        } else {
            let chunk = self.chunks.entry(cpos).or_default();
            chunk.set(lx, ly, lz, state)
        }
    }

    pub fn chunk_count(&self) -> usize {
        self.chunks.len()
    }

    pub fn non_air_count(&self) -> usize {
        self.chunks.values().map(|c| c.non_air_count() as usize).sum()
    }

    /// 按确定性顺序遍历全部非空气方块。
    pub fn iter_non_air(&self) -> impl Iterator<Item = (BlockPos, BlockState)> + '_ {
        self.chunks
            .iter()
            .flat_map(|(&cpos, chunk)| chunk.iter_non_air(cpos))
    }
}

/// 60 gt 滑动窗口内的红石火把翻转记录（达 8 次进入烧毁状态，对齐 Java 版）。
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct TorchBurnoutWindow {
    pub toggle_ticks: VecDeque<u64>,
    pub burned_out: bool,
}

impl TorchBurnoutWindow {
    pub const WINDOW_TICKS: u64 = 60;
    pub const MAX_TOGGLES: usize = 8;

    pub fn prune(&mut self, now: u64) {
        while let Some(&oldest) = self.toggle_ticks.front() {
            if now.saturating_sub(oldest) > Self::WINDOW_TICKS {
                self.toggle_ticks.pop_front();
            } else {
                break;
            }
        }
        if self.toggle_ticks.len() < Self::MAX_TOGGLES {
            self.burned_out = false;
        }
    }

    /// 记录一次熄灭翻转，返回此次是否刚刚触发烧毁。
    pub fn record_turn_off(&mut self, now: u64) -> bool {
        self.prune(now);
        self.toggle_ticks.push_back(now);
        if self.toggle_ticks.len() >= Self::MAX_TOGGLES {
            let newly_burned = !self.burned_out;
            self.burned_out = true;
            newly_burned
        } else {
            false
        }
    }

    pub fn is_burned_out(&mut self, now: u64) -> bool {
        self.prune(now);
        self.burned_out
    }
}

/// 移动中的活塞方块状态。
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct MovingBlockState {
    pub payload: BlockState,
    pub dir: Dir,
    pub extending: bool,
    pub is_piston_head: bool,
    pub progress: u8, // 0 -> 1 -> 2（达 2 落地）
}

/// 漏斗运行态冷却记录（8 gt 传输周期 + 本刻已处理标记以保证各朝向冷却守恒）。
#[derive(Copy, Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct HopperRuntime {
    pub cooldown: u8,
    pub last_ticked: u64,
}

/// 轻量离散掉落物栈（垂直下落、可被漏斗吸取并触发木/测重压力板）。
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct DroppedItemStack {
    pub stack: ItemStack,
    pub age: u64,
}

/// 原生行为模块运行态句柄索引。
#[derive(
    Copy, Clone, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize,
)]
pub struct NativeInstanceId(pub u32);

/// 封装芯片的运行态后端类型。
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum ChipBackend {
    SubWorld(SubWorldId),
    Native(NativeInstanceId),
}

/// 芯片外表面某格位法向上的端口运行态绑定。
#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct OuterPortBinding {
    pub port_id: PortId,
    pub kind: PortKind,
    pub dir: PortDir,
    pub last_power: u8,
}

/// 父世界中单个封装芯片实例的运行态描述与引脚映射表。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChipPlacement {
    pub id: InstanceId,
    pub label: Option<String>,
    pub module_id: ModuleId,
    pub origin: BlockPos,
    pub transform: Transform,
    pub shell_size: [u8; 3],
    pub backend: ChipBackend,
    #[serde(with = "outer_ports_serde")]
    pub outer_ports: BTreeMap<(BlockPos, Dir), OuterPortBinding>,
    pub port_to_outer: BTreeMap<PortId, (BlockPos, Dir)>,
}

mod outer_ports_serde {
    use super::OuterPortBinding;
    use crate::math::{BlockPos, Dir};
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use std::collections::BTreeMap;

    #[derive(Serialize, Deserialize)]
    struct Entry {
        pos: [i32; 3],
        face: Dir,
        binding: OuterPortBinding,
    }

    pub fn serialize<S>(
        map: &BTreeMap<(BlockPos, Dir), OuterPortBinding>,
        serializer: S,
    ) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let entries: Vec<Entry> = map
            .iter()
            .map(|(&(p, face), &binding)| Entry {
                pos: [p.x, p.y, p.z],
                face,
                binding,
            })
            .collect();
        entries.serialize(serializer)
    }

    pub fn deserialize<'de, D>(
        deserializer: D,
    ) -> Result<BTreeMap<(BlockPos, Dir), OuterPortBinding>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let entries = Vec::<Entry>::deserialize(deserializer)?;
        let mut map = BTreeMap::new();
        for e in entries {
            map.insert(
                (BlockPos::new(e.pos[0], e.pos[1], e.pos[2]), e.face),
                e.binding,
            );
        }
        Ok(map)
    }
}

/// 运行态子世界节点，存放于 Simulation 的扁平 Arena 中。
#[derive(Clone, Debug)]
pub struct SubWorld {
    pub id: SubWorldId,
    pub parent: Option<(SubWorldId, InstanceId)>,
    pub grid: ChunkMap,
    pub bounds: Option<WorldBounds>,
    pub inventories: BTreeMap<BlockPos, Inventory>,
    pub hoppers: BTreeMap<BlockPos, HopperRuntime>,
    pub torch_burnouts: BTreeMap<BlockPos, TorchBurnoutWindow>,
    pub moving_blocks: BTreeMap<BlockPos, MovingBlockState>,
    pub dropped_items: BTreeMap<BlockPos, Vec<DroppedItemStack>>,
    /// 放置在本子世界中的所有下一级封装芯片实例。
    pub chips: BTreeMap<InstanceId, ChipPlacement>,
    /// 本子世界作为封装芯片内部时，各内部端口锚点的坐标与方向元数据。
    pub port_anchors: BTreeMap<PortId, BlockPos>,
    pub inner_port_meta: BTreeMap<PortId, (PortKind, PortDir)>,
    pub awake: bool,
}

impl SubWorld {
    pub fn new(id: SubWorldId, parent: Option<(SubWorldId, InstanceId)>, bounds: Option<WorldBounds>) -> Self {
        Self {
            id,
            parent,
            grid: ChunkMap::new(),
            bounds,
            inventories: BTreeMap::new(),
            hoppers: BTreeMap::new(),
            torch_burnouts: BTreeMap::new(),
            moving_blocks: BTreeMap::new(),
            dropped_items: BTreeMap::new(),
            chips: BTreeMap::new(),
            port_anchors: BTreeMap::new(),
            inner_port_meta: BTreeMap::new(),
            awake: true,
        }
    }

    /// O(log P) 查询父世界芯片外壳某体素面是否绑定了端口。
    pub fn chip_outer_port(
        &self,
        shell_pos: BlockPos,
        outer_face: Dir,
    ) -> Option<(InstanceId, &ChipPlacement, &OuterPortBinding)> {
        let BlockState::ChipShell { instance_id } = self.get_block(shell_pos) else {
            return None;
        };
        let chip = self.chips.get(&instance_id)?;
        let binding = chip.outer_ports.get(&(shell_pos, outer_face))?;
        Some((instance_id, chip, binding))
    }

    #[inline]
    pub fn in_bounds(&self, pos: BlockPos) -> bool {
        self.bounds.is_none_or(|b| b.contains(pos))
    }

    #[inline]
    pub fn get_block(&self, pos: BlockPos) -> BlockState {
        if !self.in_bounds(pos) {
            return BlockState::Air;
        }
        self.grid.get(pos)
    }

    pub fn set_block(&mut self, pos: BlockPos, state: BlockState) -> BlockState {
        let prev = self.grid.set(pos, state);
        if !matches!(state, BlockState::RedstoneTorch { .. }) {
            self.torch_burnouts.remove(&pos);
        }
        match state {
            BlockState::Chest { .. } => {
                self.inventories.entry(pos).or_insert_with(Inventory::chest);
                self.hoppers.remove(&pos);
            }
            BlockState::Barrel { .. } => {
                self.inventories.entry(pos).or_insert_with(Inventory::barrel);
                self.hoppers.remove(&pos);
            }
            BlockState::Dropper { .. } => {
                self.inventories.entry(pos).or_insert_with(Inventory::dropper);
                self.hoppers.remove(&pos);
            }
            BlockState::Hopper { .. } => {
                self.inventories.entry(pos).or_insert_with(Inventory::hopper);
                self.hoppers.entry(pos).or_default();
            }
            _ => {
                self.inventories.remove(&pos);
                self.hoppers.remove(&pos);
            }
        }
        prev
    }

    /// 在指定体素格内生成（并按上限合并）轻量离散掉落物，返回该格掉落物总数。
    pub fn spawn_dropped_item(&mut self, pos: BlockPos, mut incoming: ItemStack) -> u32 {
        let entry = self.dropped_items.entry(pos).or_default();
        for existing in entry.iter_mut() {
            if existing.stack.item == incoming.item
                && existing.stack.count < existing.stack.item.max_stack
            {
                let space = existing.stack.item.max_stack - existing.stack.count;
                let move_cnt = space.min(incoming.count);
                existing.stack.count += move_cnt;
                incoming.count -= move_cnt;
                if incoming.count == 0 {
                    break;
                }
            }
        }
        if incoming.count > 0 {
            entry.push(DroppedItemStack {
                stack: incoming,
                age: 0,
            });
        }
        entry.iter().map(|d| d.stack.count as u32).sum()
    }

    pub fn dropped_item_total_at(&self, pos: BlockPos) -> u32 {
        self.dropped_items
            .get(&pos)
            .map_or(0, |v| v.iter().map(|d| d.stack.count as u32).sum())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunk_map_reclaims_empty_chunks_and_iterates_deterministically() {
        let mut map = ChunkMap::new();
        let p1 = BlockPos::new(-1, 0, -1);
        let p2 = BlockPos::new(10, 5, 3);
        map.set(p1, BlockState::Solid);
        map.set(p2, BlockState::RedstoneBlock);
        assert_eq!(map.chunk_count(), 2);
        assert_eq!(map.non_air_count(), 2);

        let items: Vec<_> = map.iter_non_air().collect();
        assert_eq!(items.len(), 2);

        map.set(p1, BlockState::Air);
        assert_eq!(map.chunk_count(), 1);
        assert_eq!(map.get(p1), BlockState::Air);
        assert_eq!(map.get(p2), BlockState::RedstoneBlock);
    }

    #[test]
    fn torch_burnout_triggers_on_8th_toggle_within_60_ticks_and_cools_down() {
        let mut win = TorchBurnoutWindow::default();
        for i in 0..7 {
            assert!(!win.record_turn_off(i * 4));
            assert!(!win.is_burned_out(i * 4));
        }
        assert!(win.record_turn_off(28));
        assert!(win.is_burned_out(50));
        // 超过 60 gt 后最早的记录滑出窗口，自动恢复
        assert!(!win.is_burned_out(61));
    }
}
