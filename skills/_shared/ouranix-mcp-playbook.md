# Ouranix 双引擎工具选型与工程参考（51 原生 MCP × Rhai × Python OVOX）

Ouranix 是基于 Rust + 硬件 GPU（DX12/Vulkan/Metal）的实时多版本 Minecraft Java 引擎（支持 **`1.20.1 / 1.21.1 / 1.21.11 / 26.3`，默认 `1.21.11`**，Ouranix Studio `http://127.0.0.1:7860`），提供 **51 个原生 MCP 工具**（全状态原子 Undo/Redo 覆盖方块、方块实体、展示实体与群系）、内置 **Rhai 可编程几何脚本（`ouranix_eval_sculpt`）** 与批处理 **Python `OuranixCanvas` + `ouranix_apply_voxel_bin`**。

> **红线 vs 自由边界**：下方**四条系统安全红线**与物理可造底线是不可逾越的铁板（`禁止 / MUST NOT`）；除此之外，所有构图、风格、比例、配色、工具路线与艺术表达 **100% 归你自由发挥**——前沿模型既可直接用 `ouranix_eval_sculpt`（Rhai SDF/放样/旋转体/镜像）或 `ouranix_set_blocks` / `OuranixCanvas` 手写原创几何，也可搭配 `ouranix_build_structure` 参数化生成器提速。除非用户要求全自动直出，在关键方案分叉点可用 `ouranix_design_choice` 让用户拍板。

---

## 零、四条系统安全硬红线（禁止 / MUST NOT）

1. **严禁未经授权原地改写用户存档**：未获用户明确要求，**禁止（MUST NOT）**调用 `ouranix_export_world(patch_world_dir=...)` 原地修改本地 Minecraft 存档；获授权后开启 `backup=true` 并提醒先在客户端关闭该存档。
2. **严禁未经授权塞入自定义头颅或自绘资源包**：未获用户明确许可，**禁止（MUST NOT）**放置自定义玩家头颅（`ouranix_set_block_entity` 的 `player_head` / `player_wall_head`）或调用 `ouranix_import_mod(action="paint_resource_pack" | "paint_block_texture")` 改动材质包（生存模式下，未获授权同样**禁止**调用 `ouranix_spawn_display_entities`）。
3. **严禁模型自行审批 `appeal_audit`**：怀疑某条阻断项属于误报时，必须先自行渲染并核查 `>= 2` 张多角度视图，再仅提交 `ouranix_inspect_region(mode="appeal_audit", action="request", evidence_views=[...], rationale=...)` 请求；**禁止（MUST NOT）**自批放行、编造人口头同意或伪造 `approval_token`（必须由用户在 Studio 点击签发绑定当前 `world.revision` 的一次性令牌）。
4. **严禁臆造非法方块 ID 或不兼容方块状态**：**禁止（MUST NOT）**杜撰目标 MC 版本中不存在的方块 ID（如 `polished_andesite_wall`、`smooth_stone_stairs`、`quartz_wall`、`oak_wall`、`marble_block`、`concrete_stairs` 等）或非法属性；拿不准时调 `ouranix_list_mod_blocks` 核验。

## 一、坐标系与楼梯 / 半砖朝向 3 行速查

- **坐标系**：`+X` = 东（East）、`-X` = 西（West）、`+Y` = 上（Up）、`+Z` = 南（South）、`-Z` = 北（North）；1 格 = 1 米。
- **楼梯**：`facing=<dir>` 指向**高半侧（背侧 / 爬升方向）**——例如朝南屋坡背靠北脊应写 `facing=north`；`half=top` 为**倒梯**（顶面齐平、底部悬挑，用于飞檐/拱券/托座），`half=bottom`（默认）为正放；拐角衔接可交 `ouranix_resolve_world`。
- **半砖与贴面件**：半砖 `[type=top]` 贴格顶（放蜡烛/花盆/灯笼防悬空 `0.5` 格）、`[type=bottom]`（默认）贴格底、`[type=double]` 为整块；活板门 `[open=true]` / 门 / 梯子 / 墙火把 / 墙告示牌的 `facing` 指向**面向空气的一侧**（支撑墙在反方向）；树叶带 `[persistent=true]`。

---

## 二、原生工具优先与三大构建路径分工

> **原生工具优先（Native-First）**：凡是原生 Ouranix MCP 工具与 `ouranix_eval_sculpt`（Rhai，400 万块/次，内置实时视口同步与原子 Undo）能完成的建模、选块色卡（`palette_sheet`）、参考图叠图与防镜像（`ref_compare`）、物理做旧（`masonry_coursing`/`weathering_causes`）、审图、审计与导出，**一律优先直接调用原生 Ouranix 工具**；**不要**用本地 Python 脚本重造轮子去手写体素、手搓 NBT/`.litematic`/`.schem`、自写 PIL 叠图或绕开引擎。仅当超大规模多阶段城邦文法确实超出单次 Rhai 表达范围时，再把 Python `OuranixCanvas → ouranix_apply_voxel_bin` 作为可选批处理通道。

| 任务场景 | 推荐原生工具路径 | 特点说明 |
| :--- | :--- | :--- |
| **原创异形几何、曲线建筑、精准参数化建模** | **`ouranix_eval_sculpt`（Rhai，400 万块/次，原子 Undo）** | 首选可编程几何路径：内置 `mirror_x/z/xz`、`radial_set`、`repeat_linear`、`bezier3`/`bezier_tube`、`polygon_fill`、`revolve`/`hollow_revolve`、`loft_y`、SDF（`sd_box`/`sd_sphere`/`sd_cylinder`/`sd_torus`/`sd_capsule`/`smin`/`smax`）、`surface_y`/`ground_down` 与可选 `subvoxel_scale=2\|4`、`part_id`、`auto_resolve`。不受预设边界限制。 |
| **山脉、峡谷、悬崖、河道、浮空岛** | **`sculpt_terrain` → `erode_terrain` → `terrain_brush` / `sky_island`** | GPU 水力侵蚀出自然山脊与沟壑；配 `query_surface` 获取精确贴地高程。 |
| **拱桥、飞扶壁、渡槽、盘山路、巨龙** | **`sculpt_curve`（`bezier`/`catmull_rom`/`catenary`/`helix` + `loft_bounds`）** | 支持渐变半径、自定义截面放样与自动桥墩。 |
| **斜向房屋、倾斜屋顶、折线城墙** | **`build_rotated`（任意 `yaw/pitch/roll`，`watertight=true`）** | 快速旋转已建结构或参数体块，减少漏缝针孔。 |
| **常见标准构件提速（屋顶/拱顶/室内/树木/风化）** | **`build_structure` / `scatter_forest` / `replace_blocks` / `set_biome` / `set_block_entity`** | 可作快速起型或与 Rhai / `set_blocks` 混用；`replace_blocks` 支持物理做旧（`weathering_causes`）、水平错缝砌筑（`masonry_coursing`、`max_cluster_run`、`base_field_ratio`）与保留楼梯/半砖朝向。 |
| **局部精修与地图画** | **`set_blocks`（`plane="xz"\|"xy"\|"zy"`）/ `fill_box` / `replace_blocks` / `undo` / `build_mapart`** | 局部小改可直接点绘或按 `part_id` 替换，无需推倒重来。 |
| **【备选】超大规模城邦多阶段批处理** | **Python `OuranixCanvas` → `ouranix_apply_voxel_bin`** | 仅在超大规模循环文法/多阶段批处理超出单次 Rhai 范围时选用；按模块分阶段 `flush(label=...)` 保持可回滚与实时同步。 |

**推荐视觉核验节奏**（按场景复杂度灵活增减）：地形定型后、主骨架落定后、细部与屋顶展开后各拍图复查一次，发现比例或穿模问题及时 `ouranix_undo` 或局部精修。

---

## 三、Ouranix 51 工具速查路由

| 场景 | 工具组合 | 关键参数与说明 |
| :--- | :--- | :--- |
| **1. 地形与浮岛** | `sculpt_terrain` → `erode_terrain` → `terrain_brush` / `sky_island` | 侵蚀后用 `query_surface` 取真实高程。 |
| **2. 自由编程几何（Rhai）** | `eval_sculpt` | 支持 `part_id`、`replace_part`、`auto_resolve`、`subvoxel_scale: 2\|4`、`merge_existing: true`；任意自定义曲线、穹顶、塔尖、旋转对称体与 SDF 布尔皆可一气呵成。 |
| **3. 曲线放样与斜向构筑** | `sculpt_curve` / `build_rotated` | `sculpt_curve` 支持 `loft_bounds` 放样手雕截面；`build_rotated` 支持 `watertight=true`。 |
| **4. 可选大建筑与坡地预设** | `survey_map(include_constraints=true)` → `build_structure(kind="site_grounding"\|"macro_massing"\|"cga_facade"\|"multi_wing_roof"\|"urban_parcel_fabric")` | 可选提速方案：先 `macro_massing(phase="greybox")` + `capture_camera(preset="multiscale")` 看体量，再细化或换用 `eval_sculpt` / `set_blocks` 精雕。 |
| **5. 通用曲面顶/拱顶/室内/园林预设** | `build_structure(kind="parametric_roof"\|"parametric_vault"\|"interior_structure"\|"tree"\|"garden_rock"\|"waterfall"\|"garden_path"\|"garden_bridge")` | `interior_structure(furnish=true, room_type\|story_rooms=...)` 自动保 `0.6×1.8` 动线；`scatter_forest` 内置 `jiangnan`/`autumn`/`alpine` 等混林预设。 |
| **6. 精细点绘、垂直立面蓝图与子体素** | `set_blocks`（`origin`+`legend`+`layers` + `plane="xz"\|"xy"\|"zy"` + `subvoxel_scale: 2\|4`）+ `fill_box` + `set_block_entity` | `plane="xy"|"zy"` 适合竖向直绘立面；`subvoxel_scale: 2\|4` 将每 `1³` 格的 `2³`/`4³` 占位按主材质 IoU 编译为**单个**合法原版方块状态，适合同材质拱券、石雕与倒角（1~2 格多材质薄构件如小建筑翼角建议直接写明确方块状态）。 |
| **7. 材质探索与共性参考** | `list_mod_blocks` / `template(action="study_cluster"\|"perturb_prompt"\|"study_library_cluster"\|"seed_starter_library")` | `perturb_prompt` 默认开启词块微扰（需严格按原词执行时传 `perturb_prompt=false`）；`study_cluster` 汇总多个样本的 `shared_invariants` 与 `variation_axes` 供参考。 |
| **8. 资产库小品复用** | `template(action="search"\|"preview"\|"paste"\|"snap"\|"scatter"\|"save"\|"export_pack")` | 适合复用树木、路灯、摊位等小品（`scatter` 搭 3+ 变体与随机旋转、`palette_remap` 统一色板）；主角地标建议定制雕刻。 |
| **9. 物理做旧、错缝砌筑与 CIELAB 渐变** | `replace_blocks` | 原生支持 `masonry_coursing`（水平错缝分段 + `max_cluster_run` + `base_field_ratio`）与 `weathering_causes`（`damp_base`/`window_drip`/`eave_shadow`/`corner_wear`/`all`）；`solve_palette_only=true` 实时解算当前图集 CIELAB 色带；生存向传 `exclude_gravity=true`。 |
| **10. 地图画 / 群系 / 导入改图** | `build_mapart` / `set_biome` / `import_world` → `survey_map` → `get_annotations` → `resolve_annotation` | 改图先读 Studio 3D 标注与高程，改完标记解决。 |
| **11. 视觉色卡、参考叠图、游线审图与审计** | `capture_camera(preset="palette_sheet"\|"ref_compare"\|"walkthrough_3pt"\|"bay_corner_sample"\|"multiscale"\|..., quality="vanilla"\|"cinematic", include_audit=true, async_job=true)` + `inspect_region(mode="audit_craft", physical_only=..., include_preview=true)` | `palette_sheet` 实时拼图集色卡；`ref_compare` 同机位并排/叠加 + `landmarks` 防镜像；`walkthrough_3pt` 1.62m 三点游线；`bay_corner_sample` 单开间+转角打样；只需物理门禁传 `physical_only=true`；异步录视频用 `async_job=true` + 轮询 `studio_status`。 |
| **12. MC 多版本与模组块** | `new_world(mc_version=..., mod_loader=...)` / `set_mc_version(convert_existing=true)` / `import_mod` → `list_mods` → `list_mod_blocks` → `capture_camera(preset="render_block_states")` | 支持 NeoForge / Fabric / Quilt / Forge；使用未知模组块前先用 `render_block_states` 核验贴图与 `MISSING` 状态。 |
| **13. 严格按需扩展能力（展示实体 / 自定义头颅 / 自绘资源包）** | `spawn_display_entities` / `set_block_entity(player_head, ...)` / `import_mod(action="paint_resource_pack"\|"paint_block_texture")` | **未获用户明确授权禁止（MUST NOT）启用自定义头颅或自绘材质包**（生存模式下同样禁止未授权展示实体；获准后头颅需自绘 `faces`+`hat_faces` 或外部 64×64 PNG / HeadDB 哈希；资源包传 `filename=""` 可恢复纯原版 16×）。 |
| **14. 中式比例与气密导出** | `chinese_column_grid` + `east_asian_roof` / `cruciform_xieshan` → `audit_chinese` / `audit_enclosure` → `resolve_world(auto_seal_roof=true, auto_seal_seams=true)` → `save_world` → `export_world` / `_litematic` / `_schem` | 中式檐厚宜随跨度缩放：小品（`<=14`）`0.5~1.5` 格薄檐（`double_rafter=false`）；中型（`15~26`）`1.5~2.5` 格单椽；大殿（`>=28`）可启用五层重椽（`2.5~4` 格）。也可直接用 `eval_sculpt` 手写屋面曲线。 |
| **15. 多分支方案决策（`ouranix_design_choice`）** | `ouranix_design_choice(action="draft"\|"ask"\|"await"\|"answer"\|"cancel"\|"list")` | 除非用户要求全自动直出，在关键设计取舍点可采样 2~4 稿并推给 Studio 右下角托盘（`?decision=<id>`）或聊天文本选项，等待用户选择后落盘。 |

---

## 四、版本差异与工程注意事项

1. **MC 四版本合法方块差异（禁止臆造不存在的方块 ID）**：
   - 全版本均**无** `polished_andesite_wall`、`polished_diorite_wall`、`polished_granite_wall`、`stone_wall`、`smooth_stone_wall`、`smooth_stone_stairs`、`quartz_wall`、`cut_copper_wall` 及任何木质 `*_wall`。
   - **`26.3`**：兼容 `1.21.11` 全系并支持 `26.3` 新石材/矿块，采用新目录 `dimensions/minecraft/overworld/`（`DataVersion 5023`）。
   - **`1.21.11`（默认）**：锁链为 `iron_chain`，支持 `pale_oak_*`、`resin_*`、`*_shelf`、`copper_bars`、`copper_lantern`、`copper_chest`、`tuff_bricks`、`copper_bulb`、`short_grass`。
   - **`1.21.1`**：锁链为 `chain`，支持 `tuff_bricks` / `copper_bulb` / `copper_grate` / `short_grass`，**无** `pale_oak_*`/`resin_*`/`*_shelf`/`copper_bars`/`copper_lantern`（可用 `birch_*`/`bricks`/`chiseled_bookshelf`/`iron_bars`/`lantern` 替代）。
   - **`1.20.1`**：锁链为 `chain`、矮草为 `grass`，**无** 1.21+ 凝灰岩砖/铜灯/铜格栅/苍白橡木（可用 `stone_bricks`/`polished_andesite`/`ochre_froglight`/`cut_copper` 替代）。
2. **命名部件（`part_id`）与物理门禁边界**：
   - 写入主体建筑部件（`build_structure` / `fill_box` / `set_blocks` / `eval_sculpt`）时传入清晰的 `part_id`（如 `main_hall`、`north_roof`、`clock_tower`），便于按部件查看（`preview_mode="parts_color"`）、局部替换（`replace_part`）与返修；完整 `audit_craft` 也会检查 `NO_NAMED_PARTS`。
   - **真正需要守住的是物理与结构底线**：零孤立浮空砌体（`FLOATING_CLUSTER`）、零悬空重力块（`UNSUPPORTED_GRAVITY`）、封闭房间无屋顶/墙角针孔漏风（`ENCLOSURE_LEAKS`）、室内无完全封死不可达空间（`UNREACHABLE_SEALED_INTERIOR`）。
   - 风格类启发提示（如 `FLAT_BLANK_WALL_PANEL`、`LOCAL_MATERIAL_NOISE`、`RIGID_CLUSTER_GRID`、`BOXINESS` 等）**仅作参考建议，不作为审美硬卡点**；需要跳过这些启发项时直接调用 `audit_craft(physical_only=true)`。
   - 发现几何问题建议直接 `ouranix_undo` 或按 `part_id` 局部重做，少在坏几何上叠补丁；多 Agent 协作时再用 `claim_region` 分区。
3. **高度上限与地形笔刷**：
   - 建超高塔或高山时，在 `new_world` 中提前设置 `max_y = 511` 或 `1023`，避免在 `Y=319` 被截断；海面用 `terrain_brush(mode="lower")` 时控制 `strength <= 18` 防止挖穿海底。
4. **Python `OuranixCanvas` 编码注意事项**：
   - 使用仓库自带 [`scripts/ouranix_canvas.py`](../scripts/ouranix_canvas.py)，传入与 `new_world` 一致的 `world_id`；每次 `flush(label=...)` 对应一条独立 Undo 记录。
   - 贴地前用 `ouranix_query_surface` 读取真实高程；Python 中对 `bool` 取反用 `not`（勿用按位 `~`，`~True == -2`）；挖空或下沉水渠显式写入 `minecraft:air`；调整地形局部高程时用平滑权重插值，避免全局 `np.maximum(h, land_y)` 误抬海洋。
5. **资产库与原存档写回安全**：
   - 复用资产前先 `search` → `preview`；`scatter` 建议配 3+ 变体且 `min_spacing > 最大外接宽`。
   - **禁止（MUST NOT）**在未获用户明确要求时调用 `export_world(patch_world_dir=..., backup=true)` 原地写回真实存档；获准后务必保留 `backup=true` 并提醒先在 Minecraft 客户端关闭该存档。
