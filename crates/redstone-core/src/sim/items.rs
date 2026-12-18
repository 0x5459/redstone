use crate::block::{BlockState, PlateKind, PortId, SubWorldId};
use crate::design::DropperMode;
use crate::item::{ItemStack, ItemType};
use crate::math::{BlockPos, Dir};
use crate::module::PortKind;
use crate::observe::{DeltaEvent, FeedbackKind};
use crate::sim::Simulation;
use crate::sim::rng::deterministic_slot_index;
use crate::sim::ticks::TickPriority;
use crate::world::{ChipBackend, NativeInstanceId};
use std::collections::BTreeSet;

/// 物品跨界传输方向模式。
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum InventoryMode {
    Push,
    Pull,
}

/// 解析后的物品容器终点（支持任意嵌套子世界方块容器与原生行为芯片物品引脚）。
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum InventoryEndpoint {
    Block {
        world: SubWorldId,
        pos: BlockPos,
    },
    NativePort {
        native_id: NativeInstanceId,
        port_id: PortId,
    },
}

/// 判断轻量离散掉落物能否向下穿透某方块格。
pub fn is_item_passable(state: BlockState) -> bool {
    matches!(
        state,
        BlockState::Air
            | BlockState::RedstoneWire { .. }
            | BlockState::PressurePlate { .. }
            | BlockState::Button { .. }
            | BlockState::Lever { .. }
            | BlockState::RedstoneTorch { .. }
    )
}

/// 根据当前体素格上的掉落物数量计算压力板目标信号强度（Java 版规则：石压力板忽略掉落物）。
pub fn compute_plate_power(kind: PlateKind, stack_count: usize) -> u8 {
    if stack_count == 0 {
        return 0;
    }
    match kind {
        PlateKind::Wood => 15,
        PlateKind::Stone => 0,
        PlateKind::LightWeighted => stack_count.min(15) as u8,
        PlateKind::HeavyWeighted => stack_count.div_ceil(10).min(15) as u8,
    }
}

impl Simulation {
    /// 零延迟递归解析目标位置的真实物品容器终点：
    /// 支持父世界漏斗/投掷器穿透任意多层芯片的 `ItemPort` 进入内部容器或原生芯片，
    /// 以及内部漏斗/投掷器穿透内部 `ItemPort` 锚点向父世界推拉物品。
    pub(crate) fn resolve_inventory_target(
        &self,
        mut wid: SubWorldId,
        mut pos: BlockPos,
        mut approach_dir: Dir,
        mode: InventoryMode,
    ) -> Option<InventoryEndpoint> {
        for _ in 0..64 {
            let world = &self.subworlds[wid.0 as usize];
            if !world.in_bounds(pos) {
                return None;
            }
            let block = world.get_block(pos);
            if block.has_inventory() {
                return Some(InventoryEndpoint::Block { world: wid, pos });
            }
            match block {
                BlockState::ChipShell { .. } => {
                    let outer_face = approach_dir.opposite();
                    let (_, chip, binding) = world.chip_outer_port(pos, outer_face)?;
                    if binding.kind != PortKind::Item {
                        return None;
                    }
                    let compatible = match mode {
                        InventoryMode::Push => binding.dir.accepts_external_in(),
                        InventoryMode::Pull => binding.dir.drives_external_out(),
                    };
                    if !compatible {
                        return None;
                    }
                    match chip.backend {
                        ChipBackend::Native(native_id) => {
                            return Some(InventoryEndpoint::NativePort {
                                native_id,
                                port_id: binding.port_id,
                            });
                        }
                        ChipBackend::SubWorld(child_w) => {
                            let child = &self.subworlds[child_w.0 as usize];
                            let &anchor_pos = child.port_anchors.get(&binding.port_id)?;
                            let BlockState::ItemPort { inner_face, .. } =
                                child.get_block(anchor_pos)
                            else {
                                return None;
                            };
                            wid = child_w;
                            pos = anchor_pos.offset(inner_face);
                            approach_dir = inner_face;
                        }
                    }
                }
                BlockState::ItemPort { port_id, .. } => {
                    let (pw, inst_id) = world.parent?;
                    let parent = &self.subworlds[pw.0 as usize];
                    let chip = parent.chips.get(&inst_id)?;
                    let &(shell_pos, outer_face) = chip.port_to_outer.get(&port_id)?;
                    let binding = chip.outer_ports.get(&(shell_pos, outer_face))?;
                    if binding.kind != PortKind::Item {
                        return None;
                    }
                    // 子世界向外推需要 Output/Inout；子世界向外拉需要 Input/Inout
                    let compatible = match mode {
                        InventoryMode::Push => binding.dir.drives_external_out(),
                        InventoryMode::Pull => binding.dir.accepts_external_in(),
                    };
                    if !compatible {
                        return None;
                    }
                    wid = pw;
                    pos = shell_pos.offset(outer_face);
                    approach_dir = outer_face;
                }
                _ => return None,
            }
        }
        None
    }

    pub(crate) fn endpoint_can_accept(&self, endpoint: InventoryEndpoint, item: &ItemType) -> bool {
        match endpoint {
            InventoryEndpoint::Block { world, pos } => self.subworlds[world.0 as usize]
                .inventories
                .get(&pos)
                .is_some_and(|inv| inv.can_accept(item)),
            InventoryEndpoint::NativePort { native_id, port_id } => {
                self.native_instances[native_id.0 as usize]
                    .module
                    .can_accept_item(port_id, item)
            }
        }
    }

    pub(crate) fn endpoint_try_push(&mut self, endpoint: InventoryEndpoint, item: &ItemType) -> bool {
        match endpoint {
            InventoryEndpoint::Block { world, pos } => {
                let was_empty = self.subworlds[world.0 as usize]
                    .inventories
                    .get(&pos)
                    .is_some_and(|inv| inv.is_empty());
                let pushed = self.subworlds[world.0 as usize]
                    .inventories
                    .get_mut(&pos)
                    .is_some_and(|inv| inv.try_push_one(item));
                if pushed {
                    if was_empty
                        && let Some(hr) = self.subworlds[world.0 as usize].hoppers.get_mut(&pos)
                        && hr.cooldown == 0
                    {
                        hr.cooldown = if hr.last_ticked < self.tick { 9 } else { 8 };
                    }
                    self.emit_inventory_changed(world, pos);
                }
                pushed
            }
            InventoryEndpoint::NativePort { native_id, port_id } => {
                let ok = self.native_instances[native_id.0 as usize]
                    .module
                    .push_item(port_id, item);
                if ok {
                    let pw = self.native_instances[native_id.0 as usize].parent_world;
                    let inst_id = self.native_instances[native_id.0 as usize].instance_id;
                    self.notify_comparators_on_chip_port(pw, inst_id, port_id);
                }
                ok
            }
        }
    }

    pub(crate) fn has_active_hoppers(&self) -> bool {
        for wid_idx in 0..self.subworlds.len() {
            let wid = SubWorldId(wid_idx as u32);
            let world = &self.subworlds[wid_idx];
            for (&pos, hr) in &world.hoppers {
                if hr.cooldown > 0 {
                    return true;
                }
                let BlockState::Hopper {
                    facing,
                    enabled: true,
                } = world.get_block(pos)
                else {
                    continue;
                };
                if self.hopper_can_transfer_now(wid, pos, facing.to_dir()) {
                    return true;
                }
            }
        }
        false
    }

    pub(crate) fn has_falling_dropped_items(&self) -> bool {
        for world in &self.subworlds {
            for (&pos, stacks) in &world.dropped_items {
                if stacks.is_empty() {
                    continue;
                }
                let below = pos.offset(Dir::Down);
                if world.in_bounds(below) && is_item_passable(world.get_block(below)) {
                    return true;
                }
            }
        }
        false
    }

    fn hopper_can_transfer_now(&self, wid: SubWorldId, pos: BlockPos, facing: Dir) -> bool {
        let world = &self.subworlds[wid.0 as usize];
        if let Some(inv) = world.inventories.get(&pos)
            && !inv.is_empty()
            && let Some(dst) =
                self.resolve_inventory_target(wid, pos.offset(facing), facing, InventoryMode::Push)
        {
            for stack in inv.slots.iter().flatten() {
                if stack.count > 0 && self.endpoint_can_accept(dst, &stack.item) {
                    return true;
                }
            }
        }
        let above = pos.offset(Dir::Up);
        if let Some(inv) = world.inventories.get(&pos) {
            if let Some(src) =
                self.resolve_inventory_target(wid, above, Dir::Down, InventoryMode::Pull)
            {
                match src {
                    InventoryEndpoint::Block {
                        world: sw,
                        pos: sp,
                    } => {
                        if let Some(src_inv) = self.subworlds[sw.0 as usize].inventories.get(&sp) {
                            for stack in src_inv.slots.iter().flatten() {
                                if stack.count > 0 && inv.can_accept(&stack.item) {
                                    return true;
                                }
                            }
                        }
                    }
                    InventoryEndpoint::NativePort { native_id, port_id } => {
                        if self.native_instances[native_id.0 as usize]
                            .module
                            .comparator_level(port_id)
                            > 0
                        {
                            return true;
                        }
                    }
                }
            } else if let Some(drops) = world.dropped_items.get(&above) {
                for d in drops {
                    if d.stack.count > 0 && inv.can_accept(&d.stack.item) {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Phase 3：按确定性顺序执行所有子世界漏斗的冷却递减、跨界 Push 与 Pull。
    pub(crate) fn tick_hoppers(&mut self) {
        let current_tick = self.tick;
        for wid_idx in 0..self.subworlds.len() {
            let wid = SubWorldId(wid_idx as u32);
            if self.subworlds[wid_idx].hoppers.is_empty() {
                continue;
            }
            let positions: Vec<BlockPos> =
                self.subworlds[wid_idx].hoppers.keys().copied().collect();

            for pos in positions {
                let Some(hr) = self.subworlds[wid_idx].hoppers.get_mut(&pos) else {
                    continue;
                };
                if hr.cooldown > 0 {
                    hr.cooldown -= 1;
                }
                hr.last_ticked = current_tick;
                if hr.cooldown > 0 {
                    continue;
                }

                let BlockState::Hopper {
                    facing,
                    enabled: true,
                } = self.subworlds[wid_idx].get_block(pos)
                else {
                    continue;
                };

                let mut transferred = false;

                // 1. Push
                if let Some(dst) = self.resolve_inventory_target(
                    wid,
                    pos.offset(facing.to_dir()),
                    facing.to_dir(),
                    InventoryMode::Push,
                ) {
                    let chosen_slot = self.subworlds[wid_idx]
                        .inventories
                        .get(&pos)
                        .and_then(|inv| {
                            inv.slots.iter().enumerate().find_map(|(i, s)| {
                                let st = s.as_ref()?;
                                if st.count > 0 && self.endpoint_can_accept(dst, &st.item) {
                                    Some((i, st.item.clone()))
                                } else {
                                    None
                                }
                            })
                        });

                    if let Some((slot_idx, item)) = chosen_slot
                        && self.endpoint_try_push(dst, &item)
                    {
                        if let Some(inv) = self.subworlds[wid_idx].inventories.get_mut(&pos) {
                            inv.take_from_slot(slot_idx);
                        }
                        self.emit_inventory_changed(wid, pos);
                        transferred = true;
                    }
                }

                // 2. Pull
                let above = pos.offset(Dir::Up);
                if let Some(src) =
                    self.resolve_inventory_target(wid, above, Dir::Down, InventoryMode::Pull)
                {
                    match src {
                        InventoryEndpoint::Block {
                            world: sw,
                            pos: sp,
                        } => {
                            let chosen = self.subworlds[sw.0 as usize]
                                .inventories
                                .get(&sp)
                                .and_then(|src_inv| {
                                    let dst_inv =
                                        self.subworlds[wid_idx].inventories.get(&pos)?;
                                    src_inv.slots.iter().enumerate().find_map(|(i, s)| {
                                        let st = s.as_ref()?;
                                        if st.count > 0 && dst_inv.can_accept(&st.item) {
                                            Some((i, st.item.clone()))
                                        } else {
                                            None
                                        }
                                    })
                                });
                            if let Some((slot_idx, item)) = chosen {
                                let inserted = self.subworlds[wid_idx]
                                    .inventories
                                    .get_mut(&pos)
                                    .is_some_and(|inv| inv.try_push_one(&item));
                                if inserted {
                                    if let Some(src_inv) =
                                        self.subworlds[sw.0 as usize].inventories.get_mut(&sp)
                                    {
                                        src_inv.take_from_slot(slot_idx);
                                    }
                                    self.emit_inventory_changed(sw, sp);
                                    self.emit_inventory_changed(wid, pos);
                                    transferred = true;
                                }
                            }
                        }
                        InventoryEndpoint::NativePort { native_id, port_id } => {
                            if let Some(item) = self.native_instances[native_id.0 as usize]
                                .module
                                .pull_item(port_id)
                            {
                                let inserted = self.subworlds[wid_idx]
                                    .inventories
                                    .get_mut(&pos)
                                    .is_some_and(|inv| inv.try_push_one(&item));
                                if inserted {
                                    let pw = self.native_instances[native_id.0 as usize].parent_world;
                                    let inst_id = self.native_instances[native_id.0 as usize].instance_id;
                                    self.notify_comparators_on_chip_port(pw, inst_id, port_id);
                                    self.emit_inventory_changed(wid, pos);
                                    transferred = true;
                                } else {
                                    // 若漏斗已满，退回原生端口
                                    let _ = self.native_instances[native_id.0 as usize]
                                        .module
                                        .push_item(port_id, &item);
                                }
                            }
                        }
                    }
                } else {
                    let mut sucked_any = false;
                    if let Some(mut drops) = self.subworlds[wid_idx].dropped_items.remove(&above) {
                        for d in &mut drops {
                            while d.stack.count > 0 {
                                let ok = self.subworlds[wid_idx]
                                    .inventories
                                    .get_mut(&pos)
                                    .is_some_and(|inv| inv.try_push_one(&d.stack.item));
                                if ok {
                                    d.stack.count -= 1;
                                    sucked_any = true;
                                } else {
                                    break;
                                }
                            }
                        }
                        drops.retain(|d| d.stack.count > 0);
                        let rem: u32 = drops.iter().map(|d| d.stack.count as u32).sum();
                        if !drops.is_empty() {
                            self.subworlds[wid_idx].dropped_items.insert(above, drops);
                        }
                        if sucked_any {
                            self.push_delta(
                                wid,
                                DeltaEvent::DroppedItemsChanged {
                                    pos: above,
                                    total_count: rem,
                                },
                            );
                            self.emit_inventory_changed(wid, pos);
                            self.recheck_pressure_plate_at(wid, above);
                            transferred = true;
                        }
                    }
                }

                if transferred && let Some(hr) = self.subworlds[wid_idx].hoppers.get_mut(&pos) {
                    hr.cooldown = 8;
                }
            }
        }
    }

    /// 执行投掷器（Dropper）4 gt 到期动作。
    pub(crate) fn execute_dropper_tick(&mut self, wid: SubWorldId, pos: BlockPos, facing: Dir) {
        let non_empty: Vec<usize> = self.subworlds[wid.0 as usize]
            .inventories
            .get(&pos)
            .map(|inv| {
                inv.slots
                    .iter()
                    .enumerate()
                    .filter_map(|(i, s)| s.as_ref().filter(|st| st.count > 0).map(|_| i))
                    .collect()
            })
            .unwrap_or_default();

        if non_empty.is_empty() {
            self.push_feedback(wid, pos, FeedbackKind::DropperFired { empty: true });
            return;
        }

        let slot_idx = match self.rules.dropper_mode {
            DropperMode::FirstNonEmpty => non_empty[0],
            DropperMode::DeterministicRng => {
                let pick = deterministic_slot_index(
                    self.rules.rng_seed,
                    self.tick,
                    wid,
                    pos,
                    non_empty.len(),
                );
                non_empty[pick]
            }
        };

        let Some(item) = self.subworlds[wid.0 as usize]
            .inventories
            .get(&pos)
            .and_then(|inv| inv.slots.get(slot_idx))
            .and_then(|s| s.as_ref())
            .map(|st| st.item.clone())
        else {
            return;
        };

        let front = pos.offset(facing);
        if let Some(dst) =
            self.resolve_inventory_target(wid, front, facing, InventoryMode::Push)
        {
            if self.endpoint_try_push(dst, &item) {
                if let Some(inv) = self.subworlds[wid.0 as usize].inventories.get_mut(&pos) {
                    inv.take_from_slot(slot_idx);
                }
                self.emit_inventory_changed(wid, pos);
                self.push_feedback(wid, pos, FeedbackKind::DropperFired { empty: false });
            }
        } else if self.subworlds[wid.0 as usize].in_bounds(front) {
            if let Some(inv) = self.subworlds[wid.0 as usize].inventories.get_mut(&pos) {
                inv.take_from_slot(slot_idx);
            }
            self.emit_inventory_changed(wid, pos);
            let total = self.subworlds[wid.0 as usize]
                .spawn_dropped_item(front, ItemStack::new(item, 1));
            self.push_delta(
                wid,
                DeltaEvent::DroppedItemsChanged {
                    pos: front,
                    total_count: total,
                },
            );
            self.push_feedback(wid, pos, FeedbackKind::DropperFired { empty: false });
            self.recheck_pressure_plate_at(wid, front);
        }
    }

    /// Phase 3：推进轻量离散掉落物老化与垂直下落，并联动触发压力板。
    pub(crate) fn tick_dropped_items(&mut self) {
        let despawn_limit = self.rules.item_despawn_ticks;
        for wid_idx in 0..self.subworlds.len() {
            let wid = SubWorldId(wid_idx as u32);
            if self.subworlds[wid_idx].dropped_items.is_empty() {
                continue;
            }
            let positions: Vec<BlockPos> = self.subworlds[wid_idx]
                .dropped_items
                .keys()
                .copied()
                .collect();
            let mut dirty_cells = BTreeSet::new();

            for pos in positions {
                let Some(mut list) = self.subworlds[wid_idx].dropped_items.remove(&pos) else {
                    continue;
                };
                let mut changed = false;
                for d in &mut list {
                    d.age += 1;
                }
                if despawn_limit > 0 {
                    let before = list.len();
                    list.retain(|d| d.age < despawn_limit && d.stack.count > 0);
                    if list.len() != before {
                        changed = true;
                    }
                }
                if list.is_empty() {
                    if changed {
                        dirty_cells.insert(pos);
                    }
                    continue;
                }

                let below = pos.offset(Dir::Down);
                let can_fall = is_item_passable(self.subworlds[wid_idx].get_block(below));
                if can_fall {
                    dirty_cells.insert(pos);
                    if self.subworlds[wid_idx].in_bounds(below) {
                        for d in list {
                            self.subworlds[wid_idx].spawn_dropped_item(below, d.stack);
                        }
                        dirty_cells.insert(below);
                    }
                } else {
                    self.subworlds[wid_idx].dropped_items.insert(pos, list);
                    if changed {
                        dirty_cells.insert(pos);
                    }
                }
            }

            for pos in dirty_cells {
                let total = self.subworlds[wid_idx].dropped_item_total_at(pos);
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
    }

    pub(crate) fn recheck_pressure_plate_at(&mut self, wid: SubWorldId, pos: BlockPos) {
        let BlockState::PressurePlate { kind, power } = self.subworlds[wid.0 as usize].get_block(pos)
        else {
            return;
        };
        let stack_count = self.subworlds[wid.0 as usize]
            .dropped_items
            .get(&pos)
            .map_or(0, Vec::len);
        let target = compute_plate_power(kind, stack_count);
        if target > power {
            self.write_block_and_propagate(
                wid,
                pos,
                BlockState::PressurePlate {
                    kind,
                    power: target,
                },
                Some(Dir::Down),
            );
            self.tile_ticks.schedule_if_absent(
                wid,
                pos,
                self.tick + 20,
                TickPriority::Normal,
            );
        } else if target > 0 {
            self.tile_ticks.schedule_if_absent(
                wid,
                pos,
                self.tick + 20,
                TickPriority::Normal,
            );
        }
    }

    pub(crate) fn emit_inventory_changed(&mut self, wid: SubWorldId, pos: BlockPos) {
        if let Some(inv) = self.subworlds[wid.0 as usize].inventories.get(&pos) {
            let comparator_level = inv.comparator_signal();
            let total_items = inv.total_items();
            self.push_delta(
                wid,
                DeltaEvent::InventoryChanged {
                    pos,
                    comparator_level,
                    total_items,
                },
            );
            self.notify_comparators_around(wid, pos);
            self.notify_comparators_across_item_ports(wid, pos);
        }
    }

    /// 若容器紧贴子世界内部某个 `ItemPort`，递归向外通知正在通过该物品口读取满度的外部比较器。
    fn notify_comparators_across_item_ports(&mut self, wid: SubWorldId, container_pos: BlockPos) {
        let mut outward = Vec::new();
        for dir in Dir::ALL {
            let adj = container_pos.offset(dir);
            if let BlockState::ItemPort {
                port_id,
                inner_face,
            } = self.subworlds[wid.0 as usize].get_block(adj)
                && adj.offset(inner_face) == container_pos
                && let Some((pw, inst_id)) = self.subworlds[wid.0 as usize].parent
            {
                outward.push((pw, inst_id, port_id));
            }
        }
        for (pw, inst_id, port_id) in outward {
            self.notify_comparators_on_chip_port(pw, inst_id, port_id);
        }
    }

    pub(crate) fn notify_comparators_on_chip_port(
        &mut self,
        pw: SubWorldId,
        inst_id: crate::block::InstanceId,
        port_id: PortId,
    ) {
        let outer = self.subworlds[pw.0 as usize]
            .chips
            .get(&inst_id)
            .and_then(|c| c.port_to_outer.get(&port_id).copied());
        if let Some((shell_pos, _)) = outer {
            self.notify_comparators_around(pw, shell_pos);
            self.notify_comparators_across_item_ports(pw, shell_pos);
        }
    }
}
