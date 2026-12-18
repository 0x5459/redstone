pub mod block;
pub mod codec;
pub mod design;
pub mod error;
pub mod item;
pub mod math;
pub mod module;
pub mod observe;
pub mod sim;
pub mod world;

pub use block::{
    AttachFace, BlockState, ButtonKind, ComparatorMode, HopperDir, InstanceId, PistonReaction,
    PlateKind, PortId, SlabHalf, SubWorldId, TorchMount, WireConn, WireMask,
};
pub use design::{
    DropperMode, EditAction, EditHistory, Project, WorldBlueprint, WorldBuilder, WorldRules,
};
pub use error::CoreError;
pub use item::{Inventory, ItemStack, ItemType};
pub use math::{BlockPos, ChunkPos, Dir, HorizontalDir, Rotation90, Transform, WorldBounds};
pub use module::{
    ConfigSlotDef, ConfigTarget, ConfigValue, InstanceSpec, ModuleBody, ModuleDef, ModuleId,
    NativeCtx, NativeFactory, NativeModule, NativeRegistry, PortDef, PortDir, PortKind,
    ValidationError, validate_project,
};
pub use observe::{
    DeltaEvent, DeltaSubscriptions, FeedbackKind, InstancePath, ProbeId, ProbeRuntime, ProbeTarget,
    ProbeValue, ScopedDelta, WaveformSample,
};
pub use codec::{
    ModuleBundle, decode_module_bundle_json, decode_project_json, decode_snapshot_json,
    encode_module_bundle_json, encode_project_json, encode_snapshot_json, export_module_bundle,
    import_module_bundle,
};
pub use sim::{
    NativeStateSnapshot, SimCommand, SimSnapshot, Simulation, StableOutcome, StableReport,
    StepReport, SubWorldSnapshot,
};
pub use world::{
    ChipBackend, ChipPlacement, DroppedItemStack, MovingBlockState, NativeInstanceId,
    OuterPortBinding,
};
