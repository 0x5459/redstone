pub mod items;
pub mod piston;
pub mod power;
pub mod rng;
pub mod snapshot;
pub mod ticks;
pub mod wire;

pub use snapshot::{NativeStateSnapshot, SimSnapshot, SubWorldSnapshot};

use crate::block::{BlockState, InstanceId, PistonReaction, PortId, SubWorldId};
use crate::design::{Project, WorldBlueprint, WorldRules};
use crate::error::CoreError;
use crate::item::{Inventory, ItemStack};
use crate::math::{BlockPos, Dir, HorizontalDir};
use crate::module::{
    ConfigTarget, ConfigValue, ModuleBody, ModuleDef, NativeCtx, NativeModule, NativeRegistry,
    PortKind, validate_project,
};
use crate::observe::{
    DeltaEvent, DeltaSubscriptions, FeedbackKind, InstancePath, ProbeId, ProbeRuntime, ProbeTarget,
    ProbeValue, ScopedDelta,
};
use crate::sim::items::compute_plate_power;
use crate::sim::piston::solve_piston_move;
use crate::sim::power::{
    comparator_target_output_in_sim, component_has_any_signal, diode_faces_diode, piston_is_powered,
    repeater_is_locked, repeater_rear_signal, torch_is_powered,
};
use crate::sim::ticks::{BlockEvent, BlockEventKind, BlockEventQueue, TickPriority, TileTickQueue};
use crate::sim::wire::{SignalNode, compute_wire_mask, solve_signal_network};
use crate::world::{
    ChipBackend, ChipPlacement, MovingBlockState, NativeInstanceId, OuterPortBinding, SubWorld,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// 原生行为芯片运行态包装。
pub struct NativeRuntime {
    pub id: NativeInstanceId,
    pub parent_world: SubWorldId,
    pub instance_id: InstanceId,
    pub module: Box<dyn NativeModule>,
    pub inputs: BTreeMap<PortId, u8>,
    pub outputs: BTreeMap<PortId, u8>,
    pub dirty: bool,
    pub next_wakeup: Option<u64>,
}

/// 仿真运行中可注入的外部交互指令。
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum SimCommand {
    ToggleLever {
        path: InstancePath,
        pos: BlockPos,
    },
    PressButton {
        path: InstancePath,
        pos: BlockPos,
    },
    ToggleWireDotMode {
        path: InstancePath,
        pos: BlockPos,
    },
    SetTargetPower {
        path: InstancePath,
        pos: BlockPos,
        power: u8,
    },
    SetBlock {
        path: InstancePath,
        pos: BlockPos,
        state: BlockState,
    },
    SetInventory {
        path: InstancePath,
        pos: BlockPos,
        inventory: Inventory,
    },
    SpawnDroppedItem {
        path: InstancePath,
        pos: BlockPos,
        stack: ItemStack,
    },
}

/// 单次 `step` 的执行报告。
#[derive(Clone, Debug, PartialEq)]
pub struct StepReport {
    pub tick: u64,
    pub ticks_executed: u64,
    pub deltas: Vec<ScopedDelta>,
}

/// 稳态运行结果。
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum StableOutcome {
    Stabilized { ticks_executed: u64 },
    MaxTicksReached { ticks_executed: u64 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct StableReport {
    pub tick: u64,
    pub outcome: StableOutcome,
    pub deltas: Vec<ScopedDelta>,
}

/// 红石仿真运行态引擎（支持扁平多子世界 Arena、0 刻跨芯片信号/物品流与 Rust 原生行为模块）。
pub struct Simulation {
    pub(crate) tick: u64,
    pub(crate) rules: WorldRules,
    pub(crate) subworlds: Vec<SubWorld>,
    pub(crate) native_instances: Vec<NativeRuntime>,
    pub(crate) path_index: BTreeMap<InstancePath, SubWorldId>,
    pub(crate) world_paths: Vec<InstancePath>,
    pub(crate) tile_ticks: TileTickQueue,
    pub(crate) block_events: BlockEventQueue,
    pub(crate) subscriptions: DeltaSubscriptions,
    pub(crate) probes: Vec<ProbeRuntime>,
    pub(crate) next_probe_id: u32,
    pub(crate) pending_deltas: Vec<ScopedDelta>,
    pub(crate) emit_deltas: bool,
}

impl Simulation {
    /// 便捷构造函数（无原生模块依赖），校验失败时 panic；带原生模块或需处理校验错误时请使用 `try_from_project`。
    pub fn from_project(project: &Project) -> Self {
        let empty = NativeRegistry::new();
        Self::try_from_project(project, &empty).expect("project validation failed")
    }

    /// 完整构造函数：先执行全量静态校验（无环依赖、端口绑定、外壳冲突、配置类型、原生工厂），再递归实例化全部子世界与原生模块。
    pub fn try_from_project(
        project: &Project,
        natives: &NativeRegistry,
    ) -> Result<Self, CoreError> {
        if let Err(errors) = validate_project(project, natives) {
            return Err(CoreError::ValidationFailed(errors));
        }

        let root = SubWorld::new(SubWorldId(0), None, project.root.bounds);
        let mut path_index = BTreeMap::new();
        path_index.insert(InstancePath::root(), SubWorldId(0));

        let mut sim = Self {
            tick: 0,
            rules: project.rules.clone(),
            subworlds: vec![root],
            native_instances: Vec::new(),
            path_index,
            world_paths: vec![InstancePath::root()],
            tile_ticks: TileTickQueue::new(),
            block_events: BlockEventQueue::new(),
            subscriptions: DeltaSubscriptions::default(),
            probes: Vec::new(),
            next_probe_id: 1,
            pending_deltas: Vec::new(),
            emit_deltas: false,
        };

        sim.instantiate_blueprint(
            SubWorldId(0),
            InstancePath::root(),
            &project.root,
            None,
            None,
            project,
            natives,
        )?;

        sim.bootstrap_all_worlds();
        sim.pending_deltas.clear();
        sim.emit_deltas = true;
        Ok(sim)
    }

    #[allow(clippy::too_many_arguments)]
    fn instantiate_blueprint(
        &mut self,
        wid: SubWorldId,
        path: InstancePath,
        bp: &WorldBlueprint,
        own_def: Option<&ModuleDef>,
        config_values: Option<&BTreeMap<String, ConfigValue>>,
        project: &Project,
        natives: &NativeRegistry,
    ) -> Result<(), CoreError> {
        // 1. 写入普通方块与初始容器
        for (&pos, &state) in &bp.blocks {
            self.subworlds[wid.0 as usize].set_block(pos, state);
            match state {
                BlockState::RedstonePort { port_id, .. } | BlockState::ItemPort { port_id, .. } => {
                    self.subworlds[wid.0 as usize]
                        .port_anchors
                        .insert(port_id, pos);
                }
                _ => {}
            }
        }
        for (&pos, inv) in &bp.inventories {
            if self.subworlds[wid.0 as usize].get_block(pos).has_inventory() {
                self.subworlds[wid.0 as usize]
                    .inventories
                    .insert(pos, inv.clone());
            }
        }

        // 2. 记录本子世界作为封装模块时的端口元数据，并应用 ConfigSlot 初态覆写
        if let Some(def) = own_def {
            for p in &def.ports {
                self.subworlds[wid.0 as usize]
                    .inner_port_meta
                    .insert(p.id, (p.kind, p.dir));
            }
            if let Some(cfg) = config_values {
                for slot in &def.config_slots {
                    let val = cfg.get(&slot.key).unwrap_or(&slot.default_value);
                    if let ConfigTarget::BlockAt(pos) = slot.target {
                        self.apply_config_override(wid, pos, val);
                    }
                }
            }
        }

        // 3. 递归实例化放置在当前世界中的所有下一级封装芯片
        for (&inst_id, inst) in &bp.instances {
            let def = &project.modules[&inst.module_id];

            // 合并默认配置与实例级覆写
            let mut merged_cfg = BTreeMap::new();
            for slot in &def.config_slots {
                merged_cfg.insert(slot.key.clone(), slot.default_value.clone());
            }
            for (k, v) in &inst.config_overrides {
                merged_cfg.insert(k.clone(), v.clone());
            }

            // 预计算变换后的外表面引脚映射表
            let mut outer_ports = BTreeMap::new();
            let mut port_to_outer = BTreeMap::new();
            for p in &def.ports {
                let [tx, ty, tz] = inst.transform.apply_pos(p.local_pos, def.shell_size);
                let shell_pos = BlockPos::new(
                    inst.origin.x + tx as i32,
                    inst.origin.y + ty as i32,
                    inst.origin.z + tz as i32,
                );
                let outer_face = inst.transform.apply_dir(p.outer_face);
                outer_ports.insert(
                    (shell_pos, outer_face),
                    OuterPortBinding {
                        port_id: p.id,
                        kind: p.kind,
                        dir: p.dir,
                        last_power: 0,
                    },
                );
                port_to_outer.insert(p.id, (shell_pos, outer_face));
            }

            // 在父世界中填充刚性外壳占位方块
            let [rw, rh, rd] = inst.transform.rotated_size(def.shell_size);
            for lx in 0..rw {
                for ly in 0..rh {
                    for lz in 0..rd {
                        let spos = BlockPos::new(
                            inst.origin.x + lx as i32,
                            inst.origin.y + ly as i32,
                            inst.origin.z + lz as i32,
                        );
                        self.subworlds[wid.0 as usize]
                            .set_block(spos, BlockState::ChipShell { instance_id: inst_id });
                    }
                }
            }

            let backend = match &def.body {
                ModuleBody::SubWorld(child_bp) => {
                    let child_wid = SubWorldId(self.subworlds.len() as u32);
                    let child_path = path.child(inst_id);
                    self.subworlds.push(SubWorld::new(
                        child_wid,
                        Some((wid, inst_id)),
                        child_bp.bounds,
                    ));
                    self.path_index.insert(child_path.clone(), child_wid);
                    self.world_paths.push(child_path.clone());

                    let placement = ChipPlacement {
                        id: inst_id,
                        label: inst.label.clone(),
                        module_id: inst.module_id.clone(),
                        origin: inst.origin,
                        transform: inst.transform,
                        shell_size: def.shell_size,
                        backend: ChipBackend::SubWorld(child_wid),
                        outer_ports,
                        port_to_outer,
                    };
                    self.subworlds[wid.0 as usize]
                        .chips
                        .insert(inst_id, placement);

                    self.instantiate_blueprint(
                        child_wid,
                        child_path,
                        child_bp,
                        Some(def),
                        Some(&merged_cfg),
                        project,
                        natives,
                    )?;
                    ChipBackend::SubWorld(child_wid)
                }
                ModuleBody::Native { native_type_id } => {
                    let module = natives.create(native_type_id, def, &merged_cfg)?;
                    let nid = NativeInstanceId(self.native_instances.len() as u32);
                    let mut inputs = BTreeMap::new();
                    let mut outputs = BTreeMap::new();
                    for p in &def.ports {
                        if p.kind == PortKind::Redstone {
                            if p.dir.accepts_external_in() {
                                inputs.insert(p.id, 0);
                            }
                            if p.dir.drives_external_out() {
                                outputs.insert(p.id, 0);
                            }
                        }
                    }
                    self.native_instances.push(NativeRuntime {
                        id: nid,
                        parent_world: wid,
                        instance_id: inst_id,
                        module,
                        inputs,
                        outputs,
                        dirty: true,
                        next_wakeup: None,
                    });
                    let placement = ChipPlacement {
                        id: inst_id,
                        label: inst.label.clone(),
                        module_id: inst.module_id.clone(),
                        origin: inst.origin,
                        transform: inst.transform,
                        shell_size: def.shell_size,
                        backend: ChipBackend::Native(nid),
                        outer_ports,
                        port_to_outer,
                    };
                    self.subworlds[wid.0 as usize]
                        .chips
                        .insert(inst_id, placement);
                    ChipBackend::Native(nid)
                }
            };
            let _ = backend;
        }

        Ok(())
    }

    fn apply_config_override(&mut self, wid: SubWorldId, pos: BlockPos, val: &ConfigValue) {
        let world = &mut self.subworlds[wid.0 as usize];
        match val {
            ConfigValue::Inventory(inv) => {
                if world.get_block(pos).has_inventory() {
                    world.inventories.insert(pos, inv.clone());
                }
            }
            ConfigValue::Bool(b) => match world.get_block(pos) {
                BlockState::Lever { attach, facing, .. } => {
                    world.set_block(
                        pos,
                        BlockState::Lever {
                            attach,
                            facing,
                            powered: *b,
                        },
                    );
                }
                BlockState::CopperBulb { powered, .. } => {
                    world.set_block(
                        pos,
                        BlockState::CopperBulb {
                            lit: *b,
                            powered,
                        },
                    );
                }
                _ => {}
            },
            ConfigValue::RepeaterDelay(d) => {
                if let BlockState::Repeater {
                    facing,
                    powered,
                    locked,
                    ..
                } = world.get_block(pos)
                {
                    world.set_block(
                        pos,
                        BlockState::Repeater {
                            facing,
                            delay: (*d).clamp(1, 4),
                            powered,
                            locked,
                        },
                    );
                }
            }
            ConfigValue::ComparatorMode(mode) => {
                if let BlockState::Comparator { facing, output, .. } = world.get_block(pos) {
                    world.set_block(
                        pos,
                        BlockState::Comparator {
                            facing,
                            mode: *mode,
                            output,
                        },
                    );
                }
            }
            ConfigValue::Integer(_) | ConfigValue::Bytes(_) => {}
        }
    }

    /// 全局跨子世界初始化：更新所有红石粉连接、运行跨世界信号求解与原生模块初态求值、评估全部元件。
    fn bootstrap_all_worlds(&mut self) {
        let mut seeds = BTreeSet::new();
        let mut all_blocks = Vec::new();

        for wid_idx in 0..self.subworlds.len() {
            let wid = SubWorldId(wid_idx as u32);
            let blocks: Vec<(BlockPos, BlockState)> =
                self.subworlds[wid_idx].grid.iter_non_air().collect();
            for (pos, state) in blocks {
                if let BlockState::RedstoneWire { power, mask } = state {
                    let new_mask =
                        compute_wire_mask(&self.subworlds[wid_idx], pos, mask.is_dot_mode());
                    self.subworlds[wid_idx].set_block(
                        pos,
                        BlockState::RedstoneWire {
                            power,
                            mask: new_mask,
                        },
                    );
                    seeds.insert(SignalNode::Wire(wid, pos));
                }
                all_blocks.push((wid, pos));
            }
            for (&inst_id, chip) in &self.subworlds[wid_idx].chips {
                for binding in chip.outer_ports.values() {
                    if binding.kind == PortKind::Redstone {
                        seeds.insert(SignalNode::Port(wid, inst_id, binding.port_id));
                    }
                }
            }
        }

        // 先执行一次原生模块初始化求值
        for nid_idx in 0..self.native_instances.len() {
            let changed = self.invoke_native_module(NativeInstanceId(nid_idx as u32));
            seeds.extend(changed);
        }

        if !seeds.is_empty() {
            let _ = self.flush_cross_world_signals(seeds.clone(), true);
        }

        for (wid, pos) in all_blocks {
            self.evaluate_component(wid, pos, false);
        }

        if !seeds.is_empty() {
            let _ = self.flush_cross_world_signals(seeds, true);
        }
    }

    #[inline]
    pub fn tick(&self) -> u64 {
        self.tick
    }

    #[inline]
    pub fn rules(&self) -> &WorldRules {
        &self.rules
    }

    #[inline]
    pub fn is_quiescent(&self) -> bool {
        self.tile_ticks.is_empty()
            && self.block_events.is_empty()
            && self.subworlds.iter().all(|w| w.moving_blocks.is_empty())
            && self
                .native_instances
                .iter()
                .all(|n| !n.dirty && n.next_wakeup.is_none())
            && !self.has_active_hoppers()
            && !self.has_falling_dropped_items()
    }

    pub fn resolve_world(&self, path: &InstancePath) -> Result<SubWorldId, CoreError> {
        self.path_index
            .get(path)
            .copied()
            .ok_or_else(|| CoreError::SubWorldNotFound(path.clone()))
    }

    pub fn get_block(&self, path: &InstancePath, pos: BlockPos) -> Result<BlockState, CoreError> {
        let wid = self.resolve_world(path)?;
        Ok(self.subworlds[wid.0 as usize].get_block(pos))
    }

    pub fn get_inventory(
        &self,
        path: &InstancePath,
        pos: BlockPos,
    ) -> Result<Option<&Inventory>, CoreError> {
        let wid = self.resolve_world(path)?;
        Ok(self.subworlds[wid.0 as usize].inventories.get(&pos))
    }

    pub fn dropped_item_total(&self, path: &InstancePath, pos: BlockPos) -> Result<u32, CoreError> {
        let wid = self.resolve_world(path)?;
        Ok(self.subworlds[wid.0 as usize].dropped_item_total_at(pos))
    }

    /// 列出指定子世界中的全部非空气方块（供渲染层与 WASM 快照构建使用）。
    pub fn list_blocks(&self, path: &InstancePath) -> Result<Vec<(BlockPos, BlockState)>, CoreError> {
        let wid = self.resolve_world(path)?;
        Ok(self.subworlds[wid.0 as usize].grid.iter_non_air().collect())
    }

    /// 列出指定子世界中所有正在移动的活塞方块状态。
    pub fn list_moving_blocks(
        &self,
        path: &InstancePath,
    ) -> Result<Vec<(BlockPos, MovingBlockState)>, CoreError> {
        let wid = self.resolve_world(path)?;
        Ok(self.subworlds[wid.0 as usize]
            .moving_blocks
            .iter()
            .map(|(&p, mb)| (p, mb.clone()))
            .collect())
    }

    /// 列出指定子世界内摆放的所有下一级封装芯片实例。
    pub fn list_chips(&self, path: &InstancePath) -> Result<Vec<&ChipPlacement>, CoreError> {
        let wid = self.resolve_world(path)?;
        Ok(self.subworlds[wid.0 as usize].chips.values().collect())
    }

    /// 列出指定子世界内所有容器及其库存。
    pub fn list_inventories(
        &self,
        path: &InstancePath,
    ) -> Result<Vec<(BlockPos, &Inventory)>, CoreError> {
        let wid = self.resolve_world(path)?;
        Ok(self.subworlds[wid.0 as usize]
            .inventories
            .iter()
            .map(|(&p, inv)| (p, inv))
            .collect())
    }

    /// 列出指定子世界内所有轻量离散掉落物格。
    pub fn list_dropped_items(
        &self,
        path: &InstancePath,
    ) -> Result<Vec<(BlockPos, &[crate::world::DroppedItemStack])>, CoreError> {
        let wid = self.resolve_world(path)?;
        Ok(self.subworlds[wid.0 as usize]
            .dropped_items
            .iter()
            .map(|(&p, list)| (p, list.as_slice()))
            .collect())
    }

    /// 获取当前子世界路径的层级面包屑信息（用于钻入封装芯片时展示导航路径）。
    pub fn path_breadcrumbs(
        &self,
        path: &InstancePath,
    ) -> Result<Vec<(InstanceId, String, crate::module::ModuleId)>, CoreError> {
        let mut crumbs = Vec::with_capacity(path.0.len());
        let mut cur_wid = SubWorldId(0);
        for &inst_id in &path.0 {
            let chip = self.subworlds[cur_wid.0 as usize]
                .chips
                .get(&inst_id)
                .ok_or_else(|| CoreError::SubWorldNotFound(path.clone()))?;
            let label = chip
                .label
                .clone()
                .unwrap_or_else(|| format!("{}#{}", chip.module_id.0, inst_id.0));
            crumbs.push((inst_id, label, chip.module_id.clone()));
            match chip.backend {
                ChipBackend::SubWorld(next_w) => cur_wid = next_w,
                ChipBackend::Native(_) => {
                    return Err(CoreError::SubWorldNotFound(path.clone()));
                }
            }
        }
        Ok(crumbs)
    }

    /// 读取父世界内指定封装芯片某个红石引脚当前的信号强度（0..=15）。
    pub fn read_chip_port(
        &self,
        path: &InstancePath,
        instance_id: InstanceId,
        port_id: PortId,
    ) -> Result<Option<u8>, CoreError> {
        let wid = self.resolve_world(path)?;
        let val = self.subworlds[wid.0 as usize]
            .chips
            .get(&instance_id)
            .and_then(|c| {
                let outer = c.port_to_outer.get(&port_id)?;
                c.outer_ports.get(outer).map(|b| b.last_power)
            });
        Ok(val)
    }

    pub fn read_signal(&self, path: &InstancePath, pos: BlockPos) -> Result<u8, CoreError> {
        let state = self.get_block(path, pos)?;
        let val = match state {
            BlockState::RedstoneWire { power, .. } => power,
            BlockState::Comparator { output, .. } => output,
            BlockState::Repeater { powered, .. }
            | BlockState::Observer { powered, .. }
            | BlockState::Lever { powered, .. }
            | BlockState::Button { powered, .. } => {
                if powered { 15 } else { 0 }
            }
            BlockState::RedstoneTorch { lit, .. }
            | BlockState::RedstoneLamp { lit }
            | BlockState::CopperBulb { lit, .. } => {
                if lit { 15 } else { 0 }
            }
            BlockState::RedstoneBlock => 15,
            BlockState::PressurePlate { power, .. }
            | BlockState::Target { power }
            | BlockState::RedstonePort { power, .. } => power,
            _ => 0,
        };
        Ok(val)
    }

    pub fn subscribe(&mut self, path: InstancePath) {
        self.subscriptions.subscribe(path);
    }

    pub fn unsubscribe(&mut self, path: &InstancePath) {
        self.subscriptions.unsubscribe(path);
    }

    pub fn add_probe(&mut self, name: impl Into<String>, target: ProbeTarget) -> ProbeId {
        let id = ProbeId(self.next_probe_id);
        self.next_probe_id += 1;
        let mut probe = ProbeRuntime::new(id, name, target);
        if let Some(val) = self.sample_probe_target(&probe.target) {
            probe.record(self.tick, val);
        }
        self.probes.push(probe);
        id
    }

    pub fn remove_probe(&mut self, id: ProbeId) -> bool {
        if let Some(idx) = self.probes.iter().position(|p| p.id == id) {
            self.probes.swap_remove(idx);
            true
        } else {
            false
        }
    }

    pub fn probe(&self, id: ProbeId) -> Option<&ProbeRuntime> {
        self.probes.iter().find(|p| p.id == id)
    }

    pub fn apply(&mut self, cmd: SimCommand) -> Result<Vec<ScopedDelta>, CoreError> {
        self.pending_deltas.clear();
        match cmd {
            SimCommand::ToggleLever { path, pos } => {
                let wid = self.resolve_world(&path)?;
                let state = self.subworlds[wid.0 as usize].get_block(pos);
                let BlockState::Lever {
                    attach,
                    facing,
                    powered,
                } = state
                else {
                    return Err(CoreError::InvalidInteraction {
                        pos,
                        action: "toggle_lever",
                    });
                };
                let new_powered = !powered;
                let next = BlockState::Lever {
                    attach,
                    facing,
                    powered: new_powered,
                };
                self.write_block_and_propagate(wid, pos, next, Some(attach.attached_dir(facing)));
                self.push_feedback(
                    wid,
                    pos,
                    FeedbackKind::SwitchToggled { on: new_powered },
                );
            }
            SimCommand::PressButton { path, pos } => {
                let wid = self.resolve_world(&path)?;
                let state = self.subworlds[wid.0 as usize].get_block(pos);
                let BlockState::Button {
                    kind,
                    attach,
                    facing,
                    powered,
                } = state
                else {
                    return Err(CoreError::InvalidInteraction {
                        pos,
                        action: "press_button",
                    });
                };
                if !powered {
                    let next = BlockState::Button {
                        kind,
                        attach,
                        facing,
                        powered: true,
                    };
                    self.write_block_and_propagate(
                        wid,
                        pos,
                        next,
                        Some(attach.attached_dir(facing)),
                    );
                    self.push_feedback(wid, pos, FeedbackKind::SwitchToggled { on: true });
                    self.tile_ticks.schedule_if_absent(
                        wid,
                        pos,
                        self.tick + kind.pulse_ticks(),
                        TickPriority::Normal,
                    );
                }
            }
            SimCommand::ToggleWireDotMode { path, pos } => {
                let wid = self.resolve_world(&path)?;
                let state = self.subworlds[wid.0 as usize].get_block(pos);
                let BlockState::RedstoneWire { power, mask } = state else {
                    return Err(CoreError::InvalidInteraction {
                        pos,
                        action: "toggle_wire_dot_mode",
                    });
                };
                let new_mask =
                    compute_wire_mask(&self.subworlds[wid.0 as usize], pos, !mask.is_dot_mode());
                let next = BlockState::RedstoneWire {
                    power,
                    mask: new_mask,
                };
                self.write_block_and_propagate(wid, pos, next, None);
            }
            SimCommand::SetTargetPower { path, pos, power } => {
                let wid = self.resolve_world(&path)?;
                let state = self.subworlds[wid.0 as usize].get_block(pos);
                if !matches!(state, BlockState::Target { .. }) {
                    return Err(CoreError::InvalidInteraction {
                        pos,
                        action: "set_target_power",
                    });
                }
                let next = BlockState::Target {
                    power: power.min(15),
                };
                self.write_block_and_propagate(wid, pos, next, None);
            }
            SimCommand::SetBlock { path, pos, state } => {
                let wid = self.resolve_world(&path)?;
                if let Some(bounds) = self.subworlds[wid.0 as usize].bounds
                    && !bounds.contains(pos)
                {
                    return Err(CoreError::OutOfBounds { pos, bounds });
                }
                let prev = self.subworlds[wid.0 as usize].get_block(pos);
                let extra_dir = strong_target_dir(prev).or_else(|| strong_target_dir(state));
                self.write_block_and_propagate(wid, pos, state, extra_dir);
            }
            SimCommand::SetInventory {
                path,
                pos,
                inventory,
            } => {
                let wid = self.resolve_world(&path)?;
                if !self.subworlds[wid.0 as usize].get_block(pos).has_inventory() {
                    return Err(CoreError::NotAContainer { pos });
                }
                self.subworlds[wid.0 as usize]
                    .inventories
                    .insert(pos, inventory);
                self.emit_inventory_changed(wid, pos);
            }
            SimCommand::SpawnDroppedItem { path, pos, stack } => {
                let wid = self.resolve_world(&path)?;
                if let Some(bounds) = self.subworlds[wid.0 as usize].bounds
                    && !bounds.contains(pos)
                {
                    return Err(CoreError::OutOfBounds { pos, bounds });
                }
                let total = self.subworlds[wid.0 as usize].spawn_dropped_item(pos, stack);
                self.push_delta(
                    wid,
                    DeltaEvent::DroppedItemsChanged {
                        pos,
                        total_count: total,
                    },
                );
                self.recheck_pressure_plate_at(wid, pos);
            }
        }
        self.sample_all_probes();
        Ok(std::mem::take(&mut self.pending_deltas))
    }

    pub fn step(&mut self, ticks: u64) -> StepReport {
        self.pending_deltas.clear();
        for _ in 0..ticks {
            self.step_one_tick();
        }
        StepReport {
            tick: self.tick,
            ticks_executed: ticks,
            deltas: std::mem::take(&mut self.pending_deltas),
        }
    }

    pub fn run_until_stable(&mut self, max_ticks: u64) -> StableReport {
        self.pending_deltas.clear();
        let mut executed = 0;
        while !self.is_quiescent() && executed < max_ticks {
            self.step_one_tick();
            executed += 1;
        }
        let outcome = if self.is_quiescent() {
            StableOutcome::Stabilized {
                ticks_executed: executed,
            }
        } else {
            StableOutcome::MaxTicksReached {
                ticks_executed: executed,
            }
        };
        StableReport {
            tick: self.tick,
            outcome,
            deltas: std::mem::take(&mut self.pending_deltas),
        }
    }

    fn step_one_tick(&mut self) {
        self.tick += 1;
        let current_tick = self.tick;

        // Phase 1: 计划刻（按 (priority, seq) 确定性顺序）
        while let Some(scheduled) = self.tile_ticks.pop_due(current_tick) {
            self.execute_tile_tick(scheduled.world, scheduled.pos);
        }

        // Phase 2: 方块事件（FIFO）
        while let Some(event) = self.block_events.pop() {
            self.execute_block_event(event);
        }

        // Phase 3: 方块实体与轻量实体刻 + 原生行为芯片定时唤醒
        self.tick_moving_blocks();
        self.tick_hoppers();
        self.tick_dropped_items();
        self.tick_native_modules();

        // Phase 4: 更新休眠标记并采集探针波形
        let active_global = !self.is_quiescent();
        for w in &mut self.subworlds {
            w.awake = active_global;
        }
        self.sample_all_probes();
    }

    fn tick_native_modules(&mut self) {
        let now = self.tick;
        let mut seeds = BTreeSet::new();
        for nid_idx in 0..self.native_instances.len() {
            let should_run = self.native_instances[nid_idx].dirty
                || self.native_instances[nid_idx].next_wakeup == Some(now);
            if should_run {
                if self.native_instances[nid_idx].next_wakeup == Some(now) {
                    self.native_instances[nid_idx].next_wakeup = None;
                }
                let changed = self.invoke_native_module(NativeInstanceId(nid_idx as u32));
                seeds.extend(changed);
            }
        }
        if !seeds.is_empty() {
            let notify = self.flush_cross_world_signals(seeds, true);
            for (wid, pos) in notify {
                self.evaluate_component(wid, pos, true);
            }
        }
    }

    fn invoke_native_module(&mut self, nid: NativeInstanceId) -> Vec<SignalNode> {
        let idx = nid.0 as usize;
        let old_outputs = self.native_instances[idx].outputs.clone();
        let pw = self.native_instances[idx].parent_world;
        let inst_id = self.native_instances[idx].instance_id;

        {
            let rt = &mut self.native_instances[idx];
            rt.dirty = false;
            let mut ctx = NativeCtx {
                tick: self.tick,
                redstone_inputs: &rt.inputs,
                redstone_outputs: &mut rt.outputs,
                next_wakeup: &mut rt.next_wakeup,
            };
            rt.module.on_tick(&mut ctx);
        }

        let mut changed_ports = Vec::new();
        for (&port_id, &new_val) in &self.native_instances[idx].outputs {
            let clamped = new_val.min(15);
            let old_val = old_outputs.get(&port_id).copied().unwrap_or(0);
            if clamped != old_val {
                changed_ports.push(SignalNode::Port(pw, inst_id, port_id));
            }
        }
        changed_ports
    }

    fn execute_tile_tick(&mut self, wid: SubWorldId, pos: BlockPos) {
        let state = self.subworlds[wid.0 as usize].get_block(pos);
        match state {
            BlockState::RedstoneTorch { mount, lit } => {
                let powered = torch_is_powered(&self.subworlds[wid.0 as usize], pos, mount);
                if lit && powered {
                    let burned_now = if self.rules.torch_burnout {
                        let win = self.subworlds[wid.0 as usize]
                            .torch_burnouts
                            .entry(pos)
                            .or_default();
                        win.record_turn_off(self.tick)
                    } else {
                        false
                    };
                    let next = BlockState::RedstoneTorch { mount, lit: false };
                    self.write_block_and_propagate(wid, pos, next, Some(Dir::Up));
                    if burned_now {
                        self.push_feedback(wid, pos, FeedbackKind::TorchBurnedOut);
                        self.tile_ticks.schedule_if_absent(
                            wid,
                            pos,
                            self.tick + 160,
                            TickPriority::Normal,
                        );
                    }
                } else if !lit && !powered {
                    if self.rules.torch_burnout {
                        let burned = self.subworlds[wid.0 as usize]
                            .torch_burnouts
                            .get_mut(&pos)
                            .is_some_and(|w| w.is_burned_out(self.tick));
                        if burned {
                            return;
                        }
                    }
                    let next = BlockState::RedstoneTorch { mount, lit: true };
                    self.write_block_and_propagate(wid, pos, next, Some(Dir::Up));
                }
            }

            BlockState::Repeater {
                facing,
                delay,
                powered,
                locked,
            } => {
                if locked {
                    return;
                }
                let input_on = repeater_rear_signal(&self.subworlds[wid.0 as usize], pos, facing) > 0;
                if powered && !input_on {
                    let next = BlockState::Repeater {
                        facing,
                        delay,
                        powered: false,
                        locked,
                    };
                    self.write_block_and_propagate(wid, pos, next, Some(facing.to_dir()));
                } else if !powered {
                    let next = BlockState::Repeater {
                        facing,
                        delay,
                        powered: true,
                        locked,
                    };
                    self.write_block_and_propagate(wid, pos, next, Some(facing.to_dir()));
                    if !input_on {
                        let prio = if diode_faces_diode(&self.subworlds[wid.0 as usize], pos, facing) {
                            TickPriority::ExtremelyHigh
                        } else {
                            TickPriority::VeryHigh
                        };
                        self.tile_ticks.schedule_if_absent(
                            wid,
                            pos,
                            self.tick + u64::from(delay) * 2,
                            prio,
                        );
                    }
                }
            }

            BlockState::Comparator {
                facing,
                mode,
                output,
            } => {
                let target = comparator_target_output_in_sim(self, wid, pos, facing, mode);
                if target != output {
                    let next = BlockState::Comparator {
                        facing,
                        mode,
                        output: target,
                    };
                    self.write_block_and_propagate(wid, pos, next, Some(facing.to_dir()));
                }
            }

            BlockState::Observer { facing, powered } => {
                if !powered {
                    let next = BlockState::Observer {
                        facing,
                        powered: true,
                    };
                    self.write_block_and_propagate(wid, pos, next, Some(facing.opposite()));
                    self.tile_ticks.schedule_if_absent(
                        wid,
                        pos,
                        self.tick + 2,
                        TickPriority::Normal,
                    );
                } else {
                    let next = BlockState::Observer {
                        facing,
                        powered: false,
                    };
                    self.write_block_and_propagate(wid, pos, next, Some(facing.opposite()));
                }
            }

            BlockState::RedstoneLamp { lit } => {
                if lit && !component_has_any_signal(&self.subworlds[wid.0 as usize], pos) {
                    self.write_block_and_propagate(wid, pos, BlockState::RedstoneLamp { lit: false }, None);
                }
            }

            BlockState::Button {
                kind,
                attach,
                facing,
                powered: true,
            } => {
                let next = BlockState::Button {
                    kind,
                    attach,
                    facing,
                    powered: false,
                };
                self.write_block_and_propagate(
                    wid,
                    pos,
                    next,
                    Some(attach.attached_dir(facing)),
                );
                self.push_feedback(wid, pos, FeedbackKind::SwitchToggled { on: false });
            }

            BlockState::PressurePlate { kind, power } => {
                let stack_count = self.subworlds[wid.0 as usize]
                    .dropped_items
                    .get(&pos)
                    .map_or(0, Vec::len);
                let target = compute_plate_power(kind, stack_count);
                if target != power {
                    self.write_block_and_propagate(
                        wid,
                        pos,
                        BlockState::PressurePlate {
                            kind,
                            power: target,
                        },
                        Some(Dir::Down),
                    );
                }
                if target > 0 {
                    self.tile_ticks.schedule_if_absent(
                        wid,
                        pos,
                        self.tick + 20,
                        TickPriority::Normal,
                    );
                }
            }

            BlockState::Dropper { facing, .. } => {
                self.execute_dropper_tick(wid, pos, facing);
            }

            _ => {}
        }
    }

    fn execute_block_event(&mut self, event: BlockEvent) {
        match event.kind {
            BlockEventKind::NoteBlockPlay { note } => {
                self.push_feedback(event.world, event.pos, FeedbackKind::NotePlayed { note });
            }
            BlockEventKind::PistonExtend { sticky, facing } => {
                self.execute_piston_extend(event.world, event.pos, sticky, facing);
            }
            BlockEventKind::PistonRetract { sticky, facing } => {
                self.execute_piston_retract(event.world, event.pos, sticky, facing);
            }
        }
    }

    fn execute_piston_extend(&mut self, wid: SubWorldId, pos: BlockPos, sticky: bool, facing: Dir) {
        let current = self.subworlds[wid.0 as usize].get_block(pos);
        if current
            != (BlockState::Piston {
                sticky,
                facing,
                extended: false,
            })
        {
            return;
        }
        let head_pos = pos.offset(facing);
        let Some(plan) = solve_piston_move(
            &self.subworlds[wid.0 as usize],
            pos,
            head_pos,
            facing,
            true,
        ) else {
            return;
        };

        let pushed_payloads: Vec<(BlockPos, BlockState)> = plan
            .to_push
            .iter()
            .map(|&p| (p, self.subworlds[wid.0 as usize].get_block(p)))
            .collect();

        let mut touched = BTreeSet::new();
        touched.insert(pos);
        touched.insert(head_pos);

        let ext_state = BlockState::Piston {
            sticky,
            facing,
            extended: true,
        };
        self.subworlds[wid.0 as usize].set_block(pos, ext_state);
        self.push_delta(wid, DeltaEvent::BlockChanged { pos, state: ext_state });

        for &dp in &plan.to_destroy {
            self.subworlds[wid.0 as usize].set_block(dp, BlockState::Air);
            self.push_delta(
                wid,
                DeltaEvent::BlockChanged {
                    pos: dp,
                    state: BlockState::Air,
                },
            );
            touched.insert(dp);
        }
        for &(p, _) in &pushed_payloads {
            self.subworlds[wid.0 as usize].set_block(p, BlockState::Air);
            self.push_delta(
                wid,
                DeltaEvent::BlockChanged {
                    pos: p,
                    state: BlockState::Air,
                },
            );
            touched.insert(p);
        }

        for &(p, payload) in &pushed_payloads {
            let dest = p.offset(facing);
            let mb = MovingBlockState {
                payload,
                dir: facing,
                extending: true,
                is_piston_head: false,
                progress: 0,
            };
            self.subworlds[wid.0 as usize].set_block(dest, BlockState::MovingPiston);
            self.subworlds[wid.0 as usize]
                .moving_blocks
                .insert(dest, mb);
            self.push_delta(
                wid,
                DeltaEvent::BlockChanged {
                    pos: dest,
                    state: BlockState::MovingPiston,
                },
            );
            self.push_delta(
                wid,
                DeltaEvent::MovingBlockUpdated {
                    pos: dest,
                    dir: facing,
                    progress: 0,
                    payload,
                },
            );
            touched.insert(dest);
        }

        let head_payload = BlockState::PistonHead { sticky, facing };
        let head_mb = MovingBlockState {
            payload: head_payload,
            dir: facing,
            extending: true,
            is_piston_head: true,
            progress: 0,
        };
        self.subworlds[wid.0 as usize].set_block(head_pos, BlockState::MovingPiston);
        self.subworlds[wid.0 as usize]
            .moving_blocks
            .insert(head_pos, head_mb);
        self.push_delta(
            wid,
            DeltaEvent::BlockChanged {
                pos: head_pos,
                state: BlockState::MovingPiston,
            },
        );
        self.push_delta(
            wid,
            DeltaEvent::MovingBlockUpdated {
                pos: head_pos,
                dir: facing,
                progress: 0,
                payload: head_payload,
            },
        );
        self.push_feedback(wid, pos, FeedbackKind::PistonExtended { sticky });

        self.propagate_batch(wid, &touched);
    }

    fn execute_piston_retract(&mut self, wid: SubWorldId, pos: BlockPos, sticky: bool, facing: Dir) {
        let current = self.subworlds[wid.0 as usize].get_block(pos);
        if current
            != (BlockState::Piston {
                sticky,
                facing,
                extended: true,
            })
        {
            return;
        }

        let head_pos = pos.offset(facing);
        let mut touched = BTreeSet::new();
        touched.insert(pos);
        touched.insert(head_pos);

        match self.subworlds[wid.0 as usize].get_block(head_pos) {
            BlockState::PistonHead { facing: hf, .. } if hf == facing => {
                self.subworlds[wid.0 as usize].set_block(head_pos, BlockState::Air);
                self.push_delta(
                    wid,
                    DeltaEvent::BlockChanged {
                        pos: head_pos,
                        state: BlockState::Air,
                    },
                );
            }
            BlockState::MovingPiston => {
                let is_own_head = self.subworlds[wid.0 as usize]
                    .moving_blocks
                    .get(&head_pos)
                    .is_some_and(|mb| mb.is_piston_head && mb.extending && mb.dir == facing);
                if is_own_head {
                    self.subworlds[wid.0 as usize].moving_blocks.remove(&head_pos);
                    self.subworlds[wid.0 as usize].set_block(head_pos, BlockState::Air);
                    self.push_delta(wid, DeltaEvent::MovingBlockFinished { pos: head_pos });
                    self.push_delta(
                        wid,
                        DeltaEvent::BlockChanged {
                            pos: head_pos,
                            state: BlockState::Air,
                        },
                    );
                }
            }
            _ => {}
        }

        if sticky {
            let pull_pos = head_pos.offset(facing);
            let pull_state = self.subworlds[wid.0 as usize].get_block(pull_pos);
            if !pull_state.is_air()
                && matches!(pull_state.piston_reaction(), PistonReaction::Normal)
                && let Some(plan) = solve_piston_move(
                    &self.subworlds[wid.0 as usize],
                    pos,
                    pull_pos,
                    facing.opposite(),
                    false,
                )
            {
                let pulled_payloads: Vec<(BlockPos, BlockState)> = plan
                    .to_push
                    .iter()
                    .map(|&p| (p, self.subworlds[wid.0 as usize].get_block(p)))
                    .collect();

                for &dp in &plan.to_destroy {
                    self.subworlds[wid.0 as usize].set_block(dp, BlockState::Air);
                    self.push_delta(
                        wid,
                        DeltaEvent::BlockChanged {
                            pos: dp,
                            state: BlockState::Air,
                        },
                    );
                    touched.insert(dp);
                }
                for &(p, _) in &pulled_payloads {
                    self.subworlds[wid.0 as usize].set_block(p, BlockState::Air);
                    self.push_delta(
                        wid,
                        DeltaEvent::BlockChanged {
                            pos: p,
                            state: BlockState::Air,
                        },
                    );
                    touched.insert(p);
                }
                for &(p, payload) in &pulled_payloads {
                    let dest = p.offset(facing.opposite());
                    let mb = MovingBlockState {
                        payload,
                        dir: facing.opposite(),
                        extending: false,
                        is_piston_head: false,
                        progress: 0,
                    };
                    self.subworlds[wid.0 as usize].set_block(dest, BlockState::MovingPiston);
                    self.subworlds[wid.0 as usize]
                        .moving_blocks
                        .insert(dest, mb);
                    self.push_delta(
                        wid,
                        DeltaEvent::BlockChanged {
                            pos: dest,
                            state: BlockState::MovingPiston,
                        },
                    );
                    self.push_delta(
                        wid,
                        DeltaEvent::MovingBlockUpdated {
                            pos: dest,
                            dir: facing.opposite(),
                            progress: 0,
                            payload,
                        },
                    );
                    touched.insert(dest);
                }
            }
        }

        let base_payload = BlockState::Piston {
            sticky,
            facing,
            extended: false,
        };
        let base_mb = MovingBlockState {
            payload: base_payload,
            dir: facing.opposite(),
            extending: false,
            is_piston_head: false,
            progress: 0,
        };
        self.subworlds[wid.0 as usize].set_block(pos, BlockState::MovingPiston);
        self.subworlds[wid.0 as usize]
            .moving_blocks
            .insert(pos, base_mb);
        self.push_delta(
            wid,
            DeltaEvent::BlockChanged {
                pos,
                state: BlockState::MovingPiston,
            },
        );
        self.push_delta(
            wid,
            DeltaEvent::MovingBlockUpdated {
                pos,
                dir: facing.opposite(),
                progress: 0,
                payload: base_payload,
            },
        );
        self.push_feedback(wid, pos, FeedbackKind::PistonRetracted { sticky });

        self.propagate_batch(wid, &touched);
    }

    fn tick_moving_blocks(&mut self) {
        for wid_idx in 0..self.subworlds.len() {
            let wid = SubWorldId(wid_idx as u32);
            if self.subworlds[wid_idx].moving_blocks.is_empty() {
                continue;
            }
            let positions: Vec<BlockPos> = self.subworlds[wid_idx]
                .moving_blocks
                .keys()
                .copied()
                .collect();

            let mut finished: Vec<(BlockPos, MovingBlockState)> = Vec::new();
            for pos in positions {
                let mut advance_event = None;
                if let Some(mb) = self.subworlds[wid_idx].moving_blocks.get_mut(&pos) {
                    if mb.progress >= 2 {
                        let done = self.subworlds[wid_idx].moving_blocks.remove(&pos).unwrap();
                        finished.push((pos, done));
                    } else {
                        mb.progress += 1;
                        advance_event = Some((mb.dir, mb.progress, mb.payload));
                    }
                }
                if let Some((dir, progress, payload)) = advance_event {
                    self.push_delta(
                        wid,
                        DeltaEvent::MovingBlockUpdated {
                            pos,
                            dir,
                            progress,
                            payload,
                        },
                    );
                }
            }

            if finished.is_empty() {
                continue;
            }

            let mut landed = BTreeSet::new();
            let mut landed_observers = Vec::new();
            for (pos, done) in finished {
                self.subworlds[wid_idx].set_block(pos, done.payload);
                self.push_delta(wid, DeltaEvent::MovingBlockFinished { pos });
                self.push_delta(
                    wid,
                    DeltaEvent::BlockChanged {
                        pos,
                        state: done.payload,
                    },
                );
                if matches!(done.payload, BlockState::Observer { powered: false, .. }) {
                    landed_observers.push(pos);
                }
                landed.insert(pos);
            }

            self.propagate_batch(wid, &landed);

            for obs_pos in landed_observers {
                self.tile_ticks.schedule_if_absent(
                    wid,
                    obs_pos,
                    self.tick + 2,
                    TickPriority::Normal,
                );
            }
        }
    }

    /// 跨世界迭代刷新：执行多源 0 刻信号网络求解，并将端口强充能与原生芯片组合输出传播至收敛。
    fn flush_cross_world_signals(
        &mut self,
        initial_seeds: BTreeSet<SignalNode>,
        allow_native_reaction: bool,
    ) -> BTreeSet<(SubWorldId, BlockPos)> {
        let mut seeds = initial_seeds;
        let mut all_notify = BTreeSet::new();

        for _ in 0..64 {
            if seeds.is_empty() {
                break;
            }
            let seed_vec: Vec<SignalNode> = seeds.into_iter().collect();
            let res = solve_signal_network(&mut self.subworlds, &mut self.native_instances, &seed_vec);
            let mut next_seeds = BTreeSet::new();

            // 1. 红石粉与内部 RedstonePort 锚点变更通知
            for (w, pos, state) in res.changed_wires {
                self.push_delta(w, DeltaEvent::BlockChanged { pos, state });
                self.notify_observers_watching(w, pos);
                self.collect_wire_or_port_effects(w, pos, &mut all_notify, &mut next_seeds);
            }

            // 2. 封装芯片外表面端口变更通知（含向外部强充能实心块及子世界内部锚点传播）
            for (pw, inst_id, port_id, power) in res.changed_ports {
                self.push_delta(
                    pw,
                    DeltaEvent::ChipPortSignalChanged {
                        instance_id: inst_id,
                        port_id,
                        power,
                    },
                );

                let outer_and_backend = self.subworlds[pw.0 as usize]
                    .chips
                    .get(&inst_id)
                    .and_then(|c| Some((*c.port_to_outer.get(&port_id)?, c.backend)));

                if let Some(((shell_pos, outer_face), backend)) = outer_and_backend {
                    let ext = shell_pos.offset(outer_face);
                    all_notify.insert((pw, ext));
                    self.notify_observers_watching(pw, shell_pos);

                    // 若外部紧邻格是导电实心块，刷新其 6 邻域的元件及红石网络种子
                    if self.subworlds[pw.0 as usize].get_block(ext).is_opaque_conductor() {
                        for d2 in Dir::ALL {
                            let around = ext.offset(d2);
                            all_notify.insert((pw, around));
                            self.collect_node_seed_at(pw, around, d2.opposite(), &mut next_seeds);
                        }
                    }

                    // 若为 SubWorld 芯片，同样刷新子世界内部锚点周围的元件与导电实心块
                    if let ChipBackend::SubWorld(cw) = backend
                        && let Some(&anchor_pos) =
                            self.subworlds[cw.0 as usize].port_anchors.get(&port_id)
                    {
                        self.notify_observers_watching(cw, anchor_pos);
                        self.collect_wire_or_port_effects(
                            cw,
                            anchor_pos,
                            &mut all_notify,
                            &mut next_seeds,
                        );
                    }
                }
            }

            // 3. 若有原生行为芯片输入变更，立即执行组合反应并将其变化输出重新入队
            if allow_native_reaction {
                for nid in res.dirty_natives {
                    let changed_ports = self.invoke_native_module(nid);
                    next_seeds.extend(changed_ports);
                }
            }

            seeds = next_seeds;
        }

        all_notify
    }

    fn collect_node_seed_at(
        &self,
        wid: SubWorldId,
        pos: BlockPos,
        face_from_source: Dir,
        seeds: &mut BTreeSet<SignalNode>,
    ) {
        let world = &self.subworlds[wid.0 as usize];
        match world.get_block(pos) {
            BlockState::RedstoneWire { .. } => {
                seeds.insert(SignalNode::Wire(wid, pos));
            }
            BlockState::ChipShell { .. } => {
                if let Some((inst_id, _, b)) = world.chip_outer_port(pos, face_from_source)
                    && b.kind == PortKind::Redstone
                {
                    seeds.insert(SignalNode::Port(wid, inst_id, b.port_id));
                }
            }
            BlockState::RedstonePort { port_id, .. } => {
                if let Some((pw, inst_id)) = world.parent {
                    seeds.insert(SignalNode::Port(pw, inst_id, port_id));
                }
            }
            _ => {}
        }
    }

    fn collect_wire_or_port_effects(
        &self,
        wid: SubWorldId,
        pos: BlockPos,
        notify_positions: &mut BTreeSet<(SubWorldId, BlockPos)>,
        next_seeds: &mut BTreeSet<SignalNode>,
    ) {
        let world = &self.subworlds[wid.0 as usize];
        for dir in Dir::ALL {
            let n = pos.offset(dir);
            notify_positions.insert((wid, n));
            if world.get_block(n).is_opaque_conductor() {
                for d2 in Dir::ALL {
                    let around = n.offset(d2);
                    notify_positions.insert((wid, around));
                    self.collect_node_seed_at(wid, around, d2.opposite(), next_seeds);
                }
            }
        }
    }

    fn propagate_batch(&mut self, wid: SubWorldId, touched: &BTreeSet<BlockPos>) {
        let mut dirty_seeds = BTreeSet::new();
        let mut notify_positions = BTreeSet::new();

        for &pos in touched {
            self.notify_observers_watching(wid, pos);
            let st = self.subworlds[wid.0 as usize].get_block(pos);
            let sdir = strong_target_dir(st);
            self.collect_affected_positions(
                wid,
                pos,
                sdir,
                &mut dirty_seeds,
                &mut notify_positions,
            );
            for dir in Dir::ALL {
                let nb_pos = pos.offset(dir);
                if self.subworlds[wid.0 as usize]
                    .get_block(nb_pos)
                    .is_opaque_conductor()
                {
                    for d2 in Dir::ALL {
                        let around = nb_pos.offset(d2);
                        notify_positions.insert((wid, around));
                        self.collect_node_seed_at(wid, around, d2.opposite(), &mut dirty_seeds);
                    }
                }
            }
        }

        if !dirty_seeds.is_empty() {
            let extra = self.flush_cross_world_signals(dirty_seeds, true);
            notify_positions.extend(extra);
        }

        for (target_w, target_pos) in notify_positions {
            self.evaluate_component(target_w, target_pos, true);
        }
    }

    pub(crate) fn write_block_and_propagate(
        &mut self,
        wid: SubWorldId,
        pos: BlockPos,
        new_state: BlockState,
        strong_dir: Option<Dir>,
    ) {
        let prev = self.subworlds[wid.0 as usize].set_block(pos, new_state);
        if prev == new_state {
            return;
        }
        self.push_delta(
            wid,
            DeltaEvent::BlockChanged {
                pos,
                state: new_state,
            },
        );
        self.notify_observers_watching(wid, pos);

        let mut dirty_seeds = BTreeSet::new();
        let mut notify_positions = BTreeSet::new();
        self.collect_affected_positions(
            wid,
            pos,
            strong_dir,
            &mut dirty_seeds,
            &mut notify_positions,
        );

        if !dirty_seeds.is_empty() {
            let extra = self.flush_cross_world_signals(dirty_seeds, true);
            notify_positions.extend(extra);
        }

        for (target_w, target_pos) in notify_positions {
            self.evaluate_component(target_w, target_pos, true);
        }
    }

    fn collect_affected_positions(
        &self,
        wid: SubWorldId,
        pos: BlockPos,
        strong_dir: Option<Dir>,
        dirty_seeds: &mut BTreeSet<SignalNode>,
        notify_positions: &mut BTreeSet<(SubWorldId, BlockPos)>,
    ) {
        let world = &self.subworlds[wid.0 as usize];
        notify_positions.insert((wid, pos));

        if matches!(world.get_block(pos), BlockState::RedstoneWire { .. }) {
            dirty_seeds.insert(SignalNode::Wire(wid, pos));
        }
        if let BlockState::RedstonePort { port_id, .. } = world.get_block(pos)
            && let Some((pw, inst_id)) = world.parent
        {
            dirty_seeds.insert(SignalNode::Port(pw, inst_id, port_id));
        }

        for dir in Dir::ALL {
            let n = pos.offset(dir);
            notify_positions.insert((wid, n));
            self.collect_node_seed_at(wid, n, dir.opposite(), dirty_seeds);
        }
        for h in HorizontalDir::ALL {
            let side = pos.offset_horiz(h);
            for dy in [Dir::Up, Dir::Down] {
                let diag = side.offset(dy);
                if matches!(world.get_block(diag), BlockState::RedstoneWire { .. }) {
                    dirty_seeds.insert(SignalNode::Wire(wid, diag));
                }
            }
        }
        let below = pos.offset(Dir::Down);
        if matches!(world.get_block(below), BlockState::RedstoneWire { .. }) {
            dirty_seeds.insert(SignalNode::Wire(wid, below));
        }

        if let Some(sdir) = strong_dir {
            let conductor_pos = pos.offset(sdir);
            if world.get_block(conductor_pos).is_opaque_conductor() {
                for d2 in Dir::ALL {
                    let around = conductor_pos.offset(d2);
                    notify_positions.insert((wid, around));
                    self.collect_node_seed_at(wid, around, d2.opposite(), dirty_seeds);
                }
            }
        }

        for dir in Dir::ALL {
            let n = pos.offset(dir);
            let n2 = n.offset(dir);
            if matches!(world.get_block(n2), BlockState::Comparator { .. }) {
                notify_positions.insert((wid, n2));
            }
        }
    }

    fn notify_observers_watching(&mut self, wid: SubWorldId, changed_pos: BlockPos) {
        for dir in Dir::ALL {
            let obs_pos = changed_pos.offset(dir);
            if let BlockState::Observer { facing, powered } =
                self.subworlds[wid.0 as usize].get_block(obs_pos)
                && facing == dir.opposite()
                && !powered
            {
                self.tile_ticks.schedule_if_absent(
                    wid,
                    obs_pos,
                    self.tick + 2,
                    TickPriority::Normal,
                );
            }
        }
    }

    pub(crate) fn notify_comparators_around(&mut self, wid: SubWorldId, container_pos: BlockPos) {
        let mut to_eval = BTreeSet::new();
        for h in HorizontalDir::ALL {
            let d = h.to_dir();
            let p1 = container_pos.offset(d);
            if matches!(
                self.subworlds[wid.0 as usize].get_block(p1),
                BlockState::Comparator { .. }
            ) {
                to_eval.insert(p1);
            }
            if self.subworlds[wid.0 as usize]
                .get_block(p1)
                .is_opaque_conductor()
            {
                let p2 = p1.offset(d);
                if matches!(
                    self.subworlds[wid.0 as usize].get_block(p2),
                    BlockState::Comparator { .. }
                ) {
                    to_eval.insert(p2);
                }
            }
        }
        for pos in to_eval {
            self.evaluate_component(wid, pos, true);
        }
    }

    fn evaluate_component(&mut self, wid: SubWorldId, pos: BlockPos, allow_immediate_triggers: bool) {
        let state = self.subworlds[wid.0 as usize].get_block(pos);
        match state {
            BlockState::RedstoneTorch { mount, lit } => {
                let powered = torch_is_powered(&self.subworlds[wid.0 as usize], pos, mount);
                if lit && powered {
                    self.tile_ticks
                        .schedule_if_absent(wid, pos, self.tick + 2, TickPriority::Normal);
                } else if !lit && !powered {
                    let burned = self.rules.torch_burnout
                        && self.subworlds[wid.0 as usize]
                            .torch_burnouts
                            .get_mut(&pos)
                            .is_some_and(|w| w.is_burned_out(self.tick));
                    if !burned {
                        self.tile_ticks.schedule_if_absent(
                            wid,
                            pos,
                            self.tick + 2,
                            TickPriority::Normal,
                        );
                    }
                }
            }

            BlockState::Repeater {
                facing,
                delay,
                powered,
                locked,
            } => {
                let new_locked = repeater_is_locked(&self.subworlds[wid.0 as usize], pos, facing);
                if new_locked != locked {
                    let next = BlockState::Repeater {
                        facing,
                        delay,
                        powered,
                        locked: new_locked,
                    };
                    self.subworlds[wid.0 as usize].set_block(pos, next);
                    self.push_delta(wid, DeltaEvent::BlockChanged { pos, state: next });
                    self.notify_observers_watching(wid, pos);
                }
                if new_locked {
                    return;
                }
                let input_on = repeater_rear_signal(&self.subworlds[wid.0 as usize], pos, facing) > 0;
                if input_on != powered {
                    let faces_diode = diode_faces_diode(&self.subworlds[wid.0 as usize], pos, facing);
                    let prio = if faces_diode {
                        TickPriority::ExtremelyHigh
                    } else if powered {
                        TickPriority::VeryHigh
                    } else {
                        TickPriority::High
                    };
                    self.tile_ticks.schedule_if_absent(
                        wid,
                        pos,
                        self.tick + u64::from(delay) * 2,
                        prio,
                    );
                }
            }

            BlockState::Comparator {
                facing,
                mode,
                output,
            } => {
                let target = comparator_target_output_in_sim(self, wid, pos, facing, mode);
                if target != output {
                    let prio = if diode_faces_diode(&self.subworlds[wid.0 as usize], pos, facing) {
                        TickPriority::High
                    } else {
                        TickPriority::Normal
                    };
                    self.tile_ticks
                        .schedule_if_absent(wid, pos, self.tick + 2, prio);
                }
            }

            BlockState::RedstoneLamp { lit } => {
                let powered = component_has_any_signal(&self.subworlds[wid.0 as usize], pos);
                if !lit && powered {
                    self.write_block_and_propagate(wid, pos, BlockState::RedstoneLamp { lit: true }, None);
                } else if lit && !powered {
                    self.tile_ticks
                        .schedule_if_absent(wid, pos, self.tick + 4, TickPriority::Normal);
                }
            }

            BlockState::CopperBulb { lit, powered } => {
                let now_powered = component_has_any_signal(&self.subworlds[wid.0 as usize], pos);
                if now_powered && !powered {
                    let next_lit = if allow_immediate_triggers { !lit } else { lit };
                    let next = BlockState::CopperBulb {
                        lit: next_lit,
                        powered: true,
                    };
                    self.write_block_and_propagate(wid, pos, next, None);
                    self.notify_comparators_around(wid, pos);
                } else if !now_powered && powered {
                    let next = BlockState::CopperBulb {
                        lit,
                        powered: false,
                    };
                    self.write_block_and_propagate(wid, pos, next, None);
                }
            }

            BlockState::NoteBlock { note, powered } => {
                let now_powered = component_has_any_signal(&self.subworlds[wid.0 as usize], pos);
                if now_powered && !powered {
                    let next = BlockState::NoteBlock {
                        note,
                        powered: true,
                    };
                    self.subworlds[wid.0 as usize].set_block(pos, next);
                    self.push_delta(wid, DeltaEvent::BlockChanged { pos, state: next });
                    self.notify_observers_watching(wid, pos);
                    if allow_immediate_triggers {
                        self.block_events.push(BlockEvent {
                            world: wid,
                            pos,
                            kind: BlockEventKind::NoteBlockPlay { note },
                        });
                    }
                } else if !now_powered && powered {
                    let next = BlockState::NoteBlock {
                        note,
                        powered: false,
                    };
                    self.subworlds[wid.0 as usize].set_block(pos, next);
                    self.push_delta(wid, DeltaEvent::BlockChanged { pos, state: next });
                    self.notify_observers_watching(wid, pos);
                }
            }

            BlockState::Piston {
                sticky,
                facing,
                extended,
            } => {
                let powered = piston_is_powered(&self.subworlds[wid.0 as usize], pos, facing);
                if !extended && powered {
                    if solve_piston_move(
                        &self.subworlds[wid.0 as usize],
                        pos,
                        pos.offset(facing),
                        facing,
                        true,
                    )
                    .is_some()
                    {
                        self.block_events.push_unique(BlockEvent {
                            world: wid,
                            pos,
                            kind: BlockEventKind::PistonExtend { sticky, facing },
                        });
                    }
                } else if extended && !powered {
                    self.block_events.push_unique(BlockEvent {
                        world: wid,
                        pos,
                        kind: BlockEventKind::PistonRetract { sticky, facing },
                    });
                }
            }

            BlockState::Hopper { facing, enabled } => {
                let should_enable = !component_has_any_signal(&self.subworlds[wid.0 as usize], pos);
                if should_enable != enabled {
                    let next = BlockState::Hopper {
                        facing,
                        enabled: should_enable,
                    };
                    self.subworlds[wid.0 as usize].set_block(pos, next);
                    self.push_delta(wid, DeltaEvent::BlockChanged { pos, state: next });
                    self.notify_observers_watching(wid, pos);
                }
            }

            BlockState::Dropper { facing, triggered } => {
                let now_powered = component_has_any_signal(&self.subworlds[wid.0 as usize], pos);
                if now_powered && !triggered {
                    let next = BlockState::Dropper {
                        facing,
                        triggered: true,
                    };
                    self.subworlds[wid.0 as usize].set_block(pos, next);
                    self.push_delta(wid, DeltaEvent::BlockChanged { pos, state: next });
                    self.notify_observers_watching(wid, pos);
                    if allow_immediate_triggers {
                        self.tile_ticks.schedule_if_absent(
                            wid,
                            pos,
                            self.tick + 4,
                            TickPriority::Normal,
                        );
                    }
                } else if !now_powered && triggered {
                    let next = BlockState::Dropper {
                        facing,
                        triggered: false,
                    };
                    self.subworlds[wid.0 as usize].set_block(pos, next);
                    self.push_delta(wid, DeltaEvent::BlockChanged { pos, state: next });
                    self.notify_observers_watching(wid, pos);
                }
            }

            _ => {}
        }
    }

    pub(crate) fn push_delta(&mut self, wid: SubWorldId, event: DeltaEvent) {
        if !self.emit_deltas {
            return;
        }
        let path = &self.world_paths[wid.0 as usize];
        if self.subscriptions.is_subscribed(path) {
            self.pending_deltas.push(ScopedDelta {
                path: path.clone(),
                event,
            });
        }
    }

    pub(crate) fn push_feedback(&mut self, wid: SubWorldId, pos: BlockPos, kind: FeedbackKind) {
        self.push_delta(wid, DeltaEvent::Feedback { pos, kind });
    }

    fn sample_probe_target(&self, target: &ProbeTarget) -> Option<ProbeValue> {
        match target {
            ProbeTarget::BlockPower { path, pos } => {
                let sig = self.read_signal(path, *pos).ok()?;
                Some(ProbeValue::Redstone(sig))
            }
            ProbeTarget::BlockLit { path, pos } => {
                let state = self.get_block(path, *pos).ok()?;
                let lit = match state {
                    BlockState::RedstoneLamp { lit }
                    | BlockState::RedstoneTorch { lit, .. }
                    | BlockState::CopperBulb { lit, .. } => lit,
                    BlockState::Repeater { powered, .. }
                    | BlockState::Observer { powered, .. }
                    | BlockState::Lever { powered, .. }
                    | BlockState::Button { powered, .. } => powered,
                    BlockState::RedstoneWire { power, .. } => power > 0,
                    BlockState::Comparator { output, .. } => output > 0,
                    _ => false,
                };
                Some(ProbeValue::Bool(lit))
            }
            ProbeTarget::InventorySummary { path, pos } => {
                let wid = self.resolve_world(path).ok()?;
                let inv = self.subworlds[wid.0 as usize].inventories.get(pos)?;
                Some(ProbeValue::Inventory {
                    comparator: inv.comparator_signal(),
                    total: inv.total_items(),
                })
            }
            ProbeTarget::ChipPortRedstone {
                path,
                instance_id,
                port_id,
            } => {
                let p = self.read_chip_port(path, *instance_id, *port_id).ok()??;
                Some(ProbeValue::Redstone(p))
            }
        }
    }

    fn sample_all_probes(&mut self) {
        let now = self.tick;
        for i in 0..self.probes.len() {
            let target = self.probes[i].target.clone();
            if let Some(val) = self.sample_probe_target(&target) {
                self.probes[i].record(now, val);
            }
        }
    }
}

fn strong_target_dir(state: BlockState) -> Option<Dir> {
    match state {
        BlockState::Repeater { facing, .. } | BlockState::Comparator { facing, .. } => {
            Some(facing.to_dir())
        }
        BlockState::Observer { facing, .. } => Some(facing.opposite()),
        BlockState::RedstoneTorch { .. } => Some(Dir::Up),
        BlockState::Lever { attach, facing, .. }
        | BlockState::Button { attach, facing, .. } => Some(attach.attached_dir(facing)),
        BlockState::PressurePlate { .. } => Some(Dir::Down),
        _ => None,
    }
}
