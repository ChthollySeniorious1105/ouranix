import type { Mesh } from "three";

export type Point = [x: number, y: number, z: number];
export type Box = [
  minX: number,
  minY: number,
  minZ: number,
  maxX: number,
  maxY: number,
  maxZ: number
];
export interface Bounds {
  min_x: number;
  max_x: number;
  min_y: number;
  max_y: number;
  min_z: number;
  max_z: number;
}
export interface Region
  extends Pick<Bounds, "min_x" | "max_x" | "min_z" | "max_z"> {
  color: string;
}
export interface Annotation {
  id: string;
  x: number;
  y: number;
  z: number;
  note: string;
  resolved: boolean;
  x1?: number | null;
  y1?: number | null;
  z1?: number | null;
}
export interface WorldInfo {
  name: string;
  mc_version: string;
  undo_depth: number;
  chunk_count: number;
  bounds?: Bounds | null;
  region_locks?: Region[];
}
export interface Workflow {
  id: string;
  title: string;
  status: string;
  non_air_blocks: number;
  last_activity: string;
}
export interface GpuInfo {
  enabled: boolean;
  adapter_name: string;
  backend: string;
}
export interface MeshPair {
  op: Mesh | null;
  tr: Mesh | null;
}
export interface AtlasMeta {
  grid_cols: number;
  atlas_version: number;
  blocks: Record<string, { side: number }>;
}
interface AnimationTile {
  tile_idx: number;
  tx: number;
  ty: number;
  sheet_row: number;
  frame_count: number;
  interpolate: boolean;
  total_ticks: number;
  schedule: [frameIndex: number, ticks: number][];
}
export interface AnimationManifest {
  tiles: AnimationTile[];
  tile_px: number;
  atlas_px: number;
  grid_cols: number;
}
export interface AnimatedTile {
  tileIdx: number;
  tx: number;
  ty: number;
  interpolate: boolean;
  totalTicks: number;
  schedule: AnimationTile["schedule"];
  frames: Uint8Array<ArrayBuffer>[];
  lastKey: number;
}
export interface DisplayEntity {
  id: string;
  kind: string;
  pos: Point;
  scale: Point;
  translation: Point;
  yaw: number;
  pitch: number;
  roll: number;
  billboard: string;
  bright: boolean;
  tag: string;
  block_spec: string;
  item_id: string;
  text: string;
  text_color: string;
  bold: boolean;
  background: number;
  glow_color: number | null;
}
export interface Variant {
  id: string;
  name: string;
  active: boolean;
  thumbnail: string;
  block_count: number;
  unique_blocks: number;
  display_count: number;
}
export interface DecisionOption {
  index: number;
  variant_id: string;
  label: string;
  axis: string;
  axis_value: string;
  note: string;
  thumbnail: string;
  audit: { blocking_count: number; advisory_count?: number } | null;
}
export interface DesignDecision {
  id: string;
  world_id: string;
  prompt: string;
  bounds: Box | null;
  options: DecisionOption[];
  status: "pending" | "answered" | "cancelled";
  recommended_variant_id: string | null;
  chosen_index: number | null;
  chosen_by: string | null;
}
export interface DecisionTrayState {
  decision: DesignDecision | null;
  previewedVariantId: string | null;
  minimized: boolean;
  submitting: boolean;
  submittingVariantId: string | null;
}
export interface DecisionAnswer {
  chosen_index: number | null;
  audit_after: { verdict?: string } | null;
}

export interface Gradient {
  palette: string[];
  stops: {
    block: string;
    block_hex: string;
    delta_e: number;
    roughness: number;
  }[];
}
export interface DebugInfo {
  full_spec: string;
  pos: Point;
  properties: { name: string; value: string }[];
}
export interface Keyframe {
  cam: Point;
  look_at: Point;
  fov_deg: number;
}
export interface LibraryAsset {
  id: string;
  name: string;
  size: Point;
  anchor: Point;
  has_thumbnail: boolean;
  sockets: { name: string; pos: Point; dir: string; kind: string }[];
  updated_at: number;
  tree_path: string;
  category: string;
  tags: string[];
}
export interface ModInfo {
  mod_id: string;
  name: string;
  filename: string;
  version: string;
  loader: string;
  loaders: string[];
  compatible_mc_versions: string[];
  mc_version_range: string;
  namespaces: string[];
  block_count: number;
}
export interface ModBlock {
  id: string;
  name_zh: string;
  name_en: string;
  shape: string;
  side_tile: number;
  has_custom_model: boolean;
  model_boxes: number;
}
export interface ResourcePackInfo {
  name: string;
  description: string;
  tile_px: number;
  icon_data_url: string;
  replaced_tiles: number;
  total_vanilla_tiles: number;
}
export interface ResourcePackList {
  active: ResourcePackInfo | null;
  packs: { active: boolean; filename: string; size_kb: number }[];
}
export interface MapartPreview {
  preview_png_b64: string;
  width_blocks: number;
  depth_blocks: number;
  maps_x: number;
  maps_z: number;
  height_span: number;
  palette_colors: number;
  total_blocks: number;
  support_blocks: number;
  noobline_blocks: number;
  elapsed_ms: number;
  materials: { block: string; count: number; stacks: number }[];
}
export interface BomReport {
  total_blocks: number;
  total_items: number;
  total_stacks: number;
  total_shulker_boxes: number;
  items: {
    item_id: string;
    display_name: string;
    shulker_boxes: number;
    stacks: number;
    remainder: number;
    is_modded: boolean;
    count: number;
    note: string;
  }[];
}
export interface RenderJob {
  progress: number;
  stage: string;
  status: string;
  download_url: string;
  filename: string;
  width: number;
  height: number;
  fps: number;
  encoder: string;
  size_mb: number;
  elapsed_sec: number;
  error?: string;
}
export interface AuditMarker {
  pos?: Point;
  size?: Point;
  x?: number;
  y?: number;
  z?: number;
  severity: string;
  fix_hint?: string;
  auto_fixable?: boolean;
  code?: string;
  label: string;
  kind: string;
}
export interface PerturbConfig {
  enabled: boolean;
  intensity: number;
  intensity_pct?: number;
  leave_blank_prob?: number;
  max_slots?: number;
  max_coords?: number;
  intensity_label?: string;
}
export interface UserConfigPatch {
  time_of_day?: string;
  render_quality?: string;
}
export interface PromptPreview {
  slot_template: string;
  original_prompt: string;
  used_seed: number;
  active_slot_count: number;
  max_slots: number;
  max_coords: number;
  locked_physical_axes: string[];
  chunks: { action: string; original_chunk: string }[];
  orthogonal_coords: {
    axis: string;
    axis_label_zh: string;
    value_zh: string;
  }[];
}

export type AtlasChange = { atlas_version: number; atlas_grid_cols: number };
export type StudioMessage =
  | {
      type: "workflows_updated";
      workflows: Workflow[];
      port?: number;
      viewing_id?: string;
      active_id: string;
      gpu?: GpuInfo;
    }
  | ({ type: "atlas_ready"; is_fallback: boolean } & AtlasChange)
  | { type: "world_reset"; info: WorldInfo; activity?: string }
  | {
      type: "world_info";
      info: WorldInfo;
      annotations?: Annotation[];
      display_entities?: DisplayEntity[];
      pending_decisions?: DesignDecision[];
      mods?: AtlasChange & { mod_count: number };
      activity?: string;
    }
  | {
      type: "atlas_updated";
      version: number;
      grid_cols: number;
      mod_count: number;
      custom_head_count?: number;
      mod_blocks: number;
    }
  | { type: "library_updated"; count: number }
  | {
      type: "display_entities_updated";
      display_entities: DisplayEntity[];
      info?: WorldInfo;
      activity?: string;
    }
  | { type: "variants_updated"; variants: Variant[] }
  | { type: "decision_created"; world_id: string; decision: DesignDecision }
  | {
      type: "decision_answered";
      world_id: string;
      decision: Pick<DesignDecision, "id" | "chosen_index" | "chosen_by">;
    }
  | { type: "decision_cancelled"; world_id: string; decision_id: string }
  | { type: "variant_committed"; world_id: string; id: string }
  | { type: "annotations_updated"; annotations: Annotation[] }
  | { type: "evict_chunks" | "evict_lod1"; chunks: [number, number][] }
  | { type: "stream_bounds"; near_box: number[]; lod1_box?: number[] }
  | { type: "regions_updated"; regions: Region[] }
  | { type: "focus_camera"; cam: Point; look_at: Point }
  | { type: "export_ready"; export: { zip_mb: number } };

// Error replies do not promise any of the success-only fields.
export type ApiReply<T extends object> =
  | ({ ok: true; error?: string } & T)
  | ({ ok?: false; error?: string } & Partial<T>);
export interface VersionChange {
  mc_version: string;
  converted_blocks: number;
  substitutions: Record<string, unknown>;
  data_version: number;
}
export interface LibraryList {
  assets: LibraryAsset[];
  total: number;
  categories: Record<string, number>;
}
export interface Mods extends AtlasChange {
  mods: ModInfo[];
  total_mods: number;
  total_mod_blocks: number;
  atlas_px: number;
}
export interface ModImport extends AtlasChange {
  imported: { mod_info: ModInfo; blocks_added: number }[];
  total_mod_blocks: number;
}
export interface ResourcePackChange extends AtlasChange {
  data: ResourcePackList;
  resource_pack: ResourcePackInfo;
}
export interface ExportPreview {
  dimensions_whd: Point;
  non_air_blocks: number;
  unique_states: number;
  parts_count: number;
  parts_sample: string[];
  target_exists: boolean;
  target_filename: string;
  session_lock_detected: boolean;
  mc_version: string;
  snapshot_count: number;
  backup_note: string;
}
export interface Download {
  download_url: string;
  filename: string;
}
export interface CardImage {
  dimensions_whd?: Point;
  non_air_blocks?: number;
  craft_score?: number;
  craft_grade?: string;
  defect_budget_summary?: string;
  defect_budget_items?: string[];
  blocking_count?: number;
  advisory_count?: number;
}
export interface CutawayImage {
  dimensions_whd?: Point;
  clip_y?: number;
}
type SchematicMeta = { filename: string; dimensions: Point; size_kb: number };
export interface SchematicExport {
  download_url: string;
  error?: string;
  litematic?: SchematicMeta;
  schematic?: SchematicMeta;
  schem?: SchematicMeta;
}
export interface Datapack {
  filename: string;
  mc_version: string;
  pack_format: number;
  total_blocks: number;
  total_commands: number;
  total_batches: number;
  estimated_duration_sec: number;
  order_used: string;
}
export type DisplayList = { display_entities: DisplayEntity[] };
export type VariantList = { variants: Variant[] };
export type Result<T> = { result: T };
export type FileExport<Details extends object = object> = {
  download_url: string;
  result: { filename: string; file_size_bytes: number } & Details;
};
export interface AuditReport {
  markers: AuditMarker[];
  auto_seal_result?: {
    roof_leaks_sealed?: number;
    seam_leaks_sealed?: number;
    sealed_blocks?: number;
    placed_blocks?: number;
  };
  report?: {
    verdict: string;
    craft_score: number;
    craft_grade: string;
    blocking_defects: unknown[];
    advisories?: unknown[];
    defect_budget?: {
      summary?: string;
      items?: { label?: string; code?: string }[];
    };
  };
}
type CraftScore = {
  verdict?: string;
  craft_score?: number;
  craft_grade?: string;
  blocking_defects?: number;
  advisory_defects?: number;
};
export interface CraftFix {
  before?: CraftScore;
  after?: CraftScore;
  total_voxels_changed: number;
  remaining_defects: unknown[];
  actions_applied: { summary: string; defect_code: string }[];
}
