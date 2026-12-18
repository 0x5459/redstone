use crate::block::SubWorldId;
use crate::math::BlockPos;
use rand_chacha::ChaCha8Rng;
use rand_chacha::rand_core::{RngCore, SeedableRng};

/// 跨原生与 `wasm32` 位级一致的确定性索引选择（供阶段 3 投掷器多非空槽位随机选取使用）。
pub fn deterministic_slot_index(
    seed: u64,
    tick: u64,
    world: SubWorldId,
    pos: BlockPos,
    choices: usize,
) -> usize {
    if choices <= 1 {
        return 0;
    }
    let mut material = [0u8; 32];
    material[0..8].copy_from_slice(&seed.to_le_bytes());
    material[8..16].copy_from_slice(&tick.to_le_bytes());
    material[16..20].copy_from_slice(&world.0.to_le_bytes());
    material[20..24].copy_from_slice(&pos.x.to_le_bytes());
    material[24..28].copy_from_slice(&pos.y.to_le_bytes());
    material[28..32].copy_from_slice(&pos.z.to_le_bytes());
    let mut rng = ChaCha8Rng::from_seed(material);
    (rng.next_u64() as usize) % choices
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_slot_index_is_reproducible_and_in_range() {
        let pos = BlockPos::new(3, 4, -5);
        let a = deterministic_slot_index(42, 100, SubWorldId(0), pos, 9);
        let b = deterministic_slot_index(42, 100, SubWorldId(0), pos, 9);
        assert_eq!(a, b);
        assert!(a < 9);
    }
}
