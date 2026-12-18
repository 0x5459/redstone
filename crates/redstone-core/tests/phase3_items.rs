use redstone_core::{
    AttachFace, BlockPos, BlockState, ComparatorMode, Dir, DropperMode, HorizontalDir, HopperDir,
    InstancePath, Inventory, ItemStack, ItemType, PlateKind, ProbeTarget, SimCommand,
    Simulation, StableOutcome, WorldBuilder, WorldRules,
};

fn root() -> InstancePath {
    InstancePath::root()
}

#[test]
fn hopper_chain_8gt_cooldown_conservation_is_direction_independent() {
    // 验证向东 (+X) 与向西 (-X) 两条 3 级漏斗链传输 1 个物品耗时严格一致（不因坐标遍历序瞬移）
    let diamond = ItemType::stackable_64("minecraft:diamond");
    let mut start_inv = Inventory::hopper();
    start_inv.slots[0] = Some(ItemStack::new(diamond.clone(), 1));

    let project = WorldBuilder::new()
        // 东向链：x=0 -> x=1 -> x=2 -> chest(3)
        .set(0, 1, 0, BlockState::Hopper { facing: HopperDir::East, enabled: true })
        .inventory(0, 1, 0, start_inv.clone())
        .set(1, 1, 0, BlockState::Hopper { facing: HopperDir::East, enabled: true })
        .set(2, 1, 0, BlockState::Hopper { facing: HopperDir::East, enabled: true })
        .set(3, 1, 0, BlockState::Chest { facing: HorizontalDir::North })
        // 西向链：x=3 -> x=2 -> x=1 -> chest(0) (位于 z=3 隔离)
        .set(3, 1, 3, BlockState::Hopper { facing: HopperDir::West, enabled: true })
        .inventory(3, 1, 3, start_inv)
        .set(2, 1, 3, BlockState::Hopper { facing: HopperDir::West, enabled: true })
        .set(1, 1, 3, BlockState::Hopper { facing: HopperDir::West, enabled: true })
        .set(0, 1, 3, BlockState::Chest { facing: HorizontalDir::North })
        .into_project();

    let mut sim = Simulation::from_project(&project);
    let east_chest = BlockPos::new(3, 1, 0);
    let west_chest = BlockPos::new(0, 1, 3);

    // 第 1 刻从首漏斗发出，之后每级隔 8 gt：1 + 8 + 8 = 17 刻精准到达两端的终点箱子
    sim.step(16);
    assert_eq!(sim.get_inventory(&root(), east_chest).unwrap().unwrap().total_items(), 0);
    assert_eq!(sim.get_inventory(&root(), west_chest).unwrap().unwrap().total_items(), 0);

    sim.step(1);
    assert_eq!(sim.get_inventory(&root(), east_chest).unwrap().unwrap().total_items(), 1);
    assert_eq!(sim.get_inventory(&root(), west_chest).unwrap().unwrap().total_items(), 1);
}

#[test]
fn etho_hopper_clock_oscillates_redstone_block_periodically() {
    // 经典 Etho 漏斗时钟（机械活塞 + 漏斗 + 比较器三合一联调！）：
    // - 两个对顶漏斗：H0(1,1,0, East) <-> H1(2,1,0, West)
    // - 红石块位于 (1,1,1) 或 (2,1,1)，锁住紧邻的其中一个漏斗！
    // - 比较器 C0(0,1,0, West) 读 H0，驱动实心块 (-1,1,0) 顶粉 (-1,2,0) 驱动粘性活塞 P0(0,1,1, East)？
    //   标准紧凑布局（全部在 y=1，超清晰）：
    //   - H0(2,1,0, East) <-> H1(3,1,0, West)
    //   - 比较器 C0(1,1,0, West) 读 H0 -> 实心块 (0,1,0) -> 粉 (0,1,1) -> 粘性活塞 P0(1,1,1, East)
    //   - 比较器 C1(4,1,0, East) 读 H1 -> 实心块 (5,1,0) -> 粉 (5,1,1) -> 粘性活塞 P1(4,1,1, West)
    //   - 红石块初始位于 (2,1,1)（紧贴 H0，锁住 H0；此时 H1 解锁，把物品全送进 H0；
    //     当 H1 清空后 C1=0 -> P1 断电收回 -> 此时 H0 有物品 C0=15 -> P0 伸出把红石块推到 (3,1,1) 锁住 H1，
    //     H0 解锁把物品全部送回 H1，周而复始！）
    let stone = ItemType::stackable_64("minecraft:stone");
    let mut h1_inv = Inventory::hopper();
    h1_inv.slots[0] = Some(ItemStack::new(stone, 4)); // 4 物品 => 半周期 ~32gt

    let project = WorldBuilder::new()
        .floor_solid(-1, 6, 0, -1, 3)
        .set(2, 1, 0, BlockState::Hopper { facing: HopperDir::East, enabled: true })
        .set(3, 1, 0, BlockState::Hopper { facing: HopperDir::West, enabled: true })
        .inventory(3, 1, 0, h1_inv)
        // 左侧比较器 -> 实心块 -> 红石粉 -> 粘性活塞 P0
        .set(1, 1, 0, BlockState::comparator(HorizontalDir::West, ComparatorMode::Compare))
        .set(0, 1, 0, BlockState::Solid)
        .set(0, 1, 1, BlockState::wire())
        .set(1, 1, 1, BlockState::piston(true, Dir::East))
        // 右侧比较器 -> 实心块 -> 红石粉 -> 粘性活塞 P1
        .set(4, 1, 0, BlockState::comparator(HorizontalDir::East, ComparatorMode::Compare))
        .set(5, 1, 0, BlockState::Solid)
        .set(5, 1, 1, BlockState::wire())
        .set(4, 1, 1, BlockState::piston(true, Dir::West))
        // 红石块起始在 (2,1,1) 锁住 H0
        .set(2, 1, 1, BlockState::RedstoneBlock)
        .into_project();

    let mut sim = Simulation::from_project(&project);
    let rb_probe = sim.add_probe(
        "rb_right",
        ProbeTarget::BlockPower {
            path: root(),
            pos: BlockPos::new(3, 1, 1),
        },
    );

    // 跑 220 gt：红石块应在 (2,1,1) 与 (3,1,1) 间多次来回切换
    let rep = sim.run_until_stable(220);
    assert_eq!(
        rep.outcome,
        StableOutcome::MaxTicksReached { ticks_executed: 220 },
        "Etho clock should keep oscillating indefinitely"
    );

    let transitions = sim.probe(rb_probe).unwrap().samples.len();
    assert!(
        transitions >= 5,
        "expected at least 5 state transitions on Etho clock redstone block, got {transitions}: {:?}",
        sim.probe(rb_probe).unwrap().samples
    );
}

#[test]
fn dropper_vertical_item_elevator_and_air_drop_onto_pressure_plate() {
    let iron = ItemType::stackable_64("minecraft:iron_ingot");
    let mut bottom_inv = Inventory::dropper();
    bottom_inv.slots[0] = Some(ItemStack::new(iron.clone(), 2));

    // 1. 垂直 3 级投掷器电梯 + 顶层箱子：
    //    D0(1,1,0, Up) -> D1(1,2,0, Up) -> D2(1,3,0, Up) -> Chest(1,4,0)
    //    左侧独立触发拉杆：L0(0,1,0), L1(0,2,0), L2(0,3,0)（中间留空避免串扰，分别用按钮/中继器触发）
    let elevator = WorldBuilder::new()
        .floor_solid(-2, 3, 0, -1, 1)
        .set(1, 1, 0, BlockState::Dropper { facing: Dir::Up, triggered: false })
        .inventory(1, 1, 0, bottom_inv)
        .set(1, 2, 0, BlockState::Dropper { facing: Dir::Up, triggered: false })
        .set(1, 3, 0, BlockState::Dropper { facing: Dir::Up, triggered: false })
        .set(1, 4, 0, BlockState::Chest { facing: HorizontalDir::North })
        .set(0, 1, 0, BlockState::lever(AttachFace::Floor, HorizontalDir::East, false))
        .set(0, 2, 0, BlockState::Solid)
        .set(-1, 2, 0, BlockState::lever(AttachFace::Wall, HorizontalDir::West, false))
        .set(2, 3, 0, BlockState::Solid)
        .set(3, 3, 0, BlockState::lever(AttachFace::Wall, HorizontalDir::East, false))
        .into_project_with_rules(WorldRules {
            dropper_mode: DropperMode::FirstNonEmpty,
            ..WorldRules::default()
        });

    let mut sim = Simulation::from_project(&elevator);
    // 依次脉冲 L0 -> L1 -> L2 把 1 个铁锭从 D0 运到顶层箱子 (1,4,0)
    for lever_pos in [
        BlockPos::new(0, 1, 0),
        BlockPos::new(-1, 2, 0),
        BlockPos::new(3, 3, 0),
    ] {
        sim.apply(SimCommand::ToggleLever {
            path: root(),
            pos: lever_pos,
        })
        .unwrap();
        sim.run_until_stable(10);
        sim.apply(SimCommand::ToggleLever {
            path: root(),
            pos: lever_pos,
        })
        .unwrap();
        sim.run_until_stable(10);
    }
    assert_eq!(
        sim.get_inventory(&root(), BlockPos::new(1, 4, 0))
            .unwrap()
            .unwrap()
            .total_items(),
        1
    );

    // 2. 投掷器朝空气吐物 -> 掉落 2 格到木压力板上点亮红石灯（验证压力板触发与掉落物重力）
    let mut d_inv = Inventory::dropper();
    d_inv.slots[0] = Some(ItemStack::new(iron.clone(), 1));
    let plate_project = WorldBuilder::new()
        .floor_solid(0, 4, 0, 0, 1)
        .set(0, 4, 0, BlockState::lever(AttachFace::Wall, HorizontalDir::West, false))
        .set(1, 4, 0, BlockState::Dropper { facing: Dir::East, triggered: false })
        .inventory(1, 4, 0, d_inv)
        // x=2, y=4 为空气，物品垂直落下至 y=2 的木压力板（底部 y=1 为实心块）
        .set(2, 1, 0, BlockState::Solid)
        .set(2, 2, 0, BlockState::PressurePlate { kind: PlateKind::Wood, power: 0 })
        .set(3, 2, 0, BlockState::lamp(false))
        .into_project();

    let mut psim = Simulation::from_project(&plate_project);
    psim.apply(SimCommand::ToggleLever {
        path: root(),
        pos: BlockPos::new(0, 4, 0),
    })
    .unwrap();
    psim.step(8);
    assert_eq!(psim.dropped_item_total(&root(), BlockPos::new(2, 2, 0)).unwrap(), 1);
    assert_eq!(psim.read_signal(&root(), BlockPos::new(2, 2, 0)).unwrap(), 15);
    assert_eq!(psim.read_signal(&root(), BlockPos::new(3, 2, 0)).unwrap(), 15);

    // 3. 掉落物垂直落到被锁漏斗上方空气格 -> 解锁漏斗后自动吸取入库
    let mut h_drop_inv = Inventory::dropper();
    h_drop_inv.slots[0] = Some(ItemStack::new(iron, 1));
    let hopper_suck_project = WorldBuilder::new()
        .floor_solid(0, 4, 0, 0, 2)
        .set(0, 4, 0, BlockState::lever(AttachFace::Wall, HorizontalDir::West, false))
        .set(1, 4, 0, BlockState::Dropper { facing: Dir::East, triggered: false })
        .inventory(1, 4, 0, h_drop_inv)
        .set(2, 1, 0, BlockState::Hopper { facing: HopperDir::Down, enabled: false })
        .set(2, 1, 1, BlockState::lever(AttachFace::Floor, HorizontalDir::North, true))
        .into_project();

    let mut hsim = Simulation::from_project(&hopper_suck_project);
    hsim.apply(SimCommand::ToggleLever {
        path: root(),
        pos: BlockPos::new(0, 4, 0),
    })
    .unwrap();
    hsim.step(8);
    assert_eq!(hsim.dropped_item_total(&root(), BlockPos::new(2, 2, 0)).unwrap(), 1);
    assert_eq!(
        hsim.get_inventory(&root(), BlockPos::new(2, 1, 0))
            .unwrap()
            .unwrap()
            .total_items(),
        0
    );

    // 解锁漏斗，吸走上方掉落物
    hsim.apply(SimCommand::ToggleLever {
        path: root(),
        pos: BlockPos::new(2, 1, 1),
    })
    .unwrap();
    hsim.run_until_stable(20);
    assert_eq!(hsim.dropped_item_total(&root(), BlockPos::new(2, 2, 0)).unwrap(), 0);
    assert_eq!(
        hsim.get_inventory(&root(), BlockPos::new(2, 1, 0))
            .unwrap()
            .unwrap()
            .total_items(),
        1
    );
}

#[test]
fn impulsesv_item_sorter_separates_diamonds_from_cobble() {
    // 经典 ImpulseSV 物品分类机切片（完整还原红石满度阈值 45 -> 46 触发解锁！）：
    // - 顶层输入流（y=4）：
    //   InputChest(0,4,0) -> TransportHopper(1,4,0, East) -> OverflowChest(2,4,0)
    //   （输入箱在 TransportHopper 上方？直接用 TransportHopper(0,4,0, East) -> (1,4,0, East) -> OverflowChest(2,4,0)，
    //     在 (1,4,0) 正下方放 FilterHopper(1,3,0, North 指向非容器) 即可自动下拉匹配钻石！）
    // - 过滤漏斗 FilterHopper(1,3,0, North)：预设 [41 钻石, 1 占位A, 1 占位B, 1 占位C, 1 占位D] = 45 件 => 比较器信号 = 2！
    //   当额外吸入 1 颗钻石变为 46 件：floor(46/320 * 14) + 1 = floor(2.0125) + 1 = 3！
    // - 信号读出与解锁回路（沿 +Z 展开）：
    //   Comparator(1,3,1, South) 读 FilterHopper(1,3,0) ->
    //   Wire(1,3,2) [强 2/3] -> Wire(1,3,3) [强 1/2] -> Wire(1,3,4) [强 0/1！45件时=0，46件时=1！] ->
    //   Solid(1,2,4) 被 (1,3,4) 弱充能 -> Repeater(1,2,3, North) -> Solid(1,2,2) ->
    //   壁挂解锁火把(1,2,1, North 附着于 (1,2,2)) 平时亮着锁住下方的 OutputHopper(1,2,0, East) ->
    //   一旦钻石进到 46 件，火把熄灭，OutputHopper(1,2,0) 解锁抽走多余的 1 颗钻石送进 SortedChest(2,2,0)！
    let diamond = ItemType::stackable_64("minecraft:diamond");
    let cobble = ItemType::stackable_64("minecraft:cobblestone");

    let mut filter_inv = Inventory::hopper();
    filter_inv.slots[0] = Some(ItemStack::new(diamond.clone(), 41));
    filter_inv.slots[1] = Some(ItemStack::new(ItemType::stackable_64("filler:a"), 1));
    filter_inv.slots[2] = Some(ItemStack::new(ItemType::stackable_64("filler:b"), 1));
    filter_inv.slots[3] = Some(ItemStack::new(ItemType::stackable_64("filler:c"), 1));
    filter_inv.slots[4] = Some(ItemStack::new(ItemType::stackable_64("filler:d"), 1));
    assert_eq!(filter_inv.comparator_signal(), 2);

    let mut input_chest_inv = Inventory::chest();
    input_chest_inv.slots[0] = Some(ItemStack::new(diamond.clone(), 5));
    input_chest_inv.slots[1] = Some(ItemStack::new(cobble.clone(), 5));
    input_chest_inv.slots[2] = Some(ItemStack::new(diamond.clone(), 3));

    let project = WorldBuilder::new()
        .floor_solid(0, 4, 0, 0, 5)
        // 顶层物品输送线（y=4..5）：InputChest(0,5,0) -> H_in(0,4,0, East) -> H_pass(1,4,0, East) -> OverflowChest(2,4,0)
        .set(0, 5, 0, BlockState::Chest { facing: HorizontalDir::North })
        .inventory(0, 5, 0, input_chest_inv)
        .set(0, 4, 0, BlockState::Hopper { facing: HopperDir::East, enabled: true })
        .set(1, 4, 0, BlockState::Hopper { facing: HopperDir::East, enabled: true })
        .set(2, 4, 0, BlockState::Chest { facing: HorizontalDir::North })
        // 过滤漏斗 (1,3,0, North 指向空) + 下方输出漏斗 (1,2,0, East) -> SortedChest(2,2,0)
        .set(1, 3, 0, BlockState::Hopper { facing: HopperDir::North, enabled: true })
        .inventory(1, 3, 0, filter_inv)
        .set(1, 2, 0, BlockState::Hopper { facing: HopperDir::East, enabled: true })
        .set(2, 2, 0, BlockState::Chest { facing: HorizontalDir::North })
        // 经典 ImpulseSV 3 层立面结构：
        // y=1：壁挂火把 (1,1,1, North) 附着在 (1,1,2) 实心块，强充能上方 (1,2,1) 实心块以锁住 (1,2,0) 输出漏斗；
        //      中继器 (1,1,3, North) 由 (1,1,4) 实心块（受上方第 3 格阈值红石粉 (1,2,4) 软充能）驱动！
        .set(1, 1, 1, BlockState::torch_wall(HorizontalDir::North, true))
        .set(1, 1, 2, BlockState::Solid)
        .set(1, 1, 3, BlockState::repeater(HorizontalDir::North, 1))
        .set(1, 1, 4, BlockState::Solid)
        // y=2：支撑层实心块 (1,2,1..=3) 与下降的第 3 格阈值粉 (1,2,4)（45 件=0，46 件=1！）
        .set(1, 2, 1, BlockState::Solid)
        .set(1, 2, 2, BlockState::Solid)
        .set(1, 2, 3, BlockState::Solid)
        .set(1, 2, 4, BlockState::wire())
        // y=3：比较器 (1,3,1, South) 读过滤漏斗 -> 第 1、2 格红石粉 (1,3,2..=3)
        .set(1, 3, 1, BlockState::comparator(HorizontalDir::South, ComparatorMode::Compare))
        .set(1, 3, 2, BlockState::wire())
        .set(1, 3, 3, BlockState::wire())
        .into_project();

    let mut sim = Simulation::from_project(&project);
    let rep = sim.run_until_stable(600);
    assert!(
        matches!(rep.outcome, StableOutcome::Stabilized { .. }),
        "item sorter should stabilize after sorting all items, got {:?}",
        rep.outcome
    );

    let sorted = sim.get_inventory(&root(), BlockPos::new(2, 2, 0)).unwrap().unwrap();
    let output_hopper = sim.get_inventory(&root(), BlockPos::new(1, 2, 0)).unwrap().unwrap();
    let overflow = sim.get_inventory(&root(), BlockPos::new(2, 4, 0)).unwrap().unwrap();
    let filter_after = sim.get_inventory(&root(), BlockPos::new(1, 3, 0)).unwrap().unwrap();

    // 原版 ImpulseSV 精确时序特性：重新锁存回路 (6gt) 快于漏斗冷却 (8gt)，
    // 故最后 1 颗已分拣钻石暂留在重新锁定的下方输出漏斗内，其余 7 颗进入钻石箱，合计精确 8 颗钻石！
    assert_eq!(sorted.total_items(), 7, "sorted chest contents: {:?}", sorted.slots);
    assert_eq!(sorted.slots[0].as_ref().unwrap().item, diamond);
    assert_eq!(output_hopper.total_items(), 1, "output hopper buffer: {:?}", output_hopper.slots);
    assert_eq!(output_hopper.slots[0].as_ref().unwrap().item, diamond);
    assert_eq!(overflow.total_items(), 5, "overflow chest contents: {:?}", overflow.slots);
    assert_eq!(overflow.slots[0].as_ref().unwrap().item, cobble);
    assert_eq!(filter_after.total_items(), 45, "filter hopper should retain 41 diamonds + 4 fillers");
    assert_eq!(filter_after.slots[0].as_ref().unwrap().count, 41);
}
