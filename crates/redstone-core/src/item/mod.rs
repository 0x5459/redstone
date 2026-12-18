use serde::{Deserialize, Serialize};

/// 物品类型定义，遵循 Minecraft 标准堆叠上限（1 / 16 / 64）。
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
pub struct ItemType {
    pub id: String,
    pub max_stack: u8,
}

impl ItemType {
    pub fn stackable_64(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            max_stack: 64,
        }
    }

    pub fn stackable_16(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            max_stack: 16,
        }
    }

    pub fn unstackable(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            max_stack: 1,
        }
    }

    pub fn is_valid_max_stack(&self) -> bool {
        matches!(self.max_stack, 1 | 16 | 64)
    }
}

/// 单个容器槽位中的物品堆。
#[derive(Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct ItemStack {
    pub item: ItemType,
    pub count: u8,
}

impl ItemStack {
    pub fn new(item: ItemType, count: u8) -> Self {
        let clamped = count.min(item.max_stack.max(1));
        Self {
            item,
            count: clamped,
        }
    }
}

/// 固定槽位数的容器库存（箱子/木桶 27 格、投掷器 9 格、漏斗 5 格）。
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Inventory {
    pub slots: Vec<Option<ItemStack>>,
}

impl Inventory {
    pub fn new(slot_count: usize) -> Self {
        Self {
            slots: vec![None; slot_count],
        }
    }

    pub fn chest() -> Self {
        Self::new(27)
    }

    pub fn barrel() -> Self {
        Self::new(27)
    }

    pub fn dropper() -> Self {
        Self::new(9)
    }

    pub fn hopper() -> Self {
        Self::new(5)
    }

    pub fn is_empty(&self) -> bool {
        self.slots
            .iter()
            .all(|s| s.as_ref().is_none_or(|st| st.count == 0))
    }

    pub fn total_items(&self) -> u32 {
        self.slots
            .iter()
            .flatten()
            .map(|st| st.count as u32)
            .sum()
    }

    /// 按 Java 版容器满度公式精确计算比较器输出信号（0..=15），全程使用整数运算。
    ///
    /// 公式：若全空返回 0；否则 `floor((sum(count_i / max_stack_i) / N) * 14) + 1`。
    /// 统一乘以 64 消去分母（1/16/64 均为 64 的因数），避免浮点误差。
    pub fn comparator_signal(&self) -> u8 {
        if self.slots.is_empty() {
            return 0;
        }
        let mut weighted_sum: u64 = 0;
        let mut has_any = false;
        for stack in self.slots.iter().flatten() {
            if stack.count == 0 {
                continue;
            }
            has_any = true;
            let max_stack = u64::from(stack.item.max_stack.max(1));
            // 64 / max_stack 精确为 64、4 或 1（对任意非法值退化为整数缩放）
            weighted_sum += u64::from(stack.count) * 64 / max_stack;
        }
        if !has_any {
            return 0;
        }
        let denom = (self.slots.len() as u64) * 64;
        let scaled = (weighted_sum * 14) / denom;
        (scaled + 1).min(15) as u8
    }

    /// 检查容器是否能够再塞入至少 1 个指定物品（不修改库存）。
    pub fn can_accept(&self, item: &ItemType) -> bool {
        for slot in &self.slots {
            match slot {
                Some(stack) if stack.item == *item && stack.count < stack.item.max_stack => {
                    return true;
                }
                None => return true,
                _ => {}
            }
        }
        false
    }

    /// 从指定槽位取出 1 个物品。
    pub fn take_from_slot(&mut self, slot_idx: usize) -> Option<ItemType> {
        let slot = self.slots.get_mut(slot_idx)?;
        let stack = slot.as_mut()?;
        if stack.count == 0 {
            *slot = None;
            return None;
        }
        let item = stack.item.clone();
        stack.count -= 1;
        if stack.count == 0 {
            *slot = None;
        }
        Some(item)
    }

    /// 向首个可合并或空槽位插入 1 个物品，成功返回 true。
    pub fn try_push_one(&mut self, item: &ItemType) -> bool {
        for slot in &mut self.slots {
            if let Some(stack) = slot
                && stack.item == *item
                && stack.count < stack.item.max_stack
            {
                stack.count += 1;
                return true;
            }
        }
        for slot in &mut self.slots {
            if slot.is_none() {
                *slot = Some(ItemStack::new(item.clone(), 1));
                return true;
            }
        }
        false
    }

    /// 从首个非空槽位取出 1 个物品。
    pub fn try_pull_one(&mut self) -> Option<ItemType> {
        for slot in &mut self.slots {
            if let Some(stack) = slot
                && stack.count > 0
            {
                let item = stack.item.clone();
                stack.count -= 1;
                if stack.count == 0 {
                    *slot = None;
                }
                return Some(item);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comparator_signal_matches_java_thresholds() {
        // 标准漏斗（5 格）：空 = 0；1 个 64 堆叠 = 1；23 个 64 堆叠 = 2（物品分类机核心阈值）
        let mut hopper = Inventory::hopper();
        assert_eq!(hopper.comparator_signal(), 0);

        let stone = ItemType::stackable_64("minecraft:stone");
        hopper.slots[0] = Some(ItemStack::new(stone.clone(), 1));
        assert_eq!(hopper.comparator_signal(), 1);

        hopper.slots[0] = Some(ItemStack::new(stone.clone(), 22));
        assert_eq!(hopper.comparator_signal(), 1);

        hopper.slots[0] = Some(ItemStack::new(stone.clone(), 23));
        assert_eq!(hopper.comparator_signal(), 2);

        // 1 个不可堆叠物品在 5 格漏斗中占 1/5 => floor(14/5) + 1 = 3
        let mut unstack_hopper = Inventory::hopper();
        unstack_hopper.slots[0] = Some(ItemStack::new(ItemType::unstackable("minecraft:wooden_shovel"), 1));
        assert_eq!(unstack_hopper.comparator_signal(), 3);

        // 满容器必输出 15
        let mut full = Inventory::hopper();
        for s in &mut full.slots {
            *s = Some(ItemStack::new(stone.clone(), 64));
        }
        assert_eq!(full.comparator_signal(), 15);
    }

    #[test]
    fn push_and_pull_respects_stack_limits() {
        let mut inv = Inventory::new(2);
        let pearl = ItemType::stackable_16("minecraft:ender_pearl");
        for _ in 0..32 {
            assert!(inv.try_push_one(&pearl));
        }
        assert!(!inv.try_push_one(&pearl));
        assert_eq!(inv.total_items(), 32);
        assert_eq!(inv.try_pull_one(), Some(pearl));
        assert_eq!(inv.total_items(), 31);
    }
}
