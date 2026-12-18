export type Dir = 'West' | 'East' | 'Down' | 'Up' | 'North' | 'South';
export type HorizontalDir = 'North' | 'East' | 'South' | 'West';
export type Rotation90 = 'R0' | 'R90' | 'R180' | 'R270';
export type PortKind = 'Redstone' | 'Item';
export type PortDir = 'Input' | 'Output' | 'Inout';

export type BlockState =
  | 'Air'
  | 'Solid'
  | 'Glass'
  | 'Obsidian'
  | 'Slime'
  | 'Honey'
  | 'RedstoneBlock'
  | 'MovingPiston'
  | { Slab: { half: 'Bottom' | 'Top' | 'Double' } }
  | { GlazedTerracotta: { facing: HorizontalDir } }
  | { RedstoneWire: { power: number; mask: number } }
  | { RedstoneTorch: { mount: 'Floor' | 'WallNorth' | 'WallEast' | 'WallSouth' | 'WallWest'; lit: boolean } }
  | { Repeater: { facing: HorizontalDir; delay: number; powered: boolean; locked: boolean } }
  | { Comparator: { facing: HorizontalDir; mode: 'Compare' | 'Subtract'; output: number } }
  | { Observer: { facing: Dir; powered: boolean } }
  | { Target: { power: number } }
  | { CopperBulb: { lit: boolean; powered: boolean } }
  | { Lever: { attach: 'Floor' | 'Wall' | 'Ceiling'; facing: HorizontalDir; powered: boolean } }
  | { Button: { kind: 'Wood' | 'Stone'; attach: 'Floor' | 'Wall' | 'Ceiling'; facing: HorizontalDir; powered: boolean } }
  | { PressurePlate: { kind: 'Wood' | 'Stone' | 'LightWeighted' | 'HeavyWeighted'; power: number } }
  | { RedstoneLamp: { lit: boolean } }
  | { NoteBlock: { note: number; powered: boolean } }
  | { Piston: { sticky: boolean; facing: Dir; extended: boolean } }
  | { PistonHead: { sticky: boolean; facing: Dir } }
  | { Chest: { facing: HorizontalDir } }
  | { Barrel: { facing: Dir } }
  | { Hopper: { facing: 'Down' | 'North' | 'East' | 'South' | 'West'; enabled: boolean } }
  | { Dropper: { facing: Dir; triggered: boolean } }
  | { RedstonePort: { port_id: number; power: number } }
  | { ItemPort: { port_id: number; inner_face: Dir } }
  | { ChipShell: { instance_id: number } };

export interface PresetInfo {
  id: string;
  title: string;
  subtitle: string;
}

export interface BreadcrumbView {
  instance_id: number;
  label: string;
  module_id: string;
}

export interface BlockEntryView {
  pos: [number, number, number];
  state: BlockState;
}

export interface MovingBlockView {
  pos: [number, number, number];
  dir: Dir;
  progress: number;
  payload: BlockState;
}

export interface ChipPortView {
  id: number;
  name: string;
  kind: PortKind;
  dir: PortDir;
  world_pos: [number, number, number];
  outer_face: Dir;
  power: number;
}

export interface ChipView {
  id: number;
  label: string;
  module_id: string;
  module_name: string;
  origin: [number, number, number];
  shell_size: [number, number, number];
  rotated_size: [number, number, number];
  transform: { rotation: Rotation90; mirror_x: boolean };
  is_native: boolean;
  ports: ChipPortView[];
}

export interface InventoryView {
  pos: [number, number, number];
  comparator: number;
  total: number;
  slots: Array<[string, number, number] | null>;
}

export interface DroppedItemView {
  pos: [number, number, number];
  total: number;
  first_item: string;
}

export interface PortDef {
  id: number;
  name: string;
  kind: PortKind;
  dir: PortDir;
  local_pos: [number, number, number];
  outer_face: Dir;
}

export interface ModuleSummaryView {
  id: string;
  name: string;
  shell_size: [number, number, number];
  ports: PortDef[];
}

export interface ViewState {
  path: number[];
  breadcrumbs: BreadcrumbView[];
  tick: number;
  quiescent: boolean;
  blocks: BlockEntryView[];
  moving_blocks: MovingBlockView[];
  chips: ChipView[];
  inventories: InventoryView[];
  dropped_items: DroppedItemView[];
  modules: ModuleSummaryView[];
  can_undo: boolean;
  can_redo: boolean;
}

export type FeedbackKind =
  | { NotePlayed: { note: number } }
  | { PistonExtended: { sticky: boolean } }
  | { PistonRetracted: { sticky: boolean } }
  | { SwitchToggled: { on: boolean } }
  | 'TorchBurnedOut'
  | { DropperFired: { empty: boolean } };

export interface ScopedDelta {
  path: number[];
  event:
    | { BlockChanged: { pos: [number, number, number]; state: BlockState } }
    | { Feedback: { pos: [number, number, number]; kind: FeedbackKind } }
    | Record<string, unknown>;
}

export interface StepPayload {
  tick: number;
  quiescent: boolean;
  deltas: ScopedDelta[];
}

export type InteractionMode = 'interact' | 'build' | 'delete';

export interface PaletteItem {
  id: string;
  label: string;
  short: string;
  category: 'signal' | 'logic' | 'mech' | 'struct';
  swatch: string;
  makeState: (facing: HorizontalDir) => BlockState;
}

export type SelectedPlacement =
  | { kind: 'block'; item: PaletteItem }
  | { kind: 'chip'; module: ModuleSummaryView };

export function blockKindName(state: BlockState): string {
  if (typeof state === 'string') return state;
  return Object.keys(state)[0] ?? 'Unknown';
}

export function decodeWireMask(mask: number): {
  north: number;
  east: number;
  south: number;
  west: number;
  dot: boolean;
} {
  return {
    north: mask & 0b11,
    east: (mask >> 2) & 0b11,
    south: (mask >> 4) & 0b11,
    west: (mask >> 6) & 0b11,
    dot: (mask & (1 << 8)) !== 0,
  };
}
