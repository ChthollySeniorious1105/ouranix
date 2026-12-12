# 单图与多视角参考图校核指南（Reference Vision Guide）

当用户提供 **1 张参考图** 或 **2–240+ 张多视角参考图 / 视频帧** 要求还原建筑时，优先使用 Ouranix 原生视觉工具链（**不要**手写本地 Python/PIL 叠图或外部取色脚本），按「**色卡选材 → 拆解定尺 → 灰模同机位叠图防镜像 → 单开间打样 → 细化与人视游线复核**」闭环推进。

> **按需使用原则**：简单参考或视觉已一目了然的场景，模型可直接读取原图并挑选核心 1–2 个工具（推荐至少在灰模阶段跑一次 `preset="ref_compare"` 锁定轮廓比例与左右手性）；复杂多视角还原或高还原度临摹，可完整走一遍下方流程。

---

## 零、实拍可视化色卡选材（`preset="palette_sheet"`）

看图选方块时，直接让引擎从当前加载的**本地原版 `.jar` / 高清资源包 / 模组 `.jar` 图集**实时拼出带方块名标签的视觉色卡 PNG（默认 `images: "inline"`，多模态模型直接看图挑块，比纯猜 CIELAB 文本名更准确，且原生兼容高清资源包与 Mod）：

```json
{
  "tool": "ouranix_capture_camera",
  "arguments": {
    "preset": "palette_sheet",
    "family": "neutral_stone",
    "face": "side",
    "max_roughness": 0.38,
    "exclude_gravity": true,
    "include_mods": true
  }
}
```
- `family` 支持：`all`、`neutral_stone`、`white_pale`、`dark`、`warm_wood_sand`、`red_terracotta`、`green_copper`、`blue_slate`、`purple_plum`；
- 也可用 `query` 按关键词过滤（如 `"brick"`、`"copper"`）或传 `blocks: [...]` 只并排对比候选方块；大面外墙建议把 `max_roughness` 控在 `0.28–0.38` 避免强噪点块刷花立面。

---

## 一、单图参考工具链（Single-Image Workflow）

### 1. 前景切片、结构解析与去偏色（`preset="analyze_ref"`）
```json
{
  "tool": "ouranix_capture_camera",
  "arguments": {
    "preset": "analyze_ref",
    "reference_image": "<参考图本地路径>",
    "ref_view": "all",
    "images": "paths",
    "width": 1280,
    "height": 840
  }
}
```
- **返回模式差异**：`analyze_ref` / `analyze_multiview` / `visual_hull` / `multiview_diff` 默认 `images: "paths"`（PNG 写盘仅返路径，避免多面板 base64 撑爆上下文，需要直看内联图时显式传 `images: "inline"`，仅要结构 JSON 传 `images: "none"`）；而 `palette_sheet` / `ref_compare` / `walkthrough_3pt` / `bay_corner_sample` 默认 `images: "inline"`（直接返回多模态图像并同步落盘）。
- **`refspec.json` 契约机制说明**：调用 `analyze_ref` / `analyze_multiview` 会自动把测得的 `bays` / `datum` / `pitch` 及图片哈希写入 `projects/<world_id>/refspec.json`（可用 `ouranix_inspect_region(mode="set_refspec", refspec={bays, datum, pitch})` 人工修正）。一旦世界绑定了 `refspec`，完整 `audit_craft` 会校验开间、标高比、坡度与是否运行过视觉 Diff（`compare_image` / `multiview_diff`）；若只需物理安全底线验收可传 `physical_only=true`。
- 一次调用可返回（内建抗水印/抗背景连通域清洗）：
  - **图 1（`grid`）**：`A1–C3` 九宫格 + 边缘标尺 + `S1..S4` 高细节区域框（`ref_view="all"`）；
  - **图 2（`crops_2x2`）**：前景 `2×2` 高分重叠切片（`16%` 中心重叠，便于看清门窗细节；也可单独调 `ref_view="salient_crops"` / `"edges"`）；
  - **`architectural_structure`**：对称度 `symmetry_score_pct` / `mirror_axis_x_pct`、水平开间 `detected_horizontal_bays`、屋顶斜率映射 `roof_pitch_deg` & `mc_roof_step_ratio`、层高参考 `suggested_y_datum_table`；
  - **`lighting_profile` & `albedo_debiased_palette`**：识别参考图时段与光影色偏，按色度适应去偏后给出受光主材 `sunlit_vanilla` 与阴影过渡材 `shadow_companion`（可再用 `palette_sheet` 实图核色）；
  - **`depth_layers` & `single_view_geometry`**：2.5D 前后进深层次参考、前景占比、高宽比、天际线轮廓与 `recommended_scale_blocks`。

### 2. 建模前快速核对要点
1. **配景与构图**：留意主建筑两侧边缘配景（树、灯、围墙、台阶等）是否需要一并还原；
2. **开间与体素尺度**：若参考图含拱门、弧顶、老虎窗或雕花，参考 `recommended_scale_blocks`（常见宽度 `24–48` 格）通常更容易表达曲线，除非用户指定微缩尺度；
3. **未拍到的背面与室内**：提前规划背面、侧面与室内的延续语汇，保持整体统一；
4. **建模方式**：前后/左右精细立面可用 `ouranix_set_blocks` 的 `plane="xy"` / `plane="zy"` 竖向直绘，也可用 `ouranix_eval_sculpt`（Rhai 镜像/拱券/旋转体/SDF）或 `build_structure` 组合生成。

### 3. 灰模同机位并排/叠图 + 锚点防镜像（`preset="ref_compare"`，首选闭环）
主体灰模（先别急着细雕）落地后，立即用原生 `preset="ref_compare"` 锁定轮廓比例与左右手性，确认体块不错位、不镜像后再进入立面细化：
```json
{
  "tool": "ouranix_capture_camera",
  "arguments": {
    "preset": "ref_compare",
    "reference_path": "<参考图本地路径>",
    "cam": [...],
    "look_at": [...],
    "fov": 44,
    "overlay_alpha": 0.45,
    "quality": "vanilla",
    "landmarks": [
      { "name": "left_wing_eave", "ref_xy": [210, 340], "render_xy": [216, 336] },
      { "name": "main_ridge",     "ref_xy": [512, 160], "render_xy": [510, 164] },
      { "name": "right_tower",    "ref_xy": [820, 220], "render_xy": [815, 226] }
    ]
  }
}
```
- **自动对齐与双图输出**：自动纠正参考图 EXIF 方向并按参考图宽高比渲染；未传 `cam`/`look_at` 时可改传 `ref_view`（如 `"front"`/`"front_right"`）+ `front_axis` + `projection="ortho"|"perspective"`；默认 `images: "inline"` 一次输出 **并排对照图（`side_by_side_path`）** 与 **可调透明度叠加图（`alpha_overlay_path`，`overlay_alpha` 范围 `0.10–0.90`）**。
- **锚点量化与防镜像门禁**：建议标出 **≥ 3 个非对称锚点**（如左右翼檐角、主脊/塔尖、偏心门洞）；引擎返回 `pixel_mae`、`landmark_deltas`、`mean_offset_px`、`max_offset_px`、`mean_offset_norm`、`horizontal_order_warnings` 与 `mirror_detected`。若 **`mirror_detected: true`**，说明建筑或机位左右镜像翻反，必须先修正朝向/X-Z 对称再继续细化。

### 4. 单图自动机位拟合 + 语义热图 + 3D 修复框（`compare_image`，按需深检）
当不确定相机参数或想定位漏建/多余体素的 3D 世界坐标框时，补跑一次带 `compare_image` 的自动拟合：
```json
{
  "tool": "ouranix_capture_camera",
  "arguments": {
    "cam": [...], "look_at": [...], "fov": 44,
    "time_of_day": "auto",
    "auto_match_camera": true,
    "compare_image": "<参考图本地路径>",
    "diff_mode": "semantic_edges",
    "overlay_grid": true,
    "overlay_axes": true
  }
}
```
- `auto_match_camera: true` 自动微调 `(yaw/pitch/dist/fov)` 对齐轮廓，`time_of_day: "auto"` 匹配光照时段；
- `diff_mode: "semantic_edges"`（或 `"semantic"` / `"edge_overlay"`）叠加语义热图（青=漏建 / 洋红=多余 / 琥珀=偏色）与 Sobel 结构线；
- 返回的 `diff_metrics` 提供 `aligned_silhouette_iou_pct`、`framing_offset_pct`、`skyline_mae_pct`、`worst_cells` 及经 Z-Buffer 反投影的精确 3D 修复框 `fix_boxes_world`，便于针对性局部修差。

---

## 二、多视角参考图 & 视频帧工作流（Multi-View Workflow）

当提供 **2–240+ 张多视角图片或视频抽帧目录** 时，建议先统一坐标系与各层 Y 标高，再从体量到细部推进，避免四面错位或左右镜像写反：

### 阶段 0 · 多图筛选、配准、选色与可选 3D 包络
1. **多视角总控图板（`preset="analyze_multiview"`）**：
   - 大量图片或视频帧目录可直接传 `image_dir` + `auto_curate: true` + `max_views: 6..12`，Pure-Rust 自动按清晰度与 64 位 dHash 精选互补视角；
   - 已精选 2–6 张图直接传 `views: [{ref, view, label}, ...]`，输出共享水平 Y 标高参考线、跨视角融合去偏色 `fused_albedo_vanilla_palette` 与 `recommended_3d_scale_blocks`，并配合 `preset="palette_sheet"` 实图定色板。
2. **可选正交 3D 剪影包络（`preset="visual_hull"`）**：
   - **引擎前提**：`visual_hull` 仅接受明确标定、覆盖至少 2 条正交轴的正/侧/背/顶视图（`front`/`back` + `left`/`right`/`side`/`top`）。若输入为透视/3/4 视角或仅有单轴视图，引擎会自动降级为 `structure_only` 避免生成畸变包络。
   ```json
   {
     "tool": "ouranix_capture_camera",
     "arguments": {
       "preset": "visual_hull",
       "images": "paths",
       "views": [
         { "ref": "<正面图>", "view": "front" },
         { "ref": "<右面图>", "view": "right" },
         { "ref": "<背面图>", "view": "back"  },
         { "ref": "<左面图>", "view": "left"  }
       ],
       "target_width": 28,
       "colorize_hull": true,
       "place_guide": false
     }
   }
   ```
   可输出 `derived_dims_whd`、正/侧 ASCII 轮廓及可选着色参考壳（`place_guide: true` 放入世界且支持随时撤销）。
3. **统一坐标系与标高**：明确 `front_axis`（默认 `"+z"`），借助烟囱、塔楼等共有特征核对四面左右关系，并统一 `ground_y`、`plinth_top_y`、`eave_y`、`ridge_y` 等共享 Y 标高。

### 阶段 1 · 体量轮廓校核
先搭出主体墙廓、屋面斜坡、附屋、烟囱与主要开洞，优先对主视角跑 **`preset="ref_compare"`** 锁死比例与防镜像，再用 **`preset="multiview_diff"`**（配合 `auto_match_camera: true` + `diff_mode: "semantic_edges"`）或 **`preset="ortho_elevations"`** 对齐四面宽高比、檐高线与屋脊倾角：
```json
{
  "tool": "ouranix_capture_camera",
  "arguments": {
    "preset": "multiview_diff",
    "front_axis": "+z",
    "projection": "ortho",
    "diff_mode": "edge_overlay",
    "overlay_grid": true,
    "overlay_axes": true,
    "views": [
      { "ref": "<正面图>", "view": "front" },
      { "ref": "<右面图>", "view": "right" },
      { "ref": "<背面图>", "view": "back"  },
      { "ref": "<左面图>", "view": "left"  }
    ]
  }
}
```
*(若参考图为 3/4 透视视角，改用 `projection: "perspective"` 及 `"front_right"` / `"front_left"` 等视角或显式传入 `cam`/`look_at`/`fov`。)*

### 阶段 2 · 单开间打样、细部雕刻与物理做旧
- **单开间 + 转角打样（`preset="bay_corner_sample"`）**：大立面铺开前，先做好 1 个代表性开间 + 1 个转角，调 `capture_camera(preset="bay_corner_sample", quality="vanilla")` 近景验收窗框、檐口与转角收口，无误后再扩展全楼；
- 前后立面可用 `ouranix_set_blocks(plane="xy", ...)`、左右立面用 `plane="zy"`，水平楼板与室内用 `plane="xz"`，复杂曲线或对称部件可用 `ouranix_eval_sculpt`（Rhai）；
- 外墙旧化与砌筑质感优先用 `ouranix_replace_blocks` 原生算子：`masonry_coursing=true` + `max_cluster_run` + `base_field_ratio`（水平错缝分段控连片）、`weathering_causes`（`damp_base`/`window_drip`/`eave_shadow`/`corner_wear`/`all`）或 `y_gradient=true`。

### 阶段 3 · 多视角 + 1.62m 游线复核与导出
复拍 `preset="ref_compare"` / `preset="multiview_diff"` 确认偏差收敛后，加拍 **`preset="walkthrough_3pt"`**（1.62m 玩家眼高「入口 → 转折 → 内部回望」三点游线）与 `quality="vanilla"` 核查近景真实质感，按需运行 `audit_craft`（纯物理底线传 `physical_only=true`）与 `turnaround` 检查灯光与室内，最后 `resolve_world` → `save_world` → 导出交付。
