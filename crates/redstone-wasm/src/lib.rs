pub mod presets;
pub mod stdlib;

use redstone_core::{
    BlockPos, BlockState, ChipBackend, ComparatorMode, Dir, EditAction, EditHistory, InstanceId, InstancePath, InstanceSpec, ModuleBody, ModuleDef, ModuleId, NativeRegistry,
    PortDef, PortDir, PortId, PortKind, Project, Rotation90, ScopedDelta, SimCommand, Simulation,
    Transform, WorldBlueprint, decode_module_bundle_json, decode_project_json,
    decode_snapshot_json, encode_module_bundle_json, encode_project_json, encode_snapshot_json,
    export_module_bundle, import_module_bundle, validate_project,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use wasm_bindgen::prelude::*;

fn js_err(msg: impl ToString) -> JsValue {
    JsValue::from_str(&msg.to_string())
}

fn parse_path(path_json: &str) -> Result<InstancePath, JsValue> {
    let ids: Vec<u32> = serde_json::from_str(path_json).map_err(js_err)?;
    Ok(InstancePath(ids.into_iter().map(InstanceId).collect()))
}

#[derive(Serialize)]
struct BreadcrumbView {
    instance_id: u32,
    label: String,
    module_id: String,
}

#[derive(Serialize)]
struct BlockEntryView {
    pos: [i32; 3],
    state: BlockState,
}

#[derive(Serialize)]
struct MovingBlockView {
    pos: [i32; 3],
    dir: Dir,
    progress: u8,
    payload: BlockState,
}

#[derive(Serialize)]
struct ChipPortView {
    id: u16,
    name: String,
    kind: PortKind,
    dir: PortDir,
    world_pos: [i32; 3],
    outer_face: Dir,
    power: u8,
}

#[derive(Serialize)]
struct ChipView {
    id: u32,
    label: String,
    module_id: String,
    module_name: String,
    origin: [i32; 3],
    shell_size: [u8; 3],
    rotated_size: [u8; 3],
    transform: Transform,
    is_native: bool,
    ports: Vec<ChipPortView>,
}

#[derive(Serialize)]
struct InventoryView {
    pos: [i32; 3],
    comparator: u8,
    total: u32,
    slots: Vec<Option<(String, u8, u8)>>,
}

#[derive(Serialize)]
struct DroppedItemView {
    pos: [i32; 3],
    total: u32,
    first_item: String,
}

#[derive(Serialize)]
struct ModuleSummaryView {
    id: String,
    name: String,
    shell_size: [u8; 3],
    ports: Vec<PortDef>,
}

#[derive(Serialize)]
struct ViewState {
    path: Vec<u32>,
    breadcrumbs: Vec<BreadcrumbView>,
    tick: u64,
    quiescent: bool,
    blocks: Vec<BlockEntryView>,
    moving_blocks: Vec<MovingBlockView>,
    chips: Vec<ChipView>,
    inventories: Vec<InventoryView>,
    dropped_items: Vec<DroppedItemView>,
    modules: Vec<ModuleSummaryView>,
    can_undo: bool,
    can_redo: bool,
}

#[derive(Serialize)]
struct StepPayload {
    tick: u64,
    quiescent: bool,
    deltas: Vec<ScopedDelta>,
}

#[derive(Deserialize)]
struct EncapsulatePortInput {
    internal_pos: [i32; 3],
    name: String,
    kind: PortKind,
    dir: PortDir,
    local_pos: [u8; 3],
    outer_face: Dir,
    #[serde(default)]
    inner_face: Option<Dir>,
}

#[derive(Deserialize)]
struct EncapsulateRequest {
    module_id: String,
    name: String,
    min: [i32; 3],
    max: [i32; 3],
    shell_size: [u8; 3],
    ports: Vec<EncapsulatePortInput>,
}

/// 面向网页 3D 工作台的 WASM 会话对象：持有编辑态 `Project` + 撤销栈 + 运行态 `Simulation`。
#[wasm_bindgen]
pub struct WasmWorkbench {
    project: Project,
    sim: Simulation,
    history: EditHistory,
    active_path: InstancePath,
    next_instance_id: u32,
}

#[wasm_bindgen]
impl WasmWorkbench {
    /// 获取所有内置可玩预设列表（JSON）。
    #[wasm_bindgen]
    pub fn list_presets() -> String {
        serde_json::to_string(&presets::preset_catalog()).unwrap_or_else(|_| "[]".to_string())
    }

    /// 按预设 ID 创建工作台（`"adder8"` / `"mechanical"` / `"sorter"` / `"sandbox"`）。
    #[wasm_bindgen(constructor)]
    pub fn new(preset_id: &str) -> Result<WasmWorkbench, JsValue> {
        let project = presets::build_preset(preset_id)
            .ok_or_else(|| js_err(format!("unknown preset '{preset_id}'")))?;
        Self::from_project_internal(project)
    }

    /// 从版本化项目 JSON 创建工作台。
    #[wasm_bindgen]
    pub fn from_project_json(json: &str) -> Result<WasmWorkbench, JsValue> {
        let project = decode_project_json(json).map_err(js_err)?;
        Self::from_project_internal(project)
    }

    fn from_project_internal(project: Project) -> Result<WasmWorkbench, JsValue> {
        let natives = NativeRegistry::new();
        let sim = Simulation::try_from_project(&project, &natives).map_err(js_err)?;
        let max_id = project
            .root
            .instances
            .keys()
            .map(|id| id.0)
            .max()
            .unwrap_or(0);
        Ok(Self {
            project,
            sim,
            history: EditHistory::new(),
            active_path: InstancePath::root(),
            next_instance_id: max_id + 1,
        })
    }

    fn rebuild_sim_preserving_path(&mut self) -> Result<(), JsValue> {
        let natives = NativeRegistry::new();
        let mut next_sim = Simulation::try_from_project(&self.project, &natives).map_err(js_err)?;
        if next_sim.resolve_world(&self.active_path).is_err() {
            self.active_path = InstancePath::root();
        }
        next_sim.subscribe(self.active_path.clone());
        self.sim = next_sim;
        Ok(())
    }

    /// 切换当前 3D 镜头所处子世界路径（自动切换 Delta 订阅）。
    #[wasm_bindgen]
    pub fn set_active_path(&mut self, path_json: &str) -> Result<(), JsValue> {
        let next = parse_path(path_json)?;
        self.sim.resolve_world(&next).map_err(js_err)?;
        if self.active_path != next {
            if !self.active_path.is_root() {
                self.sim.unsubscribe(&self.active_path);
            }
            self.sim.subscribe(next.clone());
            self.active_path = next;
        }
        Ok(())
    }

    /// 推进 `ticks` 个 20Hz 游戏刻，返回当前刻号、稳态标记与订阅路径的增量 `Delta`（含音效反馈事件）。
    #[wasm_bindgen]
    pub fn step(&mut self, ticks: u32) -> String {
        let rep = self.sim.step(u64::from(ticks));
        let payload = StepPayload {
            tick: rep.tick,
            quiescent: self.sim.is_quiescent(),
            deltas: rep.deltas,
        };
        serde_json::to_string(&payload).unwrap_or_else(|_| "{}".to_string())
    }

    /// 运行直至进入稳态或达到 `max_ticks` 上限。
    #[wasm_bindgen]
    pub fn run_until_stable(&mut self, max_ticks: u32) -> String {
        let rep = self.sim.run_until_stable(u64::from(max_ticks));
        let payload = StepPayload {
            tick: rep.tick,
            quiescent: self.sim.is_quiescent(),
            deltas: rep.deltas,
        };
        serde_json::to_string(&payload).unwrap_or_else(|_| "{}".to_string())
    }

    /// 一键从编辑态蓝图重置仿真到 tick 0。
    #[wasm_bindgen]
    pub fn reset(&mut self) -> Result<String, JsValue> {
        self.rebuild_sim_preserving_path()?;
        self.get_view_state(&serde_json::to_string(&self.active_path.0.iter().map(|i| i.0).collect::<Vec<_>>()).unwrap())
    }

    /// 获取指定子世界路径的完整渲染视图状态（支持顶层与任意深度的封装芯片钻入）。
    #[wasm_bindgen]
    pub fn get_view_state(&self, path_json: &str) -> Result<String, JsValue> {
        let path = parse_path(path_json)?;
        let crumbs_raw = self.sim.path_breadcrumbs(&path).map_err(js_err)?;
        let breadcrumbs = crumbs_raw
            .into_iter()
            .map(|(id, label, mid)| BreadcrumbView {
                instance_id: id.0,
                label,
                module_id: mid.0,
            })
            .collect();

        let blocks = self
            .sim
            .list_blocks(&path)
            .map_err(js_err)?
            .into_iter()
            .filter(|(_, st)| !matches!(st, BlockState::ChipShell { .. }))
            .map(|(p, state)| BlockEntryView {
                pos: [p.x, p.y, p.z],
                state,
            })
            .collect();

        let moving_blocks = self
            .sim
            .list_moving_blocks(&path)
            .map_err(js_err)?
            .into_iter()
            .map(|(p, mb)| MovingBlockView {
                pos: [p.x, p.y, p.z],
                dir: mb.dir,
                progress: mb.progress,
                payload: mb.payload,
            })
            .collect();

        let chips = self
            .sim
            .list_chips(&path)
            .map_err(js_err)?
            .into_iter()
            .map(|c| {
                let mod_def = self.project.modules.get(&c.module_id);
                let module_name = mod_def
                    .map(|m| m.name.clone())
                    .unwrap_or_else(|| c.module_id.0.clone());
                let ports = c
                    .outer_ports
                    .iter()
                    .map(|(&(wpos, face), b)| {
                        let pname = mod_def
                            .and_then(|m| m.port_by_id(b.port_id))
                            .map(|pd| pd.name.clone())
                            .unwrap_or_else(|| format!("P{}", b.port_id.0));
                        ChipPortView {
                            id: b.port_id.0,
                            name: pname,
                            kind: b.kind,
                            dir: b.dir,
                            world_pos: [wpos.x, wpos.y, wpos.z],
                            outer_face: face,
                            power: b.last_power,
                        }
                    })
                    .collect();

                ChipView {
                    id: c.id.0,
                    label: c
                        .label
                        .clone()
                        .unwrap_or_else(|| format!("{}#{}", c.module_id.0, c.id.0)),
                    module_id: c.module_id.0.clone(),
                    module_name,
                    origin: [c.origin.x, c.origin.y, c.origin.z],
                    shell_size: c.shell_size,
                    rotated_size: c.transform.rotated_size(c.shell_size),
                    transform: c.transform,
                    is_native: matches!(c.backend, ChipBackend::Native(_)),
                    ports,
                }
            })
            .collect();

        let inventories = self
            .sim
            .list_inventories(&path)
            .map_err(js_err)?
            .into_iter()
            .map(|(p, inv)| InventoryView {
                pos: [p.x, p.y, p.z],
                comparator: inv.comparator_signal(),
                total: inv.total_items(),
                slots: inv
                    .slots
                    .iter()
                    .map(|s| s.as_ref().map(|st| (st.item.id.clone(), st.count, st.item.max_stack)))
                    .collect(),
            })
            .collect();

        let dropped_items = self
            .sim
            .list_dropped_items(&path)
            .map_err(js_err)?
            .into_iter()
            .filter_map(|(p, list)| {
                let first = list.first()?;
                let total: u32 = list.iter().map(|d| d.stack.count as u32).sum();
                Some(DroppedItemView {
                    pos: [p.x, p.y, p.z],
                    total,
                    first_item: first.stack.item.id.clone(),
                })
            })
            .collect();

        let modules = self
            .project
            .modules
            .values()
            .map(|m| ModuleSummaryView {
                id: m.id.0.clone(),
                name: m.name.clone(),
                shell_size: m.shell_size,
                ports: m.ports.clone(),
            })
            .collect();

        let view = ViewState {
            path: path.0.iter().map(|i| i.0).collect(),
            breadcrumbs,
            tick: self.sim.tick(),
            quiescent: self.sim.is_quiescent(),
            blocks,
            moving_blocks,
            chips,
            inventories,
            dropped_items,
            modules,
            can_undo: self.history.can_undo(),
            can_redo: self.history.can_redo(),
        };
        serde_json::to_string(&view).map_err(js_err)
    }

    /// 智能交互：拨拉杆、按按钮、切换中继器档位、切换比较器模式、切换红石粉点状、调整音符盒音高。
    #[wasm_bindgen]
    pub fn interact_at(
        &mut self,
        path_json: &str,
        x: i32,
        y: i32,
        z: i32,
    ) -> Result<String, JsValue> {
        let path = parse_path(path_json)?;
        let pos = BlockPos::new(x, y, z);
        let state = self.sim.get_block(&path, pos).map_err(js_err)?;

        let deltas = match state {
            BlockState::Lever { .. } => self
                .sim
                .apply(SimCommand::ToggleLever { path: path.clone(), pos })
                .map_err(js_err)?,
            BlockState::Button { .. } => self
                .sim
                .apply(SimCommand::PressButton { path: path.clone(), pos })
                .map_err(js_err)?,
            BlockState::RedstoneWire { .. } => self
                .sim
                .apply(SimCommand::ToggleWireDotMode { path: path.clone(), pos })
                .map_err(js_err)?,
            BlockState::Repeater {
                facing,
                delay,
                powered,
                locked,
            } => {
                let next_delay = if delay >= 4 { 1 } else { delay + 1 };
                let next = BlockState::Repeater {
                    facing,
                    delay: next_delay,
                    powered,
                    locked,
                };
                if path.is_root() {
                    let _ = self.project.root.set_block(pos, next);
                }
                self.sim
                    .apply(SimCommand::SetBlock { path, pos, state: next })
                    .map_err(js_err)?
            }
            BlockState::Comparator {
                facing,
                mode,
                output,
            } => {
                let next_mode = match mode {
                    ComparatorMode::Compare => ComparatorMode::Subtract,
                    ComparatorMode::Subtract => ComparatorMode::Compare,
                };
                let next = BlockState::Comparator {
                    facing,
                    mode: next_mode,
                    output,
                };
                if path.is_root() {
                    let _ = self.project.root.set_block(pos, next);
                }
                self.sim
                    .apply(SimCommand::SetBlock { path, pos, state: next })
                    .map_err(js_err)?
            }
            BlockState::NoteBlock { note, powered } => {
                let next = BlockState::NoteBlock {
                    note: (note + 1) % 25,
                    powered,
                };
                if path.is_root() {
                    let _ = self.project.root.set_block(pos, next);
                }
                self.sim
                    .apply(SimCommand::SetBlock { path, pos, state: next })
                    .map_err(js_err)?
            }
            _ => Vec::new(),
        };

        let payload = StepPayload {
            tick: self.sim.tick(),
            quiescent: self.sim.is_quiescent(),
            deltas,
        };
        serde_json::to_string(&payload).map_err(js_err)
    }

    /// 放置或删除单个方块（顶层自动记录 Undo/Redo 撤销栈，并实时热同步至运行态仿真）。
    #[wasm_bindgen]
    pub fn set_block(
        &mut self,
        path_json: &str,
        x: i32,
        y: i32,
        z: i32,
        state_json: &str,
    ) -> Result<String, JsValue> {
        let path = parse_path(path_json)?;
        let pos = BlockPos::new(x, y, z);
        let state: BlockState = serde_json::from_str(state_json).map_err(js_err)?;

        // 防止覆盖芯片外壳
        if matches!(
            self.sim.get_block(&path, pos).map_err(js_err)?,
            BlockState::ChipShell { .. }
        ) {
            return Err(js_err("cannot overwrite chip shell directly; remove chip first"));
        }

        if path.is_root() {
            self.history
                .set_block(&mut self.project.root, pos, state)
                .map_err(js_err)?;
        }
        let deltas = self
            .sim
            .apply(SimCommand::SetBlock { path, pos, state })
            .map_err(js_err)?;
        let payload = StepPayload {
            tick: self.sim.tick(),
            quiescent: self.sim.is_quiescent(),
            deltas,
        };
        serde_json::to_string(&payload).map_err(js_err)
    }

    /// 在顶层世界放置一颗模块库中的封装芯片（支持 4 向旋转与 X 镜像），立即校验并刷新仿真。
    #[wasm_bindgen]
    pub fn place_chip(
        &mut self,
        module_id: &str,
        x: i32,
        y: i32,
        z: i32,
        rot: u8,
        mirror_x: bool,
    ) -> Result<String, JsValue> {
        let rotation = match rot % 4 {
            1 => Rotation90::R90,
            2 => Rotation90::R180,
            3 => Rotation90::R270,
            _ => Rotation90::R0,
        };
        let inst_id = InstanceId(self.next_instance_id);
        self.next_instance_id += 1;

        let spec = InstanceSpec {
            id: inst_id,
            label: Some(format!("{module_id}#{}", inst_id.0)),
            module_id: ModuleId(module_id.to_string()),
            origin: BlockPos::new(x, y, z),
            transform: Transform::new(rotation, mirror_x),
            config_overrides: BTreeMap::new(),
        };

        self.history
            .execute(&mut self.project.root, EditAction::PlaceInstance { spec })
            .map_err(js_err)?;

        // 若放置导致外壳冲突或越界，立即回滚该编辑并返回明确错误
        if let Err(err) = self.rebuild_sim_preserving_path() {
            let _ = self.history.undo(&mut self.project.root);
            let _ = self.rebuild_sim_preserving_path();
            return Err(err);
        }
        self.get_view_state("[]")
    }

    /// 移除顶层世界的一颗封装芯片实例（支持 Undo 撤销恢复）。
    #[wasm_bindgen]
    pub fn remove_chip(&mut self, instance_id: u32) -> Result<String, JsValue> {
        let id = InstanceId(instance_id);
        let spec = self
            .project
            .root
            .instances
            .get(&id)
            .cloned()
            .ok_or_else(|| js_err(format!("chip instance {instance_id} not found")))?;
        self.history
            .execute(&mut self.project.root, EditAction::RemoveInstance { spec })
            .map_err(js_err)?;
        self.rebuild_sim_preserving_path()?;
        self.get_view_state("[]")
    }

    #[wasm_bindgen]
    pub fn undo(&mut self) -> Result<String, JsValue> {
        if self.history.undo(&mut self.project.root).map_err(js_err)? {
            self.rebuild_sim_preserving_path()?;
        }
        self.get_view_state("[]")
    }

    #[wasm_bindgen]
    pub fn redo(&mut self) -> Result<String, JsValue> {
        if self.history.redo(&mut self.project.root).map_err(js_err)? {
            self.rebuild_sim_preserving_path()?;
        }
        self.get_view_state("[]")
    }

    /// 将当前顶层世界指定 3D 包围盒内的电路一键封装为新的紧凑黑盒芯片模块，立即加入模块库！
    #[wasm_bindgen]
    pub fn encapsulate_region(&mut self, req_json: &str) -> Result<String, JsValue> {
        let req: EncapsulateRequest = serde_json::from_str(req_json).map_err(js_err)?;
        let min = BlockPos::new(
            req.min[0].min(req.max[0]),
            req.min[1].min(req.max[1]),
            req.min[2].min(req.max[2]),
        );
        let max = BlockPos::new(
            req.min[0].max(req.max[0]),
            req.min[1].max(req.max[1]),
            req.min[2].max(req.max[2]),
        );

        let mut sub_bp = WorldBlueprint::new();
        for (&pos, &state) in &self.project.root.blocks {
            if pos.x >= min.x
                && pos.x <= max.x
                && pos.y >= min.y
                && pos.y <= max.y
                && pos.z >= min.z
                && pos.z <= max.z
            {
                let norm = BlockPos::new(pos.x - min.x, pos.y - min.y, pos.z - min.z);
                sub_bp.set_block(norm, state).map_err(js_err)?;
                if let Some(inv) = self.project.root.inventories.get(&pos) {
                    let _ = sub_bp.set_inventory(norm, inv.clone());
                }
            }
        }
        // 复制落在选区内的嵌套子芯片实例
        for (&inst_id, inst) in &self.project.root.instances {
            let o = inst.origin;
            if o.x >= min.x
                && o.x <= max.x
                && o.y >= min.y
                && o.y <= max.y
                && o.z >= min.z
                && o.z <= max.z
            {
                let mut cloned = inst.clone();
                cloned.origin = BlockPos::new(o.x - min.x, o.y - min.y, o.z - min.z);
                sub_bp.instances.insert(inst_id, cloned);
            }
        }

        // 将用户选定的内部接口坐标转换为内部锚点方块并声明外部引脚
        let mut ports = Vec::with_capacity(req.ports.len());
        for (idx, p) in req.ports.into_iter().enumerate() {
            let pid = PortId(idx as u16);
            let norm = BlockPos::new(
                p.internal_pos[0] - min.x,
                p.internal_pos[1] - min.y,
                p.internal_pos[2] - min.z,
            );
            let anchor = match p.kind {
                PortKind::Redstone => BlockState::RedstonePort {
                    port_id: pid,
                    power: 0,
                },
                PortKind::Item => BlockState::ItemPort {
                    port_id: pid,
                    inner_face: p.inner_face.unwrap_or(Dir::Down),
                },
            };
            sub_bp.set_block(norm, anchor).map_err(js_err)?;
            ports.push(PortDef {
                id: pid,
                name: p.name,
                kind: p.kind,
                dir: p.dir,
                local_pos: p.local_pos,
                outer_face: p.outer_face,
            });
        }

        let mid = ModuleId(req.module_id);
        let def = ModuleDef {
            id: mid.clone(),
            name: req.name,
            shell_size: req.shell_size,
            ports,
            config_slots: vec![],
            body: ModuleBody::SubWorld(sub_bp),
        };

        let prev = self.project.modules.insert(mid.clone(), def);
        let natives = NativeRegistry::new();
        if let Err(errs) = validate_project(&self.project, &natives) {
            if let Some(old) = prev {
                self.project.modules.insert(mid, old);
            } else {
                self.project.modules.remove(&mid);
            }
            return Err(js_err(format!("encapsulation validation failed: {errs:?}")));
        }

        self.get_view_state("[]")
    }

    #[wasm_bindgen]
    pub fn export_project_json(&self, pretty: bool) -> Result<String, JsValue> {
        encode_project_json(&self.project, pretty).map_err(js_err)
    }

    #[wasm_bindgen]
    pub fn export_module_bundle_json(&self, module_id: &str) -> Result<String, JsValue> {
        let bundle = export_module_bundle(&self.project, &ModuleId(module_id.to_string()))
            .map_err(js_err)?;
        encode_module_bundle_json(&bundle, false).map_err(js_err)
    }

    #[wasm_bindgen]
    pub fn import_module_bundle_json(
        &mut self,
        bundle_json: &str,
        overwrite: bool,
    ) -> Result<String, JsValue> {
        let bundle = decode_module_bundle_json(bundle_json).map_err(js_err)?;
        let imported = import_module_bundle(&mut self.project, bundle, overwrite).map_err(js_err)?;
        let names: Vec<String> = imported.into_iter().map(|m| m.0).collect();
        serde_json::to_string(&names).map_err(js_err)
    }

    #[wasm_bindgen]
    pub fn snapshot_json(&self) -> Result<String, JsValue> {
        let snap = self.sim.snapshot();
        encode_snapshot_json(&snap, false).map_err(js_err)
    }

    #[wasm_bindgen]
    pub fn restore_snapshot_json(&mut self, json: &str) -> Result<String, JsValue> {
        let snap = decode_snapshot_json(json).map_err(js_err)?;
        self.sim.restore(&snap).map_err(js_err)?;
        self.get_view_state(
            &serde_json::to_string(
                &self.active_path.0.iter().map(|i| i.0).collect::<Vec<_>>(),
            )
            .unwrap(),
        )
    }
}
