use crate::math::{Dir, HorizontalDir};
use serde::{Deserialize, Serialize};

/// 扁平子世界池索引，0 恒为顶层 Root 世界。
#[derive(
    Copy, Clone, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize,
)]
pub struct SubWorldId(pub u32);

/// 父世界中封装芯片实例的唯一 ID。
#[derive(
    Copy, Clone, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize,
)]
pub struct InstanceId(pub u32);

/// 单个模块内的端口 ID。
#[derive(
    Copy, Clone, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize,
)]
pub struct PortId(pub u16);

#[repr(u8)]
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum SlabHalf {
    Bottom = 0,
    Top = 1,
    Double = 2,
}

#[repr(u8)]
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum TorchMount {
    Floor = 0,
    /// 壁挂火把：记录火把指向的朝向（其附着方块位于 `facing.opposite()`）。
    WallNorth = 1,
    WallEast = 2,
    WallSouth = 3,
    WallWest = 4,
}

impl TorchMount {
    pub const fn wall(facing: HorizontalDir) -> Self {
        match facing {
            HorizontalDir::North => TorchMount::WallNorth,
            HorizontalDir::East => TorchMount::WallEast,
            HorizontalDir::South => TorchMount::WallSouth,
            HorizontalDir::West => TorchMount::WallWest,
        }
    }

    /// 返回火把所附着方块相对于火把自身的方向。
    #[inline]
    pub const fn attached_dir(self) -> Dir {
        match self {
            TorchMount::Floor => Dir::Down,
            TorchMount::WallNorth => Dir::South,
            TorchMount::WallEast => Dir::West,
            TorchMount::WallSouth => Dir::North,
            TorchMount::WallWest => Dir::East,
        }
    }
}

#[repr(u8)]
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum ComparatorMode {
    Compare = 0,
    Subtract = 1,
}

#[repr(u8)]
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum AttachFace {
    Floor = 0,
    Wall = 1,
    Ceiling = 2,
}

impl AttachFace {
    /// 附着方块相对于拉杆/按钮自身的方向。
    #[inline]
    pub const fn attached_dir(self, facing: HorizontalDir) -> Dir {
        match self {
            AttachFace::Floor => Dir::Down,
            AttachFace::Ceiling => Dir::Up,
            AttachFace::Wall => facing.opposite().to_dir(),
        }
    }
}

#[repr(u8)]
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum ButtonKind {
    Wood = 0,
    Stone = 1,
}

impl ButtonKind {
    #[inline]
    pub const fn pulse_ticks(self) -> u64 {
        match self {
            ButtonKind::Wood => 30,
            ButtonKind::Stone => 20,
        }
    }
}

#[repr(u8)]
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum PlateKind {
    Wood = 0,
    Stone = 1,
    LightWeighted = 2,
    HeavyWeighted = 3,
}

#[repr(u8)]
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum HopperDir {
    Down = 0,
    North = 1,
    East = 2,
    South = 3,
    West = 4,
}

impl HopperDir {
    #[inline]
    pub const fn to_dir(self) -> Dir {
        match self {
            HopperDir::Down => Dir::Down,
            HopperDir::North => Dir::North,
            HopperDir::East => Dir::East,
            HopperDir::South => Dir::South,
            HopperDir::West => Dir::West,
        }
    }
}

/// 红石粉单侧连接状态。
#[repr(u8)]
#[derive(Copy, Clone, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum WireConn {
    #[default]
    None = 0,
    Side = 1,
    Up = 2,
}

impl WireConn {
    #[inline]
    pub const fn from_bits(bits: u16) -> Self {
        match bits & 0b11 {
            1 => WireConn::Side,
            2 => WireConn::Up,
            _ => WireConn::None,
        }
    }

    #[inline]
    pub const fn is_connected(self) -> bool {
        !matches!(self, WireConn::None)
    }
}

/// 紧凑的红石粉四向连接掩码（bit 0..7 存 N/E/S/W 各 2bit；bit 8 存手动点状模式）。
#[derive(Copy, Clone, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub struct WireMask(pub u16);

impl WireMask {
    const DOT_BIT: u16 = 1 << 8;

    #[inline]
    pub const fn get(self, dir: HorizontalDir) -> WireConn {
        let shift = (dir as u16) * 2;
        WireConn::from_bits(self.0 >> shift)
    }

    #[inline]
    pub const fn with(self, dir: HorizontalDir, conn: WireConn) -> Self {
        let shift = (dir as u16) * 2;
        let cleared = self.0 & !(0b11 << shift);
        Self(cleared | ((conn as u16) << shift))
    }

    #[inline]
    pub const fn is_dot_mode(self) -> bool {
        (self.0 & Self::DOT_BIT) != 0
    }

    #[inline]
    pub const fn with_dot_mode(self, dot: bool) -> Self {
        if dot {
            Self(self.0 | Self::DOT_BIT)
        } else {
            Self(self.0 & !Self::DOT_BIT)
        }
    }

    #[inline]
    pub const fn cross(dot_mode: bool) -> Self {
        let base = (WireConn::Side as u16)
            | ((WireConn::Side as u16) << 2)
            | ((WireConn::Side as u16) << 4)
            | ((WireConn::Side as u16) << 6);
        Self(base).with_dot_mode(dot_mode)
    }

    #[inline]
    pub const fn empty(dot_mode: bool) -> Self {
        Self(0).with_dot_mode(dot_mode)
    }
}

/// 紧凑 8 字节方块状态，直接内联存于 8×8×8 Chunk 网格。
#[derive(Copy, Clone, Debug, Default, Eq, PartialEq, Hash, Serialize, Deserialize)]
pub enum BlockState {
    // 1. 基础与结构方块
    #[default]
    Air,
    Solid,
    Glass,
    Slab {
        half: SlabHalf,
    },
    Obsidian,
    Slime,
    Honey,
    GlazedTerracotta {
        facing: HorizontalDir,
    },

    // 2. 红石信号与逻辑方块
    RedstoneWire {
        power: u8,
        mask: WireMask,
    },
    RedstoneTorch {
        mount: TorchMount,
        lit: bool,
    },
    RedstoneBlock,
    Repeater {
        facing: HorizontalDir,
        delay: u8, // 1..=4（对应 2/4/6/8 gt）
        powered: bool,
        locked: bool,
    },
    Comparator {
        facing: HorizontalDir,
        mode: ComparatorMode,
        output: u8, // 0..=15
    },
    Observer {
        facing: Dir, // 检测面朝向，输出面在 facing.opposite()
        powered: bool,
    },
    Target {
        power: u8,
    },
    CopperBulb {
        lit: bool,
        powered: bool,
    },
    Lever {
        attach: AttachFace,
        facing: HorizontalDir,
        powered: bool,
    },
    Button {
        kind: ButtonKind,
        attach: AttachFace,
        facing: HorizontalDir,
        powered: bool,
    },
    PressurePlate {
        kind: PlateKind,
        power: u8,
    },
    RedstoneLamp {
        lit: bool,
    },
    NoteBlock {
        note: u8, // 0..=24
        powered: bool,
    },

    // 3. 机械与物品流方块
    Piston {
        sticky: bool,
        facing: Dir,
        extended: bool,
    },
    PistonHead {
        sticky: bool,
        facing: Dir,
    },
    MovingPiston,
    Chest {
        facing: HorizontalDir,
    },
    Barrel {
        facing: Dir,
    },
    Hopper {
        facing: HopperDir,
        enabled: bool,
    },
    Dropper {
        facing: Dir,
        triggered: bool,
    },

    // 4. 电路封装专用方块
    RedstonePort {
        port_id: PortId,
        power: u8,
    },
    ItemPort {
        port_id: PortId,
        inner_face: Dir,
    },
    ChipShell {
        instance_id: InstanceId,
    },
}

// 编译期保证 BlockState 体积不超过 8 字节，确保 8×8×8 Chunk <= 4 KiB。
const _: () = assert!(core::mem::size_of::<BlockState>() <= 8);

/// 方块对活塞推拉的物理响应类别（Java 版规则）。
#[repr(u8)]
#[derive(Copy, Clone, Debug, Eq, PartialEq, Hash)]
pub enum PistonReaction {
    /// 可被推动，也可被粘性活塞或粘液/蜂蜜块拉动。
    Normal = 0,
    /// 被推动时直接破坏清除，不能被拉动（红石粉、火把、中继器等附着件）。
    Destroy = 1,
    /// 不可推动也不可拉动（黑曜石、容器、已伸出活塞、芯片外壳等）。
    Block = 2,
    /// 只可被直接推动，不被拉动，且不与粘液/蜂蜜块粘连（釉面陶瓦）。
    PushOnly = 3,
}

impl BlockState {
    #[inline]
    pub const fn piston(sticky: bool, facing: Dir) -> Self {
        Self::Piston {
            sticky,
            facing,
            extended: false,
        }
    }

    #[inline]
    pub const fn piston_reaction(self) -> PistonReaction {
        match self {
            Self::Air => PistonReaction::Normal,
            Self::RedstoneWire { .. }
            | Self::RedstoneTorch { .. }
            | Self::Repeater { .. }
            | Self::Comparator { .. }
            | Self::Lever { .. }
            | Self::Button { .. }
            | Self::PressurePlate { .. } => PistonReaction::Destroy,
            Self::Obsidian
            | Self::MovingPiston
            | Self::PistonHead { .. }
            | Self::Piston { extended: true, .. }
            | Self::Chest { .. }
            | Self::Barrel { .. }
            | Self::Hopper { .. }
            | Self::Dropper { .. }
            | Self::RedstonePort { .. }
            | Self::ItemPort { .. }
            | Self::ChipShell { .. } => PistonReaction::Block,
            Self::GlazedTerracotta { .. } => PistonReaction::PushOnly,
            _ => PistonReaction::Normal,
        }
    }

    /// 是否为粘性结构块（粘液块或蜂蜜块）。
    #[inline]
    pub const fn is_sticky_block(self) -> bool {
        matches!(self, Self::Slime | Self::Honey)
    }

    /// 两个相邻方块在活塞推拉时是否彼此粘连（粘液块与蜂蜜块互不粘连；釉面陶瓦与任何块不粘连）。
    #[inline]
    pub const fn sticks_to(self, other: BlockState) -> bool {
        if !self.is_sticky_block() && !other.is_sticky_block() {
            return false;
        }
        if matches!(
            (self, other),
            (Self::Slime, Self::Honey) | (Self::Honey, Self::Slime)
        ) {
            return false;
        }
        !self.is_air()
            && !other.is_air()
            && matches!(self.piston_reaction(), PistonReaction::Normal)
            && matches!(other.piston_reaction(), PistonReaction::Normal)
    }

    #[inline]
    pub const fn wire() -> Self {
        Self::RedstoneWire {
            power: 0,
            mask: WireMask::cross(false),
        }
    }

    #[inline]
    pub const fn wire_dot() -> Self {
        Self::RedstoneWire {
            power: 0,
            mask: WireMask::empty(true),
        }
    }

    #[inline]
    pub const fn torch_floor(lit: bool) -> Self {
        Self::RedstoneTorch {
            mount: TorchMount::Floor,
            lit,
        }
    }

    #[inline]
    pub const fn torch_wall(facing: HorizontalDir, lit: bool) -> Self {
        Self::RedstoneTorch {
            mount: TorchMount::wall(facing),
            lit,
        }
    }

    #[inline]
    pub const fn repeater(facing: HorizontalDir, delay: u8) -> Self {
        let clamped = if delay < 1 {
            1
        } else if delay > 4 {
            4
        } else {
            delay
        };
        Self::Repeater {
            facing,
            delay: clamped,
            powered: false,
            locked: false,
        }
    }

    #[inline]
    pub const fn comparator(facing: HorizontalDir, mode: ComparatorMode) -> Self {
        Self::Comparator {
            facing,
            mode,
            output: 0,
        }
    }

    #[inline]
    pub const fn observer(facing: Dir) -> Self {
        Self::Observer {
            facing,
            powered: false,
        }
    }

    #[inline]
    pub const fn lever(attach: AttachFace, facing: HorizontalDir, powered: bool) -> Self {
        Self::Lever {
            attach,
            facing,
            powered,
        }
    }

    #[inline]
    pub const fn button(kind: ButtonKind, attach: AttachFace, facing: HorizontalDir) -> Self {
        Self::Button {
            kind,
            attach,
            facing,
            powered: false,
        }
    }

    #[inline]
    pub const fn copper_bulb(lit: bool) -> Self {
        Self::CopperBulb {
            lit,
            powered: false,
        }
    }

    #[inline]
    pub const fn lamp(lit: bool) -> Self {
        Self::RedstoneLamp { lit }
    }

    #[inline]
    pub const fn is_air(self) -> bool {
        matches!(self, Self::Air)
    }

    /// 是否为 Java 版规则下的不透明导电实心方块（可被强/弱充能并截断上方红石爬坡）。
    ///
    /// 注：在 Java 版中粘液块可导电，蜂蜜块/玻璃/半砖/活塞/箱子/漏斗/红石块均不作为被动导电实心块。
    #[inline]
    pub const fn is_opaque_conductor(self) -> bool {
        matches!(
            self,
            Self::Solid
                | Self::Slab {
                    half: SlabHalf::Double
                }
                | Self::Obsidian
                | Self::Slime
                | Self::GlazedTerracotta { .. }
                | Self::Target { .. }
                | Self::CopperBulb { .. }
                | Self::RedstoneLamp { .. }
                | Self::NoteBlock { .. }
                | Self::Barrel { .. }
                | Self::Dropper { .. }
        )
    }

    /// 是否为「透明单向向上传电」基底（玻璃、上半砖）：
    /// 放置在其上的红石粉可将信号向斜上方传递，但不能向斜下方传递。
    #[inline]
    pub const fn is_upward_only_wire_base(self) -> bool {
        matches!(
            self,
            Self::Glass
                | Self::Slab {
                    half: SlabHalf::Top
                }
        )
    }

    /// 放置在其上的红石粉能否从下方获得支撑。
    #[inline]
    pub const fn can_support_wire(self) -> bool {
        self.is_opaque_conductor()
            || self.is_upward_only_wire_base()
            || matches!(self, Self::Hopper { .. } | Self::RedstoneBlock | Self::Honey)
    }

    /// 是否占据完整固体顶部/侧面阻挡红石粉斜向爬坡（不透明导电块或不可穿透的实心体）。
    #[inline]
    pub const fn blocks_wire_diagonal(self) -> bool {
        self.is_opaque_conductor()
    }

    /// 是否在红石粉位于 `self + toward` 时自动吸引红石粉朝向自己连接（未考虑芯片外壳端口）。
    #[inline]
    pub const fn wire_connects_from(self, wire_to_self: HorizontalDir) -> bool {
        match self {
            Self::RedstoneWire { .. }
            | Self::RedstoneTorch { .. }
            | Self::RedstoneBlock
            | Self::Lever { .. }
            | Self::Button { .. }
            | Self::PressurePlate { .. }
            | Self::Target { .. }
            | Self::Comparator { .. }
            | Self::RedstonePort { .. } => true,
            Self::Repeater { facing, .. } => {
                // 中继器仅沿自身轴向（输入端和输出端）自动连接红石粉
                matches!(
                    (facing, wire_to_self),
                    (HorizontalDir::North | HorizontalDir::South, HorizontalDir::North | HorizontalDir::South)
                        | (HorizontalDir::East | HorizontalDir::West, HorizontalDir::East | HorizontalDir::West)
                )
            }
            Self::Observer { facing, .. } => {
                // 侦测器仅在其背面输出端自动连接红石粉
                match facing.to_horizontal() {
                    Some(obs_face) => matches!(
                        (obs_face, wire_to_self),
                        (HorizontalDir::North, HorizontalDir::North)
                            | (HorizontalDir::East, HorizontalDir::East)
                            | (HorizontalDir::South, HorizontalDir::South)
                            | (HorizontalDir::West, HorizontalDir::West)
                    ),
                    None => false,
                }
            }
            _ => false,
        }
    }

    /// 该方块能否提供比较器模拟输出（容器由外部库存计算，此处处理非容器内联状态）。
    #[inline]
    pub const fn inline_comparator_override(self) -> Option<u8> {
        match self {
            Self::CopperBulb { lit, .. } => Some(if lit { 15 } else { 0 }),
            _ => None,
        }
    }

    /// 是否为带有库存容器的方块。
    #[inline]
    pub const fn has_inventory(self) -> bool {
        matches!(
            self,
            Self::Chest { .. } | Self::Barrel { .. } | Self::Hopper { .. } | Self::Dropper { .. }
        )
    }

    /// 硬充能（Strong Power）：向 `toward` 方向发出的、可穿过一层实心方块并点亮对侧红石粉的强信号。
    #[inline]
    pub const fn hard_power_into(self, toward: Dir) -> u8 {
        match self {
            Self::Repeater {
                facing, powered, ..
            } => {
                if powered && matches_dir(facing.to_dir(), toward) {
                    15
                } else {
                    0
                }
            }
            Self::Comparator { facing, output, .. } => {
                if matches_dir(facing.to_dir(), toward) {
                    output
                } else {
                    0
                }
            }
            Self::Observer { facing, powered } => {
                if powered && matches_dir(facing.opposite(), toward) {
                    15
                } else {
                    0
                }
            }
            Self::RedstoneTorch { lit, .. } => {
                // 红石火把仅强充能正上方方块
                if lit && matches!(toward, Dir::Up) {
                    15
                } else {
                    0
                }
            }
            Self::Lever {
                attach,
                facing,
                powered,
            } => {
                if powered && matches_dir(attach.attached_dir(facing), toward) {
                    15
                } else {
                    0
                }
            }
            Self::Button {
                attach,
                facing,
                powered,
                ..
            } => {
                if powered && matches_dir(attach.attached_dir(facing), toward) {
                    15
                } else {
                    0
                }
            }
            Self::PressurePlate { power, .. } => {
                if matches!(toward, Dir::Down) {
                    power
                } else {
                    0
                }
            }
            _ => 0,
        }
    }

    /// 软充能（Dust Power）：仅红石粉向紧邻实心块（下方或已连接的水平侧）注入的弱充能。
    /// 被软充能的实心块可驱动中继器/比较器/火把/活塞/红石灯等元件，但不会点亮对侧红石粉。
    #[inline]
    pub const fn dust_power_into(self, toward: Dir) -> u8 {
        match self {
            Self::RedstoneWire { power, mask } => {
                if power == 0 {
                    return 0;
                }
                match toward {
                    Dir::Down => power,
                    Dir::Up => 0,
                    _ => match toward.to_horizontal() {
                        Some(h) if mask.get(h).is_connected() => power,
                        _ => 0,
                    },
                }
            }
            _ => 0,
        }
    }

    /// 直接邻接信号（Direct Neighbor Signal）：发射源向紧邻格 `self + toward` 直接提供的信号强度（不经实心块中转）。
    #[inline]
    pub const fn direct_neighbor_signal_into(self, toward: Dir) -> u8 {
        match self {
            Self::RedstoneBlock => 15,
            Self::RedstoneTorch { mount, lit } => {
                if lit && !matches_dir(mount.attached_dir(), toward) {
                    15
                } else {
                    0
                }
            }
            Self::Lever { powered, .. } | Self::Button { powered, .. } => {
                if powered { 15 } else { 0 }
            }
            Self::PressurePlate { power, .. } => power,
            Self::Target { power } => power,
            _ => {
                let hard = self.hard_power_into(toward);
                let dust = self.dust_power_into(toward);
                if hard >= dust { hard } else { dust }
            }
        }
    }
}

#[inline]
const fn matches_dir(a: Dir, b: Dir) -> bool {
    (a as u8) == (b as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_state_fits_within_8_bytes() {
        assert!(core::mem::size_of::<BlockState>() <= 8);
    }

    #[test]
    fn wire_mask_pack_and_unpack() {
        let m = WireMask::empty(false)
            .with(HorizontalDir::North, WireConn::Side)
            .with(HorizontalDir::East, WireConn::Up)
            .with_dot_mode(true);
        assert_eq!(m.get(HorizontalDir::North), WireConn::Side);
        assert_eq!(m.get(HorizontalDir::East), WireConn::Up);
        assert_eq!(m.get(HorizontalDir::South), WireConn::None);
        assert_eq!(m.get(HorizontalDir::West), WireConn::None);
        assert!(m.is_dot_mode());
    }
}
