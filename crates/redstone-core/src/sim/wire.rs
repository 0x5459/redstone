use crate::block::{BlockState, InstanceId, PortId, SubWorldId, WireConn, WireMask};
use crate::math::{BlockPos, Dir, HorizontalDir};
use crate::module::{PortDir, PortKind};
use crate::sim::NativeRuntime;
use crate::sim::power::{
    block_direct_signal_into, component_signal_from_side, conductor_hard_power,
    wire_external_source_power,
};
use crate::world::{ChipBackend, NativeInstanceId, SubWorld};
use smallvec::SmallVec;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, VecDeque};

/// 跨世界统一红石信号网络节点（红石粉节点，或芯片引脚 0 刻透传通道节点）。
#[derive(Copy, Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum SignalNode {
    Wire(SubWorldId, BlockPos),
    Port(SubWorldId, InstanceId, PortId),
}

/// 单次跨世界网络求解返回的变更汇总。
#[derive(Default)]
pub struct SignalSolveOutput {
    pub changed_wires: Vec<(SubWorldId, BlockPos, BlockState)>,
    pub changed_ports: Vec<(SubWorldId, InstanceId, PortId, u8)>,
    pub dirty_natives: BTreeSet<NativeInstanceId>,
}

/// 重新计算某格红石粉的四向连接形状（自动吸附芯片外壳上的红石引脚，不吸附绝缘外壳与物品引脚）。
pub fn compute_wire_mask(world: &SubWorld, pos: BlockPos, dot_mode: bool) -> WireMask {
    let above_blocks = world.get_block(pos.offset(Dir::Up)).blocks_wire_diagonal();
    let mut conns = [WireConn::None; 4];

    for h in HorizontalDir::ALL {
        let side_pos = pos.offset_horiz(h);
        let side_block = world.get_block(side_pos);

        let connects_chip_pin = matches!(side_block, BlockState::ChipShell { .. })
            && world
                .chip_outer_port(side_pos, h.opposite().to_dir())
                .is_some_and(|(_, _, b)| b.kind == PortKind::Redstone);

        let conn = if side_block.wire_connects_from(h) || connects_chip_pin {
            WireConn::Side
        } else if !above_blocks
            && !side_block.is_air()
            && matches!(
                world.get_block(side_pos.offset(Dir::Up)),
                BlockState::RedstoneWire { .. }
            )
        {
            WireConn::Up
        } else if !side_block.blocks_wire_diagonal()
            && matches!(
                world.get_block(side_pos.offset(Dir::Down)),
                BlockState::RedstoneWire { .. }
            )
        {
            WireConn::Side
        } else {
            WireConn::None
        };
        conns[h as usize] = conn;
    }

    let connected_count = conns.iter().filter(|c| c.is_connected()).count();
    if connected_count == 0 {
        return if dot_mode {
            WireMask::empty(true)
        } else {
            WireMask::cross(false)
        };
    }

    if connected_count == 1 {
        let single_idx = conns.iter().position(|c| c.is_connected()).unwrap();
        let single_dir = HorizontalDir::ALL[single_idx];
        conns[single_dir.opposite() as usize] = WireConn::Side;
    }

    let mut mask = WireMask::empty(dot_mode);
    for h in HorizontalDir::ALL {
        mask = mask.with(h, conns[h as usize]);
    }
    mask
}

/// 返回信号可以从 `pos` **单向传出**（衰减 1）的所有同世界相邻红石粉坐标。
pub fn wire_outgoing_neighbors(world: &SubWorld, pos: BlockPos) -> SmallVec<[BlockPos; 8]> {
    let mut out = SmallVec::new();
    let above_blocks = world.get_block(pos.offset(Dir::Up)).blocks_wire_diagonal();
    let below_upward_only = world
        .get_block(pos.offset(Dir::Down))
        .is_upward_only_wire_base();

    for h in HorizontalDir::ALL {
        let side_pos = pos.offset_horiz(h);
        let side_block = world.get_block(side_pos);

        if matches!(side_block, BlockState::RedstoneWire { .. }) {
            out.push(side_pos);
            continue;
        }

        let up_pos = side_pos.offset(Dir::Up);
        if !above_blocks
            && !side_block.is_air()
            && matches!(world.get_block(up_pos), BlockState::RedstoneWire { .. })
        {
            out.push(up_pos);
        }

        let down_pos = side_pos.offset(Dir::Down);
        if !below_upward_only
            && !side_block.blocks_wire_diagonal()
            && matches!(world.get_block(down_pos), BlockState::RedstoneWire { .. })
        {
            out.push(down_pos);
        }
    }
    out
}

/// 同世界无向邻接红石粉（用于收集连通分量）。
pub fn wire_component_neighbors(world: &SubWorld, pos: BlockPos) -> SmallVec<[BlockPos; 8]> {
    let mut out = SmallVec::new();
    for h in HorizontalDir::ALL {
        let side_pos = pos.offset_horiz(h);
        if matches!(world.get_block(side_pos), BlockState::RedstoneWire { .. }) {
            out.push(side_pos);
        }
        let up_pos = side_pos.offset(Dir::Up);
        if matches!(world.get_block(up_pos), BlockState::RedstoneWire { .. }) {
            out.push(up_pos);
        }
        let down_pos = side_pos.offset(Dir::Down);
        if matches!(world.get_block(down_pos), BlockState::RedstoneWire { .. }) {
            out.push(down_pos);
        }
    }
    out
}

/// 跨世界统一 0 刻红石信号求解器（多源最大堆 Dijkstra）。
///
/// - 普通红石粉边代价 = 1（每格衰减 1）
/// - 芯片红石引脚边代价 = 0（0 刻、0 衰减，严格遵守 Input / Output / Inout 方向性）
/// - 每次由真实外部电源从零重算连通分量稳态电平，天然支持任意深度的多层芯片嵌套与双向 `Inout` 环路无自锁。
pub fn solve_signal_network(
    subworlds: &mut [SubWorld],
    natives: &mut [NativeRuntime],
    dirty_seeds: &[SignalNode],
) -> SignalSolveOutput {
    let mut output = SignalSolveOutput::default();

    // 1. 收集受影响的跨世界信号连通分量（确定性 BTreeSet）
    let mut component = BTreeSet::new();
    let mut queue = VecDeque::new();
    for &seed in dirty_seeds {
        if is_valid_node(subworlds, seed) && component.insert(seed) {
            queue.push_back(seed);
        }
    }
    if component.is_empty() {
        return output;
    }

    while let Some(u) = queue.pop_front() {
        for v in undirected_signal_neighbors(subworlds, u) {
            if is_valid_node(subworlds, v) && component.insert(v) {
                queue.push_back(v);
            }
        }
    }

    // 2. 先更新连通分量内全部红石粉的连线掩码
    let mut wire_mask_changed: BTreeMap<(SubWorldId, BlockPos), BlockState> = BTreeMap::new();
    for &node in &component {
        if let SignalNode::Wire(wid, pos) = node
            && let BlockState::RedstoneWire { power, mask } = subworlds[wid.0 as usize].get_block(pos)
        {
            let new_mask = compute_wire_mask(&subworlds[wid.0 as usize], pos, mask.is_dot_mode());
            if new_mask != mask {
                let updated = BlockState::RedstoneWire {
                    power,
                    mask: new_mask,
                };
                subworlds[wid.0 as usize].set_block(pos, updated);
                wire_mask_changed.insert((wid, pos), updated);
            }
        }
    }

    // 3. 运行多源最大堆 Dijkstra（包含全部真实电源与原生模块输出）
    let best = run_dijkstra(subworlds, natives, &component, None);

    // 4. 回写所有发生变化的红石粉与芯片引脚，并更新原生芯片输入寄存器
    for (&node, &new_power) in &best {
        match node {
            SignalNode::Wire(wid, pos) => {
                if let BlockState::RedstoneWire { power, mask } =
                    subworlds[wid.0 as usize].get_block(pos)
                    && power != new_power
                {
                    let updated = BlockState::RedstoneWire {
                        power: new_power,
                        mask,
                    };
                    subworlds[wid.0 as usize].set_block(pos, updated);
                    wire_mask_changed.insert((wid, pos), updated);
                }
            }
            SignalNode::Port(pw, inst_id, port_id) => {
                let (outer_key, backend, dir, old_power) = {
                    let Some(chip) = subworlds[pw.0 as usize].chips.get(&inst_id) else {
                        continue;
                    };
                    let Some(&outer_key) = chip.port_to_outer.get(&port_id) else {
                        continue;
                    };
                    let Some(binding) = chip.outer_ports.get(&outer_key) else {
                        continue;
                    };
                    (outer_key, chip.backend, binding.dir, binding.last_power)
                };

                if old_power != new_power {
                    if let Some(chip) = subworlds[pw.0 as usize].chips.get_mut(&inst_id)
                        && let Some(binding) = chip.outer_ports.get_mut(&outer_key)
                    {
                        binding.last_power = new_power;
                    }
                    output
                        .changed_ports
                        .push((pw, inst_id, port_id, new_power));
                }

                match backend {
                    ChipBackend::SubWorld(cw) => {
                        if let Some(&anchor_pos) =
                            subworlds[cw.0 as usize].port_anchors.get(&port_id)
                            && let BlockState::RedstonePort {
                                port_id: apid,
                                power: old_ap,
                            } = subworlds[cw.0 as usize].get_block(anchor_pos)
                            && old_ap != new_power
                        {
                            let updated = BlockState::RedstonePort {
                                port_id: apid,
                                power: new_power,
                            };
                            subworlds[cw.0 as usize].set_block(anchor_pos, updated);
                            output.changed_wires.push((cw, anchor_pos, updated));
                        }
                    }
                    ChipBackend::Native(nid) => {
                        if dir.accepts_external_in() {
                            // 对 Inout 引脚，若原生模块自身正在驱动 >0，需剔除自身贡献计算纯外部输入（防自锁）
                            let ext_input = if dir == PortDir::Inout
                                && natives[nid.0 as usize]
                                    .outputs
                                    .get(&port_id)
                                    .copied()
                                    .unwrap_or(0)
                                    > 0
                            {
                                let ext_map = run_dijkstra(
                                    subworlds,
                                    natives,
                                    &component,
                                    Some((nid, port_id)),
                                );
                                *ext_map.get(&node).unwrap_or(&0)
                            } else {
                                new_power
                            };

                            let prev_in = natives[nid.0 as usize]
                                .inputs
                                .get(&port_id)
                                .copied()
                                .unwrap_or(0);
                            if prev_in != ext_input {
                                natives[nid.0 as usize].inputs.insert(port_id, ext_input);
                                natives[nid.0 as usize].dirty = true;
                                output.dirty_natives.insert(nid);
                            }
                        }
                    }
                }
            }
        }
    }

    for ((wid, pos), state) in wire_mask_changed {
        output.changed_wires.push((wid, pos, state));
    }

    output
}

fn is_valid_node(subworlds: &[SubWorld], node: SignalNode) -> bool {
    match node {
        SignalNode::Wire(wid, pos) => matches!(
            subworlds[wid.0 as usize].get_block(pos),
            BlockState::RedstoneWire { .. }
        ),
        SignalNode::Port(pw, inst_id, port_id) => subworlds[pw.0 as usize]
            .chips
            .get(&inst_id)
            .and_then(|c| c.port_to_outer.get(&port_id))
            .and_then(|k| subworlds[pw.0 as usize].chips[&inst_id].outer_ports.get(k))
            .is_some_and(|b| b.kind == PortKind::Redstone),
    }
}

fn run_dijkstra(
    subworlds: &[SubWorld],
    natives: &[NativeRuntime],
    component: &BTreeSet<SignalNode>,
    exclude_native_seed: Option<(NativeInstanceId, PortId)>,
) -> BTreeMap<SignalNode, u8> {
    let mut best: BTreeMap<SignalNode, u8> = BTreeMap::new();
    let mut heap: BinaryHeap<(u8, SignalNode)> = BinaryHeap::new();

    for &node in component {
        let src = node_source_power(subworlds, natives, node, exclude_native_seed);
        best.insert(node, src);
        if src > 0 {
            heap.push((src, node));
        }
    }

    while let Some((p, u)) = heap.pop() {
        let cur = *best.get(&u).unwrap_or(&0);
        if p < cur || p == 0 {
            continue;
        }
        for (v, cost) in directed_signal_edges(subworlds, u) {
            if p <= cost {
                continue;
            }
            let next_p = p - cost;
            if let Some(entry) = best.get_mut(&v)
                && next_p > *entry
            {
                *entry = next_p;
                heap.push((next_p, v));
            }
        }
    }

    best
}

fn node_source_power(
    subworlds: &[SubWorld],
    natives: &[NativeRuntime],
    node: SignalNode,
    exclude_native_seed: Option<(NativeInstanceId, PortId)>,
) -> u8 {
    match node {
        SignalNode::Wire(wid, pos) => wire_external_source_power(&subworlds[wid.0 as usize], pos),
        SignalNode::Port(pw, inst_id, port_id) => {
            let parent = &subworlds[pw.0 as usize];
            let Some(chip) = parent.chips.get(&inst_id) else {
                return 0;
            };
            let Some(&(shell_pos, outer_face)) = chip.port_to_outer.get(&port_id) else {
                return 0;
            };
            let Some(binding) = chip.outer_ports.get(&(shell_pos, outer_face)) else {
                return 0;
            };

            let mut best = 0u8;

            // 1. 来自父世界外部侧的真实电源（排除红石粉与相邻红石端口，由 0 代价边处理）
            if binding.dir.accepts_external_in() {
                let ext = shell_pos.offset(outer_face);
                let ext_b = parent.get_block(ext);
                let is_graph_node = matches!(
                    ext_b,
                    BlockState::RedstoneWire { .. } | BlockState::RedstonePort { .. }
                ) || (matches!(ext_b, BlockState::ChipShell { .. })
                    && parent
                        .chip_outer_port(ext, outer_face.opposite())
                        .is_some_and(|(_, _, b)| b.kind == PortKind::Redstone));

                if !is_graph_node {
                    let sig = if binding.dir == PortDir::Input {
                        component_signal_from_side(parent, shell_pos, outer_face)
                    } else if ext_b.is_opaque_conductor() {
                        // Inout 仅读外部实心块硬充能（不读软充能防自锁）
                        conductor_hard_power(parent, ext)
                            .max(ext_b.direct_neighbor_signal_into(outer_face.opposite()))
                    } else {
                        block_direct_signal_into(parent, ext, outer_face.opposite())
                    };
                    best = best.max(sig);
                }
            }

            // 2. 来自芯片内部侧的真实电源（子世界内部方块或原生模块输出寄存器）
            if binding.dir.drives_external_out() {
                match chip.backend {
                    ChipBackend::SubWorld(cw) => {
                        let child = &subworlds[cw.0 as usize];
                        if let Some(&anchor_pos) = child.port_anchors.get(&port_id) {
                            for d in Dir::ALL {
                                let npos = anchor_pos.offset(d);
                                let nb = child.get_block(npos);
                                let is_graph_node = matches!(
                                    nb,
                                    BlockState::RedstoneWire { .. }
                                        | BlockState::RedstonePort { .. }
                                ) || (matches!(nb, BlockState::ChipShell { .. })
                                    && child
                                        .chip_outer_port(npos, d.opposite())
                                        .is_some_and(|(_, _, b)| b.kind == PortKind::Redstone));
                                if is_graph_node {
                                    continue;
                                }
                                let sig = if binding.dir == PortDir::Output {
                                    component_signal_from_side(child, anchor_pos, d)
                                } else if nb.is_opaque_conductor() {
                                    conductor_hard_power(child, npos)
                                        .max(nb.direct_neighbor_signal_into(d.opposite()))
                                } else {
                                    block_direct_signal_into(child, npos, d.opposite())
                                };
                                best = best.max(sig);
                            }
                        }
                    }
                    ChipBackend::Native(nid) => {
                        if exclude_native_seed != Some((nid, port_id)) {
                            let native_out = natives[nid.0 as usize]
                                .outputs
                                .get(&port_id)
                                .copied()
                                .unwrap_or(0)
                                .min(15);
                            best = best.max(native_out);
                        }
                    }
                }
            }

            best
        }
    }
}

fn undirected_signal_neighbors(subworlds: &[SubWorld], node: SignalNode) -> SmallVec<[SignalNode; 12]> {
    let mut out = SmallVec::new();
    match node {
        SignalNode::Wire(wid, pos) => {
            let world = &subworlds[wid.0 as usize];
            for w in wire_component_neighbors(world, pos) {
                out.push(SignalNode::Wire(wid, w));
            }
            for d in Dir::ALL {
                let npos = pos.offset(d);
                match world.get_block(npos) {
                    BlockState::ChipShell { .. } => {
                        if let Some((inst_id, _, binding)) =
                            world.chip_outer_port(npos, d.opposite())
                            && binding.kind == PortKind::Redstone
                        {
                            out.push(SignalNode::Port(wid, inst_id, binding.port_id));
                        }
                    }
                    BlockState::RedstonePort { port_id, .. } => {
                        if let Some((pw, inst_id)) = world.parent {
                            out.push(SignalNode::Port(pw, inst_id, port_id));
                        }
                    }
                    _ => {}
                }
            }
        }
        SignalNode::Port(pw, inst_id, port_id) => {
            let parent = &subworlds[pw.0 as usize];
            let Some(chip) = parent.chips.get(&inst_id) else {
                return out;
            };
            let Some(&(shell_pos, outer_face)) = chip.port_to_outer.get(&port_id) else {
                return out;
            };
            let backend = chip.backend;

            // 外侧邻居
            let ext = shell_pos.offset(outer_face);
            match parent.get_block(ext) {
                BlockState::RedstoneWire { .. } => out.push(SignalNode::Wire(pw, ext)),
                BlockState::ChipShell { .. } => {
                    if let Some((other_inst, _, ob)) =
                        parent.chip_outer_port(ext, outer_face.opposite())
                        && ob.kind == PortKind::Redstone
                    {
                        out.push(SignalNode::Port(pw, other_inst, ob.port_id));
                    }
                }
                BlockState::RedstonePort { port_id: p2, .. } => {
                    if let Some((gpw, ginst)) = parent.parent {
                        out.push(SignalNode::Port(gpw, ginst, p2));
                    }
                }
                _ => {}
            }

            // 内侧邻居（仅 SubWorld 芯片）
            if let ChipBackend::SubWorld(cw) = backend {
                let child = &subworlds[cw.0 as usize];
                if let Some(&anchor_pos) = child.port_anchors.get(&port_id) {
                    for d in Dir::ALL {
                        let npos = anchor_pos.offset(d);
                        match child.get_block(npos) {
                            BlockState::RedstoneWire { .. } => out.push(SignalNode::Wire(cw, npos)),
                            BlockState::ChipShell { .. } => {
                                if let Some((c_inst, _, cb)) =
                                    child.chip_outer_port(npos, d.opposite())
                                    && cb.kind == PortKind::Redstone
                                {
                                    out.push(SignalNode::Port(cw, c_inst, cb.port_id));
                                }
                            }
                            BlockState::RedstonePort { port_id: p2, .. } if p2 != port_id => {
                                out.push(SignalNode::Port(pw, inst_id, p2));
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
    }
    out
}

fn directed_signal_edges(
    subworlds: &[SubWorld],
    node: SignalNode,
) -> SmallVec<[(SignalNode, u8); 12]> {
    let mut out = SmallVec::new();
    match node {
        SignalNode::Wire(wid, pos) => {
            let world = &subworlds[wid.0 as usize];
            let BlockState::RedstoneWire { mask, .. } = world.get_block(pos) else {
                return out;
            };
            for v in wire_outgoing_neighbors(world, pos) {
                out.push((SignalNode::Wire(wid, v), 1));
            }
            for d in Dir::ALL {
                let wire_feeds_dir = d == Dir::Down
                    || d.to_horizontal()
                        .is_some_and(|h| mask.get(h).is_connected());
                if !wire_feeds_dir {
                    continue;
                }
                let npos = pos.offset(d);
                match world.get_block(npos) {
                    BlockState::ChipShell { .. } => {
                        if let Some((inst_id, _, binding)) =
                            world.chip_outer_port(npos, d.opposite())
                            && binding.kind == PortKind::Redstone
                            && binding.dir.accepts_external_in()
                        {
                            out.push((SignalNode::Port(wid, inst_id, binding.port_id), 0));
                        }
                    }
                    BlockState::RedstonePort { port_id, .. } => {
                        if let Some((pw, inst_id)) = world.parent
                            && world
                                .inner_port_meta
                                .get(&port_id)
                                .is_some_and(|&(k, pd)| {
                                    k == PortKind::Redstone && pd.drives_external_out()
                                })
                        {
                            out.push((SignalNode::Port(pw, inst_id, port_id), 0));
                        }
                    }
                    _ => {}
                }
            }
        }
        SignalNode::Port(pw, inst_id, port_id) => {
            let parent = &subworlds[pw.0 as usize];
            let Some(chip) = parent.chips.get(&inst_id) else {
                return out;
            };
            let Some(&(shell_pos, outer_face)) = chip.port_to_outer.get(&port_id) else {
                return out;
            };
            let Some(binding) = chip.outer_ports.get(&(shell_pos, outer_face)) else {
                return out;
            };
            let backend = chip.backend;

            // 1. 向父世界输出（Output 或 Inout）：代价 0
            if binding.dir.drives_external_out() {
                let ext = shell_pos.offset(outer_face);
                match parent.get_block(ext) {
                    BlockState::RedstoneWire { .. } => {
                        out.push((SignalNode::Wire(pw, ext), 0));
                    }
                    BlockState::ChipShell { .. } => {
                        if let Some((other_inst, _, ob)) =
                            parent.chip_outer_port(ext, outer_face.opposite())
                            && ob.kind == PortKind::Redstone
                            && ob.dir.accepts_external_in()
                        {
                            out.push((SignalNode::Port(pw, other_inst, ob.port_id), 0));
                        }
                    }
                    BlockState::RedstonePort { port_id: p2, .. } => {
                        if let Some((gpw, ginst)) = parent.parent
                            && parent
                                .inner_port_meta
                                .get(&p2)
                                .is_some_and(|&(k, pd)| {
                                    k == PortKind::Redstone && pd.drives_external_out()
                                })
                        {
                            out.push((SignalNode::Port(gpw, ginst, p2), 0));
                        }
                    }
                    _ => {}
                }
            }

            // 2. 向子世界输入（Input 或 Inout）：代价 0
            if binding.dir.accepts_external_in()
                && let ChipBackend::SubWorld(cw) = backend
            {
                let child = &subworlds[cw.0 as usize];
                if let Some(&anchor_pos) = child.port_anchors.get(&port_id) {
                    for d in Dir::ALL {
                        let npos = anchor_pos.offset(d);
                        match child.get_block(npos) {
                            BlockState::RedstoneWire { .. } => {
                                out.push((SignalNode::Wire(cw, npos), 0));
                            }
                            BlockState::ChipShell { .. } => {
                                if let Some((c_inst, _, cb)) =
                                    child.chip_outer_port(npos, d.opposite())
                                    && cb.kind == PortKind::Redstone
                                    && cb.dir.accepts_external_in()
                                {
                                    out.push((SignalNode::Port(cw, c_inst, cb.port_id), 0));
                                }
                            }
                            BlockState::RedstonePort { port_id: p2, .. }
                                if p2 != port_id
                                    && child.inner_port_meta.get(&p2).is_some_and(|&(k, pd)| {
                                        k == PortKind::Redstone && pd.drives_external_out()
                                    }) =>
                            {
                                out.push((SignalNode::Port(pw, inst_id, p2), 0));
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
    }
    out
}
