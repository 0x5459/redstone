use crate::stdlib::register_standard_library;
use redstone_core::{
    AttachFace, BlockPos, BlockState, ComparatorMode, ConfigValue, Dir, HorizontalDir, HopperDir,
    InstanceId, Inventory, ItemStack, ItemType, Project, Rotation90, Transform, WorldBuilder,
};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Serialize)]
pub struct PresetInfo {
    pub id: &'static str,
    pub title: &'static str,
    pub subtitle: &'static str,
}

pub fn preset_catalog() -> Vec<PresetInfo> {
    vec![
        PresetInfo {
            id: "music_box",
            title: "3D 红石八音盒",
            subtitle: "8 步 × 5 音阶可编曲步进音乐机：随手拨拉杆实时改谱，双击芯片钻入内部",
        },
        PresetInfo {
            id: "arcade_cyclone",
            title: "红石抓拍街机",
            subtitle: "纯红石光速靶机：瞄准中间金灯按下按钮赢钻石、涨分并触发活塞奖杯与和弦",
        },
        PresetInfo {
            id: "adder8",
            title: "8 位封装加法器",
            subtitle: "25 个嵌套 3D 子世界：8 颗全加器芯片贴面直连（双击可钻入芯片内部观察）",
        },
        PresetInfo {
            id: "chip_lab",
            title: "标准芯片实验台",
            subtitle: "可控时钟+4位计数器、XOR、RS/D锁存器、MUX 与脉冲整形芯片开箱即玩",
        },
        PresetInfo {
            id: "mechanical",
            title: "红石机械工坊",
            subtitle: "Etho 漏斗时钟 + 粘性活塞 1 刻吐方块 T 触发器 + 铜灯二进制计数器",
        },
        PresetInfo {
            id: "sorter",
            title: "双级封装分类仓库",
            subtitle: "同一 ImpulseSV 分类芯片通过 ConfigSlot 覆写分别分拣钻石与金锭",
        },
        PresetInfo {
            id: "sandbox",
            title: "空白红石工坊",
            subtitle: "17×17 石板实验台，内置 17 款标准封装芯片随时摆放与二次封装",
        },
    ]
}

pub fn build_preset(id: &str) -> Option<Project> {
    match id {
        "music_box" => Some(preset_music_box()),
        "arcade_cyclone" => Some(preset_arcade_cyclone()),
        "adder8" => Some(preset_adder8()),
        "chip_lab" => Some(preset_chip_lab()),
        "mechanical" => Some(preset_mechanical()),
        "sorter" => Some(preset_sorter()),
        "sandbox" => Some(preset_sandbox()),
        _ => None,
    }
}

/// 作品 A：3D 红石八音盒（8 步 × 5 音阶可编曲步进音乐机，C 大调五声音阶 C5/A4/G4/E4/C4）。
fn preset_music_box() -> Project {
    let mut project = Project::new();
    register_standard_library(&mut project);

    // 5 条音阶行（从北到南由高到低：C5, A4, G4, E4, C4）
    const ROW_NOTES: [u8; 5] = [18, 15, 13, 10, 6];
    const ROW_LABELS: [&str; 5] = ["C5", "A4", "G4", "E4", "C4"];
    // 预编曲一段柔和治愈的 C 大调五声八音盒循环旋律（玩家随时可拨动任意拉杆实时改谱）
    const PATTERN: [[bool; 8]; 5] = [
        [true, false, false, false, true, false, false, false], // C5
        [false, false, true, false, false, true, false, false], // A4
        [false, true, false, true, false, false, true, false],  // G4
        [true, false, false, true, false, false, false, true],  // E4
        [true, false, false, false, true, false, false, true],  // C4
    ];

    let mut wb = WorldBuilder::new()
        .floor_solid(-2, 11, 0, -1, 10)
        // 总开关拉杆（默认开启，进入即循环演奏）
        .set(-1, 1, 0, BlockState::lever(AttachFace::Floor, HorizontalDir::East, true))
        // 顶部 8 步环形步进核心芯片
        .place_chip_with_config(
            InstanceId(1),
            "8步节拍器",
            "sequencer_8",
            BlockPos::new(0, 1, 0),
            Transform::IDENTITY,
            BTreeMap::new(),
        );

    let mut next_id = 2u32;
    // 8 × 5 贴面平铺的音序步进节点芯片矩阵（顶部直接放置可点击拉杆开关音符）
    for row in 0..5i32 {
        let z = 1 + row;
        for step in 0..8i32 {
            let on = PATTERN[row as usize][step as usize];
            wb = wb
                .place_chip_with_config(
                    InstanceId(next_id),
                    format!("{}_{}", ROW_LABELS[row as usize], step + 1),
                    "seq_node",
                    BlockPos::new(step, 1, z),
                    Transform::IDENTITY,
                    BTreeMap::new(),
                )
                .set(
                    step,
                    2,
                    z,
                    BlockState::lever(AttachFace::Floor, HorizontalDir::South, on),
                );
            next_id += 1;
        }

        // 东侧 5 声部音符盒 + 同步红石灯塔（奇偶行交错且严格等长 4gt 延迟，保证和弦同刻齐奏且零串音）
        let note = ROW_NOTES[row as usize];
        if row % 2 == 0 {
            wb = wb
                .set(8, 1, z, BlockState::repeater(HorizontalDir::East, 2))
                .set(9, 1, z, BlockState::NoteBlock { note, powered: false })
                .set(9, 2, z, BlockState::lamp(false));
        } else {
            wb = wb
                .set(8, 1, z, BlockState::repeater(HorizontalDir::East, 1))
                .set(9, 1, z, BlockState::repeater(HorizontalDir::East, 1))
                .set(10, 1, z, BlockState::NoteBlock { note, powered: false })
                .set(10, 2, z, BlockState::lamp(false));
        }
    }

    // 南侧 8 步同步播放头红石灯（交错防串亮，总延迟 10gt 与音符盒发声严格同拍）
    for step in 0..8i32 {
        if step % 2 == 0 {
            wb = wb
                .set(step, 1, 6, BlockState::repeater(HorizontalDir::South, 3))
                .set(step, 1, 7, BlockState::repeater(HorizontalDir::South, 2))
                .set(step, 1, 8, BlockState::lamp(false));
        } else {
            wb = wb
                .set(step, 1, 6, BlockState::repeater(HorizontalDir::South, 2))
                .set(step, 1, 7, BlockState::repeater(HorizontalDir::South, 2))
                .set(step, 1, 8, BlockState::repeater(HorizontalDir::South, 1))
                .set(step, 1, 9, BlockState::lamp(false));
        }
    }

    project.root = wb.build();
    project
}

/// 作品 B：红石抓拍街机（Cyclone 光速靶机 + 得分计数器 + 胜利琶音 + 钻石发奖机 + 活塞奖杯）。
fn preset_arcade_cyclone() -> Project {
    let mut project = Project::new();
    register_standard_library(&mut project);

    let mut prize_stock = Inventory::dropper();
    prize_stock.slots[0] = Some(ItemStack::new(ItemType::stackable_64("minecraft:diamond"), 64));

    let mut wb = WorldBuilder::new()
        .floor_solid(-3, 13, 0, -1, 13)
        // 启动/暂停跑马灯拉杆（默认开启运行）
        .set(-1, 1, 0, BlockState::lever(AttachFace::Floor, HorizontalDir::East, true))
        // 8 步光速跑马灯核心芯片
        .place_chip_with_config(
            InstanceId(1),
            "光速跑马核心",
            "sequencer_8",
            BlockPos::new(0, 1, 0),
            Transform::IDENTITY,
            BTreeMap::new(),
        );

    // 8 盏交错防串亮跑马红石灯（全部等延迟 4gt；中间第 4 盏 x=3 为黄金靶心灯！）
    for step in 0..8i32 {
        if step % 2 == 0 {
            wb = wb
                .set(step, 1, 1, BlockState::repeater(HorizontalDir::South, 2))
                .set(step, 1, 2, BlockState::lamp(false));
        } else {
            wb = wb
                .set(step, 1, 1, BlockState::repeater(HorizontalDir::South, 1))
                .set(step, 1, 2, BlockState::repeater(HorizontalDir::South, 1))
                .set(step, 1, 3, BlockState::lamp(false));
        }
    }

    wb = wb
        // 黄金靶心视觉装饰（玻璃绝缘护框 + 脚下标靶方块，零红石串扰）
        .set(3, 0, 3, BlockState::Target { power: 0 })
        .set(2, 1, 3, BlockState::Glass)
        .set(4, 1, 3, BlockState::Glass)
        // 靶心传感支路：3 档中继器 (6gt) 使判定窗 [34,40] 完整覆盖靶心灯整段亮灯期 [28,38] 与按键整形脉冲的交集
        .set(3, 1, 4, BlockState::repeater(HorizontalDir::South, 3))
        .set(3, 1, 5, BlockState::wire())
        .set(4, 1, 5, BlockState::wire())
        .place_chip_with_config(
            InstanceId(2),
            "靶心反相器",
            "not_gate",
            BlockPos::new(2, 1, 5),
            Transform::new(Rotation90::R180, false),
            BTreeMap::new(),
        )
        .set(1, 1, 5, BlockState::wire())
        // 玩家抓拍大按钮（正对靶心灯前方 x=3, z=10，带彩陶控制台底座）
        .set(
            3,
            0,
            10,
            BlockState::GlazedTerracotta {
                facing: HorizontalDir::North,
            },
        )
        .set(
            3,
            1,
            10,
            BlockState::Button {
                kind: redstone_core::ButtonKind::Stone,
                attach: AttachFace::Floor,
                facing: HorizontalDir::North,
                powered: false,
            },
        )
        .set(2, 1, 10, BlockState::wire())
        .set(1, 1, 10, BlockState::wire())
        .set(1, 1, 9, BlockState::wire())
        .set(1, 1, 8, BlockState::wire())
        // 上升沿脉冲整形芯片（每次按键严格判定 1 次，杜绝卡键作弊）
        .place_chip_with_config(
            InstanceId(3),
            "按键整形器",
            "rising_edge",
            BlockPos::new(2, 1, 8),
            Transform::IDENTITY,
            BTreeMap::new(),
        )
        .set(3, 1, 8, BlockState::wire())
        .wire_line(BlockPos::new(1, 1, 7), BlockPos::new(4, 1, 7))
        // 左侧 MISS 判定与门 (NOT 靶心 AND 按键) -> 经减法比较器受 HIT 互锁屏蔽 -> 低音蜂鸣 + 失误灯
        .place_chip_with_config(
            InstanceId(4),
            "失误判定",
            "and_gate",
            BlockPos::new(1, 1, 6),
            Transform::new(Rotation90::R180, false),
            BTreeMap::new(),
        )
        .set(0, 1, 6, BlockState::repeater(HorizontalDir::West, 4))
        .set(-1, 1, 6, BlockState::repeater(HorizontalDir::West, 4))
        .set(-2, 1, 6, BlockState::comparator(HorizontalDir::West, ComparatorMode::Subtract))
        .set(-3, 1, 6, BlockState::NoteBlock { note: 1, powered: false })
        .set(-3, 2, 6, BlockState::lamp(false))
        // 右侧 HIT 命中判定与门 (靶心 AND 按键) -> 四重奖励联动！
        .place_chip_with_config(
            InstanceId(5),
            "命中判定",
            "and_gate",
            BlockPos::new(4, 1, 6),
            Transform::IDENTITY,
            BTreeMap::new(),
        )
        .set(5, 1, 6, BlockState::repeater(HorizontalDir::East, 1))
        .set(6, 1, 6, BlockState::wire())
        // 奖励 1：4 位二进制得分计数器 (0..15) + 4 盏交错计分灯
        .set(7, 1, 6, BlockState::repeater(HorizontalDir::East, 1))
        .place_chip_with_config(
            InstanceId(6),
            "得分计数器",
            "counter_4bit",
            BlockPos::new(8, 1, 6),
            Transform::IDENTITY,
            BTreeMap::new(),
        )
        .set(8, 1, 7, BlockState::lamp(false))
        .set(9, 1, 7, BlockState::repeater(HorizontalDir::South, 1))
        .set(9, 1, 8, BlockState::lamp(false))
        .set(10, 1, 7, BlockState::lamp(false))
        .set(11, 1, 7, BlockState::repeater(HorizontalDir::South, 1))
        .set(11, 1, 8, BlockState::lamp(false))
        // 奖励 2：三音阶 C 大调胜利琶音 (E4 -> G4 -> C5)
        .set(6, 1, 5, BlockState::repeater(HorizontalDir::North, 1))
        .set(6, 1, 4, BlockState::wire())
        .set(7, 1, 4, BlockState::repeater(HorizontalDir::East, 1))
        .set(8, 1, 4, BlockState::NoteBlock { note: 10, powered: false })
        .set(9, 1, 4, BlockState::repeater(HorizontalDir::East, 2))
        .set(10, 1, 4, BlockState::NoteBlock { note: 13, powered: false })
        .set(11, 1, 4, BlockState::repeater(HorizontalDir::East, 2))
        .set(12, 1, 4, BlockState::NoteBlock { note: 18, powered: false })
        // 奖励 3 & 4：钻石发奖投掷器 + 奖品箱 + 粘性活塞弹跳奖杯
        .set(6, 1, 7, BlockState::wire())
        .set(6, 1, 8, BlockState::repeater(HorizontalDir::South, 1))
        .set(
            6,
            1,
            9,
            BlockState::Dropper {
                facing: Dir::East,
                triggered: false,
            },
        )
        .inventory(6, 1, 9, prize_stock)
        .set(7, 1, 9, BlockState::Chest { facing: HorizontalDir::North })
        .set(6, 1, 10, BlockState::piston(true, Dir::Up))
        .set(
            6,
            2,
            10,
            BlockState::GlazedTerracotta {
                facing: HorizontalDir::North,
            },
        )
        // 命中互锁支路：沿 z=12 走线（与 z=10 按键线隔开整排 z=11 空气），命中后向西侧减法比较器送入侧屏蔽
        .set(5, 1, 9, BlockState::wire())
        .set(5, 1, 10, BlockState::wire())
        .set(5, 1, 11, BlockState::wire())
        .set(5, 1, 12, BlockState::wire())
        .set(4, 1, 12, BlockState::wire())
        .place_chip_with_config(
            InstanceId(7),
            "命中互锁",
            "pulse_extender",
            BlockPos::new(3, 1, 12),
            Transform::new(Rotation90::R180, false),
            BTreeMap::new(),
        )
        .wire_line(BlockPos::new(-2, 1, 12), BlockPos::new(2, 1, 12))
        .wire_line(BlockPos::new(-2, 1, 8), BlockPos::new(-2, 1, 11))
        .set(-2, 1, 7, BlockState::repeater(HorizontalDir::North, 1));

    project.root = wb.build();
    project
}

fn preset_adder8() -> Project {
    let mut project = Project::new();
    register_standard_library(&mut project);

    // 预置 13 (00001101) + 29 (00011101) = 42 (00101010)
    let init_a: u8 = 13;
    let init_b: u8 = 29;
    let mut wb = WorldBuilder::new().floor_solid(-2, 26, 0, -3, 3);
    for bit in 0..8 {
        let ox = bit * 3;
        let inst_id = InstanceId((bit + 1) as u32);
        let a_on = ((init_a >> bit) & 1) != 0;
        let b_on = ((init_b >> bit) & 1) != 0;
        wb = wb
            .place_chip_with_config(
                inst_id,
                format!("FA_bit{bit}"),
                "full_adder",
                BlockPos::new(ox, 1, 0),
                Transform::IDENTITY,
                BTreeMap::new(),
            )
            .set(ox, 1, -1, BlockState::lever(AttachFace::Floor, HorizontalDir::South, a_on))
            .set(ox + 2, 1, -1, BlockState::lever(AttachFace::Floor, HorizontalDir::South, b_on))
            .set(ox + 1, 1, 1, BlockState::lamp(false));
    }
    wb = wb.set(24, 1, 0, BlockState::lamp(false));
    project.root = wb.build();
    project
}

fn preset_chip_lab() -> Project {
    let mut project = Project::new();
    register_standard_library(&mut project);

    let wb = WorldBuilder::new()
        .floor_solid(-1, 13, 0, -1, 10)
        // 1. 可控时钟 + 4 位二进制计数器（默认开启运行，实时点亮 4 盏二进制红石灯）
        .set(0, 1, 1, BlockState::lever(AttachFace::Floor, HorizontalDir::East, true))
        .place_chip_with_config(
            InstanceId(1),
            "可控时钟",
            "clock_gen",
            BlockPos::new(1, 1, 1),
            Transform::IDENTITY,
            BTreeMap::new(),
        )
        .place_chip_with_config(
            InstanceId(2),
            "4位计数器",
            "counter_4bit",
            BlockPos::new(2, 1, 1),
            Transform::IDENTITY,
            BTreeMap::new(),
        )
        .set(2, 1, 2, BlockState::lamp(false))
        .set(3, 1, 2, BlockState::repeater(HorizontalDir::South, 1))
        .set(3, 1, 3, BlockState::lamp(false))
        .set(4, 1, 2, BlockState::lamp(false))
        .set(5, 1, 2, BlockState::repeater(HorizontalDir::South, 1))
        .set(5, 1, 3, BlockState::lamp(false))
        .set(6, 1, 1, BlockState::NoteBlock { note: 18, powered: false })
        // 2. 异或门 XOR 演示站
        .set(10, 1, 0, BlockState::lever(AttachFace::Floor, HorizontalDir::South, true))
        .set(10, 1, 2, BlockState::lever(AttachFace::Floor, HorizontalDir::North, false))
        .place_chip_with_config(
            InstanceId(3),
            "XOR 异或门",
            "xor_gate",
            BlockPos::new(10, 1, 1),
            Transform::IDENTITY,
            BTreeMap::new(),
        )
        .set(11, 1, 1, BlockState::lamp(false))
        // 3. RS 锁存器演示站
        .set(1, 1, 4, BlockState::lever(AttachFace::Floor, HorizontalDir::South, false))
        .set(1, 1, 6, BlockState::lever(AttachFace::Floor, HorizontalDir::North, false))
        .place_chip_with_config(
            InstanceId(4),
            "RS 锁存器",
            "sr_latch",
            BlockPos::new(1, 1, 5),
            Transform::IDENTITY,
            BTreeMap::new(),
        )
        .set(2, 1, 5, BlockState::lamp(false))
        .set(0, 1, 5, BlockState::lamp(false))
        // 4. D 锁存器（1 位寄存器）演示站
        .set(4, 1, 5, BlockState::lever(AttachFace::Floor, HorizontalDir::East, true))
        .set(5, 1, 4, BlockState::lever(AttachFace::Floor, HorizontalDir::South, false))
        .place_chip_with_config(
            InstanceId(5),
            "D 锁存器",
            "d_latch",
            BlockPos::new(5, 1, 5),
            Transform::IDENTITY,
            BTreeMap::new(),
        )
        .set(6, 1, 5, BlockState::lamp(false))
        // 5. 上升沿脉冲 -> 脉冲延长器 级联站
        .set(8, 1, 5, BlockState::lever(AttachFace::Floor, HorizontalDir::East, false))
        .place_chip_with_config(
            InstanceId(6),
            "上升沿脉冲",
            "rising_edge",
            BlockPos::new(9, 1, 5),
            Transform::IDENTITY,
            BTreeMap::new(),
        )
        .place_chip_with_config(
            InstanceId(7),
            "脉冲延长器",
            "pulse_extender",
            BlockPos::new(10, 1, 5),
            Transform::IDENTITY,
            BTreeMap::new(),
        )
        .set(11, 1, 5, BlockState::lamp(false))
        // 6. 2 选 1 数据选择器 MUX 演示站
        .set(2, 1, 7, BlockState::lever(AttachFace::Floor, HorizontalDir::South, true))
        .set(2, 1, 9, BlockState::lever(AttachFace::Floor, HorizontalDir::North, false))
        .set(1, 1, 8, BlockState::lever(AttachFace::Floor, HorizontalDir::East, false))
        .place_chip_with_config(
            InstanceId(8),
            "2选1选择器",
            "mux_2to1",
            BlockPos::new(2, 1, 8),
            Transform::IDENTITY,
            BTreeMap::new(),
        )
        .set(3, 1, 8, BlockState::lamp(false))
        // 7. T 触发器演示站
        .set(8, 1, 8, BlockState::lever(AttachFace::Floor, HorizontalDir::East, false))
        .place_chip_with_config(
            InstanceId(9),
            "T 触发器",
            "t_flip_flop",
            BlockPos::new(9, 1, 8),
            Transform::IDENTITY,
            BTreeMap::new(),
        )
        .set(10, 1, 8, BlockState::lamp(false));

    project.root = wb.build();
    project
}

fn preset_mechanical() -> Project {
    let mut project = Project::new();
    register_standard_library(&mut project);

    let mut h1_inv = Inventory::hopper();
    h1_inv.slots[0] = Some(ItemStack::new(ItemType::stackable_64("minecraft:stone"), 5));

    let wb = WorldBuilder::new()
        .floor_solid(-1, 12, 0, -1, 10)
        // 1. Etho 漏斗时钟 (z = 0..2)
        .set(2, 1, 1, BlockState::Hopper { facing: HopperDir::East, enabled: true })
        .set(3, 1, 1, BlockState::Hopper { facing: HopperDir::West, enabled: true })
        .inventory(3, 1, 1, h1_inv)
        .set(1, 1, 1, BlockState::comparator(HorizontalDir::West, ComparatorMode::Compare))
        .set(0, 1, 1, BlockState::Solid)
        .set(0, 1, 2, BlockState::wire())
        .set(1, 1, 2, BlockState::piston(true, Dir::East))
        .set(4, 1, 1, BlockState::comparator(HorizontalDir::East, ComparatorMode::Compare))
        .set(5, 1, 1, BlockState::Solid)
        .set(5, 1, 2, BlockState::wire())
        .set(4, 1, 2, BlockState::piston(true, Dir::West))
        .set(2, 1, 2, BlockState::RedstoneBlock)
        .set(2, 1, 3, BlockState::lamp(false))
        .set(3, 1, 3, BlockState::lamp(false))
        // 2. 粘性活塞 1 红石刻吐方块 T 触发器 (z = 6)
        .set(0, 1, 6, BlockState::lever(AttachFace::Floor, HorizontalDir::East, false))
        .set(1, 1, 6, BlockState::observer(Dir::West))
        .set(2, 1, 6, BlockState::piston(true, Dir::East))
        .set(3, 1, 6, BlockState::RedstoneBlock)
        .set(5, 1, 6, BlockState::lamp(false))
        // 3. 铜灯二进制计数器 + 音符盒 (z = 9)
        .set(0, 1, 9, BlockState::lever(AttachFace::Floor, HorizontalDir::East, false))
        .set(1, 1, 9, BlockState::observer(Dir::West))
        .set(2, 1, 9, BlockState::copper_bulb(false))
        .set(3, 1, 9, BlockState::comparator(HorizontalDir::East, ComparatorMode::Compare))
        .set(4, 1, 9, BlockState::copper_bulb(false))
        .set(5, 1, 9, BlockState::comparator(HorizontalDir::East, ComparatorMode::Compare))
        .set(6, 1, 9, BlockState::copper_bulb(false))
        .set(2, 1, 8, BlockState::NoteBlock { note: 12, powered: false })
        .set(4, 1, 8, BlockState::NoteBlock { note: 16, powered: false })
        .set(6, 1, 8, BlockState::NoteBlock { note: 19, powered: false })
        // 4. 粘液/蜂蜜平行不粘连演示 (x = 8..11, z = 1..3)
        .set(8, 1, 1, BlockState::lever(AttachFace::Floor, HorizontalDir::East, false))
        .set(9, 1, 1, BlockState::piston(true, Dir::East))
        .set(10, 1, 1, BlockState::Slime)
        .set(10, 2, 1, BlockState::Solid)
        .set(10, 1, 2, BlockState::Honey);

    project.root = wb.build();
    project
}

fn preset_sorter() -> Project {
    let make_filter = |item: &ItemType| {
        let mut inv = Inventory::hopper();
        inv.slots[0] = Some(ItemStack::new(item.clone(), 41));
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
    input_chest.slots[0] = Some(ItemStack::new(diamond.clone(), 8));
    input_chest.slots[1] = Some(ItemStack::new(gold.clone(), 6));
    input_chest.slots[2] = Some(ItemStack::new(cobble, 10));

    let mut cfg_diamond = BTreeMap::new();
    cfg_diamond.insert("filter_inv".into(), ConfigValue::Inventory(make_filter(&diamond)));
    let mut cfg_gold = BTreeMap::new();
    cfg_gold.insert("filter_inv".into(), ConfigValue::Inventory(make_filter(&gold)));

    let mut project = Project::new();
    register_standard_library(&mut project);
    project.root = WorldBuilder::new()
        .floor_solid(-2, 7, 0, -2, 3)
        .set(0, 3, 0, BlockState::Chest { facing: HorizontalDir::North })
        .inventory(0, 3, 0, input_chest)
        .set(0, 2, 0, BlockState::Hopper { facing: HopperDir::East, enabled: true })
        .place_chip_with_config(
            InstanceId(1),
            "钻石分拣芯片",
            "sorter_slice",
            BlockPos::new(1, 2, 0),
            Transform::IDENTITY,
            cfg_diamond,
        )
        .place_chip_with_config(
            InstanceId(2),
            "金锭分拣芯片",
            "sorter_slice",
            BlockPos::new(2, 2, 0),
            Transform::IDENTITY,
            cfg_gold,
        )
        .set(1, 1, 0, BlockState::Chest { facing: HorizontalDir::North })
        .set(2, 1, 0, BlockState::Chest { facing: HorizontalDir::North })
        .set(3, 2, 0, BlockState::Chest { facing: HorizontalDir::North })
        // 比较器实时指示 3 个结果箱是否有货
        .set(1, 1, 1, BlockState::comparator(HorizontalDir::South, ComparatorMode::Compare))
        .set(1, 1, 2, BlockState::lamp(false))
        .set(2, 1, 1, BlockState::comparator(HorizontalDir::South, ComparatorMode::Compare))
        .set(2, 1, 2, BlockState::lamp(false))
        .set(4, 2, 0, BlockState::comparator(HorizontalDir::East, ComparatorMode::Compare))
        .set(5, 2, 0, BlockState::lamp(false))
        .build();
    project
}

fn preset_sandbox() -> Project {
    let mut project = Project::new();
    register_standard_library(&mut project);
    project.root = WorldBuilder::new().floor_solid(-8, 8, 0, -8, 8).build();
    project
}

#[cfg(test)]
mod tests {
    use super::*;
    use redstone_core::{
        DeltaEvent, FeedbackKind, InstancePath, NativeRegistry, SimCommand, Simulation,
        validate_project,
    };

    #[test]
    fn all_builtin_presets_validate_and_step_cleanly() {
        let natives = NativeRegistry::new();
        for info in preset_catalog() {
            let project = build_preset(info.id).expect("preset must exist");
            assert!(
                project.modules.len() >= 19,
                "preset '{}' should include the full 19-chip standard library",
                info.id
            );
            validate_project(&project, &natives)
                .unwrap_or_else(|e| panic!("preset '{}' failed validation: {e:?}", info.id));
            let mut sim = Simulation::try_from_project(&project, &natives).unwrap();
            let rep = sim.step(20);
            assert_eq!(rep.tick, 20);
        }
    }

    #[test]
    fn music_box_plays_melody_notes_across_full_8_step_loop() {
        let project = build_preset("music_box").unwrap();
        let natives = NativeRegistry::new();
        let mut sim = Simulation::try_from_project(&project, &natives).unwrap();
        let rep = sim.step(70);
        let mut played_notes = std::collections::BTreeSet::new();
        for d in rep.deltas {
            if let DeltaEvent::Feedback {
                kind: FeedbackKind::NotePlayed { note },
                ..
            } = d.event
            {
                played_notes.insert(note);
            }
        }
        // C5(18), A4(15), G4(13), E4(10), C4(6) 5 个声部均在循环中奏响
        for expected_note in [6u8, 10, 13, 15, 18] {
            assert!(
                played_notes.contains(&expected_note),
                "music box should play note {expected_note}, got {played_notes:?}"
            );
        }
    }

    #[test]
    fn arcade_cyclone_awards_score_and_diamond_on_bullseye_hit_and_buzzes_on_miss() {
        let project = build_preset("arcade_cyclone").unwrap();
        let natives = NativeRegistry::new();
        let mut sim = Simulation::try_from_project(&project, &natives).unwrap();

        let is_lit = |s: &Simulation, x: i32, y: i32, z: i32| {
            matches!(
                s.get_block(&InstancePath::root(), BlockPos::new(x, y, z)).unwrap(),
                BlockState::RedstoneLamp { lit: true }
            )
        };
        let prize_count = |s: &Simulation| -> u32 {
            s.list_inventories(&InstancePath::root())
                .unwrap()
                .into_iter()
                .find(|(p, _)| *p == BlockPos::new(7, 1, 9))
                .map(|(_, inv)| inv.total_items())
                .unwrap_or(0)
        };

        // 1. 等待靶心灯 (3,1,3) 熄灭时按下按钮 -> 应触发失误蜂鸣 (note=1)，不加分不发钻石
        sim.step(6);
        assert!(!is_lit(&sim, 3, 1, 3));
        sim.apply(SimCommand::PressButton {
            path: InstancePath::root(),
            pos: BlockPos::new(3, 1, 10),
        })
        .unwrap();
        let mut saw_miss_buzz = false;
        for _ in 0..32 {
            let r = sim.step(1);
            for d in r.deltas {
                if let DeltaEvent::Feedback {
                    kind: FeedbackKind::NotePlayed { note: 1 },
                    ..
                } = d.event
                {
                    saw_miss_buzz = true;
                }
            }
        }
        assert!(saw_miss_buzz, "expected miss buzzer when pressing off-target");
        assert_eq!(prize_count(&sim), 0);
        assert!(!is_lit(&sim, 8, 1, 7)); // Score bit 0 仍为 0

        // 等按钮复位并推进直到靶心灯 (3,1,3) 点亮
        let mut found_window = false;
        for _ in 0..80 {
            sim.step(1);
            let btn_ready = matches!(
                sim.get_block(&InstancePath::root(), BlockPos::new(3, 1, 10)).unwrap(),
                BlockState::Button { powered: false, .. }
            );
            if btn_ready && is_lit(&sim, 3, 1, 3) {
                found_window = true;
                break;
            }
        }
        assert!(found_window, "bullseye lamp (3,1,3) must light up during cycle");

        // 2. 在靶心灯亮起的瞬间按下按钮 -> 应命中加分、发 1 颗钻石、奏响胜利三和弦，且绝不误触发失误蜂鸣！
        sim.apply(SimCommand::PressButton {
            path: InstancePath::root(),
            pos: BlockPos::new(3, 1, 10),
        })
        .unwrap();
        let mut fanfare_notes = std::collections::BTreeSet::new();
        for _ in 0..35 {
            let r = sim.step(1);
            for d in r.deltas {
                if let DeltaEvent::Feedback {
                    kind: FeedbackKind::NotePlayed { note },
                    ..
                } = d.event
                {
                    fanfare_notes.insert(note);
                }
            }
        }
        assert!(is_lit(&sim, 8, 1, 7), "score bit 0 should increment to 1 after bullseye hit");
        assert_eq!(prize_count(&sim), 1, "prize chest should receive 1 diamond");
        assert!(
            !fanfare_notes.contains(&1),
            "miss buzzer must be suppressed on bullseye hit, got {fanfare_notes:?}"
        );
        for note in [10u8, 13, 18] {
            assert!(
                fanfare_notes.contains(&note),
                "expected victory fanfare note {note}, got {fanfare_notes:?}"
            );
        }
    }
}
