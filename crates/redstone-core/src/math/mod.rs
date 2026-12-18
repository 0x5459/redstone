use serde::{Deserialize, Serialize};
use std::ops::{Add, Sub};

pub const CHUNK_SIZE: i32 = 8;

/// 3D 体素整数坐标（右手系，对齐 Minecraft：+X 东，+Y 上，+Z 南）。
#[derive(
    Copy, Clone, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize,
)]
pub struct BlockPos {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl BlockPos {
    pub const ZERO: Self = Self { x: 0, y: 0, z: 0 };

    #[inline]
    pub const fn new(x: i32, y: i32, z: i32) -> Self {
        Self { x, y, z }
    }

    #[inline]
    pub const fn offset(self, dir: Dir) -> Self {
        let (dx, dy, dz) = dir.delta();
        Self {
            x: self.x + dx,
            y: self.y + dy,
            z: self.z + dz,
        }
    }

    #[inline]
    pub const fn offset_n(self, dir: Dir, n: i32) -> Self {
        let (dx, dy, dz) = dir.delta();
        Self {
            x: self.x + dx * n,
            y: self.y + dy * n,
            z: self.z + dz * n,
        }
    }

    #[inline]
    pub const fn offset_horiz(self, dir: HorizontalDir) -> Self {
        self.offset(dir.to_dir())
    }

    #[inline]
    pub const fn chunk_pos(self) -> ChunkPos {
        ChunkPos {
            x: self.x.div_euclid(CHUNK_SIZE),
            y: self.y.div_euclid(CHUNK_SIZE),
            z: self.z.div_euclid(CHUNK_SIZE),
        }
    }

    #[inline]
    pub const fn chunk_local(self) -> (usize, usize, usize) {
        (
            self.x.rem_euclid(CHUNK_SIZE) as usize,
            self.y.rem_euclid(CHUNK_SIZE) as usize,
            self.z.rem_euclid(CHUNK_SIZE) as usize,
        )
    }
}

impl Add for BlockPos {
    type Output = Self;

    #[inline]
    fn add(self, rhs: Self) -> Self::Output {
        Self::new(self.x + rhs.x, self.y + rhs.y, self.z + rhs.z)
    }
}

impl Sub for BlockPos {
    type Output = Self;

    #[inline]
    fn sub(self, rhs: Self) -> Self::Output {
        Self::new(self.x - rhs.x, self.y - rhs.y, self.z - rhs.z)
    }
}

/// 8×8×8 Chunk 整数坐标。
#[derive(
    Copy, Clone, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize,
)]
pub struct ChunkPos {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl ChunkPos {
    #[inline]
    pub const fn new(x: i32, y: i32, z: i32) -> Self {
        Self { x, y, z }
    }

    #[inline]
    pub const fn origin(self) -> BlockPos {
        BlockPos::new(
            self.x * CHUNK_SIZE,
            self.y * CHUNK_SIZE,
            self.z * CHUNK_SIZE,
        )
    }
}

/// 6 向枚举。顺序固定为确定性邻域更新顺序：West, East, Down, Up, North, South。
#[repr(u8)]
#[derive(Copy, Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
pub enum Dir {
    West = 0,  // -X
    East = 1,  // +X
    Down = 2,  // -Y
    Up = 3,    // +Y
    North = 4, // -Z
    South = 5, // +Z
}

impl Dir {
    /// 固定确定性 6 邻域遍历顺序（对齐 Java 版确定性通知顺序）。
    pub const ALL: [Dir; 6] = [
        Dir::West,
        Dir::East,
        Dir::Down,
        Dir::Up,
        Dir::North,
        Dir::South,
    ];

    pub const HORIZONTAL: [Dir; 4] = [Dir::North, Dir::East, Dir::South, Dir::West];

    #[inline]
    pub const fn delta(self) -> (i32, i32, i32) {
        match self {
            Dir::West => (-1, 0, 0),
            Dir::East => (1, 0, 0),
            Dir::Down => (0, -1, 0),
            Dir::Up => (0, 1, 0),
            Dir::North => (0, 0, -1),
            Dir::South => (0, 0, 1),
        }
    }

    #[inline]
    pub const fn opposite(self) -> Self {
        match self {
            Dir::West => Dir::East,
            Dir::East => Dir::West,
            Dir::Down => Dir::Up,
            Dir::Up => Dir::Down,
            Dir::North => Dir::South,
            Dir::South => Dir::North,
        }
    }

    #[inline]
    pub const fn to_horizontal(self) -> Option<HorizontalDir> {
        match self {
            Dir::North => Some(HorizontalDir::North),
            Dir::East => Some(HorizontalDir::East),
            Dir::South => Some(HorizontalDir::South),
            Dir::West => Some(HorizontalDir::West),
            Dir::Down | Dir::Up => None,
        }
    }

    #[inline]
    pub const fn is_horizontal(self) -> bool {
        self.to_horizontal().is_some()
    }
}

/// 水平 4 向枚举。
#[repr(u8)]
#[derive(Copy, Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
pub enum HorizontalDir {
    North = 0, // -Z
    East = 1,  // +X
    South = 2, // +Z
    West = 3,  // -X
}

impl HorizontalDir {
    pub const ALL: [HorizontalDir; 4] = [
        HorizontalDir::North,
        HorizontalDir::East,
        HorizontalDir::South,
        HorizontalDir::West,
    ];

    #[inline]
    pub const fn to_dir(self) -> Dir {
        match self {
            HorizontalDir::North => Dir::North,
            HorizontalDir::East => Dir::East,
            HorizontalDir::South => Dir::South,
            HorizontalDir::West => Dir::West,
        }
    }

    #[inline]
    pub const fn opposite(self) -> Self {
        match self {
            HorizontalDir::North => HorizontalDir::South,
            HorizontalDir::East => HorizontalDir::West,
            HorizontalDir::South => HorizontalDir::North,
            HorizontalDir::West => HorizontalDir::East,
        }
    }

    /// 俯视顺时针旋转 90 度（North -> East -> South -> West）。
    #[inline]
    pub const fn cw(self) -> Self {
        match self {
            HorizontalDir::North => HorizontalDir::East,
            HorizontalDir::East => HorizontalDir::South,
            HorizontalDir::South => HorizontalDir::West,
            HorizontalDir::West => HorizontalDir::North,
        }
    }

    /// 俯视逆时针旋转 90 度（North -> West -> South -> East）。
    #[inline]
    pub const fn ccw(self) -> Self {
        match self {
            HorizontalDir::North => HorizontalDir::West,
            HorizontalDir::West => HorizontalDir::South,
            HorizontalDir::South => HorizontalDir::East,
            HorizontalDir::East => HorizontalDir::North,
        }
    }

    #[inline]
    pub const fn mirror_x(self) -> Self {
        match self {
            HorizontalDir::East => HorizontalDir::West,
            HorizontalDir::West => HorizontalDir::East,
            other => other,
        }
    }

    #[inline]
    pub const fn rotate(self, rot: Rotation90) -> Self {
        match rot {
            Rotation90::R0 => self,
            Rotation90::R90 => self.cw(),
            Rotation90::R180 => self.opposite(),
            Rotation90::R270 => self.ccw(),
        }
    }
}

impl From<HorizontalDir> for Dir {
    #[inline]
    fn from(value: HorizontalDir) -> Self {
        value.to_dir()
    }
}

/// 绕 Y 轴俯视顺时针 90 度整数倍旋转。
#[repr(u8)]
#[derive(Copy, Clone, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum Rotation90 {
    #[default]
    R0 = 0,
    R90 = 1,
    R180 = 2,
    R270 = 3,
}

impl Rotation90 {
    #[inline]
    pub const fn inverse(self) -> Self {
        match self {
            Rotation90::R0 => Rotation90::R0,
            Rotation90::R90 => Rotation90::R270,
            Rotation90::R180 => Rotation90::R180,
            Rotation90::R270 => Rotation90::R90,
        }
    }
}

/// 芯片摆放变换：先按局部 X 轴镜像，再绕 Y 轴顺时针旋转。
#[derive(Copy, Clone, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct Transform {
    pub rotation: Rotation90,
    pub mirror_x: bool,
}

impl Transform {
    pub const IDENTITY: Self = Self {
        rotation: Rotation90::R0,
        mirror_x: false,
    };

    #[inline]
    pub const fn new(rotation: Rotation90, mirror_x: bool) -> Self {
        Self { rotation, mirror_x }
    }

    /// 变换后的外壳包围盒尺寸 (rw, rh, rd)。
    #[inline]
    pub const fn rotated_size(self, shell_size: [u8; 3]) -> [u8; 3] {
        let [w, h, d] = shell_size;
        match self.rotation {
            Rotation90::R0 | Rotation90::R180 => [w, h, d],
            Rotation90::R90 | Rotation90::R270 => [d, h, w],
        }
    }

    /// 局部外壳格位 -> 变换后的局部偏移（仍位于 [0..rw, 0..rh, 0..rd)）。
    #[inline]
    pub const fn apply_pos(self, local: [u8; 3], shell_size: [u8; 3]) -> [u8; 3] {
        let [w, _h, d] = shell_size;
        let [lx, ly, lz] = local;
        let x1 = if self.mirror_x { w - 1 - lx } else { lx };
        let z1 = lz;
        match self.rotation {
            Rotation90::R0 => [x1, ly, z1],
            Rotation90::R90 => [d - 1 - z1, ly, x1],
            Rotation90::R180 => [w - 1 - x1, ly, d - 1 - z1],
            Rotation90::R270 => [z1, ly, w - 1 - x1],
        }
    }

    /// 变换后的局部偏移 -> 还原回原始局部外壳格位。
    #[inline]
    pub const fn inverse_pos(self, transformed: [u8; 3], shell_size: [u8; 3]) -> [u8; 3] {
        let [w, _h, d] = shell_size;
        let [tx, ty, tz] = transformed;
        let (x1, z1) = match self.rotation {
            Rotation90::R0 => (tx, tz),
            Rotation90::R90 => (tz, d - 1 - tx),
            Rotation90::R180 => (w - 1 - tx, d - 1 - tz),
            Rotation90::R270 => (w - 1 - tz, tx),
        };
        let lx = if self.mirror_x { w - 1 - x1 } else { x1 };
        [lx, ty, z1]
    }

    /// 变换方向向量（局部面法向 -> 父世界面法向）。
    #[inline]
    pub const fn apply_dir(self, dir: Dir) -> Dir {
        match dir.to_horizontal() {
            Some(h) => {
                let h1 = if self.mirror_x { h.mirror_x() } else { h };
                h1.rotate(self.rotation).to_dir()
            }
            None => dir,
        }
    }

    /// 逆变换方向向量（父世界面法向 -> 局部面法向）。
    #[inline]
    pub const fn inverse_dir(self, dir: Dir) -> Dir {
        match dir.to_horizontal() {
            Some(h) => {
                let h1 = h.rotate(self.rotation.inverse());
                let h2 = if self.mirror_x { h1.mirror_x() } else { h1 };
                h2.to_dir()
            }
            None => dir,
        }
    }
}

/// 闭区间三维轴对齐包围盒 `[min, max]`。
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct WorldBounds {
    pub min: BlockPos,
    pub max: BlockPos,
}

impl WorldBounds {
    pub const fn new(min: BlockPos, max: BlockPos) -> Self {
        Self { min, max }
    }

    #[inline]
    pub const fn contains(self, pos: BlockPos) -> bool {
        pos.x >= self.min.x
            && pos.x <= self.max.x
            && pos.y >= self.min.y
            && pos.y <= self.max.y
            && pos.z >= self.min.z
            && pos.z <= self.max.z
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negative_block_pos_chunk_mapping_is_euclidean() {
        let p = BlockPos::new(-1, -8, -9);
        assert_eq!(p.chunk_pos(), ChunkPos::new(-1, -1, -2));
        assert_eq!(p.chunk_local(), (7, 0, 7));

        let origin = p.chunk_pos().origin();
        let (lx, ly, lz) = p.chunk_local();
        assert_eq!(
            BlockPos::new(origin.x + lx as i32, origin.y + ly as i32, origin.z + lz as i32),
            p
        );
    }

    #[test]
    fn transform_pos_and_dir_are_exact_bijections() {
        let shell = [3, 2, 5];
        for rot in [
            Rotation90::R0,
            Rotation90::R90,
            Rotation90::R180,
            Rotation90::R270,
        ] {
            for mirror_x in [false, true] {
                let tf = Transform::new(rot, mirror_x);
                let rsize = tf.rotated_size(shell);
                for x in 0..shell[0] {
                    for y in 0..shell[1] {
                        for z in 0..shell[2] {
                            let local = [x, y, z];
                            let mapped = tf.apply_pos(local, shell);
                            assert!(mapped[0] < rsize[0]);
                            assert!(mapped[1] < rsize[1]);
                            assert!(mapped[2] < rsize[2]);
                            assert_eq!(tf.inverse_pos(mapped, shell), local);
                        }
                    }
                }
                for dir in Dir::ALL {
                    assert_eq!(tf.inverse_dir(tf.apply_dir(dir)), dir);
                }
            }
        }
    }
}
