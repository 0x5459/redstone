use crate::block::{BlockState, ComparatorMode, InstanceId, PortId};
use crate::design::{Project, WorldBlueprint};
use crate::error::CoreError;
use crate::item::{Inventory, ItemType};
use crate::math::{BlockPos, Dir, Transform};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use thiserror::Error;

/// 模块库中可复用电路模块的唯一标识。
#[derive(
    Clone, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize,
)]
pub struct ModuleId(pub String);

impl From<&str> for ModuleId {
    fn from(value: &str) -> Self {
        Self(value.to_string())
    }
}

impl From<String> for ModuleId {
    fn from(value: String) -> Self {
        Self(value)
    }
}

/// 引脚跨界传输类型。
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum PortKind {
    /// 0..=15 完整模拟红石信号（0 刻、0 衰减）。
    Redstone,
    /// 零延迟透明物品流代理接口。
    Item,
}

/// 引脚传输方向。
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum PortDir {
    Input,
    Output,
    Inout,
}

impl PortDir {
    #[inline]
    pub const fn accepts_external_in(self) -> bool {
        matches!(self, PortDir::Input | PortDir::Inout)
    }

    #[inline]
    pub const fn drives_external_out(self) -> bool {
        matches!(self, PortDir::Output | PortDir::Inout)
    }
}

/// 封装芯片外表面引脚定义。
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct PortDef {
    pub id: PortId,
    pub name: String,
    pub kind: PortKind,
    pub dir: PortDir,
    pub local_pos: [u8; 3],
    pub outer_face: Dir,
}

/// 实例级初态配置插槽的目标位置。
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ConfigTarget {
    BlockAt(BlockPos),
    NativeParam,
}

/// 实例级初态配置值。
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ConfigValue {
    Inventory(Inventory),
    Bool(bool),
    RepeaterDelay(u8),
    ComparatorMode(ComparatorMode),
    Integer(i64),
    Bytes(Vec<u8>),
}

impl ConfigValue {
    pub fn same_kind(&self, other: &Self) -> bool {
        core::mem::discriminant(self) == core::mem::discriminant(other)
    }
}

/// 模块可暴露的命名初态配置项（Config Slot）。
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ConfigSlotDef {
    pub key: String,
    pub target: ConfigTarget,
    pub default_value: ConfigValue,
}

/// 模块实现体：真实 3D 红石子世界，或 Rust 原生代码行为模块。
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ModuleBody {
    SubWorld(WorldBlueprint),
    Native { native_type_id: String },
}

/// 模块库中的电路封装定义（Definition）。
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ModuleDef {
    pub id: ModuleId,
    pub name: String,
    pub shell_size: [u8; 3],
    pub ports: Vec<PortDef>,
    pub config_slots: Vec<ConfigSlotDef>,
    pub body: ModuleBody,
}

impl ModuleDef {
    pub fn port_by_id(&self, id: PortId) -> Option<&PortDef> {
        self.ports.iter().find(|p| p.id == id)
    }

    pub fn port_by_name(&self, name: &str) -> Option<&PortDef> {
        self.ports.iter().find(|p| p.name == name)
    }
}

/// 父世界中的芯片实例摆放规格（活引用，不拷贝内部方块）。
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct InstanceSpec {
    pub id: InstanceId,
    pub label: Option<String>,
    pub module_id: ModuleId,
    pub origin: BlockPos,
    pub transform: Transform,
    pub config_overrides: BTreeMap<String, ConfigValue>,
}

/// 引擎提供给原生行为芯片的受控上下文。
pub struct NativeCtx<'a> {
    pub tick: u64,
    /// 各 `Input` / `Inout` 引脚上的外部驱动信号（对 `Inout` 不含自身输出贡献，防止自锁）。
    pub redstone_inputs: &'a BTreeMap<PortId, u8>,
    /// 本芯片对 `Output` / `Inout` 引脚驱动的输出信号（0..=15）。
    pub redstone_outputs: &'a mut BTreeMap<PortId, u8>,
    /// 可选：预约未来某个精确游戏刻唤醒执行 `on_tick`（适合时钟/定时器/状态机）。
    pub next_wakeup: &'a mut Option<u64>,
}

/// Rust 原生行为模块接口，与 3D 封装模块共享同一外壳与引脚契约。
pub trait NativeModule: Send {
    fn on_tick(&mut self, ctx: &mut NativeCtx<'_>);

    fn can_accept_item(&self, _port: PortId, _item: &ItemType) -> bool {
        false
    }

    fn push_item(&mut self, _port: PortId, _item: &ItemType) -> bool {
        false
    }

    fn pull_item(&mut self, _port: PortId) -> Option<ItemType> {
        None
    }

    fn comparator_level(&self, _port: PortId) -> u8 {
        0
    }

    fn save_state(&self) -> serde_json::Value {
        serde_json::Value::Null
    }

    fn load_state(&mut self, _state: &serde_json::Value) -> Result<(), CoreError> {
        Ok(())
    }
}

/// 原生行为模块工厂。
pub trait NativeFactory: Send + Sync {
    fn type_id(&self) -> &str;
    fn create(
        &self,
        def: &ModuleDef,
        config: &BTreeMap<String, ConfigValue>,
    ) -> Result<Box<dyn NativeModule>, CoreError>;
}

/// 原生模块工厂注册表。
#[derive(Default)]
pub struct NativeRegistry {
    factories: BTreeMap<String, Box<dyn NativeFactory>>,
}

impl NativeRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register<F: NativeFactory + 'static>(&mut self, factory: F) {
        self.factories
            .insert(factory.type_id().to_string(), Box::new(factory));
    }

    pub fn contains(&self, type_id: &str) -> bool {
        self.factories.contains_key(type_id)
    }

    pub fn create(
        &self,
        type_id: &str,
        def: &ModuleDef,
        config: &BTreeMap<String, ConfigValue>,
    ) -> Result<Box<dyn NativeModule>, CoreError> {
        let factory = self
            .factories
            .get(type_id)
            .ok_or_else(|| CoreError::NativeTypeNotFound(type_id.to_string()))?;
        factory.create(def, config)
    }
}

/// 蓝图与模块库静态校验错误。
#[derive(Clone, Debug, Eq, PartialEq, Error)]
pub enum ValidationError {
    #[error("cyclic module dependency detected: {0:?}")]
    CycleDetected(Vec<ModuleId>),

    #[error("module '{module_id:?}' has zero dimension in shell_size {shell_size:?}")]
    InvalidShellSize {
        module_id: ModuleId,
        shell_size: [u8; 3],
    },

    #[error("module '{module_id:?}' port {port_id:?} ('{name}') is duplicated")]
    DuplicatePort {
        module_id: ModuleId,
        port_id: PortId,
        name: String,
    },

    #[error("module '{module_id:?}' port {port_id:?} at {local_pos:?} face {outer_face:?} is not on outer surface")]
    PortNotOnOuterSurface {
        module_id: ModuleId,
        port_id: PortId,
        local_pos: [u8; 3],
        outer_face: Dir,
    },

    #[error("module '{module_id:?}' has duplicate port binding on face ({local_pos:?}, {outer_face:?})")]
    DuplicatePortFace {
        module_id: ModuleId,
        local_pos: [u8; 3],
        outer_face: Dir,
    },

    #[error("module '{module_id:?}' port {port_id:?} missing or mismatched internal anchor block")]
    PortAnchorMismatch {
        module_id: ModuleId,
        port_id: PortId,
    },

    #[error("module '{module_id:?}' has orphan internal port block {port_id:?} at {pos:?}")]
    OrphanInternalPort {
        module_id: ModuleId,
        port_id: PortId,
        pos: BlockPos,
    },

    #[error("module '{module_id:?}' references unknown native_type_id '{native_type_id}'")]
    UnknownNativeType {
        module_id: ModuleId,
        native_type_id: String,
    },

    #[error("world '{scope}' instance {instance_id:?} references missing module '{module_id:?}'")]
    MissingModule {
        scope: String,
        instance_id: InstanceId,
        module_id: ModuleId,
    },

    #[error("world '{scope}' instance {instance_id:?} shell at {pos:?} collides with existing block or chip")]
    ShellCollision {
        scope: String,
        instance_id: InstanceId,
        pos: BlockPos,
    },

    #[error("world '{scope}' instance {instance_id:?} shell at {pos:?} exceeds world bounds")]
    ShellOutOfBounds {
        scope: String,
        instance_id: InstanceId,
        pos: BlockPos,
    },

    #[error("module '{module_id:?}' config slot '{key}' target is invalid or incompatible")]
    InvalidConfigSlot { module_id: ModuleId, key: String },

    #[error("world '{scope}' instance {instance_id:?} config override '{key}' is unknown or type-mismatched")]
    InvalidConfigOverride {
        scope: String,
        instance_id: InstanceId,
        key: String,
    },
}

/// 对整个 `Project`（包含模块库无环性、端口绑定、外壳冲突、配置插槽与原生工厂）执行全量静态校验。
pub fn validate_project(
    project: &Project,
    natives: &NativeRegistry,
) -> Result<(), Vec<ValidationError>> {
    let mut errors = Vec::new();

    // 1. 模块依赖图三色 DFS 环检测
    detect_cycles(&project.modules, &mut errors);

    // 2. 校验每个模块定义自身（外壳尺寸、外表面引脚、内部锚点、ConfigSlot、原生工厂）
    for (key_id, def) in &project.modules {
        validate_module_def(key_id, def, natives, &mut errors);
    }

    // 3. 校验 Root 与每个 SubWorld 模块内部的芯片实例摆放
    validate_blueprint_instances("root", &project.root, &project.modules, &mut errors);
    for (mid, def) in &project.modules {
        if let ModuleBody::SubWorld(bp) = &def.body {
            validate_blueprint_instances(&mid.0, bp, &project.modules, &mut errors);
        }
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

fn detect_cycles(modules: &BTreeMap<ModuleId, ModuleDef>, errors: &mut Vec<ValidationError>) {
    // 0 = 未访问, 1 = 访问中(栈内), 2 = 已完成
    let mut color: BTreeMap<&ModuleId, u8> = BTreeMap::new();
    let mut stack: Vec<ModuleId> = Vec::new();

    fn dfs<'a>(
        u: &'a ModuleId,
        modules: &'a BTreeMap<ModuleId, ModuleDef>,
        color: &mut BTreeMap<&'a ModuleId, u8>,
        stack: &mut Vec<ModuleId>,
        errors: &mut Vec<ValidationError>,
    ) {
        color.insert(u, 1);
        stack.push(u.clone());
        if let Some(def) = modules.get(u)
            && let ModuleBody::SubWorld(bp) = &def.body
        {
            for inst in bp.instances.values() {
                if let Some((next_key, _)) = modules.get_key_value(&inst.module_id) {
                    match color.get(next_key).copied().unwrap_or(0) {
                        0 => dfs(next_key, modules, color, stack, errors),
                        1 => {
                            if let Some(start) = stack.iter().position(|m| m == next_key) {
                                let mut cycle = stack[start..].to_vec();
                                cycle.push(next_key.clone());
                                errors.push(ValidationError::CycleDetected(cycle));
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        stack.pop();
        color.insert(u, 2);
    }

    for mid in modules.keys() {
        if color.get(mid).copied().unwrap_or(0) == 0 {
            dfs(mid, modules, &mut color, &mut stack, errors);
        }
    }
}

fn validate_module_def(
    module_id: &ModuleId,
    def: &ModuleDef,
    natives: &NativeRegistry,
    errors: &mut Vec<ValidationError>,
) {
    let [w, h, d] = def.shell_size;
    if w == 0 || h == 0 || d == 0 {
        errors.push(ValidationError::InvalidShellSize {
            module_id: module_id.clone(),
            shell_size: def.shell_size,
        });
    }

    let mut seen_ids = BTreeSet::new();
    let mut seen_names = BTreeSet::new();
    let mut seen_faces = BTreeSet::new();
    for p in &def.ports {
        if !seen_ids.insert(p.id) || !seen_names.insert(p.name.as_str()) {
            errors.push(ValidationError::DuplicatePort {
                module_id: module_id.clone(),
                port_id: p.id,
                name: p.name.clone(),
            });
        }
        let [lx, ly, lz] = p.local_pos;
        let inside = lx < w && ly < h && lz < d;
        let (dx, dy, dz) = p.outer_face.delta();
        let nx = lx as i32 + dx;
        let ny = ly as i32 + dy;
        let nz = lz as i32 + dz;
        let outside =
            nx < 0 || nx >= w as i32 || ny < 0 || ny >= h as i32 || nz < 0 || nz >= d as i32;
        if !inside || !outside {
            errors.push(ValidationError::PortNotOnOuterSurface {
                module_id: module_id.clone(),
                port_id: p.id,
                local_pos: p.local_pos,
                outer_face: p.outer_face,
            });
        }
        if !seen_faces.insert((p.local_pos, p.outer_face)) {
            errors.push(ValidationError::DuplicatePortFace {
                module_id: module_id.clone(),
                local_pos: p.local_pos,
                outer_face: p.outer_face,
            });
        }
    }

    match &def.body {
        ModuleBody::SubWorld(bp) => {
            // 扫描内部所有端口锚点方块
            let mut inner_ports: BTreeMap<PortId, Vec<(BlockPos, PortKind)>> = BTreeMap::new();
            for (&pos, &state) in &bp.blocks {
                match state {
                    BlockState::RedstonePort { port_id, .. } => {
                        inner_ports.entry(port_id).or_default().push((pos, PortKind::Redstone));
                    }
                    BlockState::ItemPort { port_id, .. } => {
                        inner_ports.entry(port_id).or_default().push((pos, PortKind::Item));
                    }
                    _ => {}
                }
            }

            let declared_ids: BTreeSet<PortId> = def.ports.iter().map(|p| p.id).collect();
            for p in &def.ports {
                match inner_ports.get(&p.id) {
                    Some(list) if list.len() == 1 && list[0].1 == p.kind => {}
                    _ => {
                        errors.push(ValidationError::PortAnchorMismatch {
                            module_id: module_id.clone(),
                            port_id: p.id,
                        });
                    }
                }
            }
            for (pid, list) in &inner_ports {
                if !declared_ids.contains(pid) {
                    for &(pos, _) in list {
                        errors.push(ValidationError::OrphanInternalPort {
                            module_id: module_id.clone(),
                            port_id: *pid,
                            pos,
                        });
                    }
                }
            }

            // 校验 ConfigSlot 目标块类型匹配
            for slot in &def.config_slots {
                match &slot.target {
                    ConfigTarget::BlockAt(pos) => {
                        let st = bp.get_block(*pos);
                        let ok = match &slot.default_value {
                            ConfigValue::Inventory(_) => st.has_inventory(),
                            ConfigValue::Bool(_) => matches!(
                                st,
                                BlockState::Lever { .. } | BlockState::CopperBulb { .. }
                            ),
                            ConfigValue::RepeaterDelay(d) => {
                                matches!(st, BlockState::Repeater { .. }) && (1..=4).contains(d)
                            }
                            ConfigValue::ComparatorMode(_) => {
                                matches!(st, BlockState::Comparator { .. })
                            }
                            _ => false,
                        };
                        if !ok {
                            errors.push(ValidationError::InvalidConfigSlot {
                                module_id: module_id.clone(),
                                key: slot.key.clone(),
                            });
                        }
                    }
                    ConfigTarget::NativeParam => {
                        errors.push(ValidationError::InvalidConfigSlot {
                            module_id: module_id.clone(),
                            key: slot.key.clone(),
                        });
                    }
                }
            }
        }
        ModuleBody::Native { native_type_id } => {
            if !natives.contains(native_type_id) {
                errors.push(ValidationError::UnknownNativeType {
                    module_id: module_id.clone(),
                    native_type_id: native_type_id.clone(),
                });
            }
        }
    }
}

fn validate_blueprint_instances(
    scope: &str,
    bp: &WorldBlueprint,
    modules: &BTreeMap<ModuleId, ModuleDef>,
    errors: &mut Vec<ValidationError>,
) {
    let mut occupied: BTreeSet<BlockPos> = BTreeSet::new();
    for (&inst_id, inst) in &bp.instances {
        let Some(def) = modules.get(&inst.module_id) else {
            errors.push(ValidationError::MissingModule {
                scope: scope.to_string(),
                instance_id: inst_id,
                module_id: inst.module_id.clone(),
            });
            continue;
        };

        let [rw, rh, rd] = inst.transform.rotated_size(def.shell_size);
        for lx in 0..rw {
            for ly in 0..rh {
                for lz in 0..rd {
                    let pos = BlockPos::new(
                        inst.origin.x + lx as i32,
                        inst.origin.y + ly as i32,
                        inst.origin.z + lz as i32,
                    );
                    if let Some(bounds) = bp.bounds
                        && !bounds.contains(pos)
                    {
                        errors.push(ValidationError::ShellOutOfBounds {
                            scope: scope.to_string(),
                            instance_id: inst_id,
                            pos,
                        });
                    }
                    if !bp.get_block(pos).is_air() || !occupied.insert(pos) {
                        errors.push(ValidationError::ShellCollision {
                            scope: scope.to_string(),
                            instance_id: inst_id,
                            pos,
                        });
                    }
                }
            }
        }

        // 校验 ConfigOverride
        for (key, val) in &inst.config_overrides {
            let valid = def
                .config_slots
                .iter()
                .find(|s| &s.key == key)
                .is_some_and(|slot| {
                    slot.default_value.same_kind(val)
                        && match val {
                            ConfigValue::RepeaterDelay(d) => (1..=4).contains(d),
                            _ => true,
                        }
                });
            if !valid {
                errors.push(ValidationError::InvalidConfigOverride {
                    scope: scope.to_string(),
                    instance_id: inst_id,
                    key: key.clone(),
                });
            }
        }
    }
}
