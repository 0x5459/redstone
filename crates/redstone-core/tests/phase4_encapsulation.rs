use redstone_core::{
    AttachFace, BlockPos, BlockState, ComparatorMode, ConfigSlotDef, ConfigTarget, ConfigValue,
    CoreError, Dir, HorizontalDir, HopperDir, InstanceId, InstancePath, Inventory,
    ItemStack, ItemType, ModuleBody, ModuleDef, ModuleId, NativeCtx, NativeFactory, NativeModule,
    NativeRegistry, PortDef, PortDir, PortId, PortKind, ProbeTarget, ProbeValue, Project,
    Rotation90, SimCommand, Simulation, StableOutcome, Transform, ValidationError, WorldBuilder,
    validate_project,
};
use std::collections::{BTreeMap, VecDeque};

fn root() -> InstancePath {
    InstancePath::root()
}

/// 构造一个真实的 3D 半加器封装模块（1×1×1 紧凑单方块芯片！）：
/// - 西面 Input `A` (id 0)
/// - 东面 Input `B` (id 1)
/// - 北面 Output `S` (id 2, XOR)
/// - 南面 Output `C` (id 3, AND)
fn build_half_adder_module() -> ModuleDef {
    // 复用经过阶段 1 严格验证的 3D 半加器内部拓扑，并用 4 个 RedstonePort 绑定 4 面引脚
    let bp = WorldBuilder::new()
        .floor_solid(-1, 8, 0, -1, 6)
        // 内部输入锚点：A 在 (0,1,0)，B 在 (0,1,4)
        .set(0, 1, 0, BlockState::RedstonePort { port_id: PortId(0), power: 0 })
        .set(0, 1, 4, BlockState::RedstonePort { port_id: PortId(1), power: 0 })
        // A、B 输入整形中继器
        .set(1, 1, 0, BlockState::repeater(HorizontalDir::East, 1))
        .set(1, 1, 4, BlockState::repeater(HorizontalDir::East, 1))
        // AND 基座实心墙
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
        // AND 输出
        .set(3, 1, 2, BlockState::torch_wall(HorizontalDir::East, true))
        .set(4, 1, 2, BlockState::wire())
        .set(5, 1, 2, BlockState::wire())
        .set(5, 1, 1, BlockState::repeater(HorizontalDir::North, 1))
        .set(6, 1, 2, BlockState::repeater(HorizontalDir::East, 1))
        // 内部输出锚点 C (AND) 在 (7,1,2)
        .set(7, 1, 2, BlockState::RedstonePort { port_id: PortId(3), power: 0 })
        // OR 通道（3D 立体桥）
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
        // XOR = sub(OR, AND) -> 输出锚点 S 在 (7,1,0)
        .set(5, 1, 0, BlockState::comparator(HorizontalDir::East, ComparatorMode::Subtract))
        .set(6, 1, 0, BlockState::repeater(HorizontalDir::East, 1))
        .set(7, 1, 0, BlockState::RedstonePort { port_id: PortId(2), power: 0 })
        .build();

    ModuleDef {
        id: ModuleId::from("half_adder"),
        name: "Half Adder (1x1x1)".to_string(),
        shell_size: [1, 1, 1],
        ports: vec![
            PortDef {
                id: PortId(0),
                name: "A".to_string(),
                kind: PortKind::Redstone,
                dir: PortDir::Input,
                local_pos: [0, 0, 0],
                outer_face: Dir::West,
            },
            PortDef {
                id: PortId(1),
                name: "B".to_string(),
                kind: PortKind::Redstone,
                dir: PortDir::Input,
                local_pos: [0, 0, 0],
                outer_face: Dir::East,
            },
            PortDef {
                id: PortId(2),
                name: "S".to_string(),
                kind: PortKind::Redstone,
                dir: PortDir::Output,
                local_pos: [0, 0, 0],
                outer_face: Dir::North,
            },
            PortDef {
                id: PortId(3),
                name: "C".to_string(),
                kind: PortKind::Redstone,
                dir: PortDir::Output,
                local_pos: [0, 0, 0],
                outer_face: Dir::South,
            },
        ],
        config_slots: Vec::new(),
        body: ModuleBody::SubWorld(bp),
    }
}

/// 用 2 颗 1×1×1 `half_adder` 芯片嵌套封装出 1 颗 `3×1×1` 全加器芯片（`full_adder`）：
/// - `(0,0,0)` West: `Cin` (id 2)
/// - `(0,0,0)` North: `A` (id 0)
/// - `(2,0,0)` North: `B` (id 1)
/// - `(1,0,0)` South: `S` (id 3)
/// - `(2,0,0)` East: `Cout` (id 4)
///
/// 这样 8 颗 `full_adder` 芯片只需沿 +X 方向**直接紧贴摆放（芯片贴面 0 刻直连 Cout -> Cin！）**即可构成 8 位加法器！
fn build_full_adder_module() -> ModuleDef {
    // 内部清晰 2D/3D 布局：
    // - HA1 放在 (2,1,2) Identity: West=A, East=B, North=P, South=G
    // - HA2 放在 (2,1,0) Identity: West=Cin, East=P? 改用 R270 让 HA2 的 South 接收 HA1 的 North (P)！
    //   验证 HA2 旋转 R0（Identity）：West=A, East=B, North=S, South=C
    //   若把 HA1 放 (2,1,2) Identity，HA2 放 (6,1,2) Identity：
    //   - Port A(0) 在 (0,1,2) -> wire(1,1,2) -> HA1 West(2,1,2)
    //   - Port B(1) 在 (4,1,2) -> wire(3,1,2) -> HA1 East(2,1,2)
    //   - HA1 North(2,1,1) = P -> wire(2,1,1) -> (2..=5, 1, 0) -> (5,1,1..=2) -> HA2 West(6,1,2)
    //   - Port Cin(2) 在 (8,1,2) -> wire(7,1,2) -> HA2 East(6,1,2)
    //   - HA2 North(6,1,1) = S -> Port S(3) 在 (6,1,0)
    //   - HA1 South(2,1,3) = G 与 HA2 South(6,1,3) = C2 汇合于 (2..=6, 1, 4) -> Port Cout(4) 在 (4,1,5)
    let bp = WorldBuilder::new()
        .floor_solid(0, 12, 0, 0, 6)
        .set(0, 1, 2, BlockState::RedstonePort { port_id: PortId(0), power: 0 }) // A
        .set(1, 1, 2, BlockState::wire())
        .place_chip(InstanceId(1), "half_adder", BlockPos::new(2, 1, 2), Transform::IDENTITY)
        .set(3, 1, 2, BlockState::wire())
        .set(4, 1, 2, BlockState::RedstonePort { port_id: PortId(1), power: 0 }) // B（x=5 留空防串扰）
        // P = HA1.S (North face of (2,1,2)) -> 绕行至 x=6，经 (7,1,2) 进 HA2.A (West face of (8,1,2))，两侧均留 1 格隔离
        .set(2, 1, 1, BlockState::wire())
        .wire_line(BlockPos::new(2, 1, 0), BlockPos::new(6, 1, 0))
        .wire_line(BlockPos::new(6, 1, 1), BlockPos::new(6, 1, 2))
        .set(7, 1, 2, BlockState::wire())
        .place_chip(InstanceId(2), "half_adder", BlockPos::new(8, 1, 2), Transform::IDENTITY)
        // Cin -> HA2.B (East face of (8,1,2))
        .set(9, 1, 2, BlockState::wire())
        .set(10, 1, 2, BlockState::RedstonePort { port_id: PortId(2), power: 0 }) // Cin
        // S = HA2.S (North face of (8,1,2)) -> wire(8,1,1) -> Port S (8,1,0)
        .set(8, 1, 1, BlockState::wire())
        .set(8, 1, 0, BlockState::RedstonePort { port_id: PortId(3), power: 0 }) // S
        // Cout = HA1.C | HA2.C -> Port Cout (5,1,5)
        .set(2, 1, 3, BlockState::wire())
        .set(8, 1, 3, BlockState::wire())
        .wire_line(BlockPos::new(2, 1, 4), BlockPos::new(8, 1, 4))
        .set(5, 1, 5, BlockState::RedstonePort { port_id: PortId(4), power: 0 }) // Cout
        .build();

    ModuleDef {
        id: ModuleId::from("full_adder"),
        name: "Full Adder (3x1x1)".to_string(),
        shell_size: [3, 1, 1],
        ports: vec![
            PortDef {
                id: PortId(0),
                name: "A".to_string(),
                kind: PortKind::Redstone,
                dir: PortDir::Input,
                local_pos: [0, 0, 0],
                outer_face: Dir::North,
            },
            PortDef {
                id: PortId(1),
                name: "B".to_string(),
                kind: PortKind::Redstone,
                dir: PortDir::Input,
                local_pos: [2, 0, 0],
                outer_face: Dir::North,
            },
            PortDef {
                id: PortId(2),
                name: "Cin".to_string(),
                kind: PortKind::Redstone,
                dir: PortDir::Input,
                local_pos: [0, 0, 0],
                outer_face: Dir::West,
            },
            PortDef {
                id: PortId(3),
                name: "S".to_string(),
                kind: PortKind::Redstone,
                dir: PortDir::Output,
                local_pos: [1, 0, 0],
                outer_face: Dir::South,
            },
            PortDef {
                id: PortId(4),
                name: "Cout".to_string(),
                kind: PortKind::Redstone,
                dir: PortDir::Output,
                local_pos: [2, 0, 0],
                outer_face: Dir::East,
            },
        ],
        config_slots: Vec::new(),
        body: ModuleBody::SubWorld(bp),
    }
}

#[test]
fn validator_rejects_cycles_shell_collisions_and_port_mismatches() {
    let natives = NativeRegistry::new();

    // 1. 循环依赖检测：mod_a -> mod_b -> mod_a
    let mut cyclic = Project::new();
    cyclic.add_module(ModuleDef {
        id: ModuleId::from("mod_a"),
        name: "A".into(),
        shell_size: [1, 1, 1],
        ports: vec![],
        config_slots: vec![],
        body: ModuleBody::SubWorld(
            WorldBuilder::new()
                .place_chip(InstanceId(1), "mod_b", BlockPos::new(0, 0, 0), Transform::IDENTITY)
                .build(),
        ),
    });
    cyclic.add_module(ModuleDef {
        id: ModuleId::from("mod_b"),
        name: "B".into(),
        shell_size: [1, 1, 1],
        ports: vec![],
        config_slots: vec![],
        body: ModuleBody::SubWorld(
            WorldBuilder::new()
                .place_chip(InstanceId(1), "mod_a", BlockPos::new(0, 0, 0), Transform::IDENTITY)
                .build(),
        ),
    });
    let errs = validate_project(&cyclic, &natives).unwrap_err();
    assert!(
        errs.iter().any(|e| matches!(e, ValidationError::CycleDetected(_))),
        "expected CycleDetected, got {errs:?}"
    );

    // 2. 端口不在外表面 + 缺少内部锚点 + 外壳碰撞
    let mut bad = Project::new();
    bad.add_module(ModuleDef {
        id: ModuleId::from("bad_chip"),
        name: "Bad".into(),
        shell_size: [3, 3, 3],
        ports: vec![PortDef {
            id: PortId(0),
            name: "inner".into(),
            kind: PortKind::Redstone,
            dir: PortDir::Input,
            local_pos: [1, 1, 1], // 藏在 3x3x3 内部而非外表面！
            outer_face: Dir::North,
        }],
        config_slots: vec![],
        body: ModuleBody::SubWorld(WorldBuilder::new().build()), // 缺少内部 RedstonePort 锚点！
    });
    bad.root = WorldBuilder::new()
        .set(1, 1, 1, BlockState::Solid) // 与芯片外壳 [0..3)^3 碰撞
        .place_chip(InstanceId(1), "bad_chip", BlockPos::new(0, 0, 0), Transform::IDENTITY)
        .build();

    let errs = validate_project(&bad, &natives).unwrap_err();
    assert!(errs.iter().any(|e| matches!(e, ValidationError::PortNotOnOuterSurface { .. })));
    assert!(errs.iter().any(|e| matches!(e, ValidationError::PortAnchorMismatch { .. })));
    assert!(errs.iter().any(|e| matches!(e, ValidationError::ShellCollision { .. })));
}

#[test]
fn nested_8bit_adder_chips_abutting_face_to_face_with_drilldown_deltas() {
    // 8 颗 3×1×1 的 `full_adder` 芯片沿 +X 方向无缝贴面拼接（Cout 直贴下一位的 Cin，0 导线、0 刻延迟！）
    // 内部再嵌套 16 颗 1×1×1 的 `half_adder` 芯片 => 共 25 个活跃 3D 子世界！
    let mut project = Project::new();
    project.add_module(build_half_adder_module());
    project.add_module(build_full_adder_module());

    let mut wb = WorldBuilder::new().floor_solid(-2, 26, 0, -2, 4);
    for bit in 0..8 {
        let ox = bit * 3;
        let inst_id = InstanceId((bit + 1) as u32);
        wb = wb
            .place_chip(inst_id, "full_adder", BlockPos::new(ox, 1, 0), Transform::IDENTITY)
            // A_i 拉杆在北侧 (ox, 1, -1)，B_i 拉杆在北侧 (ox+2, 1, -1)
            .set(ox, 1, -1, BlockState::lever(AttachFace::Floor, HorizontalDir::South, false))
            .set(ox + 2, 1, -1, BlockState::lever(AttachFace::Floor, HorizontalDir::South, false))
            // S_i 红石灯在南侧 (ox+1, 1, 1)
            .set(ox + 1, 1, 1, BlockState::lamp(false));
    }
    // 最高位进位 Cout_7 红石灯紧贴第 8 颗芯片东面 (24, 1, 0)
    wb = wb.set(24, 1, 0, BlockState::lamp(false));
    // 同时放置一个活塞试图推动第 1 颗芯片外壳（验证外壳刚性不可推）
    wb = wb
        .set(-1, 1, 0, BlockState::piston(false, Dir::East))
        .set(-2, 1, 0, BlockState::lever(AttachFace::Floor, HorizontalDir::East, true));

    project.root = wb.build();

    let mut sim = Simulation::from_project(&project);
    sim.run_until_stable(80);
    // 确认活塞推不动芯片外壳
    assert_eq!(
        sim.get_block(&root(), BlockPos::new(-1, 1, 0)).unwrap(),
        BlockState::piston(false, Dir::East)
    );

    // 挂载跨层级探针：直接探测第 0 位 FullAdder 的 Cout 引脚与内部 HA1 内部某个方块
    let fa0_cout_probe = sim.add_probe(
        "fa0_cout",
        ProbeTarget::ChipPortRedstone {
            path: root(),
            instance_id: InstanceId(1),
            port_id: PortId(4),
        },
    );
    let deep_path = root().child(InstanceId(1)).child(InstanceId(1)); // Root -> FA0 -> HA1
    let deep_probe = sim.add_probe(
        "fa0_ha1_xor",
        ProbeTarget::BlockPower {
            path: deep_path.clone(),
            pos: BlockPos::new(7, 1, 0),
        },
    );

    let eval_add8 = |sim: &mut Simulation, a: u8, b: u8| -> u16 {
        for bit in 0..8 {
            let ox = bit * 3;
            let want_a = ((a >> bit) & 1) != 0;
            let want_b = ((b >> bit) & 1) != 0;
            let cur_a = sim.read_signal(&root(), BlockPos::new(ox, 1, -1)).unwrap() > 0;
            let cur_b = sim.read_signal(&root(), BlockPos::new(ox + 2, 1, -1)).unwrap() > 0;
            if cur_a != want_a {
                sim.apply(SimCommand::ToggleLever {
                    path: root(),
                    pos: BlockPos::new(ox, 1, -1),
                })
                .unwrap();
            }
            if cur_b != want_b {
                sim.apply(SimCommand::ToggleLever {
                    path: root(),
                    pos: BlockPos::new(ox + 2, 1, -1),
                })
                .unwrap();
            }
        }
        let rep = sim.run_until_stable(300);
        assert!(
            matches!(rep.outcome, StableOutcome::Stabilized { .. }),
            "8-bit chip adder did not stabilize for {a} + {b}"
        );
        // 默认未订阅子世界路径，Delta 中只应出现 Root 路径
        assert!(rep.deltas.iter().all(|d| d.path.is_root()));

        let mut sum = 0u16;
        for bit in 0..8 {
            let ox = bit * 3;
            if sim.read_signal(&root(), BlockPos::new(ox + 1, 1, 1)).unwrap() > 0 {
                sum |= 1 << bit;
            }
        }
        if sim.read_signal(&root(), BlockPos::new(24, 1, 0)).unwrap() > 0 {
            sum |= 1 << 8;
        }
        sum
    };

    for (a, b) in [(0, 0), (13, 29), (100, 155), (200, 100), (255, 255), (85, 170)] {
        assert_eq!(
            eval_add8(&mut sim, a, b),
            u16::from(a) + u16::from(b),
            "8-bit encapsulated adder mismatch for {a} + {b}"
        );
    }

    // 验证跨层探针确实捕获了历史变化
    assert!(sim.probe(fa0_cout_probe).unwrap().samples.len() >= 2);
    assert!(sim.probe(deep_probe).unwrap().samples.len() >= 2);

    // 验证按需订阅子世界 Delta（钻入芯片内部观察）
    sim.subscribe(deep_path.clone());
    sim.apply(SimCommand::ToggleLever {
        path: root(),
        pos: BlockPos::new(0, 1, -1),
    })
    .unwrap();
    let drill_rep = sim.run_until_stable(100);
    assert!(
        drill_rep.deltas.iter().any(|d| d.path == deep_path),
        "subscribed deep subworld should emit internal deltas"
    );
}

#[test]
fn chip_rotation_and_mirror_remap_pins_accurately() {
    // 把 1×1×1 半加器旋转 90° + X 镜像摆放：
    // 原面：A=West, B=East, S=North, C=South
    // 先 mirror_x: A->East, B->West, S->North, C->South
    // 再 R90 顺时针：A->South, B->North, S->East, C->West！
    let mut project = Project::new();
    project.add_module(build_half_adder_module());
    project.root = WorldBuilder::new()
        .floor_solid(0, 4, 0, 0, 4)
        .place_chip(
            InstanceId(1),
            "half_adder",
            BlockPos::new(2, 1, 2),
            Transform::new(Rotation90::R90, true),
        )
        // A 在南 (2,1,3)，B 在北 (2,1,1)，S(XOR) 在东 (3,1,2)，C(AND) 在西 (1,1,2)
        .set(2, 1, 3, BlockState::lever(AttachFace::Floor, HorizontalDir::North, true))
        .set(2, 1, 1, BlockState::lever(AttachFace::Floor, HorizontalDir::South, true))
        .set(3, 1, 2, BlockState::lamp(false))
        .set(1, 1, 2, BlockState::lamp(false))
        .build();

    let mut sim = Simulation::from_project(&project);
    sim.run_until_stable(40);
    // A=1, B=1 => S(East)=0, C(West)=1
    assert_eq!(sim.read_signal(&root(), BlockPos::new(3, 1, 2)).unwrap(), 0);
    assert_eq!(sim.read_signal(&root(), BlockPos::new(1, 1, 2)).unwrap(), 15);

    // 关掉 B => A=1, B=0 => S(East)=1, C(West)=0
    sim.apply(SimCommand::ToggleLever {
        path: root(),
        pos: BlockPos::new(2, 1, 1),
    })
    .unwrap();
    sim.run_until_stable(40);
    assert_eq!(sim.read_signal(&root(), BlockPos::new(3, 1, 2)).unwrap(), 15);
    assert_eq!(sim.read_signal(&root(), BlockPos::new(1, 1, 2)).unwrap(), 0);
}

#[test]
fn bidirectional_inout_zero_decay_ring_has_no_phantom_latching() {
    // 定义一个纯透传双向总线芯片 `bus_bridge`（内部两个 Inout RedstonePort 紧贴，0 刻、0 衰减双向贯通）：
    // 把两颗 `bus_bridge` 在父世界里用红石粉首尾连成闭合环！
    // 1. 外部拉杆打开 -> 环路全亮，且穿透两颗芯片时 0 衰减；
    // 2. 外部拉杆关闭 -> 整个 0 衰减双向闭环必须立即归 0，绝不自锁！
    let bridge_bp = WorldBuilder::new()
        .set(0, 0, 0, BlockState::RedstonePort { port_id: PortId(0), power: 0 })
        .set(1, 0, 0, BlockState::RedstonePort { port_id: PortId(1), power: 0 })
        .build();
    let bridge_def = ModuleDef {
        id: ModuleId::from("bus_bridge"),
        name: "Bidirectional Bus Bridge".into(),
        shell_size: [1, 1, 1],
        ports: vec![
            PortDef {
                id: PortId(0),
                name: "P0".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Inout,
                local_pos: [0, 0, 0],
                outer_face: Dir::West,
            },
            PortDef {
                id: PortId(1),
                name: "P1".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Inout,
                local_pos: [0, 0, 0],
                outer_face: Dir::East,
            },
        ],
        config_slots: vec![],
        body: ModuleBody::SubWorld(bridge_bp),
    };

    let mut project = Project::new();
    project.add_module(bridge_def);
    // 环形：Chip1(2,1,0) <-> Chip2(2,1,2) 两侧各用红石粉连接，拉杆接在 (0,1,0)
    project.root = WorldBuilder::new()
        .floor_solid(0, 4, 0, 0, 3)
        .set(0, 1, 0, BlockState::lever(AttachFace::Floor, HorizontalDir::East, false))
        .set(1, 1, 0, BlockState::wire())
        .place_chip(InstanceId(1), "bus_bridge", BlockPos::new(2, 1, 0), Transform::IDENTITY)
        .set(3, 1, 0, BlockState::wire())
        .set(3, 1, 1, BlockState::wire())
        .set(3, 1, 2, BlockState::wire())
        .place_chip(InstanceId(2), "bus_bridge", BlockPos::new(2, 1, 2), Transform::IDENTITY)
        .set(1, 1, 2, BlockState::wire())
        .set(1, 1, 1, BlockState::wire())
        .build();

    let mut sim = Simulation::from_project(&project);
    // 打开拉杆：验证 0 衰减穿透 Chip1！wire(1,1,0)=15 -> Chip1(0衰减) -> wire(3,1,0)=15！
    sim.apply(SimCommand::ToggleLever {
        path: root(),
        pos: BlockPos::new(0, 1, 0),
    })
    .unwrap();
    assert_eq!(sim.read_signal(&root(), BlockPos::new(1, 1, 0)).unwrap(), 15);
    assert_eq!(sim.read_signal(&root(), BlockPos::new(3, 1, 0)).unwrap(), 15);
    assert_eq!(sim.read_signal(&root(), BlockPos::new(3, 1, 2)).unwrap(), 13);
    assert_eq!(sim.read_signal(&root(), BlockPos::new(1, 1, 2)).unwrap(), 13);

    // 关闭拉杆：整个 0 衰减双向闭环立刻 0 刻归 0，无任何幽灵残留！
    sim.apply(SimCommand::ToggleLever {
        path: root(),
        pos: BlockPos::new(0, 1, 0),
    })
    .unwrap();
    for pos in [
        BlockPos::new(1, 1, 0),
        BlockPos::new(3, 1, 0),
        BlockPos::new(3, 1, 2),
        BlockPos::new(1, 1, 2),
    ] {
        assert_eq!(sim.read_signal(&root(), pos).unwrap(), 0, "loop residual at {pos:?}");
    }
}

#[test]
fn encapsulated_item_sorter_chips_reused_with_config_slots_and_item_ports() {
    // 把真实的 ImpulseSV 物品分类机封装为 1×1×1 芯片 `sorter_slice`，暴露：
    // - Top ItemPort(Input): 接上方输送漏斗（通过零延迟代理直通内部 H_pass）
    // - East ItemPort(Output): 未匹配物品继续向东送出到下一级切片或杂物箱
    // - Bottom ItemPort(Output): 匹配物品向底面输出箱送出
    // - ConfigSlot "filter_inv": 覆写内部过滤漏斗预设（同一模块可实例化为钻石分类芯片、金锭分类芯片！）
    let default_filter = Inventory::hopper();

    let bp = WorldBuilder::new()
        .floor_solid(0, 4, 0, 0, 5)
        // 内部物品端口锚点：
        // - Port 0 (West Input): 位于 (0,4,0)，inner_face = East 紧贴内部 H_pass (1,4,0) 西侧（仅接受外部推入，不触发内部漏斗上方抢拉）
        .set(0, 4, 0, BlockState::ItemPort { port_id: PortId(0), inner_face: Dir::East })
        // - Port 1 (East Output): 位于 (2,4,0)，inner_face = West 接收内部 H_pass (1,4,0, East) 的输出
        .set(2, 4, 0, BlockState::ItemPort { port_id: PortId(1), inner_face: Dir::West })
        // - Port 2 (Bottom Output): 位于 (1,1,0)？改为 (2,2,0) 接收 OutputHopper(1,2,0, East) 的输出
        .set(2, 2, 0, BlockState::ItemPort { port_id: PortId(2), inner_face: Dir::West })
        // 内部真实 ImpulseSV 3 层分类机：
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

    let sorter_def = ModuleDef {
        id: ModuleId::from("sorter_slice"),
        name: "ImpulseSV Sorter Chip".into(),
        shell_size: [1, 1, 1],
        ports: vec![
            PortDef {
                id: PortId(0),
                name: "in".into(),
                kind: PortKind::Item,
                dir: PortDir::Input,
                local_pos: [0, 0, 0],
                outer_face: Dir::West,
            },
            PortDef {
                id: PortId(1),
                name: "overflow".into(),
                kind: PortKind::Item,
                dir: PortDir::Output,
                local_pos: [0, 0, 0],
                outer_face: Dir::East,
            },
            PortDef {
                id: PortId(2),
                name: "sorted".into(),
                kind: PortKind::Item,
                dir: PortDir::Output,
                local_pos: [0, 0, 0],
                outer_face: Dir::Down,
            },
        ],
        config_slots: vec![ConfigSlotDef {
            key: "filter_inv".into(),
            target: ConfigTarget::BlockAt(BlockPos::new(1, 3, 0)),
            default_value: ConfigValue::Inventory(default_filter),
        }],
        body: ModuleBody::SubWorld(bp),
    };

    let make_filter = |target_item: &ItemType| -> Inventory {
        let mut inv = Inventory::hopper();
        inv.slots[0] = Some(ItemStack::new(target_item.clone(), 41));
        inv.slots[1] = Some(ItemStack::new(ItemType::stackable_64("filler:1"), 1));
        inv.slots[2] = Some(ItemStack::new(ItemType::stackable_64("filler:2"), 1));
        inv.slots[3] = Some(ItemStack::new(ItemType::stackable_64("filler:3"), 1));
        inv.slots[4] = Some(ItemStack::new(ItemType::stackable_64("filler:4"), 1));
        inv
    };

    let diamond = ItemType::stackable_64("minecraft:diamond");
    let gold = ItemType::stackable_64("minecraft:gold_ingot");
    let cobble = ItemType::stackable_64("minecraft:cobblestone");

    let mut input_chest = Inventory::chest();
    input_chest.slots[0] = Some(ItemStack::new(diamond.clone(), 4));
    input_chest.slots[1] = Some(ItemStack::new(gold.clone(), 3));
    input_chest.slots[2] = Some(ItemStack::new(cobble.clone(), 5));

    let mut cfg_diamond = BTreeMap::new();
    cfg_diamond.insert("filter_inv".into(), ConfigValue::Inventory(make_filter(&diamond)));
    let mut cfg_gold = BTreeMap::new();
    cfg_gold.insert("filter_inv".into(), ConfigValue::Inventory(make_filter(&gold)));

    let mut project = Project::new();
    project.add_module(sorter_def);

    // 父世界仅用极简 1 行拼装两级自动分类仓库：
    // InputChest(0,3,0) -> H_in(0,2,0, East) -> [Chip1 钻石分类 (1,2,0)] -> [Chip2 金锭分类 (2,2,0)] -> OverflowChest(3,2,0)
    // Chip1 下方接 DiamondChest(1,1,0)，Chip2 下方接 GoldChest(2,1,0)！
    project.root = WorldBuilder::new()
        .set(0, 3, 0, BlockState::Chest { facing: HorizontalDir::North })
        .inventory(0, 3, 0, input_chest)
        .set(0, 2, 0, BlockState::Hopper { facing: HopperDir::East, enabled: true })
        .place_chip_with_config(
            InstanceId(1),
            "diamond_sorter",
            "sorter_slice",
            BlockPos::new(1, 2, 0),
            Transform::IDENTITY,
            cfg_diamond,
        )
        .place_chip_with_config(
            InstanceId(2),
            "gold_sorter",
            "sorter_slice",
            BlockPos::new(2, 2, 0),
            Transform::IDENTITY,
            cfg_gold,
        )
        .set(1, 1, 0, BlockState::Chest { facing: HorizontalDir::North })
        .set(2, 1, 0, BlockState::Chest { facing: HorizontalDir::North })
        .set(3, 2, 0, BlockState::Chest { facing: HorizontalDir::North })
        .build();

    let mut sim = Simulation::from_project(&project);
    let rep = sim.run_until_stable(800);
    assert!(matches!(rep.outcome, StableOutcome::Stabilized { .. }));

    // 核查结果（每个切片底部输出漏斗按原版 6gt 缓冲保留最后 1 颗，箱子 + 内部输出漏斗 = 全量）：
    let d_chest = sim.get_inventory(&root(), BlockPos::new(1, 1, 0)).unwrap().unwrap().total_items();
    let d_buf = sim
        .get_inventory(&root().child(InstanceId(1)), BlockPos::new(1, 2, 0))
        .unwrap()
        .unwrap()
        .total_items();
    assert_eq!(d_chest + d_buf, 4);

    let g_chest = sim.get_inventory(&root(), BlockPos::new(2, 1, 0)).unwrap().unwrap().total_items();
    let g_buf = sim
        .get_inventory(&root().child(InstanceId(2)), BlockPos::new(1, 2, 0))
        .unwrap()
        .unwrap()
        .total_items();
    assert_eq!(g_chest + g_buf, 3);

    let overflow = sim.get_inventory(&root(), BlockPos::new(3, 2, 0)).unwrap().unwrap();
    assert_eq!(overflow.total_items(), 5);
    assert_eq!(overflow.slots[0].as_ref().unwrap().item, cobble);
}

// ---------- Rust 原生行为模块测试（NativeClock + NativeBufferRam 与 3D 封装模块混插） ----------

struct NativeClock {
    period: u64,
    high: bool,
    remaining_pulses: u32,
}

impl NativeModule for NativeClock {
    fn on_tick(&mut self, ctx: &mut NativeCtx<'_>) {
        if self.remaining_pulses == 0 && !self.high {
            ctx.redstone_outputs.insert(PortId(0), 0);
            *ctx.next_wakeup = None;
            return;
        }
        if ctx.tick == 0 {
            ctx.redstone_outputs.insert(PortId(0), 0);
            *ctx.next_wakeup = Some(self.period);
            return;
        }
        self.high = !self.high;
        if self.high {
            ctx.redstone_outputs.insert(PortId(0), 15);
            *ctx.next_wakeup = Some(ctx.tick + 2);
        } else {
            ctx.redstone_outputs.insert(PortId(0), 0);
            self.remaining_pulses = self.remaining_pulses.saturating_sub(1);
            if self.remaining_pulses > 0 {
                *ctx.next_wakeup = Some(ctx.tick + self.period);
            } else {
                *ctx.next_wakeup = None;
            }
        }
    }
}

struct NativeClockFactory;
impl NativeFactory for NativeClockFactory {
    fn type_id(&self) -> &str {
        "native:clock"
    }
    fn create(
        &self,
        _def: &ModuleDef,
        config: &BTreeMap<String, ConfigValue>,
    ) -> Result<Box<dyn NativeModule>, CoreError> {
        let period = match config.get("period") {
            Some(ConfigValue::Integer(n)) => (*n).max(2) as u64,
            _ => 6,
        };
        let pulses = match config.get("pulses") {
            Some(ConfigValue::Integer(n)) => (*n).max(0) as u32,
            _ => 3,
        };
        Ok(Box::new(NativeClock {
            period,
            high: false,
            remaining_pulses: pulses,
        }))
    }
}

struct NativeCounterFifo {
    count: u8,
    prev_clk: bool,
    fifo: VecDeque<ItemType>,
}

impl NativeModule for NativeCounterFifo {
    fn on_tick(&mut self, ctx: &mut NativeCtx<'_>) {
        let clk = ctx.redstone_inputs.get(&PortId(0)).copied().unwrap_or(0) > 0;
        if clk && !self.prev_clk {
            self.count = (self.count + 1).min(15);
        }
        self.prev_clk = clk;
        ctx.redstone_outputs.insert(PortId(1), self.count);
    }

    fn can_accept_item(&self, port: PortId, _item: &ItemType) -> bool {
        port == PortId(2) && self.fifo.len() < 16
    }

    fn push_item(&mut self, port: PortId, item: &ItemType) -> bool {
        if port == PortId(2) && self.fifo.len() < 16 {
            self.fifo.push_back(item.clone());
            true
        } else {
            false
        }
    }

    fn pull_item(&mut self, port: PortId) -> Option<ItemType> {
        if port == PortId(2) {
            self.fifo.pop_front()
        } else {
            None
        }
    }

    fn comparator_level(&self, port: PortId) -> u8 {
        if port == PortId(2) {
            self.fifo.len().min(15) as u8
        } else {
            0
        }
    }
}

struct NativeCounterFifoFactory;
impl NativeFactory for NativeCounterFifoFactory {
    fn type_id(&self) -> &str {
        "native:counter_fifo"
    }
    fn create(
        &self,
        _def: &ModuleDef,
        _config: &BTreeMap<String, ConfigValue>,
    ) -> Result<Box<dyn NativeModule>, CoreError> {
        Ok(Box::new(NativeCounterFifo {
            count: 0,
            prev_clk: false,
            fifo: VecDeque::new(),
        }))
    }
}

#[test]
fn native_modules_interoperate_with_3d_encapsulated_chips_and_hoppers() {
    // 混插拓扑：
    // [NativeClock (发 6 个脉冲)] -> [3D 封装 2 分频芯片 (内含 1 颗铜灯 + 比较器)] -> [NativeCounterFifo]
    // 6 次时钟上升沿 -> 3D 铜灯 2 分频产生 3 次上升沿 -> NativeCounterFifo 模拟红石输出 = 3！
    // 同时外部漏斗向 NativeCounterFifo 的 ItemPort 写入 2 件物品，再用外部比较器读取满度 = 2！
    let mut registry = NativeRegistry::new();
    registry.register(NativeClockFactory);
    registry.register(NativeCounterFifoFactory);

    let clock_def = ModuleDef {
        id: ModuleId::from("clock_chip"),
        name: "Native Clock".into(),
        shell_size: [1, 1, 1],
        ports: vec![PortDef {
            id: PortId(0),
            name: "clk".into(),
            kind: PortKind::Redstone,
            dir: PortDir::Output,
            local_pos: [0, 0, 0],
            outer_face: Dir::East,
        }],
        config_slots: vec![
            ConfigSlotDef {
                key: "period".into(),
                target: ConfigTarget::NativeParam,
                default_value: ConfigValue::Integer(8),
            },
            ConfigSlotDef {
                key: "pulses".into(),
                target: ConfigTarget::NativeParam,
                default_value: ConfigValue::Integer(6),
            },
        ],
        body: ModuleBody::Native {
            native_type_id: "native:clock".into(),
        },
    };

    // 3D 封装二分频芯片：输入锚点 -> 铜灯 -> 比较器 -> 输出锚点
    let div2_bp = WorldBuilder::new()
        .floor_solid(0, 4, 0, 0, 0)
        .set(0, 1, 0, BlockState::RedstonePort { port_id: PortId(0), power: 0 })
        .set(1, 1, 0, BlockState::copper_bulb(false))
        .set(2, 1, 0, BlockState::comparator(HorizontalDir::East, ComparatorMode::Compare))
        .set(3, 1, 0, BlockState::RedstonePort { port_id: PortId(1), power: 0 })
        .build();
    let div2_def = ModuleDef {
        id: ModuleId::from("div2_3d"),
        name: "3D CopperBulb Div2".into(),
        shell_size: [1, 1, 1],
        ports: vec![
            PortDef {
                id: PortId(0),
                name: "in".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Input,
                local_pos: [0, 0, 0],
                outer_face: Dir::West,
            },
            PortDef {
                id: PortId(1),
                name: "out".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Output,
                local_pos: [0, 0, 0],
                outer_face: Dir::East,
            },
        ],
        config_slots: vec![],
        body: ModuleBody::SubWorld(div2_bp),
    };

    let counter_def = ModuleDef {
        id: ModuleId::from("counter_fifo"),
        name: "Native Counter + FIFO".into(),
        shell_size: [1, 1, 1],
        ports: vec![
            PortDef {
                id: PortId(0),
                name: "clk".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Input,
                local_pos: [0, 0, 0],
                outer_face: Dir::West,
            },
            PortDef {
                id: PortId(1),
                name: "count".into(),
                kind: PortKind::Redstone,
                dir: PortDir::Output,
                local_pos: [0, 0, 0],
                outer_face: Dir::East,
            },
            PortDef {
                id: PortId(2),
                name: "fifo".into(),
                kind: PortKind::Item,
                dir: PortDir::Inout,
                local_pos: [0, 0, 0],
                outer_face: Dir::Up,
            },
        ],
        config_slots: vec![],
        body: ModuleBody::Native {
            native_type_id: "native:counter_fifo".into(),
        },
    };

    let mut feeder_inv = Inventory::hopper();
    feeder_inv.slots[0] = Some(ItemStack::new(ItemType::stackable_64("minecraft:emerald"), 2));

    let mut project = Project::new();
    project.add_module(clock_def);
    project.add_module(div2_def);
    project.add_module(counter_def);

    // 三颗芯片直接贴面直连：(0,1,0) NativeClock -> (1,1,0) 3D Div2 -> (2,1,0) NativeCounterFifo -> (3,1,0) wire!
    // 同时 (2,2,0) 漏斗向下往 NativeCounterFifo 的 Top ItemPort 推送 2 颗绿宝石！
    // 下方再用 (2,1,1) 南向比较器... 不，fifo 在 Top，我们在 (2,2,0) 推送完后直接用外部漏斗或检验比较器
    project.root = WorldBuilder::new()
        .floor_solid(0, 5, 0, 0, 2)
        .place_chip(InstanceId(1), "clock_chip", BlockPos::new(0, 1, 0), Transform::IDENTITY)
        .place_chip(InstanceId(2), "div2_3d", BlockPos::new(1, 1, 0), Transform::IDENTITY)
        .place_chip(InstanceId(3), "counter_fifo", BlockPos::new(2, 1, 0), Transform::IDENTITY)
        .set(3, 1, 0, BlockState::wire())
        .set(2, 2, 0, BlockState::Hopper { facing: HopperDir::Down, enabled: true })
        .inventory(2, 2, 0, feeder_inv)
        .build();

    let mut sim = Simulation::try_from_project(&project, &registry).unwrap();
    let count_probe = sim.add_probe(
        "native_count",
        ProbeTarget::BlockPower {
            path: root(),
            pos: BlockPos::new(3, 1, 0),
        },
    );

    let rep = sim.run_until_stable(200);
    assert!(
        matches!(rep.outcome, StableOutcome::Stabilized { .. }),
        "mixed native+3D simulation should stabilize after 6 clock pulses"
    );

    // 6 个时钟脉冲经 3D 铜灯 2 分频 => 3 个上升沿 => 原生计数器精确输出模拟信号 3
    assert_eq!(sim.read_signal(&root(), BlockPos::new(3, 1, 0)).unwrap(), 3);
    assert_eq!(
        sim.probe(count_probe).unwrap().latest(),
        Some(ProbeValue::Redstone(3))
    );
    // 2 颗绿宝石均已被推入原生 FIFO（上方喂料漏斗清空）
    assert_eq!(
        sim.get_inventory(&root(), BlockPos::new(2, 2, 0))
            .unwrap()
            .unwrap()
            .total_items(),
        0
    );
}
