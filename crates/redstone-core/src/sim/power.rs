use crate::block::{BlockState, ComparatorMode, SubWorldId, TorchMount};
use crate::math::{BlockPos, Dir, HorizontalDir};
use crate::module::{PortDir, PortKind};
use crate::sim::Simulation;
use crate::sim::items::{InventoryEndpoint, InventoryMode};
use crate::world::SubWorld;

/// 世界感知的硬充能发射查询（支持 `ChipShell` Output 引脚与子世界内部 `RedstonePort` Input 锚点）。
pub fn block_hard_power_into(world: &SubWorld, emitter_pos: BlockPos, toward: Dir) -> u8 {
    let state = world.get_block(emitter_pos);
    match state {
        BlockState::ChipShell { .. } => {
            if let Some((_, _, binding)) = world.chip_outer_port(emitter_pos, toward)
                && binding.kind == PortKind::Redstone
                && binding.dir == PortDir::Output
            {
                binding.last_power
            } else {
                0
            }
        }
        BlockState::RedstonePort { port_id, power } => {
            if world
                .inner_port_meta
                .get(&port_id)
                .is_some_and(|&(k, d)| k == PortKind::Redstone && d == PortDir::Input)
            {
                power
            } else {
                0
            }
        }
        _ => state.hard_power_into(toward),
    }
}

/// 世界感知的软充能发射查询（红石粉以及 `Inout` 双向引脚端点）。
pub fn block_dust_power_into(world: &SubWorld, emitter_pos: BlockPos, toward: Dir) -> u8 {
    let state = world.get_block(emitter_pos);
    match state {
        BlockState::ChipShell { .. } => {
            if let Some((_, _, binding)) = world.chip_outer_port(emitter_pos, toward)
                && binding.kind == PortKind::Redstone
                && binding.dir == PortDir::Inout
            {
                binding.last_power
            } else {
                0
            }
        }
        BlockState::RedstonePort { port_id, power } => {
            if world
                .inner_port_meta
                .get(&port_id)
                .is_some_and(|&(k, d)| k == PortKind::Redstone && d == PortDir::Inout)
            {
                power
            } else {
                0
            }
        }
        _ => state.dust_power_into(toward),
    }
}

/// 世界感知的直接邻接信号发射查询。
pub fn block_direct_signal_into(world: &SubWorld, emitter_pos: BlockPos, toward: Dir) -> u8 {
    let state = world.get_block(emitter_pos);
    match state {
        BlockState::ChipShell { .. } => {
            if let Some((_, _, binding)) = world.chip_outer_port(emitter_pos, toward)
                && binding.kind == PortKind::Redstone
                && binding.dir.drives_external_out()
            {
                binding.last_power
            } else {
                0
            }
        }
        BlockState::RedstonePort { port_id, power } => {
            if world
                .inner_port_meta
                .get(&port_id)
                .is_some_and(|&(k, d)| k == PortKind::Redstone && d.accepts_external_in())
            {
                power
            } else {
                0
            }
        }
        _ => state.direct_neighbor_signal_into(toward),
    }
}

/// 计算不透明导电实心块 `pos` 当前接收到的最大**硬充能（Strong Power）**强度（0..=15）。
pub fn conductor_hard_power(world: &SubWorld, pos: BlockPos) -> u8 {
    let mut best = 0u8;
    for dir in Dir::ALL {
        let p = block_hard_power_into(world, pos.offset(dir), dir.opposite());
        if p > best {
            best = p;
            if best == 15 {
                break;
            }
        }
    }
    best
}

/// 计算不透明导电实心块 `pos` 当前接收到的最大**软充能（Dust Power）**强度（0..=15）。
pub fn conductor_soft_power(world: &SubWorld, pos: BlockPos) -> u8 {
    let mut best = 0u8;
    for dir in Dir::ALL {
        let p = block_dust_power_into(world, pos.offset(dir), dir.opposite());
        if p > best {
            best = p;
            if best == 15 {
                break;
            }
        }
    }
    best
}

/// 计算位于 `wire_pos` 的红石粉从**非红石粉、非端口边**外部真实电源获得的初始信号强度（0..=15）。
pub fn wire_external_source_power(world: &SubWorld, wire_pos: BlockPos) -> u8 {
    let mut best = 0u8;
    for dir in Dir::ALL {
        let npos = wire_pos.offset(dir);
        let nb = world.get_block(npos);
        // 红石粉与红石端口由跨世界 0 刻求解器的显式边处理，避免环路自锁
        if matches!(nb, BlockState::RedstoneWire { .. } | BlockState::RedstonePort { .. }) {
            continue;
        }
        if matches!(nb, BlockState::ChipShell { .. })
            && world
                .chip_outer_port(npos, dir.opposite())
                .is_some_and(|(_, _, b)| b.kind == PortKind::Redstone)
        {
            continue;
        }
        let p = if nb.is_opaque_conductor() {
            conductor_hard_power(world, npos).max(nb.direct_neighbor_signal_into(dir.opposite()))
        } else {
            block_direct_signal_into(world, npos, dir.opposite())
        };
        if p > best {
            best = p;
            if best == 15 {
                break;
            }
        }
    }
    best
}

/// 计算常规元件（中继器、比较器、红石灯、铜灯、音符盒、活塞等）在 `pos` 处从 `dir` 侧接收的信号强度。
pub fn component_signal_from_side(world: &SubWorld, pos: BlockPos, dir: Dir) -> u8 {
    let npos = pos.offset(dir);
    let nb = world.get_block(npos);
    if nb.is_opaque_conductor() {
        conductor_hard_power(world, npos)
            .max(conductor_soft_power(world, npos))
            .max(nb.direct_neighbor_signal_into(dir.opposite()))
    } else {
        block_direct_signal_into(world, npos, dir.opposite())
    }
}

/// 判断活塞是否被激活（Java 洁净规则：检查除推出面 `facing` 外的其余 5 个相邻面，不含 QC 准连接）。
pub fn piston_is_powered(world: &SubWorld, pos: BlockPos, facing: Dir) -> bool {
    for dir in Dir::ALL {
        if dir == facing {
            continue;
        }
        if component_signal_from_side(world, pos, dir) > 0 {
            return true;
        }
    }
    false
}

/// 判断常规非方向性元件（红石灯、铜灯、音符盒、投掷器、漏斗等）是否从 6 个方向任一侧被激活。
pub fn component_has_any_signal(world: &SubWorld, pos: BlockPos) -> bool {
    for dir in Dir::ALL {
        if component_signal_from_side(world, pos, dir) > 0 {
            return true;
        }
    }
    false
}

/// 判断红石火把所附着的方块是否被充能（触发火把熄灭）。
pub fn torch_is_powered(world: &SubWorld, pos: BlockPos, mount: TorchMount) -> bool {
    let attached_dir = mount.attached_dir();
    component_signal_from_side(world, pos, attached_dir) > 0
}

/// 中继器后方输入信号（0..=15）。
pub fn repeater_rear_signal(world: &SubWorld, pos: BlockPos, facing: HorizontalDir) -> u8 {
    component_signal_from_side(world, pos, facing.opposite().to_dir())
}

/// 判断中继器是否被左右任一侧的激活中继器或比较器锁存。
pub fn repeater_is_locked(world: &SubWorld, pos: BlockPos, facing: HorizontalDir) -> bool {
    for side in [facing.cw(), facing.ccw()] {
        let nb = world.get_block(pos.offset_horiz(side));
        let pointing_into_self = side.opposite();
        match nb {
            BlockState::Repeater {
                facing: nf,
                powered: true,
                ..
            } if nf == pointing_into_self => return true,
            BlockState::Comparator {
                facing: nf,
                output,
                ..
            } if nf == pointing_into_self && output > 0 => return true,
            _ => {}
        }
    }
    false
}

/// 跨世界查询某方块/物品端口的比较器满度覆盖值（容器库存、铜灯、跨 `ItemPort` 的内部容器或原生芯片）。
pub fn block_comparator_override_in_sim(
    sim: &Simulation,
    wid: SubWorldId,
    pos: BlockPos,
    approach_dir: Dir,
) -> Option<u8> {
    let world = &sim.subworlds[wid.0 as usize];
    let block = world.get_block(pos);
    if let Some(inline) = block.inline_comparator_override() {
        return Some(inline);
    }
    if let Some(ep) = sim.resolve_inventory_target(wid, pos, approach_dir, InventoryMode::Pull) {
        return Some(match ep {
            InventoryEndpoint::Block {
                world: tw,
                pos: tp,
            } => sim.subworlds[tw.0 as usize]
                .inventories
                .get(&tp)
                .map_or(0, |inv| inv.comparator_signal()),
            InventoryEndpoint::NativePort { native_id, port_id } => {
                sim.native_instances[native_id.0 as usize]
                    .module
                    .comparator_level(port_id)
                    .min(15)
            }
        });
    }
    None
}

/// 比较器后方输入信号（支持直接读容器/铜灯/跨 `ItemPort`，以及穿过单层实心块读后方容器/铜灯）。
pub fn comparator_rear_signal_in_sim(
    sim: &Simulation,
    wid: SubWorldId,
    pos: BlockPos,
    facing: HorizontalDir,
) -> u8 {
    let world = &sim.subworlds[wid.0 as usize];
    let rear_dir = facing.opposite().to_dir();
    let rear_pos = pos.offset(rear_dir);
    let rear_block = world.get_block(rear_pos);

    if let Some(ov) = block_comparator_override_in_sim(sim, wid, rear_pos, rear_dir) {
        return ov;
    }

    let direct = component_signal_from_side(world, pos, rear_dir);
    if rear_block.is_opaque_conductor() && direct < 15 {
        let behind_pos = rear_pos.offset(rear_dir);
        if let Some(ov) = block_comparator_override_in_sim(sim, wid, behind_pos, rear_dir) {
            return direct.max(ov);
        }
    }
    direct
}

/// 比较器两侧输入信号（侧端接受红石粉、红石块、指向自身的中继器/比较器，以及紧邻的芯片红石引脚）。
pub fn comparator_side_signal(world: &SubWorld, pos: BlockPos, facing: HorizontalDir) -> u8 {
    let mut best = 0u8;
    for side in [facing.cw(), facing.ccw()] {
        let npos = pos.offset_horiz(side);
        let nb = world.get_block(npos);
        let pointing_into_self = side.opposite();
        let sig = match nb {
            BlockState::RedstoneWire { power, .. } => power,
            BlockState::RedstoneBlock => 15,
            BlockState::Repeater {
                facing: nf,
                powered: true,
                ..
            } if nf == pointing_into_self => 15,
            BlockState::Comparator {
                facing: nf,
                output,
                ..
            } if nf == pointing_into_self => output,
            BlockState::ChipShell { .. } | BlockState::RedstonePort { .. } => {
                block_direct_signal_into(world, npos, pointing_into_self.to_dir())
            }
            _ => 0,
        };
        if sig > best {
            best = sig;
        }
    }
    best
}

/// 按比较/减法模式计算比较器目标输出信号（支持跨世界 `ItemPort` 读取）。
pub fn comparator_target_output_in_sim(
    sim: &Simulation,
    wid: SubWorldId,
    pos: BlockPos,
    facing: HorizontalDir,
    mode: ComparatorMode,
) -> u8 {
    let rear = comparator_rear_signal_in_sim(sim, wid, pos, facing);
    let side = comparator_side_signal(&sim.subworlds[wid.0 as usize], pos, facing);
    match mode {
        ComparatorMode::Compare => {
            if rear >= side {
                rear
            } else {
                0
            }
        }
        ComparatorMode::Subtract => rear.saturating_sub(side),
    }
}

/// 检查二极管（中继器/比较器）输出端是否正对另一个二极管。
pub fn diode_faces_diode(world: &SubWorld, pos: BlockPos, facing: HorizontalDir) -> bool {
    let front = world.get_block(pos.offset_horiz(facing));
    matches!(
        front,
        BlockState::Repeater { .. } | BlockState::Comparator { .. }
    )
}
