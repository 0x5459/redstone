use crate::design::Project;
use crate::error::CoreError;
use crate::module::{ModuleBody, ModuleDef, ModuleId};
use crate::sim::SimSnapshot;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};

/// 可独立分享/导入的自包含模块蓝图包（自动携带入口模块及其全部递归依赖子模块）。
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ModuleBundle {
    pub schema_version: u32,
    pub entry_module: ModuleId,
    pub modules: BTreeMap<ModuleId, ModuleDef>,
}

impl ModuleBundle {
    pub const SCHEMA_VERSION: u32 = 1;
}

/// 将编辑态 `Project` 编码为版本化 JSON（纯内存，兼容 WASM）。
pub fn encode_project_json(project: &Project, pretty: bool) -> Result<String, CoreError> {
    if pretty {
        Ok(serde_json::to_string_pretty(project)?)
    } else {
        Ok(serde_json::to_string(project)?)
    }
}

/// 从版本化 JSON 解码 `Project`，校验 `schema_version`。
pub fn decode_project_json(input: &str) -> Result<Project, CoreError> {
    let project: Project = serde_json::from_str(input)?;
    if project.schema_version != Project::SCHEMA_VERSION {
        return Err(CoreError::UnsupportedSchemaVersion {
            found: project.schema_version,
            supported: Project::SCHEMA_VERSION,
        });
    }
    Ok(project)
}

/// 从项目中导出单个模块及其全部递归依赖子模块，生成可跨项目/网页分享的 `ModuleBundle`。
pub fn export_module_bundle(
    project: &Project,
    entry: &ModuleId,
) -> Result<ModuleBundle, CoreError> {
    if !project.modules.contains_key(entry) {
        return Err(CoreError::ModuleNotFound(entry.0.clone()));
    }
    let mut collected = BTreeMap::new();
    let mut queue = VecDeque::new();
    queue.push_back(entry.clone());

    while let Some(mid) = queue.pop_front() {
        if collected.contains_key(&mid) {
            continue;
        }
        let def = project
            .modules
            .get(&mid)
            .ok_or_else(|| CoreError::ModuleNotFound(mid.0.clone()))?;
        if let ModuleBody::SubWorld(bp) = &def.body {
            for inst in bp.instances.values() {
                if !collected.contains_key(&inst.module_id) {
                    queue.push_back(inst.module_id.clone());
                }
            }
        }
        collected.insert(mid, def.clone());
    }

    Ok(ModuleBundle {
        schema_version: ModuleBundle::SCHEMA_VERSION,
        entry_module: entry.clone(),
        modules: collected,
    })
}

/// 将分享的 `ModuleBundle` 导入到目标项目模块库中，返回本次写入的模块 ID 列表。
pub fn import_module_bundle(
    project: &mut Project,
    bundle: ModuleBundle,
    overwrite: bool,
) -> Result<Vec<ModuleId>, CoreError> {
    if bundle.schema_version != ModuleBundle::SCHEMA_VERSION {
        return Err(CoreError::UnsupportedSchemaVersion {
            found: bundle.schema_version,
            supported: ModuleBundle::SCHEMA_VERSION,
        });
    }
    if !overwrite {
        for mid in bundle.modules.keys() {
            if project.modules.contains_key(mid) {
                return Err(CoreError::ModuleAlreadyExists(mid.0.clone()));
            }
        }
    }
    let mut imported = Vec::with_capacity(bundle.modules.len());
    for (mid, def) in bundle.modules {
        project.modules.insert(mid.clone(), def);
        imported.push(mid);
    }
    Ok(imported)
}

pub fn encode_module_bundle_json(bundle: &ModuleBundle, pretty: bool) -> Result<String, CoreError> {
    if pretty {
        Ok(serde_json::to_string_pretty(bundle)?)
    } else {
        Ok(serde_json::to_string(bundle)?)
    }
}

pub fn decode_module_bundle_json(input: &str) -> Result<ModuleBundle, CoreError> {
    let bundle: ModuleBundle = serde_json::from_str(input)?;
    if bundle.schema_version != ModuleBundle::SCHEMA_VERSION {
        return Err(CoreError::UnsupportedSchemaVersion {
            found: bundle.schema_version,
            supported: ModuleBundle::SCHEMA_VERSION,
        });
    }
    Ok(bundle)
}

pub fn encode_snapshot_json(snapshot: &SimSnapshot, pretty: bool) -> Result<String, CoreError> {
    if pretty {
        Ok(serde_json::to_string_pretty(snapshot)?)
    } else {
        Ok(serde_json::to_string(snapshot)?)
    }
}

pub fn decode_snapshot_json(input: &str) -> Result<SimSnapshot, CoreError> {
    let snapshot: SimSnapshot = serde_json::from_str(input)?;
    if snapshot.schema_version != SimSnapshot::SCHEMA_VERSION {
        return Err(CoreError::UnsupportedSchemaVersion {
            found: snapshot.schema_version,
            supported: SimSnapshot::SCHEMA_VERSION,
        });
    }
    Ok(snapshot)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::BlockState;
    use crate::design::WorldBuilder;
    use crate::math::{BlockPos, HorizontalDir};

    #[test]
    fn project_json_roundtrip_preserves_blocks_and_rules() {
        let project = WorldBuilder::new()
            .set(0, 0, 0, BlockState::Solid)
            .set(0, 1, 0, BlockState::wire())
            .set(1, 1, 0, BlockState::repeater(HorizontalDir::East, 3))
            .into_project();

        let json = encode_project_json(&project, true).unwrap();
        let decoded = decode_project_json(&json).unwrap();
        assert_eq!(decoded, project);
        assert_eq!(
            decoded.root.get_block(BlockPos::new(1, 1, 0)),
            BlockState::repeater(HorizontalDir::East, 3)
        );
    }
}
