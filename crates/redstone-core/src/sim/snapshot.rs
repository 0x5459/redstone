use crate::block::{BlockState, InstanceId, PortId, SubWorldId};
use crate::design::WorldRules;
use crate::error::CoreError;
use crate::item::Inventory;
use crate::math::{BlockPos, WorldBounds};
use crate::module::{PortDir, PortKind};
use crate::observe::InstancePath;
use crate::sim::Simulation;
use crate::sim::ticks::{BlockEvent, BlockEventQueue, ScheduledTileTick, TileTickQueue};
use crate::world::{
    ChipPlacement, DroppedItemStack, HopperRuntime, MovingBlockState, NativeInstanceId, SubWorld,
    TorchBurnoutWindow,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// 单个子世界的全量无损运行态快照。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SubWorldSnapshot {
    pub id: SubWorldId,
    pub parent: Option<(SubWorldId, InstanceId)>,
    pub bounds: Option<WorldBounds>,
    pub blocks: Vec<([i32; 3], BlockState)>,
    pub inventories: Vec<([i32; 3], Inventory)>,
    pub hoppers: Vec<([i32; 3], HopperRuntime)>,
    pub torch_burnouts: Vec<([i32; 3], TorchBurnoutWindow)>,
    pub moving_blocks: Vec<([i32; 3], MovingBlockState)>,
    pub dropped_items: Vec<([i32; 3], Vec<DroppedItemStack>)>,
    pub chips: BTreeMap<InstanceId, ChipPlacement>,
    pub port_anchors: BTreeMap<PortId, BlockPos>,
    pub inner_port_meta: BTreeMap<PortId, (PortKind, PortDir)>,
    pub awake: bool,
}

/// 单个原生行为芯片的运行态快照。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NativeStateSnapshot {
    pub id: NativeInstanceId,
    pub inputs: BTreeMap<PortId, u8>,
    pub outputs: BTreeMap<PortId, u8>,
    pub dirty: bool,
    pub next_wakeup: Option<u64>,
    pub custom_state: serde_json::Value,
}

/// 整个仿真器的全量确定性快照（支持 JSON 序列化、回滚与跨平台复现）。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SimSnapshot {
    pub schema_version: u32,
    pub tick: u64,
    pub rules: WorldRules,
    pub subworlds: Vec<SubWorldSnapshot>,
    pub native_states: Vec<NativeStateSnapshot>,
    pub tile_ticks: Vec<ScheduledTileTick>,
    pub tile_tick_next_seq: u64,
    pub block_events: Vec<BlockEvent>,
    pub world_paths: Vec<InstancePath>,
}

impl SimSnapshot {
    pub const SCHEMA_VERSION: u32 = 1;
}

fn to_arr(p: BlockPos) -> [i32; 3] {
    [p.x, p.y, p.z]
}

fn from_arr(a: [i32; 3]) -> BlockPos {
    BlockPos::new(a[0], a[1], a[2])
}

impl Simulation {
    /// 捕获当前时刻的全量运行态快照（含所有嵌套子世界、计划刻、移动活塞、漏斗冷却、掉落物与原生芯片状态）。
    pub fn snapshot(&self) -> SimSnapshot {
        let subworlds = self
            .subworlds
            .iter()
            .map(|w| SubWorldSnapshot {
                id: w.id,
                parent: w.parent,
                bounds: w.bounds,
                blocks: w.grid.iter_non_air().map(|(p, s)| (to_arr(p), s)).collect(),
                inventories: w
                    .inventories
                    .iter()
                    .map(|(&p, v)| (to_arr(p), v.clone()))
                    .collect(),
                hoppers: w.hoppers.iter().map(|(&p, &v)| (to_arr(p), v)).collect(),
                torch_burnouts: w
                    .torch_burnouts
                    .iter()
                    .map(|(&p, v)| (to_arr(p), v.clone()))
                    .collect(),
                moving_blocks: w
                    .moving_blocks
                    .iter()
                    .map(|(&p, v)| (to_arr(p), v.clone()))
                    .collect(),
                dropped_items: w
                    .dropped_items
                    .iter()
                    .map(|(&p, v)| (to_arr(p), v.clone()))
                    .collect(),
                chips: w.chips.clone(),
                port_anchors: w.port_anchors.clone(),
                inner_port_meta: w.inner_port_meta.clone(),
                awake: w.awake,
            })
            .collect();

        let native_states = self
            .native_instances
            .iter()
            .map(|rt| NativeStateSnapshot {
                id: rt.id,
                inputs: rt.inputs.clone(),
                outputs: rt.outputs.clone(),
                dirty: rt.dirty,
                next_wakeup: rt.next_wakeup,
                custom_state: rt.module.save_state(),
            })
            .collect();

        let (tile_ticks, tile_tick_next_seq) = self.tile_ticks.export_entries();

        SimSnapshot {
            schema_version: SimSnapshot::SCHEMA_VERSION,
            tick: self.tick,
            rules: self.rules.clone(),
            subworlds,
            native_states,
            tile_ticks,
            tile_tick_next_seq,
            block_events: self.block_events.export_entries(),
            world_paths: self.world_paths.clone(),
        }
    }

    /// 将当前仿真实例无损回滚至先前保存的 `SimSnapshot`。
    pub fn restore(&mut self, snap: &SimSnapshot) -> Result<(), CoreError> {
        if snap.schema_version != SimSnapshot::SCHEMA_VERSION {
            return Err(CoreError::UnsupportedSchemaVersion {
                found: snap.schema_version,
                supported: SimSnapshot::SCHEMA_VERSION,
            });
        }
        if snap.native_states.len() != self.native_instances.len() {
            return Err(CoreError::SnapshotMismatch {
                reason: format!(
                    "native instance count mismatch: snapshot has {}, sim has {}",
                    snap.native_states.len(),
                    self.native_instances.len()
                ),
            });
        }

        // 先尝试恢复全部原生芯片内部状态，确保失败时不留下半更新状态
        for (rt, ns) in self
            .native_instances
            .iter_mut()
            .zip(snap.native_states.iter())
        {
            rt.module.load_state(&ns.custom_state)?;
            rt.inputs = ns.inputs.clone();
            rt.outputs = ns.outputs.clone();
            rt.dirty = ns.dirty;
            rt.next_wakeup = ns.next_wakeup;
        }

        let mut restored_worlds = Vec::with_capacity(snap.subworlds.len());
        for ws in &snap.subworlds {
            let mut w = SubWorld::new(ws.id, ws.parent, ws.bounds);
            for &(arr, st) in &ws.blocks {
                w.grid.set(from_arr(arr), st);
            }
            for (arr, inv) in &ws.inventories {
                w.inventories.insert(from_arr(*arr), inv.clone());
            }
            for &(arr, hr) in &ws.hoppers {
                w.hoppers.insert(from_arr(arr), hr);
            }
            for (arr, tb) in &ws.torch_burnouts {
                w.torch_burnouts.insert(from_arr(*arr), tb.clone());
            }
            for (arr, mb) in &ws.moving_blocks {
                w.moving_blocks.insert(from_arr(*arr), mb.clone());
            }
            for (arr, di) in &ws.dropped_items {
                w.dropped_items.insert(from_arr(*arr), di.clone());
            }
            w.chips = ws.chips.clone();
            w.port_anchors = ws.port_anchors.clone();
            w.inner_port_meta = ws.inner_port_meta.clone();
            w.awake = ws.awake;
            restored_worlds.push(w);
        }

        let mut path_index = BTreeMap::new();
        for (idx, p) in snap.world_paths.iter().enumerate() {
            path_index.insert(p.clone(), SubWorldId(idx as u32));
        }

        self.tick = snap.tick;
        self.rules = snap.rules.clone();
        self.subworlds = restored_worlds;
        self.world_paths = snap.world_paths.clone();
        self.path_index = path_index;
        self.tile_ticks = TileTickQueue::from_entries(&snap.tile_ticks, snap.tile_tick_next_seq);
        self.block_events = BlockEventQueue::from_entries(&snap.block_events);
        self.pending_deltas.clear();
        Ok(())
    }
}
