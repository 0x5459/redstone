use crate::block::SubWorldId;
use crate::math::BlockPos;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, VecDeque};

/// Java 版计划刻优先级（数值越小越优先执行）。
#[repr(i8)]
#[derive(Copy, Clone, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
pub enum TickPriority {
    ExtremelyHigh = -3,
    VeryHigh = -2,
    High = -1,
    #[default]
    Normal = 0,
    Low = 1,
    VeryLow = 2,
    ExtremelyLow = 3,
}

/// 单个待执行的计划刻事件，排序键严格为 `(tick, priority, seq)` 以保证确定性。
#[derive(Copy, Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
pub struct ScheduledTileTick {
    pub tick: u64,
    pub priority: TickPriority,
    pub seq: u64,
    pub world: SubWorldId,
    pub pos: BlockPos,
}

/// 确定性计划刻优先级队列，实现 Java 版同位置防重复入队语义。
#[derive(Clone, Debug, Default)]
pub struct TileTickQueue {
    heap: BinaryHeap<Reverse<ScheduledTileTick>>,
    pending: BTreeMap<(SubWorldId, BlockPos), u32>,
    next_seq: u64,
}

impl TileTickQueue {
    pub fn new() -> Self {
        Self::default()
    }

    #[inline]
    pub fn has_pending(&self, world: SubWorldId, pos: BlockPos) -> bool {
        self.pending.contains_key(&(world, pos))
    }

    /// 若该位置尚无未决计划刻，则按指定延迟与优先级入队；返回是否成功入队。
    pub fn schedule_if_absent(
        &mut self,
        world: SubWorldId,
        pos: BlockPos,
        target_tick: u64,
        priority: TickPriority,
    ) -> bool {
        let key = (world, pos);
        if self.pending.contains_key(&key) {
            return false;
        }
        let seq = self.next_seq;
        self.next_seq += 1;
        self.pending.insert(key, 1);
        self.heap.push(Reverse(ScheduledTileTick {
            tick: target_tick,
            priority,
            seq,
            world,
            pos,
        }));
        true
    }

    /// 弹出所有到期（`tick <= current_tick`）的计划刻，并在返回前清理 pending 标记，
    /// 以便处理函数可以立即预约下一阶段计划刻（例如侦测器亮起后再预约熄灭）。
    pub fn pop_due(&mut self, current_tick: u64) -> Option<ScheduledTileTick> {
        let is_due = self
            .heap
            .peek()
            .is_some_and(|Reverse(item)| item.tick <= current_tick);
        if !is_due {
            return None;
        }
        let Reverse(item) = self.heap.pop()?;
        let key = (item.world, item.pos);
        if let Some(cnt) = self.pending.get_mut(&key) {
            if *cnt <= 1 {
                self.pending.remove(&key);
            } else {
                *cnt -= 1;
            }
        }
        Some(item)
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.heap.is_empty()
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.heap.len()
    }

    pub fn export_entries(&self) -> (Vec<ScheduledTileTick>, u64) {
        let mut entries: Vec<ScheduledTileTick> =
            self.heap.iter().map(|Reverse(item)| *item).collect();
        entries.sort();
        (entries, self.next_seq)
    }

    pub fn from_entries(entries: &[ScheduledTileTick], next_seq: u64) -> Self {
        let mut q = Self {
            heap: BinaryHeap::new(),
            pending: BTreeMap::new(),
            next_seq,
        };
        for &item in entries {
            *q.pending.entry((item.world, item.pos)).or_insert(0) += 1;
            q.heap.push(Reverse(item));
        }
        q
    }
}

/// Phase 2 方块事件类型（音符盒演奏、活塞伸出/收回）。
#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum BlockEventKind {
    NoteBlockPlay { note: u8 },
    PistonExtend { sticky: bool, facing: crate::math::Dir },
    PistonRetract { sticky: bool, facing: crate::math::Dir },
}

#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct BlockEvent {
    pub world: SubWorldId,
    pub pos: BlockPos,
    pub kind: BlockEventKind,
}

#[derive(Clone, Debug, Default)]
pub struct BlockEventQueue {
    queue: VecDeque<BlockEvent>,
}

impl BlockEventQueue {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, event: BlockEvent) {
        self.queue.push_back(event);
    }

    pub fn push_unique(&mut self, event: BlockEvent) {
        if !self.queue.contains(&event) {
            self.queue.push_back(event);
        }
    }

    pub fn pop(&mut self) -> Option<BlockEvent> {
        self.queue.pop_front()
    }

    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    pub fn export_entries(&self) -> Vec<BlockEvent> {
        self.queue.iter().copied().collect()
    }

    pub fn from_entries(entries: &[BlockEvent]) -> Self {
        Self {
            queue: entries.iter().copied().collect(),
        }
    }
}
