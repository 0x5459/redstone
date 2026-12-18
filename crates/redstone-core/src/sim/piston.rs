use crate::block::PistonReaction;
use crate::math::{BlockPos, Dir};
use crate::world::SubWorld;

/// Java 版活塞最大可推动方块数上限。
pub const MAX_PUSH_BLOCKS: usize = 12;

/// 活塞推/拉结构求解结果。
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct PistonMovePlan {
    /// 需要整体沿 `push_dir` 移动 1 格的方块列表（按移动顺序排列）。
    pub to_push: Vec<BlockPos>,
    /// 移动前需先破坏清除的附着类方块（如红石粉、火把、中继器）。
    pub to_destroy: Vec<BlockPos>,
}

/// 求解活塞伸出或粘性活塞拉回的结构计划（支持粘液块、蜂蜜块、釉面陶瓦与 12 格上限）。
///
/// - `piston_pos`: 活塞本体坐标（永不可被自身推入/拉动）。
/// - `start_pos`: 首个受力方块坐标（伸出时为 `piston_pos + facing`；收回时为 `piston_pos + 2*facing`）。
/// - `push_dir`: 移动方向（伸出时为 `facing`；收回时为 `facing.opposite()`）。
/// - `extending`: `true` 表示伸出，`false` 表示粘性活塞收回拉动。
pub fn solve_piston_move(
    world: &SubWorld,
    piston_pos: BlockPos,
    start_pos: BlockPos,
    push_dir: Dir,
    extending: bool,
) -> Option<PistonMovePlan> {
    let mut resolver = Resolver {
        world,
        piston_pos,
        push_dir,
        extending,
        to_push: Vec::new(),
        to_destroy: Vec::new(),
    };

    if resolver.resolve(start_pos) {
        Some(PistonMovePlan {
            to_push: resolver.to_push,
            to_destroy: resolver.to_destroy,
        })
    } else {
        None
    }
}

struct Resolver<'a> {
    world: &'a SubWorld,
    piston_pos: BlockPos,
    push_dir: Dir,
    extending: bool,
    to_push: Vec<BlockPos>,
    to_destroy: Vec<BlockPos>,
}

impl<'a> Resolver<'a> {
    fn is_pushable(&self, pos: BlockPos, allow_destroy: bool, dir: Dir) -> bool {
        if pos == self.piston_pos || !self.world.in_bounds(pos) {
            return false;
        }
        let state = self.world.get_block(pos);
        if state.is_air() {
            return true;
        }
        match state.piston_reaction() {
            PistonReaction::Normal => true,
            PistonReaction::Destroy => allow_destroy,
            PistonReaction::Block => false,
            PistonReaction::PushOnly => self.extending && dir == self.push_dir,
        }
    }

    fn resolve(&mut self, start_pos: BlockPos) -> bool {
        let start_state = self.world.get_block(start_pos);
        if start_state.is_air() {
            return true;
        }
        if !self.is_pushable(start_pos, self.extending, self.push_dir) {
            return !self.extending;
        }
        if matches!(start_state.piston_reaction(), PistonReaction::Destroy) {
            if self.extending {
                self.to_destroy.push(start_pos);
            }
            return true;
        }

        if !self.add_block_line(start_pos) {
            return false;
        }

        let mut idx = 0;
        while idx < self.to_push.len() {
            let pos = self.to_push[idx];
            let state = self.world.get_block(pos);
            if state.is_sticky_block() && !self.add_branching_blocks(pos) {
                return false;
            }
            idx += 1;
        }
        true
    }

    /// 沿 `push_dir` 及其反方向收集整条受力直线上的方块（遵循 Java `PistonStructureResolver::addBlockLine`）。
    fn add_block_line(&mut self, origin: BlockPos) -> bool {
        let mut state = self.world.get_block(origin);
        if state.is_air() {
            return true;
        }
        if !self.is_pushable(origin, false, self.push_dir) {
            return true;
        }
        if origin == self.piston_pos || self.to_push.contains(&origin) {
            return true;
        }

        // 1. 沿反方向回溯被粘性块拽着一起移动的后方方块
        let mut back_count = 1usize;
        if back_count + self.to_push.len() > MAX_PUSH_BLOCKS {
            return false;
        }

        let mut prev_state = state;
        while prev_state.is_sticky_block() {
            let back_pos = origin.offset_n(self.push_dir.opposite(), back_count as i32);
            if back_pos == self.piston_pos || !self.world.in_bounds(back_pos) {
                break;
            }
            let back_state = self.world.get_block(back_pos);
            if back_state.is_air()
                || !prev_state.sticks_to(back_state)
                || !self.is_pushable(back_pos, false, self.push_dir.opposite())
            {
                break;
            }
            back_count += 1;
            if back_count + self.to_push.len() > MAX_PUSH_BLOCKS {
                return false;
            }
            prev_state = back_state;
        }

        let mut added = 0usize;
        for step in (0..back_count).rev() {
            let p = origin.offset_n(self.push_dir.opposite(), step as i32);
            if !self.to_push.contains(&p) {
                self.to_push.push(p);
                added += 1;
            }
        }

        // 2. 沿 push_dir 正向推移前方阻挡方块
        let mut forward = 1i32;
        loop {
            let next_pos = origin.offset_n(self.push_dir, forward);
            if let Some(existing_idx) = self.to_push.iter().position(|&p| p == next_pos) {
                self.reorder_list_at_collision(added, existing_idx);
                for k in 0..=(existing_idx + added) {
                    let p = self.to_push[k];
                    if self.world.get_block(p).is_sticky_block() && !self.add_branching_blocks(p) {
                        return false;
                    }
                }
                return true;
            }

            if !self.world.in_bounds(next_pos) || next_pos == self.piston_pos {
                return false;
            }

            state = self.world.get_block(next_pos);
            if state.is_air() {
                return true;
            }

            if !self.is_pushable(next_pos, true, self.push_dir) {
                return false;
            }

            if matches!(state.piston_reaction(), PistonReaction::Destroy) {
                if !self.to_destroy.contains(&next_pos) {
                    self.to_destroy.push(next_pos);
                }
                return true;
            }

            if self.to_push.len() >= MAX_PUSH_BLOCKS {
                return false;
            }

            self.to_push.push(next_pos);
            added += 1;
            forward += 1;
        }
    }

    fn reorder_list_at_collision(&mut self, added: usize, existing_idx: usize) {
        let len = self.to_push.len();
        let before = self.to_push[..existing_idx].to_vec();
        let tail = self.to_push[(len - added)..].to_vec();
        let middle = self.to_push[existing_idx..(len - added)].to_vec();
        self.to_push.clear();
        self.to_push.extend(before);
        self.to_push.extend(tail);
        self.to_push.extend(middle);
    }

    fn add_branching_blocks(&mut self, from_pos: BlockPos) -> bool {
        let from_state = self.world.get_block(from_pos);
        for dir in Dir::ALL {
            if dir == self.push_dir || dir == self.push_dir.opposite() {
                continue;
            }
            let nb_pos = from_pos.offset(dir);
            if nb_pos == self.piston_pos || !self.world.in_bounds(nb_pos) {
                continue;
            }
            let nb_state = self.world.get_block(nb_pos);
            if from_state.sticks_to(nb_state) && !self.add_block_line(nb_pos) {
                return false;
            }
        }
        true
    }
}
