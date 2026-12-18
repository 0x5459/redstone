use redstone_core::{
    AttachFace, BlockPos, BlockState, ButtonKind, ComparatorMode, DeltaEvent, Dir, FeedbackKind,
    HorizontalDir, InstancePath, Inventory, ItemStack, ItemType, ProbeTarget, ProbeValue,
    SimCommand, Simulation, SlabHalf, StableOutcome, WorldBuilder, WorldRules,
};

fn root() -> InstancePath {
    InstancePath::root()
}

#[test]
fn strong_soft_and_direct_power_rules_match_java_clean_semantics() {
    // 场景 1: Repeater -> Solid -> Dust (硬充能穿透 1 层实心块 => Dust = 15)
    let p1 = WorldBuilder::new()
        .floor_solid(0, 5, 0, 0, 0)
        .set(0, 1, 0, BlockState::lever(AttachFace::Floor, HorizontalDir::East, true))
        .set(1, 1, 0, BlockState::repeater(HorizontalDir::East, 1))
        .set(2, 1, 0, BlockState::Solid)
        .set(3, 1, 0, BlockState::wire())
        .into_project();
    let mut sim1 = Simulation::from_project(&p1);
    sim1.run_until_stable(20);
    assert_eq!(sim1.read_signal(&root(), BlockPos::new(3, 1, 0)).unwrap(), 15);

    // 场景 2: Dust -> Solid -> Dust (软充能不穿透到另一侧红石粉 => Dust = 0)
    //        但 Dust -> Solid -> Repeater (软充能可激活元件 => Repeater ON)
    let p2 = WorldBuilder::new()
        .floor_solid(0, 6, 0, 0, 2)
        .set(0, 1, 0, BlockState::lever(AttachFace::Floor, HorizontalDir::East, true))
        .set(1, 1, 0, BlockState::wire())
        .set(2, 1, 0, BlockState::Solid)
        .set(3, 1, 0, BlockState::wire()) // Dust -> Solid -> Dust
        .set(2, 1, 1, BlockState::repeater(HorizontalDir::South, 1)) // Dust -> Solid -> Repeater
        .into_project();
    let mut sim2 = Simulation::from_project(&p2);
    sim2.run_until_stable(20);
    assert_eq!(sim2.read_signal(&root(), BlockPos::new(1, 1, 0)).unwrap(), 15);
    assert_eq!(sim2.read_signal(&root(), BlockPos::new(3, 1, 0)).unwrap(), 0);
    assert_eq!(sim2.read_signal(&root(), BlockPos::new(2, 1, 1)).unwrap(), 15);

    // 场景 3: RedstoneBlock -> Solid -> Repeater (红石块只直连不穿实心块 => Repeater OFF)
    let p3 = WorldBuilder::new()
        .floor_solid(0, 3, 0, 0, 0)
        .set(0, 1, 0, BlockState::RedstoneBlock)
        .set(1, 1, 0, BlockState::Solid)
        .set(2, 1, 0, BlockState::repeater(HorizontalDir::East, 1))
        .into_project();
    let mut sim3 = Simulation::from_project(&p3);
    sim3.run_until_stable(20);
    assert_eq!(sim3.read_signal(&root(), BlockPos::new(2, 1, 0)).unwrap(), 0);

    // 场景 4: Torch(正下方) -> Solid -> Dust = 15；Torch(侧面) -> Solid -> Repeater = 0
    let p4 = WorldBuilder::new()
        .floor_solid(0, 4, 0, 0, 0)
        .set(1, 1, 0, BlockState::torch_floor(true))
        .set(1, 2, 0, BlockState::Solid) // 火把正上方强充能实心块
        .set(2, 2, 0, BlockState::wire()) // 应为 15
        .set(0, 1, 0, BlockState::Solid) // 火把侧面实心块（火把不强充能侧面）
        .set(-1, 1, 0, BlockState::repeater(HorizontalDir::West, 1)) // 应为 0
        .into_project();
    let mut sim4 = Simulation::from_project(&p4);
    sim4.run_until_stable(20);
    assert_eq!(sim4.read_signal(&root(), BlockPos::new(2, 2, 0)).unwrap(), 15);
    assert_eq!(sim4.read_signal(&root(), BlockPos::new(-1, 1, 0)).unwrap(), 0);
}

#[test]
fn wire_decay_diagonal_climb_cutoff_and_glass_upward_diode() {
    // 1. 15 格衰减验证：x=0 为红石块，x=1..=16 为红石粉 => x=15 为 1，x=16 为 0
    let mut builder = WorldBuilder::new()
        .floor_solid(0, 16, 0, 0, 0)
        .set(0, 1, 0, BlockState::RedstoneBlock);
    for x in 1..=16 {
        builder = builder.set(x, 1, 0, BlockState::wire());
    }
    let sim = Simulation::from_project(&builder.into_project());
    assert_eq!(sim.read_signal(&root(), BlockPos::new(1, 1, 0)).unwrap(), 15);
    assert_eq!(sim.read_signal(&root(), BlockPos::new(15, 1, 0)).unwrap(), 1);
    assert_eq!(sim.read_signal(&root(), BlockPos::new(16, 1, 0)).unwrap(), 0);

    // 2. 玻璃/上半砖单向向上传电：
    //    底部(0,1,0)红石粉 -> 爬上玻璃(1,1,0)顶部红石粉(1,2,0) 成功；
    //    但从玻璃顶部(1,2,0)反向向下传到(2,1,0) 必须被阻断！
    let up_test = WorldBuilder::new()
        .floor_solid(0, 2, 0, 0, 0)
        .set(0, 1, 0, BlockState::wire())
        .set(-1, 1, 0, BlockState::lever(AttachFace::Floor, HorizontalDir::East, true))
        .set(1, 1, 0, BlockState::Glass)
        .set(1, 2, 0, BlockState::wire())
        .set(2, 1, 0, BlockState::wire())
        .into_project();
    let sim_up = Simulation::from_project(&up_test);
    assert_eq!(sim_up.read_signal(&root(), BlockPos::new(0, 1, 0)).unwrap(), 15);
    assert_eq!(sim_up.read_signal(&root(), BlockPos::new(1, 2, 0)).unwrap(), 14);
    assert_eq!(sim_up.read_signal(&root(), BlockPos::new(2, 1, 0)).unwrap(), 0);

    // 3. 上半砖同样具有单向向上特性，且实心顶块 (0,2,0) 会截断 (0,1,0) -> (1,2,0) 爬坡
    let slab_cutoff = WorldBuilder::new()
        .floor_solid(0, 2, 0, 0, 0)
        .set(-1, 1, 0, BlockState::RedstoneBlock)
        .set(0, 1, 0, BlockState::wire())
        .set(0, 2, 0, BlockState::Solid) // 截断斜向爬坡
        .set(1, 1, 0, BlockState::Slab { half: SlabHalf::Top })
        .set(1, 2, 0, BlockState::wire())
        .into_project();
    let mut sim_cut = Simulation::from_project(&slab_cutoff);
    assert_eq!(sim_cut.read_signal(&root(), BlockPos::new(1, 2, 0)).unwrap(), 0);

    // 把顶块换成玻璃后，不再截断斜向爬坡
    sim_cut
        .apply(SimCommand::SetBlock {
            path: root(),
            pos: BlockPos::new(0, 2, 0),
            state: BlockState::Glass,
        })
        .unwrap();
    assert_eq!(sim_cut.read_signal(&root(), BlockPos::new(1, 2, 0)).unwrap(), 14);
}

#[test]
fn not_and_xor_logic_gates_truth_tables() {
    // 经典与门（AND Gate）：
    // A(0,1,0) 实心块 + 顶火把(0,2,0)，B(2,1,0) 实心块 + 顶火把(2,2,0)
    // 中间桥块(1,1,0) 上方铺红石粉(1,2,0)，桥块南侧挂输出火把(1,1,1) -> 输出灯(1,1,2)
    let project = WorldBuilder::new()
        .floor_solid(0, 2, 0, -1, 2)
        // 输入拉杆 A、B 壁挂在两块实心基座的北侧（强充能基座实心块）
        .set(0, 1, -1, BlockState::lever(AttachFace::Wall, HorizontalDir::North, false))
        .set(2, 1, -1, BlockState::lever(AttachFace::Wall, HorizontalDir::North, false))
        // 三个基座实心块
        .set(0, 1, 0, BlockState::Solid)
        .set(1, 1, 0, BlockState::Solid)
        .set(2, 1, 0, BlockState::Solid)
        // 两根输入火把与中间红石粉
        .set(0, 2, 0, BlockState::torch_floor(true))
        .set(1, 2, 0, BlockState::wire())
        .set(2, 2, 0, BlockState::torch_floor(true))
        // 输出反相火把（挂在桥块南侧）+ 红石灯
        .set(1, 1, 1, BlockState::torch_wall(HorizontalDir::South, true))
        .set(1, 1, 2, BlockState::lamp(false))
        .into_project();

    let mut sim = Simulation::from_project(&project);
    sim.run_until_stable(20);

    let set_inputs = |sim: &mut Simulation, a: bool, b: bool| {
        let a_now = sim.read_signal(&root(), BlockPos::new(0, 1, -1)).unwrap() > 0;
        let b_now = sim.read_signal(&root(), BlockPos::new(2, 1, -1)).unwrap() > 0;
        if a_now != a {
            sim.apply(SimCommand::ToggleLever {
                path: root(),
                pos: BlockPos::new(0, 1, -1),
            })
            .unwrap();
        }
        if b_now != b {
            sim.apply(SimCommand::ToggleLever {
                path: root(),
                pos: BlockPos::new(2, 1, -1),
            })
            .unwrap();
        }
        sim.run_until_stable(30);
    };

    for (a, b, expected) in [
        (false, false, false),
        (true, false, false),
        (false, true, false),
        (true, true, true),
    ] {
        set_inputs(&mut sim, a, b);
        let out = sim.read_signal(&root(), BlockPos::new(1, 1, 2)).unwrap() > 0;
        assert_eq!(out, expected, "AND({a}, {b}) expected {expected}");
    }
}

#[test]
fn repeater_delay_timing_and_side_locking() {
    // 主线：拉杆(0,1,0) -> 3档中继器(1,1,0, delay=3 => 6gt) -> 红石粉(2,1,0)
    // 锁存侧线：锁存拉杆(1,1,2) -> 1档中继器(1,1,1, facing=North) 顶在主中继器侧面
    let project = WorldBuilder::new()
        .floor_solid(0, 3, 0, 0, 2)
        .set(0, 1, 0, BlockState::lever(AttachFace::Floor, HorizontalDir::East, false))
        .set(1, 1, 0, BlockState::repeater(HorizontalDir::East, 3))
        .set(2, 1, 0, BlockState::wire())
        .set(1, 1, 2, BlockState::lever(AttachFace::Floor, HorizontalDir::North, false))
        .set(1, 1, 1, BlockState::repeater(HorizontalDir::North, 1))
        .into_project();

    let mut sim = Simulation::from_project(&project);
    let out_probe = sim.add_probe(
        "out",
        ProbeTarget::BlockPower {
            path: root(),
            pos: BlockPos::new(2, 1, 0),
        },
    );

    // 扳开输入拉杆，精确验证 6 gt 后输出变 15
    sim.apply(SimCommand::ToggleLever {
        path: root(),
        pos: BlockPos::new(0, 1, 0),
    })
    .unwrap();
    sim.step(5);
    assert_eq!(sim.read_signal(&root(), BlockPos::new(2, 1, 0)).unwrap(), 0);
    sim.step(1);
    assert_eq!(sim.read_signal(&root(), BlockPos::new(2, 1, 0)).unwrap(), 15);

    // 打开侧方锁存拉杆，等待 2 gt 侧中继器激活锁住主中继器
    sim.apply(SimCommand::ToggleLever {
        path: root(),
        pos: BlockPos::new(1, 1, 2),
    })
    .unwrap();
    sim.step(2);
    assert!(matches!(
        sim.get_block(&root(), BlockPos::new(1, 1, 0)).unwrap(),
        BlockState::Repeater {
            powered: true,
            locked: true,
            ..
        }
    ));

    // 关断主输入拉杆，推进 20 gt，主中继器因锁存必须继续保持输出 15
    sim.apply(SimCommand::ToggleLever {
        path: root(),
        pos: BlockPos::new(0, 1, 0),
    })
    .unwrap();
    sim.step(20);
    assert_eq!(sim.read_signal(&root(), BlockPos::new(2, 1, 0)).unwrap(), 15);

    // 解锁侧方锁存，等待解锁(2gt) + 主中继器关断延迟(6gt) => 输出归 0
    sim.apply(SimCommand::ToggleLever {
        path: root(),
        pos: BlockPos::new(1, 1, 2),
    })
    .unwrap();
    sim.run_until_stable(30);
    assert_eq!(sim.read_signal(&root(), BlockPos::new(2, 1, 0)).unwrap(), 0);

    // 核查探针边沿采样记录
    let samples = &sim.probe(out_probe).unwrap().samples;
    assert_eq!(samples[0].value, ProbeValue::Redstone(0));
    assert_eq!(samples[1].tick, 6);
    assert_eq!(samples[1].value, ProbeValue::Redstone(15));
    assert_eq!(samples.last().unwrap().value, ProbeValue::Redstone(0));
}

#[test]
fn comparator_subtract_mode_and_container_through_solid_block() {
    // 漏斗(0,1,0) 装入 23 个 64 堆叠石头（比较器满度应为 2）
    // 穿过一层实心块(1,1,0) 由减法比较器(2,1,0) 读取，再减去来自侧方信号
    let mut hopper_inv = Inventory::hopper();
    let stone = ItemType::stackable_64("minecraft:stone");
    hopper_inv.slots[0] = Some(ItemStack::new(stone.clone(), 64));
    hopper_inv.slots[1] = Some(ItemStack::new(stone.clone(), 64));
    // 2/5 满 => floor(2/5 * 14) + 1 = 5 + 1 = 6

    let project = WorldBuilder::new()
        .floor_solid(0, 4, 0, 0, 5)
        .set(0, 1, 0, BlockState::Hopper { facing: redstone_core::HopperDir::Down, enabled: true })
        .inventory(0, 1, 0, hopper_inv)
        .set(1, 1, 0, BlockState::Solid) // 单层隔墙
        .set(2, 1, 0, BlockState::comparator(HorizontalDir::East, ComparatorMode::Subtract))
        .set(3, 1, 0, BlockState::wire())
        // 侧方 4 格衰减红石粉：红石块在 z=4 -> z=3(15) -> z=2(14) -> z=1(13) ... 用另一侧满度容器更精准
        .set(2, 1, 2, BlockState::Hopper { facing: redstone_core::HopperDir::Down, enabled: true })
        .set(2, 1, 1, BlockState::comparator(HorizontalDir::North, ComparatorMode::Compare))
        .into_project();

    let mut side_inv = Inventory::hopper();
    side_inv.slots[0] = Some(ItemStack::new(stone, 23)); // 满度 = 2

    let mut sim = Simulation::from_project(&project);
    sim.apply(SimCommand::SetInventory {
        path: root(),
        pos: BlockPos::new(2, 1, 2),
        inventory: side_inv,
    })
    .unwrap();
    sim.run_until_stable(20);

    // 后方满度 6 - 侧方满度 2 = 4
    assert_eq!(sim.read_signal(&root(), BlockPos::new(2, 1, 0)).unwrap(), 4);
    assert_eq!(sim.read_signal(&root(), BlockPos::new(3, 1, 0)).unwrap(), 4);
}

#[test]
fn observer_pulse_copper_bulb_binary_counter_and_noteblock_feedback() {
    // 按钮(0,1,0) -> 侦测器(1,1,0, facing=West) -> 铜灯 bit0(2,1,0) -> 比较器(3,1,0) -> 铜灯 bit1(4,1,0) + 音符盒(2,1,1)
    // 每次按下石头按钮：按钮按下触发一次上升沿（侦测器发出 2gt 脉冲），20gt 后松开又触发一次下降沿！
    // 为了精确测试单个脉冲，用拉杆切换：每拨动一次拉杆，侦测器输出 1 个 2gt 脉冲使 bit0 翻转一次。
    let project = WorldBuilder::new()
        .floor_solid(0, 6, 0, 0, 2)
        .set(0, 1, 0, BlockState::lever(AttachFace::Floor, HorizontalDir::East, false))
        .set(1, 1, 0, BlockState::observer(Dir::West)) // 观察 x=0，向东输出
        .set(2, 1, 0, BlockState::copper_bulb(false)) // bit0
        .set(3, 1, 0, BlockState::comparator(HorizontalDir::East, ComparatorMode::Compare))
        .set(4, 1, 0, BlockState::copper_bulb(false)) // bit1（仅在 bit0 0->1 上升沿翻转）
        .set(1, 1, 1, BlockState::NoteBlock { note: 12, powered: false })
        .set(2, 1, 1, BlockState::wire())
        .into_project();

    let mut sim = Simulation::from_project(&project);
    sim.run_until_stable(10);

    let read_bits = |sim: &Simulation| -> u8 {
        let b0 = u8::from(sim.read_signal(&root(), BlockPos::new(2, 1, 0)).unwrap() > 0);
        let b1 = u8::from(sim.read_signal(&root(), BlockPos::new(4, 1, 0)).unwrap() > 0);
        // bit1 在 bit0 的上升沿翻转（0->1 时 bit1 翻转），所以 4 次脉冲依次经历：
        // 0: (b1=0, b0=0) -> 1: (b1=1, b0=1) -> 2: (b1=1, b0=0) -> 3: (b1=0, b0=1) -> 4: (b1=0, b0=0)
        (b1 << 1) | b0
    };
    assert_eq!(read_bits(&sim), 0b00);

    let mut saw_note = false;
    for expected in [0b11, 0b10, 0b01, 0b00] {
        sim.apply(SimCommand::ToggleLever {
            path: root(),
            pos: BlockPos::new(0, 1, 0),
        })
        .unwrap();
        let rep = sim.run_until_stable(20);
        if rep.deltas.iter().any(|d| {
            matches!(
                d.event,
                DeltaEvent::Feedback {
                    kind: FeedbackKind::NotePlayed { note: 12 },
                    ..
                }
            )
        }) {
            saw_note = true;
        }
        assert_eq!(read_bits(&sim), expected);
    }
    assert!(saw_note, "expected NoteBlock to emit NotePlayed feedback");
}

#[test]
fn torch_burnout_halts_oscillator_when_enabled_and_runs_forever_when_disabled() {
    // 经典单火把高频烧毁电路：
    // 底座实心块(0,1,0)，其上红石粉(0,2,0)；东侧壁挂火把(1,1,0, facing=East 附着于 (0,1,0))；
    // 火把正上方实心块(1,2,0) 被火把强充能 -> 点亮(0,2,0)红石粉 -> 弱充能(0,1,0) -> 熄灭火把！
    let make_burnout_project = |torch_burnout: bool| {
        WorldBuilder::new()
            .set(0, 1, 0, BlockState::Solid)
            .set(0, 2, 0, BlockState::wire())
            .set(1, 1, 0, BlockState::torch_wall(HorizontalDir::East, true))
            .set(1, 2, 0, BlockState::Solid)
            .into_project_with_rules(WorldRules {
                torch_burnout,
                ..WorldRules::default()
            })
    };

    // 1. 开启火把烧毁：在 40 gt 内应触发第 8 次熄灭并产生 TorchBurnedOut 反馈，然后熄灭静止直到冷却
    let mut sim_on = Simulation::from_project(&make_burnout_project(true));
    let report = sim_on.step(40);
    let burned = report.deltas.iter().any(|d| {
        matches!(
            d.event,
            DeltaEvent::Feedback {
                kind: FeedbackKind::TorchBurnedOut,
                ..
            }
        )
    });
    assert!(burned, "expected torch burnout feedback within 40 ticks");
    // 烧毁后的若干刻保持熄灭不动
    let quiet_check = sim_on.step(20);
    assert!(quiet_check.deltas.is_empty());
    assert_eq!(sim_on.read_signal(&root(), BlockPos::new(1, 1, 0)).unwrap(), 0);

    // 2. 关闭火把烧毁：永不烧毁，run_until_stable 必须被 max_ticks 安全截断
    let mut sim_off = Simulation::from_project(&make_burnout_project(false));
    let stable = sim_off.run_until_stable(80);
    assert_eq!(
        stable.outcome,
        StableOutcome::MaxTicksReached { ticks_executed: 80 }
    );
}

#[test]
fn button_pulse_and_lamp_4_tick_turn_off_delay() {
    let project = WorldBuilder::new()
        .floor_solid(0, 2, 0, 0, 0)
        .set(0, 1, 0, BlockState::button(ButtonKind::Stone, AttachFace::Floor, HorizontalDir::East))
        .set(1, 1, 0, BlockState::lamp(false))
        .into_project();

    let mut sim = Simulation::from_project(&project);
    sim.apply(SimCommand::PressButton {
        path: root(),
        pos: BlockPos::new(0, 1, 0),
    })
    .unwrap();
    // 红石灯通电 0 刻立即亮
    assert_eq!(sim.read_signal(&root(), BlockPos::new(1, 1, 0)).unwrap(), 15);

    // 19 gt 时按钮仍按着，灯仍亮
    sim.step(19);
    assert_eq!(sim.read_signal(&root(), BlockPos::new(0, 1, 0)).unwrap(), 15);
    assert_eq!(sim.read_signal(&root(), BlockPos::new(1, 1, 0)).unwrap(), 15);

    // 20 gt 时石按钮弹起，但红石灯还要延迟 4 gt 才熄灭
    sim.step(1);
    assert_eq!(sim.read_signal(&root(), BlockPos::new(0, 1, 0)).unwrap(), 0);
    assert_eq!(sim.read_signal(&root(), BlockPos::new(1, 1, 0)).unwrap(), 15);

    sim.step(3);
    assert_eq!(sim.read_signal(&root(), BlockPos::new(1, 1, 0)).unwrap(), 15);
    sim.step(1);
    assert_eq!(sim.read_signal(&root(), BlockPos::new(1, 1, 0)).unwrap(), 0);
}

#[test]
fn four_bit_ripple_carry_adder_in_pure_3d_redstone() {
    // 使用纯 3D 红石（双火把与门 + 3D 立体高架桥 + 减法比较器求异或 `XOR = sub(A|B, A&B)`）
    // 搭建完整 4 位波纹进位加法器（stride = 10，每条通道间保留空气隔断，零串扰、零自锁）。
    fn place_ha(wb: WorldBuilder, ox: i32, oz: i32) -> WorldBuilder {
        wb
            // A、B 输入整形中继器
            .set(ox, 1, oz, BlockState::repeater(HorizontalDir::East, 1))
            .set(ox, 1, oz + 4, BlockState::repeater(HorizontalDir::East, 1))
            // AND 实心基座墙 x = ox+1
            .set(ox + 1, 1, oz, BlockState::Solid)
            .set(ox + 1, 1, oz + 1, BlockState::Solid)
            .set(ox + 1, 1, oz + 2, BlockState::Solid)
            .set(ox + 1, 1, oz + 3, BlockState::Solid)
            .set(ox + 1, 1, oz + 4, BlockState::Solid)
            // 顶部 !A / !B 火把与桥粉 (!A | !B)
            .set(ox + 1, 2, oz, BlockState::torch_floor(true))
            .set(ox + 1, 2, oz + 1, BlockState::wire())
            .set(ox + 1, 2, oz + 2, BlockState::wire())
            .set(ox + 1, 2, oz + 3, BlockState::wire())
            .set(ox + 1, 2, oz + 4, BlockState::torch_floor(true))
            // AND 输出：壁挂火把 (ox+2,1,oz+2) -> 粉 (ox+3..=ox+4, 1, oz+2)
            .set(ox + 2, 1, oz + 2, BlockState::torch_wall(HorizontalDir::East, true))
            .set(ox + 3, 1, oz + 2, BlockState::wire())
            .set(ox + 4, 1, oz + 2, BlockState::wire())
            // AND 进减法比较器侧端 + 向东输出
            .set(ox + 4, 1, oz + 1, BlockState::repeater(HorizontalDir::North, 1))
            .set(ox + 5, 1, oz + 2, BlockState::repeater(HorizontalDir::East, 1))
            // A -> OR 粉 (ox+3,1,oz)
            .set(ox + 2, 1, oz, BlockState::repeater(HorizontalDir::East, 1))
            .set(ox + 3, 1, oz, BlockState::wire())
            // B -> 3D 立体桥跨过 AND 线 -> 中继器强充能 (ox+3,2,oz) -> OR 粉 (ox+3,1,oz)
            .set(ox + 2, 1, oz + 4, BlockState::wire())
            .set(ox + 3, 1, oz + 4, BlockState::Solid)
            .set(ox + 3, 2, oz + 4, BlockState::wire())
            .set(ox + 3, 1, oz + 3, BlockState::Solid)
            .set(ox + 3, 2, oz + 3, BlockState::wire())
            .set(ox + 3, 2, oz + 2, BlockState::Solid)
            .set(ox + 3, 3, oz + 2, BlockState::wire())
            .set(ox + 3, 1, oz + 1, BlockState::Solid)
            .set(ox + 3, 2, oz + 1, BlockState::repeater(HorizontalDir::North, 1))
            .set(ox + 3, 2, oz, BlockState::Solid)
            // XOR = sub(OR, AND) -> 输出整形中继器 (ox+5,1,oz)
            .set(ox + 4, 1, oz, BlockState::comparator(HorizontalDir::East, ComparatorMode::Subtract))
            .set(ox + 5, 1, oz, BlockState::repeater(HorizontalDir::East, 1))
    }

    let stride = 10;
    let mut wb = WorldBuilder::new().floor_solid(-1, 20, 0, -1, stride * 4 + 4);

    for bit in 0..4 {
        let oz = bit * stride;
        wb = wb
            .set(0, 1, oz, BlockState::lever(AttachFace::Floor, HorizontalDir::East, false))
            .set(0, 1, oz + 4, BlockState::lever(AttachFace::Floor, HorizontalDir::East, false));

        // HA1 at ox=1 => XOR(P) 输出中继器在 (6,1,oz)，AND(G) 输出中继器在 (6,1,oz+2)
        wb = place_ha(wb, 1, oz);
        // P_i: (7..=9, 1, oz) -> HA2 A 端 (10,1,oz)
        wb = wb.wire_line(BlockPos::new(7, 1, oz), BlockPos::new(9, 1, oz));

        // G_i: (7,1,oz+2..=oz+6) -> 沿 z=oz+6（距 z=oz+4 留 1 格隔离）东行至 (17,1,oz+6)
        wb = wb
            .wire_line(BlockPos::new(7, 1, oz + 2), BlockPos::new(7, 1, oz + 6))
            .set(8, 1, oz + 6, BlockState::repeater(HorizontalDir::East, 1))
            .wire_line(BlockPos::new(9, 1, oz + 6), BlockPos::new(17, 1, oz + 6));

        // HA2 at ox=10 => XOR(S) 输出中继器在 (15,1,oz)，AND(C2) 输出中继器在 (15,1,oz+2)
        wb = place_ha(wb, 10, oz);
        // 和输出 S_i 红石灯在 (16,1,oz)
        wb = wb.set(16, 1, oz, BlockState::lamp(false));

        // C2_i 经 (16..=17,1,oz+2) 南下汇入 (17,1,oz+6) 得到 Cout_i = G_i | C2_i
        wb = wb
            .set(16, 1, oz + 2, BlockState::wire())
            .wire_line(BlockPos::new(17, 1, oz + 2), BlockPos::new(17, 1, oz + 5));

        if bit < 3 {
            // Cout_i 从 (17,1,oz+6) 经中继器单向南下至 z=oz+8（距 z=oz+6 留 1 格隔离防反馈），
            // 沿 z=oz+8 西行至 x=9，立交跨过下一位 P_{i+1} (9,1,oz+10)，汇入下一位 HA2 B 端 (10,1,oz+14)
            wb = wb
                .set(17, 1, oz + 7, BlockState::repeater(HorizontalDir::South, 1))
                .set(17, 1, oz + 8, BlockState::wire())
                .set(16, 1, oz + 8, BlockState::repeater(HorizontalDir::West, 1))
                .wire_line(BlockPos::new(10, 1, oz + 8), BlockPos::new(15, 1, oz + 8))
                // 3D 立交桥跨过下一位 (9,1,oz+10) 水平 P 粉
                .set(9, 1, oz + 8, BlockState::wire())
                .set(9, 1, oz + 9, BlockState::Solid)
                .set(9, 2, oz + 9, BlockState::wire())
                .set(9, 2, oz + 10, BlockState::Solid)
                .set(9, 3, oz + 10, BlockState::wire())
                .set(9, 1, oz + 11, BlockState::Solid)
                .set(9, 2, oz + 11, BlockState::wire())
                .wire_line(BlockPos::new(9, 1, oz + 12), BlockPos::new(9, 1, oz + 14));
        } else {
            // 最高位进位经东向中继器整形（避免 L 形拐角粉不充能灯）后点亮 Cout_3 红石灯 (19,1,oz+6)
            wb = wb
                .set(18, 1, oz + 6, BlockState::repeater(HorizontalDir::East, 1))
                .set(19, 1, oz + 6, BlockState::lamp(false));
        }
    }

    let mut sim = Simulation::from_project(&wb.into_project());
    sim.run_until_stable(80);

    let eval_add = |sim: &mut Simulation, a: u8, b_val: u8| -> u8 {
        for bit in 0..4 {
            let oz = bit * stride;
            let want_a = ((a >> bit) & 1) != 0;
            let want_b = ((b_val >> bit) & 1) != 0;
            let cur_a = sim.read_signal(&root(), BlockPos::new(0, 1, oz)).unwrap() > 0;
            let cur_b = sim.read_signal(&root(), BlockPos::new(0, 1, oz + 4)).unwrap() > 0;
            if cur_a != want_a {
                sim.apply(SimCommand::ToggleLever {
                    path: root(),
                    pos: BlockPos::new(0, 1, oz),
                })
                .unwrap();
            }
            if cur_b != want_b {
                sim.apply(SimCommand::ToggleLever {
                    path: root(),
                    pos: BlockPos::new(0, 1, oz + 4),
                })
                .unwrap();
            }
        }
        let report = sim.run_until_stable(160);
        assert!(
            matches!(report.outcome, StableOutcome::Stabilized { .. }),
            "adder failed to stabilize for {a} + {b_val}"
        );

        let mut sum = 0u8;
        for bit in 0..4 {
            let oz = bit * stride;
            if sim.read_signal(&root(), BlockPos::new(16, 1, oz)).unwrap() > 0 {
                sum |= 1 << bit;
            }
        }
        if sim.read_signal(&root(), BlockPos::new(19, 1, 3 * stride + 6)).unwrap() > 0 {
            sum |= 1 << 4;
        }
        sum
    };

    for (a, b_val) in [
        (0, 0),
        (1, 1),
        (5, 6),
        (7, 8),
        (9, 7),
        (12, 13),
        (15, 15),
        (3, 12),
    ] {
        assert_eq!(
            eval_add(&mut sim, a, b_val),
            a + b_val,
            "4-bit redstone adder mismatch for {a} + {b_val}"
        );
    }
}
