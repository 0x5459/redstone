use crate::block::{BlockState, InstanceId, PortId};
use crate::math::{BlockPos, Dir};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// 从顶层 Root 到任意嵌套子世界的唯一实例路径。
#[derive(
    Clone, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize,
)]
pub struct InstancePath(pub Vec<InstanceId>);

impl InstancePath {
    pub fn root() -> Self {
        Self(Vec::new())
    }

    pub fn child(&self, instance_id: InstanceId) -> Self {
        let mut next = self.0.clone();
        next.push(instance_id);
        Self(next)
    }

    pub fn is_root(&self) -> bool {
        self.0.is_empty()
    }
}

/// 面向游戏音效与粒子特效的语义反馈事件。
#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum FeedbackKind {
    NotePlayed { note: u8 },
    PistonExtended { sticky: bool },
    PistonRetracted { sticky: bool },
    SwitchToggled { on: bool },
    TorchBurnedOut,
    DropperFired { empty: bool },
}

/// 单刻内发出的增量状态变化事件，供未来前端局部更新渲染与音效。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum DeltaEvent {
    BlockChanged {
        pos: BlockPos,
        state: BlockState,
    },
    MovingBlockUpdated {
        pos: BlockPos,
        dir: Dir,
        progress: u8,
        payload: BlockState,
    },
    MovingBlockFinished {
        pos: BlockPos,
    },
    ChipPortSignalChanged {
        instance_id: InstanceId,
        port_id: PortId,
        power: u8,
    },
    InventoryChanged {
        pos: BlockPos,
        comparator_level: u8,
        total_items: u32,
    },
    DroppedItemsChanged {
        pos: BlockPos,
        total_count: u32,
    },
    Feedback {
        pos: BlockPos,
        kind: FeedbackKind,
    },
}

/// 带有所属子世界路径的增量事件。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScopedDelta {
    pub path: InstancePath,
    pub event: DeltaEvent,
}

/// 按路径过滤 Delta 的订阅表（默认仅订阅 Root）。
#[derive(Clone, Debug)]
pub struct DeltaSubscriptions {
    paths: BTreeSet<InstancePath>,
}

impl Default for DeltaSubscriptions {
    fn default() -> Self {
        let mut paths = BTreeSet::new();
        paths.insert(InstancePath::root());
        Self { paths }
    }
}

impl DeltaSubscriptions {
    pub fn subscribe(&mut self, path: InstancePath) {
        self.paths.insert(path);
    }

    pub fn unsubscribe(&mut self, path: &InstancePath) {
        self.paths.remove(path);
    }

    pub fn is_subscribed(&self, path: &InstancePath) -> bool {
        self.paths.contains(path)
    }
}

/// 探针句柄 ID。
#[derive(Copy, Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
pub struct ProbeId(pub u32);

/// 探针观测目标，可穿透任意深度子世界。
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ProbeTarget {
    BlockPower {
        path: InstancePath,
        pos: BlockPos,
    },
    BlockLit {
        path: InstancePath,
        pos: BlockPos,
    },
    ChipPortRedstone {
        path: InstancePath,
        instance_id: InstanceId,
        port_id: PortId,
    },
    InventorySummary {
        path: InstancePath,
        pos: BlockPos,
    },
}

#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ProbeValue {
    Redstone(u8),
    Bool(bool),
    Inventory { comparator: u8, total: u32 },
}

#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct WaveformSample {
    pub tick: u64,
    pub value: ProbeValue,
}

/// 稀疏边沿采样探针：仅在采样值变化时追加记录。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProbeRuntime {
    pub id: ProbeId,
    pub name: String,
    pub target: ProbeTarget,
    pub samples: Vec<WaveformSample>,
}

impl ProbeRuntime {
    pub fn new(id: ProbeId, name: impl Into<String>, target: ProbeTarget) -> Self {
        Self {
            id,
            name: name.into(),
            target,
            samples: Vec::new(),
        }
    }

    pub fn record(&mut self, tick: u64, value: ProbeValue) {
        if self.samples.last().is_some_and(|last| last.value == value) {
            return;
        }
        self.samples.push(WaveformSample { tick, value });
    }

    pub fn latest(&self) -> Option<ProbeValue> {
        self.samples.last().map(|s| s.value)
    }
}
