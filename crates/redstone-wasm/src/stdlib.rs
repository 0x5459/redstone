use redstone_core::{
    BlockPos, BlockState, ComparatorMode, ConfigSlotDef, ConfigTarget, ConfigValue, Dir,
    HorizontalDir, HopperDir, InstanceId, Inventory, ModuleBody, ModuleDef, ModuleId, PortDef,
    PortDir, PortId, PortKind, Project, Transform, WorldBuilder,
};

/// 将全套 19 款标准内置封装红石芯片注册到目标项目中（若项目内已存在同名自定义覆盖则保留现有定义）。
pub fn register_standard_library(project: &mut Project) {
    for def in all_standard_modules() {
        project.modules.entry(def.id.clone()).or_insert(def);
    }
}

/// 返回全套 19 款经过真值表/时序校验的内置封装红石芯片模块（每颗都是真实可钻入的 3D 红石子世界）。
pub fn all_standard_modules() -> Vec<ModuleDef> {
    vec![
        // 1. 基础逻辑门
        build_not_gate_module(),
        build_and_gate_module(),
        build_or_gate_module(),
        build_nand_gate_module(),
        build_xor_gate_module(),
        // 2. 时序、锁存与脉冲
        build_t_flip_flop_module(),
        build_sr_latch_module(),
        build_d_latch_module(),
        build_rising_edge_module(),
        build_pulse_extender_module(),
        build_clock_gen_module(),
        build_sequencer_8_module(),
        build_seq_node_module(),
        // 3. 算术、路由与计数
        build_mux_2to1_module(),
        build_half_adder_module(),
        build_full_adder_module(),
        build_counter_4bit_module(),
        // 4. 物流与自动化
        build_sorter_slice_module(),
        build_auto_dropper_module(),
    ]
}

// ============================================================================
// 1. 基础逻辑门 (NOT / AND / OR / NAND / XOR)
// ============================================================================

/// 非门 NOT (1×1×1)：西 IN -> 东 OUT（经典侧插红石火把反相器）。
pub fn build_not_gate_module() -> ModuleDef {
    let bp = WorldBuilder::new()
        .floor_solid(0, 3, 0, 0, 0)
        .set(0, 1, 0, BlockState::RedstonePort { port_id: PortId(0), power: 0 })
        .set(1, 1, 0, BlockState::Solid)
        .set(2, 1, 0, BlockState::torch_wall(HorizontalDir::East, true))
        .set(3, 1, 0, BlockState::RedstonePort { port_id: PortId(1), power: 0 })
        .build();
    ModuleDef {
        id: ModuleId::from("not_gate"),
        name: "非门 NOT (1×1×1)".into(),
        shell_size: [1, 1, 1],
        ports: vec![
            PortDef {
                id: PortId(0),
                name: "IN".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Input,
                local_pos: [0, 0, 0],
                outer_face: Dir::West,
            },
            PortDef {
                id: PortId(1),
                name: "OUT".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Output,
                local_pos: [0, 0, 0],
                outer_face: Dir::East,
            },
        ],
        config_slots: vec![],
        body: ModuleBody::SubWorld(bp),
    }
}

/// 与门 AND (1×1×1)：北 A、南 B -> 东 OUT（经典双火把桥 + 输出反相火把）。
pub fn build_and_gate_module() -> ModuleDef {
    let bp = WorldBuilder::new()
        .floor_solid(0, 3, 0, 0, 2)
        .set(0, 1, 0, BlockState::RedstonePort { port_id: PortId(0), power: 0 })
        .set(1, 1, 0, BlockState::Solid)
        .set(1, 2, 0, BlockState::torch_floor(true))
        .set(0, 1, 2, BlockState::RedstonePort { port_id: PortId(1), power: 0 })
        .set(1, 1, 2, BlockState::Solid)
        .set(1, 2, 2, BlockState::torch_floor(true))
        .set(1, 1, 1, BlockState::Solid)
        .set(1, 2, 1, BlockState::wire())
        .set(2, 1, 1, BlockState::torch_wall(HorizontalDir::East, false))
        .set(3, 1, 1, BlockState::RedstonePort { port_id: PortId(2), power: 0 })
        .build();
    ModuleDef {
        id: ModuleId::from("and_gate"),
        name: "与门 AND (1×1×1)".into(),
        shell_size: [1, 1, 1],
        ports: vec![
            PortDef {
                id: PortId(0),
                name: "A".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Input,
                local_pos: [0, 0, 0],
                outer_face: Dir::North,
            },
            PortDef {
                id: PortId(1),
                name: "B".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Input,
                local_pos: [0, 0, 0],
                outer_face: Dir::South,
            },
            PortDef {
                id: PortId(2),
                name: "OUT".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Output,
                local_pos: [0, 0, 0],
                outer_face: Dir::East,
            },
        ],
        config_slots: vec![],
        body: ModuleBody::SubWorld(bp),
    }
}

/// 或门 OR (1×1×1)：北 A、南 B -> 东 OUT（双中继器单向隔离防串扰）。
pub fn build_or_gate_module() -> ModuleDef {
    let bp = WorldBuilder::new()
        .floor_solid(0, 4, 0, 0, 2)
        .set(0, 1, 0, BlockState::RedstonePort { port_id: PortId(0), power: 0 })
        .set(1, 1, 0, BlockState::repeater(HorizontalDir::East, 1))
        .set(2, 1, 0, BlockState::wire())
        .set(0, 1, 2, BlockState::RedstonePort { port_id: PortId(1), power: 0 })
        .set(1, 1, 2, BlockState::repeater(HorizontalDir::East, 1))
        .set(2, 1, 2, BlockState::wire())
        .set(2, 1, 1, BlockState::wire())
        .set(3, 1, 1, BlockState::repeater(HorizontalDir::East, 1))
        .set(4, 1, 1, BlockState::RedstonePort { port_id: PortId(2), power: 0 })
        .build();
    ModuleDef {
        id: ModuleId::from("or_gate"),
        name: "或门 OR (1×1×1)".into(),
        shell_size: [1, 1, 1],
        ports: vec![
            PortDef {
                id: PortId(0),
                name: "A".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Input,
                local_pos: [0, 0, 0],
                outer_face: Dir::North,
            },
            PortDef {
                id: PortId(1),
                name: "B".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Input,
                local_pos: [0, 0, 0],
                outer_face: Dir::South,
            },
            PortDef {
                id: PortId(2),
                name: "OUT".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Output,
                local_pos: [0, 0, 0],
                outer_face: Dir::East,
            },
        ],
        config_slots: vec![],
        body: ModuleBody::SubWorld(bp),
    }
}

/// 与非门 NAND (1×1×1)：北 A、南 B -> 东 OUT（逻辑完备门）。
pub fn build_nand_gate_module() -> ModuleDef {
    let bp = WorldBuilder::new()
        .floor_solid(0, 3, 0, 0, 2)
        .set(0, 1, 0, BlockState::RedstonePort { port_id: PortId(0), power: 0 })
        .set(1, 1, 0, BlockState::Solid)
        .set(1, 2, 0, BlockState::torch_floor(true))
        .set(0, 1, 2, BlockState::RedstonePort { port_id: PortId(1), power: 0 })
        .set(1, 1, 2, BlockState::Solid)
        .set(1, 2, 2, BlockState::torch_floor(true))
        .set(1, 1, 1, BlockState::Solid)
        .set(1, 2, 1, BlockState::wire())
        .set(2, 1, 1, BlockState::Solid)
        .set(2, 2, 1, BlockState::repeater(HorizontalDir::East, 1))
        .set(3, 1, 1, BlockState::Solid)
        .set(3, 2, 1, BlockState::RedstonePort { port_id: PortId(2), power: 0 })
        .build();
    ModuleDef {
        id: ModuleId::from("nand_gate"),
        name: "与非门 NAND (1×1×1)".into(),
        shell_size: [1, 1, 1],
        ports: vec![
            PortDef {
                id: PortId(0),
                name: "A".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Input,
                local_pos: [0, 0, 0],
                outer_face: Dir::North,
            },
            PortDef {
                id: PortId(1),
                name: "B".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Input,
                local_pos: [0, 0, 0],
                outer_face: Dir::South,
            },
            PortDef {
                id: PortId(2),
                name: "OUT".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Output,
                local_pos: [0, 0, 0],
                outer_face: Dir::East,
            },
        ],
        config_slots: vec![],
        body: ModuleBody::SubWorld(bp),
    }
}

/// 异或门 XOR (1×1×1)：北 A、南 B -> 东 OUT。
/// 无跨线对称结构：`A - (A&B)` 与 `B - (A&B)` 经双减法比较器合并输出。
pub fn build_xor_gate_module() -> ModuleDef {
    let bp = WorldBuilder::new()
        .floor_solid(0, 7, 0, 0, 2)
        // A 路与顶部火把
        .set(0, 1, 0, BlockState::RedstonePort { port_id: PortId(0), power: 0 })
        .set(1, 1, 0, BlockState::Solid)
        .set(1, 2, 0, BlockState::torch_floor(true))
        .set(2, 1, 0, BlockState::repeater(HorizontalDir::East, 1))
        .set(3, 1, 0, BlockState::comparator(HorizontalDir::East, ComparatorMode::Subtract))
        .set(4, 1, 0, BlockState::wire())
        .set(5, 1, 0, BlockState::wire())
        // B 路与顶部火把
        .set(0, 1, 2, BlockState::RedstonePort { port_id: PortId(1), power: 0 })
        .set(1, 1, 2, BlockState::Solid)
        .set(1, 2, 2, BlockState::torch_floor(true))
        .set(2, 1, 2, BlockState::repeater(HorizontalDir::East, 1))
        .set(3, 1, 2, BlockState::comparator(HorizontalDir::East, ComparatorMode::Subtract))
        .set(4, 1, 2, BlockState::wire())
        .set(5, 1, 2, BlockState::wire())
        // 中路 A&B 侧减法信号（4,1,1 留空防止与 5,1,1 输出短路）
        .set(1, 1, 1, BlockState::Solid)
        .set(1, 2, 1, BlockState::wire())
        .set(2, 1, 1, BlockState::torch_wall(HorizontalDir::East, false))
        .set(3, 1, 1, BlockState::wire())
        // 输出汇聚
        .set(5, 1, 1, BlockState::wire())
        .set(6, 1, 1, BlockState::repeater(HorizontalDir::East, 1))
        .set(7, 1, 1, BlockState::RedstonePort { port_id: PortId(2), power: 0 })
        .build();
    ModuleDef {
        id: ModuleId::from("xor_gate"),
        name: "异或门 XOR (1×1×1)".into(),
        shell_size: [1, 1, 1],
        ports: vec![
            PortDef {
                id: PortId(0),
                name: "A".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Input,
                local_pos: [0, 0, 0],
                outer_face: Dir::North,
            },
            PortDef {
                id: PortId(1),
                name: "B".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Input,
                local_pos: [0, 0, 0],
                outer_face: Dir::South,
            },
            PortDef {
                id: PortId(2),
                name: "OUT".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Output,
                local_pos: [0, 0, 0],
                outer_face: Dir::East,
            },
        ],
        config_slots: vec![],
        body: ModuleBody::SubWorld(bp),
    }
}

// ============================================================================
// 2. 时序、锁存与脉冲 (T-FF / RS Latch / D Latch / Rising Edge / Extender / Clock)
// ============================================================================

/// T 触发器 (1×1×1)：西 CLK 每次上升沿翻转 东 Q（Java 1.21 铜灯 + 比较器极简实现）。
pub fn build_t_flip_flop_module() -> ModuleDef {
    let bp = WorldBuilder::new()
        .floor_solid(0, 4, 0, 0, 0)
        .set(0, 1, 0, BlockState::RedstonePort { port_id: PortId(0), power: 0 })
        .set(1, 1, 0, BlockState::repeater(HorizontalDir::East, 1))
        .set(2, 1, 0, BlockState::copper_bulb(false))
        .set(3, 1, 0, BlockState::comparator(HorizontalDir::East, ComparatorMode::Compare))
        .set(4, 1, 0, BlockState::RedstonePort { port_id: PortId(1), power: 0 })
        .build();
    ModuleDef {
        id: ModuleId::from("t_flip_flop"),
        name: "T 触发器 T-FF (1×1×1)".into(),
        shell_size: [1, 1, 1],
        ports: vec![
            PortDef {
                id: PortId(0),
                name: "CLK".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Input,
                local_pos: [0, 0, 0],
                outer_face: Dir::West,
            },
            PortDef {
                id: PortId(1),
                name: "Q".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Output,
                local_pos: [0, 0, 0],
                outer_face: Dir::East,
            },
        ],
        config_slots: vec![],
        body: ModuleBody::SubWorld(bp),
    }
}

/// RS 锁存器 (1×1×1)：北 S（置位）、南 R（复位） -> 东 Q、西 QN（经典对称交叉耦合双火把）。
pub fn build_sr_latch_module() -> ModuleDef {
    let bp = WorldBuilder::new()
        .floor_solid(0, 6, 0, 0, 2)
        // S 输入与 QN 支路（初态 QN=15, Q=0）
        .set(0, 1, 0, BlockState::RedstonePort { port_id: PortId(0), power: 0 })
        .set(1, 1, 0, BlockState::repeater(HorizontalDir::East, 1))
        .set(2, 1, 0, BlockState::Solid)
        .set(3, 1, 0, BlockState::torch_wall(HorizontalDir::East, true))
        .set(4, 1, 0, BlockState::wire())
        .set(5, 1, 0, BlockState::repeater(HorizontalDir::East, 1))
        .set(6, 1, 0, BlockState::RedstonePort { port_id: PortId(3), power: 0 })
        // 交叉反馈中继器
        .set(4, 1, 1, BlockState::repeater(HorizontalDir::South, 1))
        .set(2, 1, 1, BlockState::repeater(HorizontalDir::North, 1))
        // R 输入与 Q 支路
        .set(6, 1, 2, BlockState::RedstonePort { port_id: PortId(1), power: 0 })
        .set(5, 1, 2, BlockState::repeater(HorizontalDir::West, 1))
        .set(4, 1, 2, BlockState::Solid)
        .set(3, 1, 2, BlockState::torch_wall(HorizontalDir::West, false))
        .set(2, 1, 2, BlockState::wire())
        .set(1, 1, 2, BlockState::repeater(HorizontalDir::West, 1))
        .set(0, 1, 2, BlockState::RedstonePort { port_id: PortId(2), power: 0 })
        .build();
    ModuleDef {
        id: ModuleId::from("sr_latch"),
        name: "RS 锁存器 (1×1×1)".into(),
        shell_size: [1, 1, 1],
        ports: vec![
            PortDef {
                id: PortId(0),
                name: "S".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Input,
                local_pos: [0, 0, 0],
                outer_face: Dir::North,
            },
            PortDef {
                id: PortId(1),
                name: "R".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Input,
                local_pos: [0, 0, 0],
                outer_face: Dir::South,
            },
            PortDef {
                id: PortId(2),
                name: "Q".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Output,
                local_pos: [0, 0, 0],
                outer_face: Dir::East,
            },
            PortDef {
                id: PortId(3),
                name: "QN".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Output,
                local_pos: [0, 0, 0],
                outer_face: Dir::West,
            },
        ],
        config_slots: vec![],
        body: ModuleBody::SubWorld(bp),
    }
}

/// D 锁存器 / 1 位内存 (1×1×1)：西 D、北 EN（高电平写入，低电平锁存） -> 东 Q。
/// 使用 Java 版标志性的中继器侧向锁存机制实现。
pub fn build_d_latch_module() -> ModuleDef {
    let bp = WorldBuilder::new()
        .floor_solid(0, 3, 0, 0, 4)
        // 数据通道 D -> 中继器 -> 可锁存中继器 -> Q
        .set(0, 1, 4, BlockState::RedstonePort { port_id: PortId(0), power: 0 })
        .set(1, 1, 4, BlockState::repeater(HorizontalDir::East, 1))
        .set(
            2,
            1,
            4,
            BlockState::Repeater {
                facing: HorizontalDir::East,
                delay: 1,
                powered: false,
                locked: true,
            },
        )
        .set(3, 1, 4, BlockState::RedstonePort { port_id: PortId(2), power: 0 })
        // EN 反相侧锁支路：EN=0 时火把点亮锁存，EN=1 时解锁写入
        .set(2, 1, 0, BlockState::RedstonePort { port_id: PortId(1), power: 0 })
        .set(2, 1, 1, BlockState::Solid)
        .set(2, 1, 2, BlockState::torch_wall(HorizontalDir::South, true))
        .set(
            2,
            1,
            3,
            BlockState::Repeater {
                facing: HorizontalDir::South,
                delay: 1,
                powered: true,
                locked: false,
            },
        )
        .build();
    ModuleDef {
        id: ModuleId::from("d_latch"),
        name: "D 锁存器 1bit (1×1×1)".into(),
        shell_size: [1, 1, 1],
        ports: vec![
            PortDef {
                id: PortId(0),
                name: "D".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Input,
                local_pos: [0, 0, 0],
                outer_face: Dir::West,
            },
            PortDef {
                id: PortId(1),
                name: "EN".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Input,
                local_pos: [0, 0, 0],
                outer_face: Dir::North,
            },
            PortDef {
                id: PortId(2),
                name: "Q".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Output,
                local_pos: [0, 0, 0],
                outer_face: Dir::East,
            },
        ],
        config_slots: vec![],
        body: ModuleBody::SubWorld(bp),
    }
}

/// 上升沿脉冲发生器 / 单稳态 (1×1×1)：西 IN 上升沿输出 4gt（2 红石刻）干净短脉冲到 东 OUT，下降沿无误触发。
pub fn build_rising_edge_module() -> ModuleDef {
    let bp = WorldBuilder::new()
        .floor_solid(0, 4, 0, 0, 2)
        .set(0, 1, 0, BlockState::RedstonePort { port_id: PortId(0), power: 0 })
        .set(1, 1, 0, BlockState::repeater(HorizontalDir::East, 1))
        .set(2, 1, 0, BlockState::wire())
        .set(3, 1, 0, BlockState::comparator(HorizontalDir::East, ComparatorMode::Subtract))
        .set(4, 1, 0, BlockState::RedstonePort { port_id: PortId(1), power: 0 })
        // 延迟 4gt 侧向关断路径
        .set(2, 1, 1, BlockState::wire())
        .set(2, 1, 2, BlockState::wire())
        .set(3, 1, 2, BlockState::wire())
        .set(3, 1, 1, BlockState::repeater(HorizontalDir::North, 2))
        .build();
    ModuleDef {
        id: ModuleId::from("rising_edge"),
        name: "上升沿脉冲 (1×1×1)".into(),
        shell_size: [1, 1, 1],
        ports: vec![
            PortDef {
                id: PortId(0),
                name: "IN".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Input,
                local_pos: [0, 0, 0],
                outer_face: Dir::West,
            },
            PortDef {
                id: PortId(1),
                name: "OUT".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Output,
                local_pos: [0, 0, 0],
                outer_face: Dir::East,
            },
        ],
        config_slots: vec![],
        body: ModuleBody::SubWorld(bp),
    }
}

/// 脉冲延长器 (1×1×1)：西 IN 短脉冲延长为约 30gt（~1.5s）稳定高电平输出到 东 OUT（经典双比较器衰减环）。
pub fn build_pulse_extender_module() -> ModuleDef {
    let bp = WorldBuilder::new()
        .floor_solid(0, 6, 0, 0, 1)
        .set(0, 1, 0, BlockState::RedstonePort { port_id: PortId(0), power: 0 })
        .set(1, 1, 0, BlockState::repeater(HorizontalDir::East, 1))
        .set(2, 1, 0, BlockState::wire())
        .set(3, 1, 0, BlockState::comparator(HorizontalDir::East, ComparatorMode::Compare))
        .set(4, 1, 0, BlockState::wire())
        .set(4, 1, 1, BlockState::wire())
        .set(3, 1, 1, BlockState::comparator(HorizontalDir::West, ComparatorMode::Compare))
        .set(2, 1, 1, BlockState::wire())
        .set(5, 1, 0, BlockState::repeater(HorizontalDir::East, 1))
        .set(6, 1, 0, BlockState::RedstonePort { port_id: PortId(1), power: 0 })
        .build();
    ModuleDef {
        id: ModuleId::from("pulse_extender"),
        name: "脉冲延长器 (1×1×1)".into(),
        shell_size: [1, 1, 1],
        ports: vec![
            PortDef {
                id: PortId(0),
                name: "IN".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Input,
                local_pos: [0, 0, 0],
                outer_face: Dir::West,
            },
            PortDef {
                id: PortId(1),
                name: "OUT".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Output,
                local_pos: [0, 0, 0],
                outer_face: Dir::East,
            },
        ],
        config_slots: vec![],
        body: ModuleBody::SubWorld(bp),
    }
}

/// 可控脉冲时钟 (1×1×1)：西 EN=1 时 东 OUT 以 32gt 稳定方波振荡（永不烧毁），EN=0 时自动静默休眠 OUT=0。
pub fn build_clock_gen_module() -> ModuleDef {
    let bp = WorldBuilder::new()
        .floor_solid(0, 9, 0, 0, 1)
        // EN 门控火把（EN=0 时保持点亮，锁死环路为低电平输出）
        .set(0, 1, 0, BlockState::RedstonePort { port_id: PortId(0), power: 0 })
        .set(1, 1, 0, BlockState::Solid)
        .set(2, 1, 0, BlockState::torch_wall(HorizontalDir::East, true))
        // 环路主干
        .set(3, 1, 0, BlockState::wire())
        .set(4, 1, 0, BlockState::repeater(HorizontalDir::East, 1))
        .set(5, 1, 0, BlockState::Solid)
        .set(6, 1, 0, BlockState::torch_wall(HorizontalDir::East, false))
        .set(7, 1, 0, BlockState::wire())
        .set(8, 1, 0, BlockState::repeater(HorizontalDir::East, 1))
        .set(9, 1, 0, BlockState::RedstonePort { port_id: PortId(1), power: 0 })
        // 环路延时反馈（2 × 3 档中继器 = 12gt，半周期 16gt，彻底远离火把烧毁阈值）
        .set(7, 1, 1, BlockState::wire())
        .set(6, 1, 1, BlockState::repeater(HorizontalDir::West, 3))
        .set(5, 1, 1, BlockState::repeater(HorizontalDir::West, 3))
        .set(4, 1, 1, BlockState::wire())
        .set(3, 1, 1, BlockState::wire())
        .build();
    ModuleDef {
        id: ModuleId::from("clock_gen"),
        name: "可控时钟 CLK (1×1×1)".into(),
        shell_size: [1, 1, 1],
        ports: vec![
            PortDef {
                id: PortId(0),
                name: "EN".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Input,
                local_pos: [0, 0, 0],
                outer_face: Dir::West,
            },
            PortDef {
                id: PortId(1),
                name: "OUT".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Output,
                local_pos: [0, 0, 0],
                outer_face: Dir::East,
            },
        ],
        config_slots: vec![],
        body: ModuleBody::SubWorld(bp),
    }
}

/// 8 步环形步进器 (8×1×1)：西 EN=1 时每 6gt 按 S0→S1→...→S7→S0 严格单热循环输出；EN=0 时通过中继器同步侧锁原位冻结。
pub fn build_sequencer_8_module() -> ModuleDef {
    let locked_ring_rep = |facing: HorizontalDir, powered: bool| BlockState::Repeater {
        facing,
        delay: 3,
        powered,
        locked: true,
    };
    let lock_driver = |facing: HorizontalDir| BlockState::Repeater {
        facing,
        delay: 1,
        powered: true,
        locked: false,
    };

    let bp = WorldBuilder::new()
        .floor_solid(0, 10, 0, 0, 8)
        // 顶排环形中继器（S0..S3，向东推进；S0 预置 1 枚循环脉冲）
        .set(2, 1, 2, locked_ring_rep(HorizontalDir::East, true))
        .set(3, 1, 2, BlockState::wire())
        .set(4, 1, 2, locked_ring_rep(HorizontalDir::East, false))
        .set(5, 1, 2, BlockState::wire())
        .set(6, 1, 2, locked_ring_rep(HorizontalDir::East, false))
        .set(7, 1, 2, BlockState::wire())
        .set(8, 1, 2, locked_ring_rep(HorizontalDir::East, false))
        .set(9, 1, 2, BlockState::wire())
        // 东侧回折（x=10，与 x=8 锁存总线隔开 1 格空气防串线）
        .set(10, 1, 2, BlockState::wire())
        .set(10, 1, 3, BlockState::wire())
        .set(10, 1, 4, BlockState::wire())
        .set(10, 1, 5, BlockState::wire())
        .set(10, 1, 6, BlockState::wire())
        .set(9, 1, 6, BlockState::wire())
        // 底排环形中继器（S4..S7，向西推进）
        .set(8, 1, 6, locked_ring_rep(HorizontalDir::West, false))
        .set(7, 1, 6, BlockState::wire())
        .set(6, 1, 6, locked_ring_rep(HorizontalDir::West, false))
        .set(5, 1, 6, BlockState::wire())
        .set(4, 1, 6, locked_ring_rep(HorizontalDir::West, false))
        .set(3, 1, 6, BlockState::wire())
        .set(2, 1, 6, locked_ring_rep(HorizontalDir::West, false))
        .set(1, 1, 6, BlockState::wire())
        // 西侧回折（x=0，与 x=2 锁存总线隔开 1 格空气防串线）
        .set(0, 1, 6, BlockState::wire())
        .set(0, 1, 5, BlockState::wire())
        .set(0, 1, 4, BlockState::wire())
        .set(0, 1, 3, BlockState::wire())
        .set(0, 1, 2, BlockState::wire())
        .set(1, 1, 2, BlockState::wire())
        // 中央零偏斜同步锁存总线（EN=0 时火把点亮锁死全部 8 级中继器，EN=1 时同刻解锁）
        .set(5, 3, 3, BlockState::RedstonePort { port_id: PortId(0), power: 0 })
        .set(5, 2, 3, BlockState::Solid)
        .set(5, 2, 4, BlockState::torch_wall(HorizontalDir::South, true))
        .wire_line(BlockPos::new(2, 1, 4), BlockPos::new(8, 1, 4))
        .set(2, 1, 3, lock_driver(HorizontalDir::North))
        .set(4, 1, 3, lock_driver(HorizontalDir::North))
        .set(6, 1, 3, lock_driver(HorizontalDir::North))
        .set(8, 1, 3, lock_driver(HorizontalDir::North))
        .set(2, 1, 5, lock_driver(HorizontalDir::South))
        .set(4, 1, 5, lock_driver(HorizontalDir::South))
        .set(6, 1, 5, lock_driver(HorizontalDir::South))
        .set(8, 1, 5, lock_driver(HorizontalDir::South))
        // 8 路隔离输出抽头 S0..S3（北侧）与 S4..S7（南侧）
        .set(3, 1, 1, BlockState::repeater(HorizontalDir::North, 1))
        .set(3, 1, 0, BlockState::RedstonePort { port_id: PortId(1), power: 0 })
        .set(5, 1, 1, BlockState::repeater(HorizontalDir::North, 1))
        .set(5, 1, 0, BlockState::RedstonePort { port_id: PortId(2), power: 0 })
        .set(7, 1, 1, BlockState::repeater(HorizontalDir::North, 1))
        .set(7, 1, 0, BlockState::RedstonePort { port_id: PortId(3), power: 0 })
        .set(9, 1, 1, BlockState::repeater(HorizontalDir::North, 1))
        .set(9, 1, 0, BlockState::RedstonePort { port_id: PortId(4), power: 0 })
        .set(7, 1, 7, BlockState::repeater(HorizontalDir::South, 1))
        .set(7, 1, 8, BlockState::RedstonePort { port_id: PortId(5), power: 0 })
        .set(5, 1, 7, BlockState::repeater(HorizontalDir::South, 1))
        .set(5, 1, 8, BlockState::RedstonePort { port_id: PortId(6), power: 0 })
        .set(3, 1, 7, BlockState::repeater(HorizontalDir::South, 1))
        .set(3, 1, 8, BlockState::RedstonePort { port_id: PortId(7), power: 0 })
        .set(1, 1, 7, BlockState::repeater(HorizontalDir::South, 1))
        .set(1, 1, 8, BlockState::RedstonePort { port_id: PortId(8), power: 0 })
        .build();

    let mut ports = vec![PortDef {
        id: PortId(0),
        name: "EN".into(),
        kind: PortKind::Redstone,
        dir: PortDir::Input,
        local_pos: [0, 0, 0],
        outer_face: Dir::West,
    }];
    for step in 0..8u8 {
        ports.push(PortDef {
            id: PortId(u16::from(step) + 1),
            name: format!("S{step}"),
            kind: PortKind::Redstone,
            dir: PortDir::Output,
            local_pos: [step, 0, 0],
            outer_face: Dir::South,
        });
    }

    ModuleDef {
        id: ModuleId::from("sequencer_8"),
        name: "8步步进器 SEQ8 (8×1×1)".into(),
        shell_size: [8, 1, 1],
        ports,
        config_slots: vec![],
        body: ModuleBody::SubWorld(bp),
    }
}

/// 音序步进节点 (1×1×1)：专为矩阵编曲机与可编程 ROM 打造的可平铺节点芯片。
/// - 北 BEAT -> 南 NEXT：0 刻透传节拍脉冲；
/// - 顶 ON：顶部直接放拉杆即可开关该格音符；
/// - 西 BUS_IN -> 东 BUS_OUT：0 刻水平合并总线 `BUS_OUT = BUS_IN OR (BEAT AND ON)`。
pub fn build_seq_node_module() -> ModuleDef {
    let bp = WorldBuilder::new()
        .floor_solid(0, 5, 0, 0, 3)
        // 0 刻节拍透传 BEAT -> NEXT + 进入与门 A 支路
        .set(0, 1, 1, BlockState::RedstonePort { port_id: PortId(0), power: 0 })
        .set(1, 1, 1, BlockState::wire())
        .set(1, 1, 0, BlockState::RedstonePort { port_id: PortId(1), power: 0 })
        .set(2, 1, 1, BlockState::repeater(HorizontalDir::East, 1))
        .set(3, 1, 1, BlockState::Solid)
        .set(3, 2, 1, BlockState::torch_floor(true))
        // 顶部开关 ON -> 进入与门 B 支路
        .set(1, 1, 3, BlockState::RedstonePort { port_id: PortId(2), power: 0 })
        .set(2, 1, 3, BlockState::repeater(HorizontalDir::East, 1))
        .set(3, 1, 3, BlockState::Solid)
        .set(3, 2, 3, BlockState::torch_floor(true))
        // 与门输出火把 (BEAT AND ON)
        .set(3, 1, 2, BlockState::Solid)
        .set(3, 2, 2, BlockState::wire())
        .set(4, 1, 2, BlockState::torch_wall(HorizontalDir::East, false))
        // 0 刻水平 OR 总线 BUS_IN -> BUS_OUT
        .set(5, 1, 1, BlockState::RedstonePort { port_id: PortId(3), power: 0 })
        .set(5, 1, 2, BlockState::wire())
        .set(5, 1, 3, BlockState::RedstonePort { port_id: PortId(4), power: 0 })
        .build();

    ModuleDef {
        id: ModuleId::from("seq_node"),
        name: "音序节点 NODE (1×1×1)".into(),
        shell_size: [1, 1, 1],
        ports: vec![
            PortDef {
                id: PortId(0),
                name: "BEAT".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Input,
                local_pos: [0, 0, 0],
                outer_face: Dir::North,
            },
            PortDef {
                id: PortId(1),
                name: "NEXT".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Output,
                local_pos: [0, 0, 0],
                outer_face: Dir::South,
            },
            PortDef {
                id: PortId(2),
                name: "ON".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Input,
                local_pos: [0, 0, 0],
                outer_face: Dir::Up,
            },
            PortDef {
                id: PortId(3),
                name: "BUS_IN".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Input,
                local_pos: [0, 0, 0],
                outer_face: Dir::West,
            },
            PortDef {
                id: PortId(4),
                name: "BUS_OUT".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Output,
                local_pos: [0, 0, 0],
                outer_face: Dir::East,
            },
        ],
        config_slots: vec![],
        body: ModuleBody::SubWorld(bp),
    }
}

// ============================================================================
// 3. 算术、路由与计数 (MUX / Half Adder / Full Adder / 4-Bit Up Counter)
// ============================================================================

/// 2 选 1 选择器 MUX (1×1×1)：西 SEL=0 选通 北 A，SEL>0 选通 南 B -> 东 OUT。
/// 纯比较器选通，支持 0..=15 模拟信号零衰减透传！
pub fn build_mux_2to1_module() -> ModuleDef {
    let bp = WorldBuilder::new()
        .floor_solid(0, 4, 0, 0, 5)
        // A 路（SEL=1 时被 1,1,1 中继器侧减法关断）
        .set(0, 1, 0, BlockState::RedstonePort { port_id: PortId(0), power: 0 })
        .set(1, 1, 0, BlockState::comparator(HorizontalDir::East, ComparatorMode::Subtract))
        .set(2, 1, 0, BlockState::comparator(HorizontalDir::East, ComparatorMode::Compare))
        .set(3, 1, 0, BlockState::wire())
        .set(3, 1, 1, BlockState::comparator(HorizontalDir::South, ComparatorMode::Compare))
        // SEL 门控分配（(2,1,2) 留空彻底隔离 (1,1,2) 实心块与 (3,1,2) 合并输出线）
        .set(0, 1, 2, BlockState::RedstonePort { port_id: PortId(2), power: 0 })
        .set(1, 1, 2, BlockState::Solid)
        .set(1, 1, 1, BlockState::repeater(HorizontalDir::North, 1))
        .set(1, 1, 3, BlockState::torch_wall(HorizontalDir::South, true))
        .set(1, 1, 4, BlockState::repeater(HorizontalDir::South, 1))
        // B 路（SEL=0 时被 1,1,4 中继器侧减法关断）
        .set(0, 1, 5, BlockState::RedstonePort { port_id: PortId(1), power: 0 })
        .set(1, 1, 5, BlockState::comparator(HorizontalDir::East, ComparatorMode::Subtract))
        .set(2, 1, 5, BlockState::comparator(HorizontalDir::East, ComparatorMode::Compare))
        .set(3, 1, 5, BlockState::wire())
        .set(3, 1, 4, BlockState::comparator(HorizontalDir::North, ComparatorMode::Compare))
        .set(3, 1, 3, BlockState::comparator(HorizontalDir::North, ComparatorMode::Compare))
        // 零衰减合并输出
        .set(3, 1, 2, BlockState::wire())
        .set(4, 1, 2, BlockState::RedstonePort { port_id: PortId(3), power: 0 })
        .build();
    ModuleDef {
        id: ModuleId::from("mux_2to1"),
        name: "2选1选择器 MUX (1×1×1)".into(),
        shell_size: [1, 1, 1],
        ports: vec![
            PortDef {
                id: PortId(0),
                name: "A".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Input,
                local_pos: [0, 0, 0],
                outer_face: Dir::North,
            },
            PortDef {
                id: PortId(1),
                name: "B".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Input,
                local_pos: [0, 0, 0],
                outer_face: Dir::South,
            },
            PortDef {
                id: PortId(2),
                name: "SEL".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Input,
                local_pos: [0, 0, 0],
                outer_face: Dir::West,
            },
            PortDef {
                id: PortId(3),
                name: "OUT".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Output,
                local_pos: [0, 0, 0],
                outer_face: Dir::East,
            },
        ],
        config_slots: vec![],
        body: ModuleBody::SubWorld(bp),
    }
}

/// 半加器 HA (1×1×1)：西 A、东 B -> 北 S（本位和）、南 C（进位）。
pub fn build_half_adder_module() -> ModuleDef {
    let bp = WorldBuilder::new()
        .floor_solid(-1, 8, 0, -1, 6)
        .set(0, 1, 0, BlockState::RedstonePort { port_id: PortId(0), power: 0 })
        .set(0, 1, 4, BlockState::RedstonePort { port_id: PortId(1), power: 0 })
        .set(1, 1, 0, BlockState::repeater(HorizontalDir::East, 1))
        .set(1, 1, 4, BlockState::repeater(HorizontalDir::East, 1))
        .set(2, 1, 0, BlockState::Solid)
        .set(2, 1, 1, BlockState::Solid)
        .set(2, 1, 2, BlockState::Solid)
        .set(2, 1, 3, BlockState::Solid)
        .set(2, 1, 4, BlockState::Solid)
        .set(2, 2, 0, BlockState::torch_floor(true))
        .set(2, 2, 1, BlockState::wire())
        .set(2, 2, 2, BlockState::wire())
        .set(2, 2, 3, BlockState::wire())
        .set(2, 2, 4, BlockState::torch_floor(true))
        .set(3, 1, 2, BlockState::torch_wall(HorizontalDir::East, true))
        .set(4, 1, 2, BlockState::wire())
        .set(5, 1, 2, BlockState::wire())
        .set(5, 1, 1, BlockState::repeater(HorizontalDir::North, 1))
        .set(6, 1, 2, BlockState::repeater(HorizontalDir::East, 1))
        .set(7, 1, 2, BlockState::RedstonePort { port_id: PortId(3), power: 0 })
        .set(3, 1, 0, BlockState::repeater(HorizontalDir::East, 1))
        .set(4, 1, 0, BlockState::wire())
        .set(3, 1, 4, BlockState::wire())
        .set(4, 1, 4, BlockState::Solid)
        .set(4, 2, 4, BlockState::wire())
        .set(4, 1, 3, BlockState::Solid)
        .set(4, 2, 3, BlockState::wire())
        .set(4, 2, 2, BlockState::Solid)
        .set(4, 3, 2, BlockState::wire())
        .set(4, 1, 1, BlockState::Solid)
        .set(4, 2, 1, BlockState::repeater(HorizontalDir::North, 1))
        .set(4, 2, 0, BlockState::Solid)
        .set(5, 1, 0, BlockState::comparator(HorizontalDir::East, ComparatorMode::Subtract))
        .set(6, 1, 0, BlockState::repeater(HorizontalDir::East, 1))
        .set(7, 1, 0, BlockState::RedstonePort { port_id: PortId(2), power: 0 })
        .build();

    ModuleDef {
        id: ModuleId::from("half_adder"),
        name: "半加器 HA (1×1×1)".into(),
        shell_size: [1, 1, 1],
        ports: vec![
            PortDef {
                id: PortId(0),
                name: "A".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Input,
                local_pos: [0, 0, 0],
                outer_face: Dir::West,
            },
            PortDef {
                id: PortId(1),
                name: "B".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Input,
                local_pos: [0, 0, 0],
                outer_face: Dir::East,
            },
            PortDef {
                id: PortId(2),
                name: "S".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Output,
                local_pos: [0, 0, 0],
                outer_face: Dir::North,
            },
            PortDef {
                id: PortId(3),
                name: "C".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Output,
                local_pos: [0, 0, 0],
                outer_face: Dir::South,
            },
        ],
        config_slots: vec![],
        body: ModuleBody::SubWorld(bp),
    }
}

/// 全加器 FA (3×1×1)：由两颗半加器芯片嵌套组成，可无限贴面级联成 N 位加法器。
pub fn build_full_adder_module() -> ModuleDef {
    let bp = WorldBuilder::new()
        .floor_solid(0, 12, 0, 0, 6)
        .set(0, 1, 2, BlockState::RedstonePort { port_id: PortId(0), power: 0 })
        .set(1, 1, 2, BlockState::wire())
        .place_chip(InstanceId(1), "half_adder", BlockPos::new(2, 1, 2), Transform::IDENTITY)
        .set(3, 1, 2, BlockState::wire())
        .set(4, 1, 2, BlockState::RedstonePort { port_id: PortId(1), power: 0 })
        .set(2, 1, 1, BlockState::wire())
        .wire_line(BlockPos::new(2, 1, 0), BlockPos::new(6, 1, 0))
        .wire_line(BlockPos::new(6, 1, 1), BlockPos::new(6, 1, 2))
        .set(7, 1, 2, BlockState::wire())
        .place_chip(InstanceId(2), "half_adder", BlockPos::new(8, 1, 2), Transform::IDENTITY)
        .set(9, 1, 2, BlockState::wire())
        .set(10, 1, 2, BlockState::RedstonePort { port_id: PortId(2), power: 0 })
        .set(8, 1, 1, BlockState::wire())
        .set(8, 1, 0, BlockState::RedstonePort { port_id: PortId(3), power: 0 })
        .set(2, 1, 3, BlockState::wire())
        .set(8, 1, 3, BlockState::wire())
        .wire_line(BlockPos::new(2, 1, 4), BlockPos::new(8, 1, 4))
        .set(5, 1, 5, BlockState::RedstonePort { port_id: PortId(4), power: 0 })
        .build();

    ModuleDef {
        id: ModuleId::from("full_adder"),
        name: "全加器 FA (3×1×1)".into(),
        shell_size: [3, 1, 1],
        ports: vec![
            PortDef {
                id: PortId(0),
                name: "A".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Input,
                local_pos: [0, 0, 0],
                outer_face: Dir::North,
            },
            PortDef {
                id: PortId(1),
                name: "B".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Input,
                local_pos: [2, 0, 0],
                outer_face: Dir::North,
            },
            PortDef {
                id: PortId(2),
                name: "Cin".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Input,
                local_pos: [0, 0, 0],
                outer_face: Dir::West,
            },
            PortDef {
                id: PortId(3),
                name: "S".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Output,
                local_pos: [1, 0, 0],
                outer_face: Dir::South,
            },
            PortDef {
                id: PortId(4),
                name: "Cout".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Output,
                local_pos: [2, 0, 0],
                outer_face: Dir::East,
            },
        ],
        config_slots: vec![],
        body: ModuleBody::SubWorld(bp),
    }
}

/// 4 位二进制递增计数器 (4×1×1)：西 CLK 每次上升沿递增 0..=15 -> 南排 Q0..Q3 + 东 COUT（可贴面级联成 8 位计数器）。
pub fn build_counter_4bit_module() -> ModuleDef {
    let mut wb = WorldBuilder::new()
        .floor_solid(0, 26, 0, 0, 3)
        .set(0, 1, 1, BlockState::RedstonePort { port_id: PortId(0), power: 0 })
        .set(1, 1, 1, BlockState::repeater(HorizontalDir::East, 1));

    for stage in 0..4i32 {
        let bx = 2 + stage * 6;
        // 第 1..3 级铜灯初始由上一级反相火把常亮供能，标记 powered=true 防止上电误翻转
        let init_powered = stage > 0;
        wb = wb
            .set(
                bx,
                1,
                1,
                BlockState::CopperBulb {
                    lit: false,
                    powered: init_powered,
                },
            )
            .set(bx + 1, 1, 1, BlockState::comparator(HorizontalDir::East, ComparatorMode::Compare))
            .set(bx + 2, 1, 1, BlockState::wire())
            .set(bx + 2, 1, 2, BlockState::repeater(HorizontalDir::South, 1))
            .set(
                bx + 2,
                1,
                3,
                BlockState::RedstonePort {
                    port_id: PortId((stage + 1) as u16),
                    power: 0,
                },
            )
            .set(bx + 3, 1, 1, BlockState::repeater(HorizontalDir::East, 1))
            .set(bx + 4, 1, 1, BlockState::Solid)
            .set(bx + 5, 1, 1, BlockState::torch_wall(HorizontalDir::East, true));
    }
    // 第 3 级反相火把位于 (25,1,1)，溢出（15->0）时产生上升沿驱动东面 COUT
    wb = wb.set(26, 1, 1, BlockState::RedstonePort { port_id: PortId(5), power: 0 });

    ModuleDef {
        id: ModuleId::from("counter_4bit"),
        name: "4位计数器 CNT4 (4×1×1)".into(),
        shell_size: [4, 1, 1],
        ports: vec![
            PortDef {
                id: PortId(0),
                name: "CLK".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Input,
                local_pos: [0, 0, 0],
                outer_face: Dir::West,
            },
            PortDef {
                id: PortId(1),
                name: "Q0".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Output,
                local_pos: [0, 0, 0],
                outer_face: Dir::South,
            },
            PortDef {
                id: PortId(2),
                name: "Q1".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Output,
                local_pos: [1, 0, 0],
                outer_face: Dir::South,
            },
            PortDef {
                id: PortId(3),
                name: "Q2".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Output,
                local_pos: [2, 0, 0],
                outer_face: Dir::South,
            },
            PortDef {
                id: PortId(4),
                name: "Q3".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Output,
                local_pos: [3, 0, 0],
                outer_face: Dir::South,
            },
            PortDef {
                id: PortId(5),
                name: "COUT".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Output,
                local_pos: [3, 0, 0],
                outer_face: Dir::East,
            },
        ],
        config_slots: vec![],
        body: ModuleBody::SubWorld(wb.build()),
    }
}

// ============================================================================
// 4. 物流与自动化 (ImpulseSV 分类芯片 / 自动投掷器芯片)
// ============================================================================

/// 物品分类芯片 (1×1×1)：经典 ImpulseSV 溢出防串扰分类机，带 ConfigSlot("filter_inv") 过滤模板槽。
pub fn build_sorter_slice_module() -> ModuleDef {
    let bp = WorldBuilder::new()
        .floor_solid(0, 4, 0, 0, 5)
        .set(0, 4, 0, BlockState::ItemPort { port_id: PortId(0), inner_face: Dir::East })
        .set(2, 4, 0, BlockState::ItemPort { port_id: PortId(1), inner_face: Dir::West })
        .set(2, 2, 0, BlockState::ItemPort { port_id: PortId(2), inner_face: Dir::West })
        .set(1, 4, 0, BlockState::Hopper { facing: HopperDir::East, enabled: true })
        .set(1, 3, 0, BlockState::Hopper { facing: HopperDir::North, enabled: true })
        .set(1, 2, 0, BlockState::Hopper { facing: HopperDir::East, enabled: true })
        .set(1, 1, 1, BlockState::torch_wall(HorizontalDir::North, true))
        .set(1, 1, 2, BlockState::Solid)
        .set(1, 1, 3, BlockState::repeater(HorizontalDir::North, 1))
        .set(1, 1, 4, BlockState::Solid)
        .set(1, 2, 1, BlockState::Solid)
        .set(1, 2, 2, BlockState::Solid)
        .set(1, 2, 3, BlockState::Solid)
        .set(1, 2, 4, BlockState::wire())
        .set(1, 3, 1, BlockState::comparator(HorizontalDir::South, ComparatorMode::Compare))
        .set(1, 3, 2, BlockState::wire())
        .set(1, 3, 3, BlockState::wire())
        .build();

    ModuleDef {
        id: ModuleId::from("sorter_slice"),
        name: "物品分类芯片 (1×1×1)".into(),
        shell_size: [1, 1, 1],
        ports: vec![
            PortDef {
                id: PortId(0),
                name: "IN".into(),
                kind: PortKind::Item,
                dir: PortDir::Input,
                local_pos: [0, 0, 0],
                outer_face: Dir::West,
            },
            PortDef {
                id: PortId(1),
                name: "PASS".into(),
                kind: PortKind::Item,
                dir: PortDir::Output,
                local_pos: [0, 0, 0],
                outer_face: Dir::East,
            },
            PortDef {
                id: PortId(2),
                name: "OUT".into(),
                kind: PortKind::Item,
                dir: PortDir::Output,
                local_pos: [0, 0, 0],
                outer_face: Dir::Down,
            },
        ],
        config_slots: vec![ConfigSlotDef {
            key: "filter_inv".into(),
            target: ConfigTarget::BlockAt(BlockPos::new(1, 3, 0)),
            default_value: ConfigValue::Inventory(Inventory::hopper()),
        }],
        body: ModuleBody::SubWorld(bp),
    }
}

/// 自动投掷器芯片 (1×1×1)：西 IN（物品）进料自动触发满载防卡死比较器时钟 -> 东 OUT（物品）连续喷射 + 南 PULSE 计数脉冲。
pub fn build_auto_dropper_module() -> ModuleDef {
    let bp = WorldBuilder::new()
        .floor_solid(0, 3, 0, 0, 6)
        // 物品通路：IN -> Dropper(East) -> OUT
        .set(0, 1, 2, BlockState::ItemPort { port_id: PortId(0), inner_face: Dir::East })
        .set(
            1,
            1,
            2,
            BlockState::Dropper {
                facing: Dir::East,
                triggered: false,
            },
        )
        .set(2, 1, 2, BlockState::ItemPort { port_id: PortId(1), inner_face: Dir::West })
        // 满箱防卡死减法比较器自激时钟（15 - 15 = 0，满载 9 组依然稳定脉冲）
        .set(1, 1, 3, BlockState::comparator(HorizontalDir::South, ComparatorMode::Subtract))
        .set(1, 1, 4, BlockState::repeater(HorizontalDir::South, 1))
        .set(1, 1, 5, BlockState::wire())
        .set(2, 1, 5, BlockState::wire())
        .set(3, 1, 5, BlockState::wire())
        .set(3, 1, 4, BlockState::wire())
        .set(3, 1, 3, BlockState::wire())
        .set(2, 1, 3, BlockState::repeater(HorizontalDir::West, 1))
        // 北侧回环从 (1,1,0) 送入 (1,1,1) 中继器尾部，正对南侧 (1,1,2) 投掷器
        .set(3, 1, 2, BlockState::wire())
        .set(3, 1, 1, BlockState::wire())
        .set(3, 1, 0, BlockState::wire())
        .set(2, 1, 0, BlockState::wire())
        .set(1, 1, 0, BlockState::wire())
        .set(1, 1, 1, BlockState::repeater(HorizontalDir::South, 1))
        // 南侧输出脉冲（每投掷 1 件触发 1 次高电平，可直连 4 位计数器统计物品数）
        .set(1, 1, 6, BlockState::RedstonePort { port_id: PortId(2), power: 0 })
        .build();

    ModuleDef {
        id: ModuleId::from("auto_dropper"),
        name: "自动投掷器 (1×1×1)".into(),
        shell_size: [1, 1, 1],
        ports: vec![
            PortDef {
                id: PortId(0),
                name: "IN".into(),
                kind: PortKind::Item,
                dir: PortDir::Input,
                local_pos: [0, 0, 0],
                outer_face: Dir::West,
            },
            PortDef {
                id: PortId(1),
                name: "OUT".into(),
                kind: PortKind::Item,
                dir: PortDir::Output,
                local_pos: [0, 0, 0],
                outer_face: Dir::East,
            },
            PortDef {
                id: PortId(2),
                name: "PULSE".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Output,
                local_pos: [0, 0, 0],
                outer_face: Dir::South,
            },
        ],
        config_slots: vec![],
        body: ModuleBody::SubWorld(bp),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use redstone_core::{
        AttachFace, InstancePath, ItemStack, ItemType, NativeRegistry, SimCommand, Simulation,
        validate_project,
    };

    fn is_lamp_lit(sim: &Simulation, pos: BlockPos) -> bool {
        matches!(
            sim.get_block(&InstancePath::root(), pos).unwrap(),
            BlockState::RedstoneLamp { lit: true }
        )
    }

    fn wire_power(sim: &Simulation, pos: BlockPos) -> u8 {
        match sim.get_block(&InstancePath::root(), pos).unwrap() {
            BlockState::RedstoneWire { power, .. } => power,
            _ => 0,
        }
    }

    fn set_lever(sim: &mut Simulation, pos: BlockPos, powered: bool) {
        let cur = matches!(
            sim.get_block(&InstancePath::root(), pos).unwrap(),
            BlockState::Lever { powered: true, .. }
        );
        if cur != powered {
            sim.apply(SimCommand::ToggleLever {
                path: InstancePath::root(),
                pos,
            })
            .unwrap();
        }
    }

    fn test_two_input_gate(module_id: &str, expected: [(bool, bool, bool); 4]) {
        let mut project = Project::new();
        register_standard_library(&mut project);
        project.root = WorldBuilder::new()
            .floor_solid(-1, 5, 0, -2, 4)
            .place_chip(InstanceId(1), module_id, BlockPos::new(1, 1, 1), Transform::IDENTITY)
            .set(1, 1, 0, BlockState::lever(AttachFace::Floor, HorizontalDir::South, false))
            .set(1, 1, 2, BlockState::lever(AttachFace::Floor, HorizontalDir::North, false))
            .set(2, 1, 1, BlockState::lamp(false))
            .build();
        let natives = NativeRegistry::new();
        validate_project(&project, &natives).unwrap();
        let mut sim = Simulation::try_from_project(&project, &natives).unwrap();
        sim.run_until_stable(40);

        for (a, b, out) in expected {
            set_lever(&mut sim, BlockPos::new(1, 1, 0), a);
            set_lever(&mut sim, BlockPos::new(1, 1, 2), b);
            sim.run_until_stable(40);
            assert_eq!(
                is_lamp_lit(&sim, BlockPos::new(2, 1, 1)),
                out,
                "gate '{module_id}' failed for A={a}, B={b}"
            );
        }
    }

    #[test]
    fn logic_gates_match_exact_truth_tables() {
        test_two_input_gate(
            "and_gate",
            [
                (false, false, false),
                (false, true, false),
                (true, false, false),
                (true, true, true),
            ],
        );
        test_two_input_gate(
            "or_gate",
            [
                (false, false, false),
                (false, true, true),
                (true, false, true),
                (true, true, true),
            ],
        );
        test_two_input_gate(
            "nand_gate",
            [
                (false, false, true),
                (false, true, true),
                (true, false, true),
                (true, true, false),
            ],
        );
        test_two_input_gate(
            "xor_gate",
            [
                (false, false, false),
                (false, true, true),
                (true, false, true),
                (true, true, false),
            ],
        );
    }

    #[test]
    fn t_flip_flop_toggles_only_on_rising_edges() {
        let mut project = Project::new();
        register_standard_library(&mut project);
        project.root = WorldBuilder::new()
            .floor_solid(0, 4, 0, 0, 2)
            .set(0, 1, 1, BlockState::lever(AttachFace::Floor, HorizontalDir::East, false))
            .place_chip(InstanceId(1), "t_flip_flop", BlockPos::new(1, 1, 1), Transform::IDENTITY)
            .set(2, 1, 1, BlockState::lamp(false))
            .build();
        let natives = NativeRegistry::new();
        validate_project(&project, &natives).unwrap();
        let mut sim = Simulation::try_from_project(&project, &natives).unwrap();
        sim.run_until_stable(20);
        assert!(!is_lamp_lit(&sim, BlockPos::new(2, 1, 1)));

        // 第 1 次上升沿 -> 亮
        set_lever(&mut sim, BlockPos::new(0, 1, 1), true);
        sim.run_until_stable(20);
        assert!(is_lamp_lit(&sim, BlockPos::new(2, 1, 1)));

        // 下降沿 -> 保持亮
        set_lever(&mut sim, BlockPos::new(0, 1, 1), false);
        sim.run_until_stable(20);
        assert!(is_lamp_lit(&sim, BlockPos::new(2, 1, 1)));

        // 第 2 次上升沿 -> 灭
        set_lever(&mut sim, BlockPos::new(0, 1, 1), true);
        sim.run_until_stable(20);
        assert!(!is_lamp_lit(&sim, BlockPos::new(2, 1, 1)));
    }

    #[test]
    fn sr_latch_sets_holds_and_resets() {
        let mut project = Project::new();
        register_standard_library(&mut project);
        project.root = WorldBuilder::new()
            .floor_solid(0, 4, 0, 0, 3)
            .place_chip(InstanceId(1), "sr_latch", BlockPos::new(2, 1, 1), Transform::IDENTITY)
            .set(2, 1, 0, BlockState::lever(AttachFace::Floor, HorizontalDir::South, false))
            .set(2, 1, 2, BlockState::lever(AttachFace::Floor, HorizontalDir::North, false))
            .set(3, 1, 1, BlockState::lamp(false)) // Q
            .set(1, 1, 1, BlockState::lamp(false)) // QN
            .build();
        let natives = NativeRegistry::new();
        validate_project(&project, &natives).unwrap();
        let mut sim = Simulation::try_from_project(&project, &natives).unwrap();
        sim.run_until_stable(30);
        assert!(!is_lamp_lit(&sim, BlockPos::new(3, 1, 1)));
        assert!(is_lamp_lit(&sim, BlockPos::new(1, 1, 1)));

        // S 脉冲 -> 锁存 Q=1, QN=0
        set_lever(&mut sim, BlockPos::new(2, 1, 0), true);
        sim.run_until_stable(30);
        set_lever(&mut sim, BlockPos::new(2, 1, 0), false);
        sim.run_until_stable(30);
        assert!(is_lamp_lit(&sim, BlockPos::new(3, 1, 1)));
        assert!(!is_lamp_lit(&sim, BlockPos::new(1, 1, 1)));

        // R 脉冲 -> 复位 Q=0, QN=1
        set_lever(&mut sim, BlockPos::new(2, 1, 2), true);
        sim.run_until_stable(30);
        set_lever(&mut sim, BlockPos::new(2, 1, 2), false);
        sim.run_until_stable(30);
        assert!(!is_lamp_lit(&sim, BlockPos::new(3, 1, 1)));
        assert!(is_lamp_lit(&sim, BlockPos::new(1, 1, 1)));
    }

    #[test]
    fn d_latch_holds_when_locked_and_samples_when_enabled() {
        let mut project = Project::new();
        register_standard_library(&mut project);
        project.root = WorldBuilder::new()
            .floor_solid(0, 4, 0, 0, 3)
            .place_chip(InstanceId(1), "d_latch", BlockPos::new(2, 1, 1), Transform::IDENTITY)
            .set(1, 1, 1, BlockState::lever(AttachFace::Floor, HorizontalDir::East, false)) // D
            .set(2, 1, 0, BlockState::lever(AttachFace::Floor, HorizontalDir::South, false)) // EN
            .set(3, 1, 1, BlockState::lamp(false)) // Q
            .build();
        let natives = NativeRegistry::new();
        validate_project(&project, &natives).unwrap();
        let mut sim = Simulation::try_from_project(&project, &natives).unwrap();
        sim.run_until_stable(20);

        // EN=0 时拨动 D=1，Q 应维持 0
        set_lever(&mut sim, BlockPos::new(1, 1, 1), true);
        sim.run_until_stable(20);
        assert!(!is_lamp_lit(&sim, BlockPos::new(3, 1, 1)));

        // 打开 EN=1 写入 D=1 -> Q=1
        set_lever(&mut sim, BlockPos::new(2, 1, 0), true);
        sim.run_until_stable(20);
        assert!(is_lamp_lit(&sim, BlockPos::new(3, 1, 1)));

        // 关闭 EN=0 锁存后把 D 置 0 -> Q 仍保持 1
        set_lever(&mut sim, BlockPos::new(2, 1, 0), false);
        sim.run_until_stable(20);
        set_lever(&mut sim, BlockPos::new(1, 1, 1), false);
        sim.run_until_stable(20);
        assert!(is_lamp_lit(&sim, BlockPos::new(3, 1, 1)));
    }

    #[test]
    fn rising_edge_emits_single_short_pulse_and_ignores_falling_edge() {
        let mut project = Project::new();
        register_standard_library(&mut project);
        project.root = WorldBuilder::new()
            .floor_solid(0, 4, 0, 0, 2)
            .set(0, 1, 1, BlockState::lever(AttachFace::Floor, HorizontalDir::East, false))
            .place_chip(InstanceId(1), "rising_edge", BlockPos::new(1, 1, 1), Transform::IDENTITY)
            .set(2, 1, 1, BlockState::wire())
            .build();
        let natives = NativeRegistry::new();
        validate_project(&project, &natives).unwrap();
        let mut sim = Simulation::try_from_project(&project, &natives).unwrap();
        sim.run_until_stable(20);

        set_lever(&mut sim, BlockPos::new(0, 1, 1), true);
        let mut on_ticks = 0u32;
        for _ in 0..20 {
            sim.step(1);
            if wire_power(&sim, BlockPos::new(2, 1, 1)) > 0 {
                on_ticks += 1;
            }
        }
        assert!(
            (2..=6).contains(&on_ticks),
            "expected short pulse, got {on_ticks} gt"
        );
        assert_eq!(wire_power(&sim, BlockPos::new(2, 1, 1)), 0);

        // 下降沿不应有任何脉冲
        set_lever(&mut sim, BlockPos::new(0, 1, 1), false);
        for _ in 0..20 {
            sim.step(1);
            assert_eq!(wire_power(&sim, BlockPos::new(2, 1, 1)), 0);
        }
    }

    #[test]
    fn pulse_extender_stretches_short_pulse() {
        let mut project = Project::new();
        register_standard_library(&mut project);
        project.root = WorldBuilder::new()
            .floor_solid(0, 5, 0, 0, 2)
            .set(0, 1, 1, BlockState::lever(AttachFace::Floor, HorizontalDir::East, false))
            .place_chip(InstanceId(1), "rising_edge", BlockPos::new(1, 1, 1), Transform::IDENTITY)
            .place_chip(InstanceId(2), "pulse_extender", BlockPos::new(2, 1, 1), Transform::IDENTITY)
            .set(3, 1, 1, BlockState::wire())
            .build();
        let natives = NativeRegistry::new();
        validate_project(&project, &natives).unwrap();
        let mut sim = Simulation::try_from_project(&project, &natives).unwrap();
        sim.run_until_stable(20);

        set_lever(&mut sim, BlockPos::new(0, 1, 1), true);
        let mut on_ticks = 0u32;
        for _ in 0..80 {
            sim.step(1);
            if wire_power(&sim, BlockPos::new(3, 1, 1)) > 0 {
                on_ticks += 1;
            }
        }
        assert!(on_ticks >= 22, "expected stretched pulse >= 22gt, got {on_ticks} gt");
        assert_eq!(wire_power(&sim, BlockPos::new(3, 1, 1)), 0);
    }

    #[test]
    fn clock_gen_sleeps_when_disabled_and_oscillates_without_burnout() {
        let mut project = Project::new();
        register_standard_library(&mut project);
        project.root = WorldBuilder::new()
            .floor_solid(0, 4, 0, 0, 2)
            .set(0, 1, 1, BlockState::lever(AttachFace::Floor, HorizontalDir::East, false))
            .place_chip(InstanceId(1), "clock_gen", BlockPos::new(1, 1, 1), Transform::IDENTITY)
            .set(2, 1, 1, BlockState::wire())
            .build();
        let natives = NativeRegistry::new();
        validate_project(&project, &natives).unwrap();
        let mut sim = Simulation::try_from_project(&project, &natives).unwrap();
        sim.run_until_stable(40);
        assert!(sim.is_quiescent());
        assert_eq!(wire_power(&sim, BlockPos::new(2, 1, 1)), 0);

        // 启动时钟并连续运行 200gt，验证持续稳定振荡不烧毁
        set_lever(&mut sim, BlockPos::new(0, 1, 1), true);
        let mut rising_edges = 0u32;
        let mut prev = false;
        for _ in 0..200 {
            sim.step(1);
            let now = wire_power(&sim, BlockPos::new(2, 1, 1)) > 0;
            if now && !prev {
                rising_edges += 1;
            }
            prev = now;
        }
        assert!(rising_edges >= 5, "expected steady clock edges, got {rising_edges}");

        // 关闭 EN 后应自动回归稳态休眠
        set_lever(&mut sim, BlockPos::new(0, 1, 1), false);
        sim.run_until_stable(60);
        assert!(sim.is_quiescent());
        assert_eq!(wire_power(&sim, BlockPos::new(2, 1, 1)), 0);
    }

    #[test]
    fn mux_2to1_preserves_exact_analog_strength() {
        let mut project = Project::new();
        register_standard_library(&mut project);
        // 利用 2 条不同长度的红石线产生模拟强度 A=13, B=11，验证零衰减选通
        project.root = WorldBuilder::new()
            .floor_solid(0, 6, 0, 0, 7)
            .set(0, 1, 0, BlockState::RedstoneBlock)
            .set(1, 1, 0, BlockState::wire()) // 15
            .set(2, 1, 0, BlockState::wire()) // 14
            .set(2, 1, 1, BlockState::wire()) // 13 -> MUX North (A)
            .set(0, 1, 6, BlockState::RedstoneBlock)
            .set(1, 1, 6, BlockState::wire()) // 15
            .set(2, 1, 6, BlockState::wire()) // 14
            .set(2, 1, 5, BlockState::wire()) // 13
            .set(2, 1, 4, BlockState::wire()) // 12
            .set(2, 1, 3, BlockState::wire()) // 11 -> MUX South (B)
            .set(1, 1, 2, BlockState::lever(AttachFace::Floor, HorizontalDir::East, false)) // SEL
            .place_chip(InstanceId(1), "mux_2to1", BlockPos::new(2, 1, 2), Transform::IDENTITY)
            .set(3, 1, 2, BlockState::wire())
            .build();
        let natives = NativeRegistry::new();
        validate_project(&project, &natives).unwrap();
        let mut sim = Simulation::try_from_project(&project, &natives).unwrap();
        sim.run_until_stable(40);
        assert_eq!(wire_power(&sim, BlockPos::new(3, 1, 2)), 13);

        set_lever(&mut sim, BlockPos::new(1, 1, 2), true);
        sim.run_until_stable(40);
        assert_eq!(wire_power(&sim, BlockPos::new(3, 1, 2)), 11);
    }

    #[test]
    fn counter_4bit_counts_exact_0_through_15_and_wraps() {
        let mut project = Project::new();
        register_standard_library(&mut project);
        // 用交错布局避免紧邻红石灯之间通过硬充能导电互相串亮
        project.root = WorldBuilder::new()
            .floor_solid(0, 7, 0, 0, 4)
            .set(0, 1, 1, BlockState::lever(AttachFace::Floor, HorizontalDir::East, false))
            .place_chip(InstanceId(1), "counter_4bit", BlockPos::new(1, 1, 1), Transform::IDENTITY)
            .set(1, 1, 2, BlockState::lamp(false)) // Q0
            .set(2, 1, 2, BlockState::repeater(HorizontalDir::South, 1))
            .set(2, 1, 3, BlockState::lamp(false)) // Q1
            .set(3, 1, 2, BlockState::lamp(false)) // Q2
            .set(4, 1, 2, BlockState::repeater(HorizontalDir::South, 1))
            .set(4, 1, 3, BlockState::lamp(false)) // Q3
            .build();
        let natives = NativeRegistry::new();
        validate_project(&project, &natives).unwrap();
        let mut sim = Simulation::try_from_project(&project, &natives).unwrap();
        sim.run_until_stable(40);

        let read_val = |s: &Simulation| -> u8 {
            let coords = [
                BlockPos::new(1, 1, 2),
                BlockPos::new(2, 1, 3),
                BlockPos::new(3, 1, 2),
                BlockPos::new(4, 1, 3),
            ];
            coords.iter().enumerate().fold(0u8, |acc, (bit, &pos)| {
                acc | (u8::from(is_lamp_lit(s, pos)) << bit)
            })
        };
        assert_eq!(read_val(&sim), 0);

        for expected in 1..=16u8 {
            set_lever(&mut sim, BlockPos::new(0, 1, 1), true);
            sim.run_until_stable(40);
            set_lever(&mut sim, BlockPos::new(0, 1, 1), false);
            sim.run_until_stable(40);
            assert_eq!(read_val(&sim), expected % 16);
        }
    }

    #[test]
    fn auto_dropper_transfers_all_items_and_stops_cleanly() {
        let mut project = Project::new();
        register_standard_library(&mut project);
        let mut in_chest = Inventory::chest();
        in_chest.slots[0] = Some(ItemStack::new(ItemType::stackable_64("minecraft:emerald"), 6));

        project.root = WorldBuilder::new()
            .floor_solid(0, 5, 0, 0, 3)
            .set(0, 2, 1, BlockState::Chest { facing: HorizontalDir::North })
            .inventory(0, 2, 1, in_chest)
            .set(0, 1, 1, BlockState::Hopper { facing: HopperDir::East, enabled: true })
            .place_chip(InstanceId(1), "auto_dropper", BlockPos::new(1, 1, 1), Transform::IDENTITY)
            .set(2, 1, 1, BlockState::Chest { facing: HorizontalDir::North })
            .build();
        let natives = NativeRegistry::new();
        validate_project(&project, &natives).unwrap();
        let mut sim = Simulation::try_from_project(&project, &natives).unwrap();
        sim.run_until_stable(200);

        let out_total = sim
            .list_inventories(&InstancePath::root())
            .unwrap()
            .into_iter()
            .find(|(p, _)| *p == BlockPos::new(2, 1, 1))
            .map(|(_, inv)| inv.total_items())
            .unwrap_or(0);
        assert_eq!(out_total, 6);
        assert!(sim.is_quiescent());
    }

    #[test]
    fn sequencer_8_steps_one_hot_and_freezes_cleanly_on_pause() {
        let mut project = Project::new();
        register_standard_library(&mut project);
        let mut wb = WorldBuilder::new()
            .floor_solid(-1, 9, 0, 0, 4)
            .set(0, 1, 1, BlockState::lever(AttachFace::Floor, HorizontalDir::East, false))
            .place_chip(InstanceId(1), "sequencer_8", BlockPos::new(1, 1, 1), Transform::IDENTITY);
        // 8 个独立南向中继器读出 S0..S7（中继器之间绝不横向串扰）
        for s in 0..8i32 {
            wb = wb.set(1 + s, 1, 2, BlockState::repeater(HorizontalDir::South, 1));
        }
        project.root = wb.build();

        let natives = NativeRegistry::new();
        validate_project(&project, &natives).unwrap();
        let mut sim = Simulation::try_from_project(&project, &natives).unwrap();
        sim.run_until_stable(20);

        let read_mask = |s: &Simulation| -> u8 {
            let mut m = 0u8;
            for bit in 0..8i32 {
                if matches!(
                    s.get_block(&InstancePath::root(), BlockPos::new(1 + bit, 1, 2)).unwrap(),
                    BlockState::Repeater { powered: true, .. }
                ) {
                    m |= 1 << bit;
                }
            }
            m
        };

        // EN=0 时严格冻结在 S0 (mask == 1)
        assert_eq!(read_mask(&sim), 1 << 0);
        assert!(sim.is_quiescent());

        // 启动 EN=1，追踪一个完整 8 步循环（含回到 S0）
        set_lever(&mut sim, BlockPos::new(0, 1, 1), true);
        let mut seen = Vec::new();
        for _ in 0..80 {
            sim.step(1);
            let m = read_mask(&sim);
            if m.count_ones() == 1 {
                let idx = m.trailing_zeros() as u8;
                if seen.last().copied() != Some(idx) {
                    seen.push(idx);
                }
            }
        }
        assert!(
            seen.starts_with(&[0, 1, 2, 3, 4, 5, 6, 7, 0]),
            "expected strict 0..7 wrap sequence, got {seen:?}"
        );

        // 暂停 EN=0，应再次冻结且维持有效单热态
        set_lever(&mut sim, BlockPos::new(0, 1, 1), false);
        sim.run_until_stable(30);
        let frozen = read_mask(&sim);
        assert_eq!(frozen.count_ones(), 1, "frozen mask should stay one-hot: {frozen:08b}");
        assert!(sim.is_quiescent());
    }

    #[test]
    fn seq_node_tiles_zero_tick_beat_and_horizontal_or_bus() {
        let mut project = Project::new();
        register_standard_library(&mut project);
        // 拼成 2×2 音序节点矩阵，测试仅第 (0,1) 与 (1,0) 拉杆开启时的独立触发
        project.root = WorldBuilder::new()
            .floor_solid(-1, 5, 0, -1, 5)
            .set(0, 1, 0, BlockState::lever(AttachFace::Floor, HorizontalDir::South, false)) // Beat 0
            .set(1, 1, 0, BlockState::lever(AttachFace::Floor, HorizontalDir::South, false)) // Beat 1
            .place_chip(InstanceId(1), "seq_node", BlockPos::new(0, 1, 1), Transform::IDENTITY)
            .place_chip(InstanceId(2), "seq_node", BlockPos::new(1, 1, 1), Transform::IDENTITY)
            .place_chip(InstanceId(3), "seq_node", BlockPos::new(0, 1, 2), Transform::IDENTITY)
            .place_chip(InstanceId(4), "seq_node", BlockPos::new(1, 1, 2), Transform::IDENTITY)
            // 仅打开 (1,1) 与 (0,2) 顶部的拉杆
            .set(1, 2, 1, BlockState::lever(AttachFace::Floor, HorizontalDir::South, true))
            .set(0, 2, 2, BlockState::lever(AttachFace::Floor, HorizontalDir::South, true))
            .set(2, 1, 1, BlockState::repeater(HorizontalDir::East, 1)) // Row 0 out
            .set(2, 1, 2, BlockState::repeater(HorizontalDir::East, 1)) // Row 1 out
            .build();
        let natives = NativeRegistry::new();
        validate_project(&project, &natives).unwrap();
        let mut sim = Simulation::try_from_project(&project, &natives).unwrap();
        sim.run_until_stable(30);

        let row_on = |s: &Simulation, z: i32| {
            matches!(
                s.get_block(&InstancePath::root(), BlockPos::new(2, 1, z)).unwrap(),
                BlockState::Repeater { powered: true, .. }
            )
        };
        assert!(!row_on(&sim, 1));
        assert!(!row_on(&sim, 2));

        // 激活 Beat 0 -> 仅 Row 1 (z=2) 触发
        set_lever(&mut sim, BlockPos::new(0, 1, 0), true);
        sim.run_until_stable(30);
        assert!(!row_on(&sim, 1));
        assert!(row_on(&sim, 2));

        // 切换至 Beat 1 -> 仅 Row 0 (z=1) 触发
        set_lever(&mut sim, BlockPos::new(0, 1, 0), false);
        set_lever(&mut sim, BlockPos::new(1, 1, 0), true);
        sim.run_until_stable(30);
        assert!(row_on(&sim, 1));
        assert!(!row_on(&sim, 2));
    }
}
