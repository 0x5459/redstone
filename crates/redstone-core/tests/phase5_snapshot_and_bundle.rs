use redstone_core::{
    AttachFace, BlockPos, BlockState, ComparatorMode, ConfigValue, CoreError, Dir, HorizontalDir,
    HopperDir, InstanceId, InstancePath, Inventory, ItemStack, ItemType, ModuleBody, ModuleDef,
    ModuleId, NativeCtx, NativeFactory, NativeModule, NativeRegistry, PortDef, PortDir, PortId,
    PortKind, Project, SimCommand, Simulation, Transform, WorldBuilder, decode_module_bundle_json,
    decode_project_json, decode_snapshot_json, encode_module_bundle_json, encode_project_json,
    encode_snapshot_json, export_module_bundle, import_module_bundle,
};
use std::collections::BTreeMap;

fn root() -> InstancePath {
    InstancePath::root()
}

/// 可持久化内部状态的原生行为计数器（验证快照回滚也覆盖 NativeModule::save_state / load_state）。
struct StatefulNativeClock {
    step_val: u8,
}

impl NativeModule for StatefulNativeClock {
    fn on_tick(&mut self, ctx: &mut NativeCtx<'_>) {
        if ctx.tick == 0 {
            ctx.redstone_outputs.insert(PortId(0), self.step_val);
            *ctx.next_wakeup = Some(4);
            return;
        }
        self.step_val = (self.step_val + 1) % 16;
        ctx.redstone_outputs.insert(PortId(0), self.step_val);
        *ctx.next_wakeup = Some(ctx.tick + 4);
    }

    fn save_state(&self) -> serde_json::Value {
        serde_json::json!({ "step_val": self.step_val })
    }

    fn load_state(&mut self, state: &serde_json::Value) -> Result<(), CoreError> {
        self.step_val = state["step_val"]
            .as_u64()
            .ok_or_else(|| CoreError::NativeError("missing step_val".into()))?
            as u8;
        Ok(())
    }
}

struct StatefulClockFactory;
impl NativeFactory for StatefulClockFactory {
    fn type_id(&self) -> &str {
        "native:stateful_clock"
    }
    fn create(
        &self,
        _def: &ModuleDef,
        _config: &BTreeMap<String, ConfigValue>,
    ) -> Result<Box<dyn NativeModule>, CoreError> {
        Ok(Box::new(StatefulNativeClock { step_val: 0 }))
    }
}

#[test]
fn full_snapshot_json_roundtrip_replays_etho_clock_and_native_module_bit_identically() {
    // 复合动态场景：Etho 漏斗时钟（活塞动态推拉 + 漏斗冷却）+ 原生状态时钟芯片 + 比较器输出
    let mut registry = NativeRegistry::new();
    registry.register(StatefulClockFactory);

    let clock_def = ModuleDef {
        id: ModuleId::from("sclock"),
        name: "Stateful Native Clock".into(),
        shell_size: [1, 1, 1],
        ports: vec![PortDef {
            id: PortId(0),
            name: "val".into(),
            kind: PortKind::Redstone,
            dir: PortDir::Output,
            local_pos: [0, 0, 0],
            outer_face: Dir::East,
        }],
        config_slots: vec![],
        body: ModuleBody::Native {
            native_type_id: "native:stateful_clock".into(),
        },
    };

    let mut h1_inv = Inventory::hopper();
    h1_inv.slots[0] = Some(ItemStack::new(ItemType::stackable_64("minecraft:stone"), 4));

    let mut project = Project::new();
    project.add_module(clock_def);
    project.root = WorldBuilder::new()
        .floor_solid(-1, 6, 0, -1, 5)
        // Etho 漏斗时钟
        .set(2, 1, 0, BlockState::Hopper { facing: HopperDir::East, enabled: true })
        .set(3, 1, 0, BlockState::Hopper { facing: HopperDir::West, enabled: true })
        .inventory(3, 1, 0, h1_inv)
        .set(1, 1, 0, BlockState::comparator(HorizontalDir::West, ComparatorMode::Compare))
        .set(0, 1, 0, BlockState::Solid)
        .set(0, 1, 1, BlockState::wire())
        .set(1, 1, 1, BlockState::piston(true, Dir::East))
        .set(4, 1, 0, BlockState::comparator(HorizontalDir::East, ComparatorMode::Compare))
        .set(5, 1, 0, BlockState::Solid)
        .set(5, 1, 1, BlockState::wire())
        .set(4, 1, 1, BlockState::piston(true, Dir::West))
        .set(2, 1, 1, BlockState::RedstoneBlock)
        // 原生状态时钟芯片 -> 红石粉
        .place_chip(InstanceId(1), "sclock", BlockPos::new(0, 1, 4), Transform::IDENTITY)
        .set(1, 1, 4, BlockState::wire())
        .build();

    // 验证包含模块库与芯片实例的完整 Project JSON 往返编解码
    let proj_json = encode_project_json(&project, false).unwrap();
    let decoded_proj = decode_project_json(&proj_json).unwrap();
    assert_eq!(decoded_proj, project);

    let mut sim = Simulation::try_from_project(&decoded_proj, &registry).unwrap();
    // 1. 先跑 35 刻（故意停在活塞推拉/漏斗冷却中途！），然后捕获 JSON 快照
    sim.step(35);
    let snap = sim.snapshot();
    let snap_json = encode_snapshot_json(&snap, false).unwrap();
    let decoded_snap = decode_snapshot_json(&snap_json).unwrap();

    // 2. 从第 35 刻继续跑 100 刻，记录全部 Delta 与终点状态（run A）
    let run_a = sim.step(100);
    let end_wire_a = sim.read_signal(&root(), BlockPos::new(1, 1, 4)).unwrap();
    let end_rb_a = sim.get_block(&root(), BlockPos::new(2, 1, 1)).unwrap();
    let end_h0_a = sim
        .get_inventory(&root(), BlockPos::new(2, 1, 0))
        .unwrap()
        .unwrap()
        .total_items();

    // 3. 回滚到反序列化后的 JSON 快照，再跑完全相同的 100 刻（run B）
    sim.restore(&decoded_snap).unwrap();
    assert_eq!(sim.tick(), 35);
    let run_b = sim.step(100);
    let end_wire_b = sim.read_signal(&root(), BlockPos::new(1, 1, 4)).unwrap();
    let end_rb_b = sim.get_block(&root(), BlockPos::new(2, 1, 1)).unwrap();
    let end_h0_b = sim
        .get_inventory(&root(), BlockPos::new(2, 1, 0))
        .unwrap()
        .unwrap()
        .total_items();

    // 4. 逐比特、逐事件完全一致！
    assert_eq!(run_a.tick, run_b.tick);
    assert_eq!(run_a.deltas, run_b.deltas);
    assert_eq!(end_wire_a, end_wire_b);
    assert_eq!(end_rb_a, end_rb_b);
    assert_eq!(end_h0_a, end_h0_b);
}

#[test]
fn module_bundle_exports_recursive_dependencies_and_imports_into_clean_project() {
    // 构造 `not_gate`（子模块）与 `double_not`（外层嵌套引用 2 颗 `not_gate`），
    // 再加一个无关模块 `unused_mod`；导出 `double_not` 的分享包应仅含 `[not_gate, double_not]` 不含 `unused_mod`！
    let not_bp = WorldBuilder::new()
        .floor_solid(0, 3, 0, 0, 0)
        .set(0, 1, 0, BlockState::RedstonePort { port_id: PortId(0), power: 0 })
        .set(1, 1, 0, BlockState::Solid)
        .set(2, 1, 0, BlockState::torch_wall(HorizontalDir::East, true))
        .set(3, 1, 0, BlockState::RedstonePort { port_id: PortId(1), power: 0 })
        .build();
    let not_def = ModuleDef {
        id: ModuleId::from("not_gate"),
        name: "NOT Gate".into(),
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
        body: ModuleBody::SubWorld(not_bp),
    };

    let dbl_bp = WorldBuilder::new()
        .set(0, 1, 0, BlockState::RedstonePort { port_id: PortId(0), power: 0 })
        .place_chip(InstanceId(1), "not_gate", BlockPos::new(1, 1, 0), Transform::IDENTITY)
        .place_chip(InstanceId(2), "not_gate", BlockPos::new(2, 1, 0), Transform::IDENTITY)
        .set(3, 1, 0, BlockState::RedstonePort { port_id: PortId(1), power: 0 })
        .build();
    let dbl_def = ModuleDef {
        id: ModuleId::from("double_not"),
        name: "4gt Buffer (2x NOT)".into(),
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
        body: ModuleBody::SubWorld(dbl_bp),
    };

    let unused_def = ModuleDef {
        id: ModuleId::from("unused_mod"),
        name: "Unused".into(),
        shell_size: [1, 1, 1],
        ports: vec![],
        config_slots: vec![],
        body: ModuleBody::SubWorld(WorldBuilder::new().build()),
    };

    let mut source_project = Project::new();
    source_project.add_module(not_def);
    source_project.add_module(dbl_def);
    source_project.add_module(unused_def);

    // 导出分享包并走 JSON 字符串往返（模拟网页复制/粘贴蓝图分享码）
    let bundle = export_module_bundle(&source_project, &ModuleId::from("double_not")).unwrap();
    assert_eq!(bundle.modules.len(), 2);
    assert!(bundle.modules.contains_key(&ModuleId::from("not_gate")));
    assert!(bundle.modules.contains_key(&ModuleId::from("double_not")));
    assert!(!bundle.modules.contains_key(&ModuleId::from("unused_mod")));

    let bundle_json = encode_module_bundle_json(&bundle, false).unwrap();
    let decoded_bundle = decode_module_bundle_json(&bundle_json).unwrap();

    // 导入一个全新空白项目，直接摆放使用
    let mut target_project = Project::new();
    let imported = import_module_bundle(&mut target_project, decoded_bundle.clone(), false).unwrap();
    assert_eq!(imported.len(), 2);

    // 重复导入且 overwrite=false 应明确拒绝冲突
    let dup_err = import_module_bundle(&mut target_project, decoded_bundle, false).unwrap_err();
    assert!(matches!(dup_err, CoreError::ModuleAlreadyExists(_)));

    target_project.root = WorldBuilder::new()
        .floor_solid(0, 3, 0, 0, 0)
        .set(0, 1, 0, BlockState::lever(AttachFace::Floor, HorizontalDir::East, false))
        .place_chip(InstanceId(1), "double_not", BlockPos::new(1, 1, 0), Transform::IDENTITY)
        .set(2, 1, 0, BlockState::lamp(false))
        .build();

    let mut sim = Simulation::from_project(&target_project);
    sim.run_until_stable(20);
    assert_eq!(sim.read_signal(&root(), BlockPos::new(2, 1, 0)).unwrap(), 0);

    sim.apply(SimCommand::ToggleLever {
        path: root(),
        pos: BlockPos::new(0, 1, 0),
    })
    .unwrap();
    // 2 级 NOT 门精确 4 gt 延迟：第 3 刻仍灭，第 4 刻亮！
    sim.step(3);
    assert_eq!(sim.read_signal(&root(), BlockPos::new(2, 1, 0)).unwrap(), 0);
    sim.step(1);
    assert_eq!(sim.read_signal(&root(), BlockPos::new(2, 1, 0)).unwrap(), 15);
}
