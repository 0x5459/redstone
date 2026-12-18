use crate::block::{BlockState, InstanceId};
use crate::error::CoreError;
use crate::item::Inventory;
use crate::math::{BlockPos, Transform, WorldBounds};
use crate::module::{ConfigValue, InstanceSpec, ModuleDef, ModuleId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// 投掷器存在多个非空槽位时的选槽策略（均为确定性）。
#[derive(Copy, Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DropperMode {
    /// 使用确定性 ChaCha PRNG 按 `(seed, tick, world_id, pos)` 选槽。
    #[default]
    DeterministicRng,
    /// 始终选取首个非空槽位。
    FirstNonEmpty,
}

/// 世界级仿真规则开关。
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct WorldRules {
    pub torch_burnout: bool,
    pub dropper_mode: DropperMode,
    pub rng_seed: u64,
    pub item_despawn_ticks: u64,
}

impl Default for WorldRules {
    fn default() -> Self {
        Self {
            torch_burnout: true,
            dropper_mode: DropperMode::DeterministicRng,
            rng_seed: 42,
            item_despawn_ticks: 6000,
        }
    }
}

/// 单个世界（主世界或模块子世界）的编辑态稀疏蓝图。
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct WorldBlueprint {
    pub bounds: Option<WorldBounds>,
    #[serde(with = "pos_map_serde")]
    pub blocks: BTreeMap<BlockPos, BlockState>,
    #[serde(with = "pos_map_serde")]
    pub inventories: BTreeMap<BlockPos, Inventory>,
    #[serde(default)]
    pub instances: BTreeMap<InstanceId, InstanceSpec>,
}

mod pos_map_serde {
    use crate::math::BlockPos;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use std::collections::BTreeMap;

    #[derive(Serialize, Deserialize)]
    struct Entry<V> {
        pos: [i32; 3],
        value: V,
    }

    pub fn serialize<S, V>(map: &BTreeMap<BlockPos, V>, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
        V: Serialize,
    {
        let entries: Vec<Entry<&V>> = map
            .iter()
            .map(|(p, v)| Entry {
                pos: [p.x, p.y, p.z],
                value: v,
            })
            .collect();
        entries.serialize(serializer)
    }

    pub fn deserialize<'de, D, V>(deserializer: D) -> Result<BTreeMap<BlockPos, V>, D::Error>
    where
        D: Deserializer<'de>,
        V: Deserialize<'de>,
    {
        let entries = Vec::<Entry<V>>::deserialize(deserializer)?;
        let mut map = BTreeMap::new();
        for e in entries {
            map.insert(BlockPos::new(e.pos[0], e.pos[1], e.pos[2]), e.value);
        }
        Ok(map)
    }
}

impl WorldBlueprint {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_bounds(bounds: WorldBounds) -> Self {
        Self {
            bounds: Some(bounds),
            ..Self::default()
        }
    }

    pub fn get_block(&self, pos: BlockPos) -> BlockState {
        self.blocks.get(&pos).copied().unwrap_or(BlockState::Air)
    }

    pub fn set_block(&mut self, pos: BlockPos, state: BlockState) -> Result<BlockState, CoreError> {
        if let Some(bounds) = self.bounds
            && !bounds.contains(pos)
        {
            return Err(CoreError::OutOfBounds { pos, bounds });
        }
        let prev = if state.is_air() {
            self.blocks.remove(&pos).unwrap_or(BlockState::Air)
        } else {
            self.blocks.insert(pos, state).unwrap_or(BlockState::Air)
        };
        if !state.has_inventory() {
            self.inventories.remove(&pos);
        }
        Ok(prev)
    }

    pub fn set_inventory(&mut self, pos: BlockPos, inv: Inventory) -> Result<Option<Inventory>, CoreError> {
        let block = self.get_block(pos);
        if !block.has_inventory() {
            return Err(CoreError::NotAContainer { pos });
        }
        Ok(self.inventories.insert(pos, inv))
    }
}

/// 可逆编辑指令，用于未来游戏编辑器实现 Ctrl+Z / Ctrl+Y 撤销重做。
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum EditAction {
    SetBlock {
        pos: BlockPos,
        before: BlockState,
        after: BlockState,
        before_inv: Option<Inventory>,
        after_inv: Option<Inventory>,
    },
    PlaceInstance {
        spec: InstanceSpec,
    },
    RemoveInstance {
        spec: InstanceSpec,
    },
    Batch(Vec<EditAction>),
}

impl EditAction {
    pub fn apply(&self, bp: &mut WorldBlueprint) -> Result<(), CoreError> {
        match self {
            EditAction::SetBlock {
                pos,
                after,
                after_inv,
                ..
            } => {
                bp.set_block(*pos, *after)?;
                if let Some(inv) = after_inv {
                    bp.set_inventory(*pos, inv.clone())?;
                } else {
                    bp.inventories.remove(pos);
                }
                Ok(())
            }
            EditAction::PlaceInstance { spec } => {
                bp.instances.insert(spec.id, spec.clone());
                Ok(())
            }
            EditAction::RemoveInstance { spec } => {
                bp.instances.remove(&spec.id);
                Ok(())
            }
            EditAction::Batch(actions) => {
                for a in actions {
                    a.apply(bp)?;
                }
                Ok(())
            }
        }
    }

    pub fn revert(&self, bp: &mut WorldBlueprint) -> Result<(), CoreError> {
        match self {
            EditAction::SetBlock {
                pos,
                before,
                before_inv,
                ..
            } => {
                bp.set_block(*pos, *before)?;
                if let Some(inv) = before_inv {
                    bp.set_inventory(*pos, inv.clone())?;
                } else {
                    bp.inventories.remove(pos);
                }
                Ok(())
            }
            EditAction::PlaceInstance { spec } => {
                bp.instances.remove(&spec.id);
                Ok(())
            }
            EditAction::RemoveInstance { spec } => {
                bp.instances.insert(spec.id, spec.clone());
                Ok(())
            }
            EditAction::Batch(actions) => {
                for a in actions.iter().rev() {
                    a.revert(bp)?;
                }
                Ok(())
            }
        }
    }
}

/// 编辑态撤销/重做历史栈。
#[derive(Clone, Debug, Default)]
pub struct EditHistory {
    undo_stack: Vec<EditAction>,
    redo_stack: Vec<EditAction>,
}

impl EditHistory {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn execute(&mut self, bp: &mut WorldBlueprint, action: EditAction) -> Result<(), CoreError> {
        action.apply(bp)?;
        self.undo_stack.push(action);
        self.redo_stack.clear();
        Ok(())
    }

    pub fn set_block(
        &mut self,
        bp: &mut WorldBlueprint,
        pos: BlockPos,
        state: BlockState,
    ) -> Result<(), CoreError> {
        let before = bp.get_block(pos);
        let before_inv = bp.inventories.get(&pos).cloned();
        let after_inv = if state.has_inventory() {
            before_inv.clone()
        } else {
            None
        };
        let action = EditAction::SetBlock {
            pos,
            before,
            after: state,
            before_inv,
            after_inv,
        };
        self.execute(bp, action)
    }

    pub fn undo(&mut self, bp: &mut WorldBlueprint) -> Result<bool, CoreError> {
        if let Some(action) = self.undo_stack.pop() {
            action.revert(bp)?;
            self.redo_stack.push(action);
            Ok(true)
        } else {
            Ok(false)
        }
    }

    pub fn redo(&mut self, bp: &mut WorldBlueprint) -> Result<bool, CoreError> {
        if let Some(action) = self.redo_stack.pop() {
            action.apply(bp)?;
            self.undo_stack.push(action);
            Ok(true)
        } else {
            Ok(false)
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }
}

/// 顶层红石项目（编辑态），包含版本信息、规则配置、模块库与根世界蓝图。
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub schema_version: u32,
    pub rules: WorldRules,
    #[serde(default)]
    pub modules: BTreeMap<ModuleId, ModuleDef>,
    pub root: WorldBlueprint,
}

impl Default for Project {
    fn default() -> Self {
        Self::new()
    }
}

impl Project {
    pub const SCHEMA_VERSION: u32 = 1;

    pub fn new() -> Self {
        Self {
            schema_version: Self::SCHEMA_VERSION,
            rules: WorldRules::default(),
            modules: BTreeMap::new(),
            root: WorldBlueprint::new(),
        }
    }

    pub fn with_rules(rules: WorldRules) -> Self {
        Self {
            schema_version: Self::SCHEMA_VERSION,
            rules,
            modules: BTreeMap::new(),
            root: WorldBlueprint::new(),
        }
    }

    pub fn add_module(&mut self, def: ModuleDef) {
        self.modules.insert(def.id.clone(), def);
    }
}

/// 面向测试与程序化搭电路的流式构造器。
pub struct WorldBuilder {
    blueprint: WorldBlueprint,
}

impl Default for WorldBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl WorldBuilder {
    pub fn new() -> Self {
        Self {
            blueprint: WorldBlueprint::new(),
        }
    }

    pub fn bounds(mut self, min: BlockPos, max: BlockPos) -> Self {
        self.blueprint.bounds = Some(WorldBounds::new(min, max));
        self
    }

    pub fn set(mut self, x: i32, y: i32, z: i32, state: BlockState) -> Self {
        self.blueprint
            .set_block(BlockPos::new(x, y, z), state)
            .expect("WorldBuilder::set coordinates must be within bounds");
        self
    }

    pub fn floor_solid(mut self, x0: i32, x1: i32, y: i32, z0: i32, z1: i32) -> Self {
        for x in x0..=x1 {
            for z in z0..=z1 {
                self = self.set(x, y, z, BlockState::Solid);
            }
        }
        self
    }

    pub fn wire_line(mut self, from: BlockPos, to: BlockPos) -> Self {
        assert!(
            (from.x == to.x && from.y == to.y) || (from.z == to.z && from.y == to.y),
            "wire_line requires an axis-aligned horizontal segment"
        );
        let (x0, x1) = (from.x.min(to.x), from.x.max(to.x));
        let (z0, z1) = (from.z.min(to.z), from.z.max(to.z));
        for x in x0..=x1 {
            for z in z0..=z1 {
                self = self.set(x, from.y, z, BlockState::wire());
            }
        }
        self
    }

    pub fn inventory(mut self, x: i32, y: i32, z: i32, inv: Inventory) -> Self {
        self.blueprint
            .set_inventory(BlockPos::new(x, y, z), inv)
            .expect("WorldBuilder::inventory target must be a container block");
        self
    }

    pub fn place_chip(
        mut self,
        id: InstanceId,
        module_id: impl Into<ModuleId>,
        origin: BlockPos,
        transform: Transform,
    ) -> Self {
        self.blueprint.instances.insert(
            id,
            InstanceSpec {
                id,
                label: None,
                module_id: module_id.into(),
                origin,
                transform,
                config_overrides: BTreeMap::new(),
            },
        );
        self
    }

    pub fn place_chip_with_config(
        mut self,
        id: InstanceId,
        label: impl Into<String>,
        module_id: impl Into<ModuleId>,
        origin: BlockPos,
        transform: Transform,
        config_overrides: BTreeMap<String, ConfigValue>,
    ) -> Self {
        self.blueprint.instances.insert(
            id,
            InstanceSpec {
                id,
                label: Some(label.into()),
                module_id: module_id.into(),
                origin,
                transform,
                config_overrides,
            },
        );
        self
    }

    pub fn build(self) -> WorldBlueprint {
        self.blueprint
    }

    pub fn into_project(self) -> Project {
        Project {
            schema_version: Project::SCHEMA_VERSION,
            rules: WorldRules::default(),
            modules: BTreeMap::new(),
            root: self.blueprint,
        }
    }

    pub fn into_project_with_rules(self, rules: WorldRules) -> Project {
        Project {
            schema_version: Project::SCHEMA_VERSION,
            rules,
            modules: BTreeMap::new(),
            root: self.blueprint,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edit_history_undo_and_redo_restores_block_and_inventory() {
        let mut bp = WorldBlueprint::new();
        let mut history = EditHistory::new();
        let pos = BlockPos::new(1, 2, 3);

        history.set_block(&mut bp, pos, BlockState::Solid).unwrap();
        assert_eq!(bp.get_block(pos), BlockState::Solid);
        assert!(history.can_undo());

        assert!(history.undo(&mut bp).unwrap());
        assert_eq!(bp.get_block(pos), BlockState::Air);
        assert!(history.can_redo());

        assert!(history.redo(&mut bp).unwrap());
        assert_eq!(bp.get_block(pos), BlockState::Solid);
    }
}
