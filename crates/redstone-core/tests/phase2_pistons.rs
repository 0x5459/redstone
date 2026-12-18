use redstone_core::{
    AttachFace, BlockPos, BlockState, DeltaEvent, Dir, FeedbackKind, HorizontalDir, InstancePath,
    SimCommand, Simulation, WorldBuilder,
};

fn root() -> InstancePath {
    InstancePath::root()
}

#[test]
fn normal_and_sticky_piston_long_pulse_push_and_pull() {
    // 普通活塞 (0,1,0) 朝东推红石块 (1,1,0) -> (2,1,0) 点亮 (3,1,0) 红石灯；断电后红石块留在原地
    // 粘性活塞 (0,1,4) 朝东推红石块 (1,1,4) -> (2,1,4) 点亮 (3,1,4) 红石灯；断电后拉回 (1,1,4) 熄灭灯
    let project = WorldBuilder::new()
        .floor_solid(-1, 5, 0, 0, 5)
        .set(-1, 1, 0, BlockState::lever(AttachFace::Floor, HorizontalDir::East, false))
        .set(0, 1, 0, BlockState::piston(false, Dir::East))
        .set(1, 1, 0, BlockState::RedstoneBlock)
        .set(3, 1, 0, BlockState::lamp(false))
        .set(-1, 1, 4, BlockState::lever(AttachFace::Floor, HorizontalDir::East, false))
        .set(0, 1, 4, BlockState::piston(true, Dir::East))
        .set(1, 1, 4, BlockState::RedstoneBlock)
        .set(3, 1, 4, BlockState::lamp(false))
        .into_project();

    let mut sim = Simulation::from_project(&project);
    sim.run_until_stable(20);
    // 确认正前方的红石块不会自激活活塞
    assert_eq!(sim.get_block(&root(), BlockPos::new(1, 1, 0)).unwrap(), BlockState::RedstoneBlock);
    assert_eq!(sim.get_block(&root(), BlockPos::new(1, 1, 4)).unwrap(), BlockState::RedstoneBlock);

    // 打开两个拉杆
    sim.apply(SimCommand::ToggleLever {
        path: root(),
        pos: BlockPos::new(-1, 1, 0),
    })
    .unwrap();
    sim.apply(SimCommand::ToggleLever {
        path: root(),
        pos: BlockPos::new(-1, 1, 4),
    })
    .unwrap();
    let rep = sim.run_until_stable(20);
    assert!(rep.deltas.iter().any(|d| matches!(
        d.event,
        DeltaEvent::Feedback {
            kind: FeedbackKind::PistonExtended { sticky: true },
            ..
        }
    )));

    assert_eq!(sim.get_block(&root(), BlockPos::new(2, 1, 0)).unwrap(), BlockState::RedstoneBlock);
    assert_eq!(sim.get_block(&root(), BlockPos::new(2, 1, 4)).unwrap(), BlockState::RedstoneBlock);
    assert_eq!(sim.read_signal(&root(), BlockPos::new(3, 1, 0)).unwrap(), 15);
    assert_eq!(sim.read_signal(&root(), BlockPos::new(3, 1, 4)).unwrap(), 15);

    // 关闭两个拉杆
    sim.apply(SimCommand::ToggleLever {
        path: root(),
        pos: BlockPos::new(-1, 1, 0),
    })
    .unwrap();
    sim.apply(SimCommand::ToggleLever {
        path: root(),
        pos: BlockPos::new(-1, 1, 4),
    })
    .unwrap();
    sim.run_until_stable(20);

    // 普通活塞不拉回，灯保持亮；粘性活塞拉回，灯熄灭
    assert_eq!(sim.get_block(&root(), BlockPos::new(2, 1, 0)).unwrap(), BlockState::RedstoneBlock);
    assert_eq!(sim.read_signal(&root(), BlockPos::new(3, 1, 0)).unwrap(), 15);
    assert_eq!(sim.get_block(&root(), BlockPos::new(1, 1, 4)).unwrap(), BlockState::RedstoneBlock);
    assert_eq!(sim.get_block(&root(), BlockPos::new(2, 1, 4)).unwrap(), BlockState::Air);
    assert_eq!(sim.read_signal(&root(), BlockPos::new(3, 1, 4)).unwrap(), 0);
}

#[test]
fn clean_rules_exclude_quasi_connectivity() {
    // 典型 Java QC 位置：活塞在 (0,1,0)，其正上方 (0,2,0) 为空气，(0,3,0) 为激活红石块（距离 2 格），
    // 再更新活塞相邻方块，在洁净规则下活塞绝不应触发伸出。
    let project = WorldBuilder::new()
        .set(0, 1, 0, BlockState::piston(false, Dir::East))
        .set(0, 3, 0, BlockState::RedstoneBlock)
        .set(1, 2, 0, BlockState::RedstoneBlock) // 对角斜上方（也是经典 QC 源）
        .into_project();

    let mut sim = Simulation::from_project(&project);
    // 强制对活塞旁 (0,1,1) 产生方块更新
    sim.apply(SimCommand::SetBlock {
        path: root(),
        pos: BlockPos::new(0, 1, 1),
        state: BlockState::Solid,
    })
    .unwrap();
    sim.run_until_stable(20);

    assert_eq!(
        sim.get_block(&root(), BlockPos::new(0, 1, 0)).unwrap(),
        BlockState::piston(false, Dir::East)
    );
}

#[test]
fn push_limit_12_immovables_and_destructible_blocks() {
    // 1. 推动 12 格石头应成功
    let mut b12 = WorldBuilder::new()
        .set(-1, 1, 0, BlockState::lever(AttachFace::Floor, HorizontalDir::East, true))
        .set(0, 1, 0, BlockState::piston(false, Dir::East));
    for x in 1..=12 {
        b12 = b12.set(x, 1, 0, BlockState::Solid);
    }
    let mut sim12 = Simulation::from_project(&b12.into_project());
    sim12.run_until_stable(20);
    assert_eq!(sim12.get_block(&root(), BlockPos::new(13, 1, 0)).unwrap(), BlockState::Solid);

    // 2. 推动 13 格石头应超限拒绝
    let mut b13 = WorldBuilder::new()
        .set(-1, 1, 0, BlockState::lever(AttachFace::Floor, HorizontalDir::East, true))
        .set(0, 1, 0, BlockState::piston(false, Dir::East));
    for x in 1..=13 {
        b13 = b13.set(x, 1, 0, BlockState::Solid);
    }
    let mut sim13 = Simulation::from_project(&b13.into_project());
    sim13.run_until_stable(20);
    assert_eq!(sim13.get_block(&root(), BlockPos::new(14, 1, 0)).unwrap(), BlockState::Air);
    assert_eq!(
        sim13.get_block(&root(), BlockPos::new(0, 1, 0)).unwrap(),
        BlockState::piston(false, Dir::East)
    );

    // 3. 黑曜石与箱子不可推；红石粉挡路会被破坏清除
    let obs_test = WorldBuilder::new()
        .set(-1, 1, 0, BlockState::lever(AttachFace::Floor, HorizontalDir::East, true))
        .set(0, 1, 0, BlockState::piston(false, Dir::East))
        .set(1, 1, 0, BlockState::Solid)
        .set(2, 1, 0, BlockState::Obsidian)
        .into_project();
    let mut sim_obs = Simulation::from_project(&obs_test);
    sim_obs.run_until_stable(20);
    assert_eq!(
        sim_obs.get_block(&root(), BlockPos::new(0, 1, 0)).unwrap(),
        BlockState::piston(false, Dir::East)
    );

    let chest_test = WorldBuilder::new()
        .set(-1, 1, 0, BlockState::lever(AttachFace::Floor, HorizontalDir::East, true))
        .set(0, 1, 0, BlockState::piston(false, Dir::East))
        .set(1, 1, 0, BlockState::Chest { facing: HorizontalDir::North })
        .into_project();
    let mut sim_chest = Simulation::from_project(&chest_test);
    sim_chest.run_until_stable(20);
    assert_eq!(
        sim_chest.get_block(&root(), BlockPos::new(0, 1, 0)).unwrap(),
        BlockState::piston(false, Dir::East)
    );

    let destroy_test = WorldBuilder::new()
        .floor_solid(0, 3, 0, 0, 0)
        .set(-1, 1, 0, BlockState::lever(AttachFace::Floor, HorizontalDir::East, true))
        .set(0, 1, 0, BlockState::piston(false, Dir::East))
        .set(1, 1, 0, BlockState::Solid)
        .set(2, 1, 0, BlockState::wire()) // 被推到的红石粉应直接破坏清除
        .into_project();
    let mut sim_dest = Simulation::from_project(&destroy_test);
    sim_dest.run_until_stable(20);
    assert_eq!(sim_dest.get_block(&root(), BlockPos::new(2, 1, 0)).unwrap(), BlockState::Solid);
}

#[test]
fn sticky_piston_1_redstone_tick_block_spitting_t_flip_flop() {
    // 经典粘性活塞 1 红石刻（2gt）吐方块 T 触发器：
    // 拉杆(0,1,0) -> 侦测器(1,1,0, facing=West) 每次拨动产生精确 2gt 脉冲 ->
    // 粘性活塞(2,1,0, facing=East) 推/拉红石块(3,1,0 <-> 4,1,0) -> 输出红石灯(5,1,0)
    let project = WorldBuilder::new()
        .floor_solid(0, 5, 0, 0, 0)
        .set(0, 1, 0, BlockState::lever(AttachFace::Floor, HorizontalDir::East, false))
        .set(1, 1, 0, BlockState::observer(Dir::West))
        .set(2, 1, 0, BlockState::piston(true, Dir::East))
        .set(3, 1, 0, BlockState::RedstoneBlock)
        .set(5, 1, 0, BlockState::lamp(false))
        .into_project();

    let mut sim = Simulation::from_project(&project);
    sim.run_until_stable(20);
    assert_eq!(sim.get_block(&root(), BlockPos::new(3, 1, 0)).unwrap(), BlockState::RedstoneBlock);
    assert_eq!(sim.read_signal(&root(), BlockPos::new(5, 1, 0)).unwrap(), 0);

    // 第 1 次 2gt 脉冲：吐出红石块到 (4,1,0)，灯亮
    sim.apply(SimCommand::ToggleLever {
        path: root(),
        pos: BlockPos::new(0, 1, 0),
    })
    .unwrap();
    sim.run_until_stable(30);
    assert_eq!(sim.get_block(&root(), BlockPos::new(3, 1, 0)).unwrap(), BlockState::Air);
    assert_eq!(sim.get_block(&root(), BlockPos::new(4, 1, 0)).unwrap(), BlockState::RedstoneBlock);
    assert_eq!(sim.read_signal(&root(), BlockPos::new(5, 1, 0)).unwrap(), 15);

    // 第 2 次 2gt 脉冲：从 (4,1,0) 拉回红石块到 (3,1,0)，灯灭
    sim.apply(SimCommand::ToggleLever {
        path: root(),
        pos: BlockPos::new(0, 1, 0),
    })
    .unwrap();
    sim.run_until_stable(30);
    assert_eq!(sim.get_block(&root(), BlockPos::new(3, 1, 0)).unwrap(), BlockState::RedstoneBlock);
    assert_eq!(sim.get_block(&root(), BlockPos::new(4, 1, 0)).unwrap(), BlockState::Air);
    assert_eq!(sim.read_signal(&root(), BlockPos::new(5, 1, 0)).unwrap(), 0);

    // 第 3 次 2gt 脉冲：再次吐出到 (4,1,0)，灯亮
    sim.apply(SimCommand::ToggleLever {
        path: root(),
        pos: BlockPos::new(0, 1, 0),
    })
    .unwrap();
    sim.run_until_stable(30);
    assert_eq!(sim.get_block(&root(), BlockPos::new(4, 1, 0)).unwrap(), BlockState::RedstoneBlock);
    assert_eq!(sim.read_signal(&root(), BlockPos::new(5, 1, 0)).unwrap(), 15);
}

#[test]
fn slime_honey_non_sticking_rails_and_glazed_terracotta() {
    // 平行双轨 + 釉面陶瓦验证：
    // - 粘液轨道 z=0: 粘性活塞(0,1,0) 推粘液块(1,1,0)，粘液块顶部粘着石头(1,2,0)
    // - 蜂蜜轨道 z=1: 紧贴粘液块旁放蜂蜜块(1,1,1)（互不粘连！推进 z=0 时 z=1 蜂蜜块纹丝不动！）
    // - 釉面陶瓦 z=-1: 紧贴粘液块北侧放釉面陶瓦(1,1,-1)（不粘连！）
    // - 釉面陶瓦直推测试 z=5: 粘性活塞(0,1,5) 推釉面陶瓦(1,1,5) 能推出到 (2,1,5)，断电不拉回！
    let project = WorldBuilder::new()
        .set(-1, 1, 0, BlockState::lever(AttachFace::Floor, HorizontalDir::East, false))
        .set(0, 1, 0, BlockState::piston(true, Dir::East))
        .set(1, 1, 0, BlockState::Slime)
        .set(1, 2, 0, BlockState::Solid) // 被粘液块黏着一起移动
        .set(1, 1, 1, BlockState::Honey) // 与粘液块相邻但不粘连
        .set(1, 1, -1, BlockState::GlazedTerracotta { facing: HorizontalDir::North }) // 不粘连
        // 釉面陶瓦只推不拉
        .set(-1, 1, 5, BlockState::lever(AttachFace::Floor, HorizontalDir::East, false))
        .set(0, 1, 5, BlockState::piston(true, Dir::East))
        .set(1, 1, 5, BlockState::GlazedTerracotta { facing: HorizontalDir::North })
        .into_project();

    let mut sim = Simulation::from_project(&project);
    sim.apply(SimCommand::ToggleLever {
        path: root(),
        pos: BlockPos::new(-1, 1, 0),
    })
    .unwrap();
    sim.apply(SimCommand::ToggleLever {
        path: root(),
        pos: BlockPos::new(-1, 1, 5),
    })
    .unwrap();
    sim.run_until_stable(20);

    // 粘液块与其顶部石头同时推进到 x=2
    assert_eq!(sim.get_block(&root(), BlockPos::new(2, 1, 0)).unwrap(), BlockState::Slime);
    assert_eq!(sim.get_block(&root(), BlockPos::new(2, 2, 0)).unwrap(), BlockState::Solid);
    // 相邻蜂蜜块与釉面陶瓦原地不动
    assert_eq!(sim.get_block(&root(), BlockPos::new(1, 1, 1)).unwrap(), BlockState::Honey);
    assert_eq!(
        sim.get_block(&root(), BlockPos::new(1, 1, -1)).unwrap(),
        BlockState::GlazedTerracotta { facing: HorizontalDir::North }
    );
    // 釉面陶瓦被直接推进到 x=2
    assert_eq!(
        sim.get_block(&root(), BlockPos::new(2, 1, 5)).unwrap(),
        BlockState::GlazedTerracotta { facing: HorizontalDir::North }
    );

    // 断电收回：粘液块把顶部石头一起拉回 x=1；釉面陶瓦留在 x=2 不被拉回
    sim.apply(SimCommand::ToggleLever {
        path: root(),
        pos: BlockPos::new(-1, 1, 0),
    })
    .unwrap();
    sim.apply(SimCommand::ToggleLever {
        path: root(),
        pos: BlockPos::new(-1, 1, 5),
    })
    .unwrap();
    sim.run_until_stable(20);

    assert_eq!(sim.get_block(&root(), BlockPos::new(1, 1, 0)).unwrap(), BlockState::Slime);
    assert_eq!(sim.get_block(&root(), BlockPos::new(1, 2, 0)).unwrap(), BlockState::Solid);
    assert_eq!(sim.get_block(&root(), BlockPos::new(2, 2, 0)).unwrap(), BlockState::Air);
    assert_eq!(
        sim.get_block(&root(), BlockPos::new(2, 1, 5)).unwrap(),
        BlockState::GlazedTerracotta { facing: HorizontalDir::North }
    );
}

#[test]
fn moved_observer_emits_landing_pulse() {
    // 活塞把侦测器从 (1,1,0) 推到 (2,1,0)，侦测器落地后自动发出 2gt 脉冲翻转紧邻铜灯 (3,1,0)
    let project = WorldBuilder::new()
        .set(-1, 1, 0, BlockState::lever(AttachFace::Floor, HorizontalDir::East, false))
        .set(0, 1, 0, BlockState::piston(false, Dir::East))
        .set(1, 1, 0, BlockState::observer(Dir::West)) // 背面朝东输出
        .set(3, 1, 0, BlockState::copper_bulb(false))
        .into_project();

    let mut sim = Simulation::from_project(&project);
    sim.apply(SimCommand::ToggleLever {
        path: root(),
        pos: BlockPos::new(-1, 1, 0),
    })
    .unwrap();
    sim.run_until_stable(30);

    assert_eq!(
        sim.get_block(&root(), BlockPos::new(2, 1, 0)).unwrap(),
        BlockState::observer(Dir::West)
    );
    assert_eq!(
        sim.read_signal(&root(), BlockPos::new(3, 1, 0)).unwrap(),
        15,
        "landed observer should pulse and toggle the copper bulb"
    );
}
