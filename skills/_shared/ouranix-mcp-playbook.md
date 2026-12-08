# Ouranix Pro 双引擎协作手册（51 原生 MCP 工具 × Python OVOX 选型与避坑）

Ouranix 是基于 Rust + 硬件 GPU（DX12/Vulkan/Metal）的实时多版本 Minecraft Java 引擎（支持 **`1.20.1 / 1.21.1 / 1.21.11 / 26.3`，默认 `1.21.11`**，Ouranix Studio `http://127.0.0.1:7860`），提供 **51 个原生 MCP 工具**（全状态原子 Undo/Redo 覆盖方块、方块实体、展示实体与群系）与高速批处理 **Python `OuranixCanvas` + `ouranix_apply_voxel_bin`**。核心原则：**让两套能力各展所长，并始终“建一点、看一眼”；除非用户明确要求「全自动一次性完成」，默认在关键设计取舍节点启用引擎侧多分支与人工拍板（`ouranix_design_choice`）**。

---

## 零、原生工具 vs Python OVOX 分工与节奏

| 任务场景 | 推荐引擎 | 实战理由 |
| :--- | :--- | :--- |
| **山脉、峡谷、悬崖、河道、浮空岛** | **原生工具**：`sculpt_terrain` → `erode_terrain` → `terrain_brush` / `sky_island` | GPU 水力侵蚀出真实山脊与沟壑；配 `query_surface` 贴地。 |
| **拱桥、飞扶壁、渡槽、盘山路、巨龙** | **原生工具**：`sculpt_curve`（`bezier`/`catmull_rom`/`catenary`/`helix` + `loft_bounds` + `support_pillars_every`） | 自带渐变半径、自定义截面放样与自动桥墩。 |
| **斜向房屋、倾斜屋顶、折线城墙** | **原生工具**：`build_rotated`（任意 `yaw/pitch/roll`，水密抗针孔） | 快速打破 90° 棋盘僵硬感。 |
| **单体定制 / 复杂城邦 / 参数化群落** | 中小体量 → **`eval_sculpt`（Rhai，400万块/次）**<br>多层递归/差异化街区/大吞吐 → **Python `OuranixCanvas` → `apply_voxel_bin`** | Python 写循环文法更精准；务必按模块拆小段 `flush` 边建边看。 |
| **树木造景、风化渐变、群系、方块实体** | **原生工具**：`build_structure(kind="tree"|"garden_rock"|"waterfall"|"garden_path"|"garden_bridge")` / `scatter_forest` / `replace_blocks` / `set_biome` / `set_block_entity` | `replace_blocks` 自带 `only_exposed=true`、3D 噪声结块与保留楼梯/半砖朝向。 |
| **地图画 / 局部手术刀精修** | **原生工具**：`build_mapart` / `undo` / `terrain_brush` / `fill_box` / `replace_blocks` | 局部修复不必推翻整脚本。 |

**「建一点、看一眼」检查锚点**（除非用户要求直出）：
1. **地形定型后**：高空鸟瞰核验高差与水陆留白；
2. **主骨架/地基落定后**：核验比例、贴坡咬合与剪影；
3. **屋顶/立面/街区每展开一批**：即刻看图，发现扁平/穿模立刻 `ouranix_undo` 修正；
4. **Python 脚本拆阶段 `flush(label=...)`**：每段后必截图检查，严禁闭眼闷写整城。

---

## 一、Ouranix 51 工具分层路由表

| 场景 | 工具组合 | 关键参数与要点 |
| :--- | :--- | :--- |
| **1. 地形与浮岛** | `sculpt_terrain` → `erode_terrain` → `terrain_brush` / `sky_island` | 侵蚀后用 `query_surface` 取真实高程；先看图再落房。 |
| **2. 曲线放样与斜向构筑** | `sculpt_curve` / `build_rotated` | `sculpt_curve` 传 `loft_bounds` 放样手雕截面；`build_rotated` 传 `watertight=true`。 |
| **3. L0.5 坡地接地与大建筑编译（`>=32`格）** | `survey_map(include_constraints=true)` → `build_structure(kind="site_grounding"\|"macro_massing"\|"cga_facade"\|"multi_wing_roof"\|"urban_parcel_fabric")` | 先 `macro_massing(phase="greybox")` + `capture_camera(preset="multiscale")` 审四尺度联图，再切 `meso`/`detailed`，配 `replace_blocks(macro_painting=true)` 与 `inspect_region(mode="audit_macro")`。 |
| **4. 通用曲面顶/拱顶/室内软装/园林** | `build_structure(kind="parametric_roof"\|"parametric_vault"\|"interior_structure"\|"tree"\|"garden_rock"\|"waterfall"\|"garden_path"\|"garden_bridge")` | `interior_structure(furnish=true, room_type\|story_rooms=...)` 自动保 `0.6×1.8` 动线；`scatter_forest` 支持 `jiangnan`/`autumn`/`alpine` 混合预设。 |
| **5. 精细点绘、立体立面蓝图与子体素** | `set_blocks`（`origin`+`legend`+`layers` + `plane="xz"\|"xy"\|"zy"` + `subvoxel_scale: 2\|4`）+ `eval_sculpt(subvoxel_scale: 2\|4, merge_existing: true)` + `fill_box` + `set_block_entity` | `plane="xy"|"zy"` 可按参考图竖画多层凹凸立面；`subvoxel_scale: 2|4` 将每 `1×1×1` 格的 `2³`/`4³` 占位掩码按主材质 IoU 编译为**单个**合法原版方块状态（40 种楼梯/半砖/活板门/栅栏/锁链），适合同材质连续拱券、石雕与倒角线脚；**非多材质微块，勿用于 1~2 格多材质细薄构件（如小建筑飞檐翼角），此类请直接显式写方块状态**。 |
| **6. 三级树共性学习 + 无硬词池微扰** | `list_mod_blocks`（一级 7 维 246 精标 + 368 维向量 + `family_cluster_summary`）/ `template(action="study_cluster"\|"perturb_prompt"\|"study_library_cluster"\|"seed_starter_library")` | **默认开启无词池词块微扰 + 正交物理坐标 `orthogonal_coords`**（要求严格字面执行传 `perturb_prompt=false`）；`study_cluster` 抽 2~8 差异样本输出 `shared_invariants` + `variation_axes`（省略原始体素，禁 1:1 照搬）；格式塔四律仅作启发，允许可控随机混搭。 |
| **7. 持久化资产库适度复用** | `template(action="search"\|"preview"\|"paste"\|"snap"\|"scatter"\|"save"\|"export_pack")` | 优先用于树木与街景小品（`scatter` 传 ≥3 变体 + 随机旋转）；核心地标必须原创；粘贴必用 `palette_remap` 融入 `PAL` 并补风化。 |
| **8. 表层风化与 CIELAB 渐变** | `replace_blocks` | `solve_palette_only=true` 实时求解色带；大建筑传 `macro_painting=true`（`macro_tripartite` + 低频 `0.055` 宽笔触）；生存向务必 `exclude_gravity=true`。 |
| **9. 地图画 / 群系 / 导入改图** | `build_mapart` / `set_biome` / `import_world` → `survey_map` → `get_annotations` → `resolve_annotation` | 改图先读 Studio 3D 图钉与高程，改完标记解决。 |
| **10. 视觉闭环、原子审计与异步拍片** | `capture_camera(preset=..., quality="vanilla"\|"cinematic", include_audit=true, async_job=true)` + `inspect_region(mode="audit_craft", include_preview=true, preview_mode="vanilla"\|"parts_color")` + TCP `audit_see` | **始终将审计与看图绑定在同一世界快照**（`include_preview=true` / `include_audit=true` / TCP `audit_see`），杜绝跨世界或跨版本幻觉；日常交替 `vanilla`（真色）与 `cinematic`（光影）；拍视频务必 `async_job=true` + 轮询 `studio_status`。 |
| **11. MC 多版本与三系列模组** | `new_world(mc_version=..., mod_loader=...)` / `set_mc_version(convert_existing=true)` / `import_mod` → `list_mods` → `list_mod_blocks` → `capture_camera(preset="render_block_states")` | 支持 NeoForge / Fabric / Quilt / Forge；放模组块前必先 `render_block_states` 看透明底 256×256 真图与 `MISSING` 标记。 |
| **12. 严格按需三件套（展示实体 / 头颅 / 自绘资源包）** | • 展示实体：`spawn_display_entities` / `list_` / `clear_`<br>• 自定义 3D 头颅：`set_block_entity(head_id, material, shading, palette, faces, hat_faces, preview=true)`<br>• AI 自绘资源包：`import_mod(action="paint_resource_pack"\|"list_resource_packs"\|"activate_resource_pack"\|"delete_resource_pack")` | **生存模式下三者均默认禁用；色彩模式下头颅与自绘资源包亦严格禁止默认调用**！仅获用户明确要求/许可后启用：头颅零预设且必须绘制底壳 `faces` + 凸起 3D `hat_faces`（或外部 64×64 PNG / HeadDB 哈希）；资源包传 `filename=""` 可还原纯原版 16×。 |
| **13. 中式弹性比例与零漏风导出** | `chinese_column_grid(clear_stale_columns=true)` + `east_asian_roof` / `cruciform_xieshan` → `audit_chinese` / `audit_enclosure` → `resolve_world(auto_seal_roof=true, auto_seal_seams=true)` → `save_world` → `export_world` / `_litematic` / `_schem` | 檐厚随跨度缩放：小品（`≤14`）`0.5~1.5` 格薄檐（`double_rafter=false`、可关 `rafter_structure=false`）；中型（`15~26`）`1.5~2.5` 格单椽；仅宏伟大殿（`≥28`）全开五层重椽（`2.5~4` 格）。忌平瓦斑马噪点；审计为辅助，视觉比例优先。 |
| **14. 默认开启：引擎侧多分支 + 双端决策（`ouranix_design_choice`）** | `ouranix_design_choice(action="draft"\|"ask"\|"await"\|"answer"\|"cancel"\|"list")` | **除非用户明确要求“全自动一次性完成/不用问我”，默认开启**：在关键取舍点（屋顶轮廓、体量退台、主立面配色等）由引擎一次沿真实建筑轴采样 2~4 稿（服务端自渲缩略图 + 客观差异对比，默认不回图省 Token），调 `ask` 推至 Studio 右下角卡片托盘（`?decision=<id>`），按 `ws_clients` 自动分流：Studio 在线则给深链并分块 `await`，离线（`fallback: true`）则直接在聊天里列客观取舍选项问人并调 `answer` 幂等落盘。触发轮次由用户在对话中决定（建议按需多轮，可随时切全自动）。 |

> **慎用泛型占位原语**：主角建筑请用参数化屋顶/拱顶、曲线放样、斜向构筑、`eval_sculpt`、`set_blocks` 或 Python `OuranixCanvas` 协同雕刻，切勿拿简单模板复制堆满全城。

---

## 二、实战避坑铁律

1. **MC 四版本合法方块差异（严禁臆造方块 ID）**：
   - 全版本均**无** `polished_andesite_wall`、`polished_diorite_wall`、`polished_granite_wall`、`stone_wall`、`smooth_stone_wall`、`smooth_stone_stairs`、`quartz_wall`、`cut_copper_wall` 及任何木质 `*_wall`。
   - **`26.3`**：兼容 `1.21.11` 全系并解锁 `26.3` 新石材/矿块，采用新目录 `dimensions/minecraft/overworld/`（`DataVersion 5023`）。
   - **`1.21.11`（默认）**：锁链 `iron_chain`，含 `pale_oak_*`、`resin_*`、`*_shelf`、`copper_bars`、`copper_lantern`、`copper_chest`、`tuff_bricks`、`copper_bulb`、`short_grass`。
   - **`1.21.1`**：锁链 `chain`，含 `tuff_bricks` / `copper_bulb` / `copper_grate` / `short_grass`，**无** `pale_oak_*`/`resin_*`/`*_shelf`/`copper_bars`/`copper_lantern`（改用 `birch_*`/`bricks`/`chiseled_bookshelf`/`iron_bars`/`lantern`）。
   - **`1.20.1`**：锁链 `chain`、矮草 `grass`，**无** 1.21+ 所有凝灰岩砖/铜灯/铜格栅/苍白橡木（改用 `stone_bricks`/`polished_andesite`/`ochre_froglight`/`cut_copper`）。
2. **强制命名部件（`part_id`）、甜点尺寸与单 Agent 顺序施工**：
   - **每次建筑体量写入（`build_structure` / `fill_box` / `set_blocks` / `eval_sculpt`）必传 `part_id`**（如 `main_hall`、`north_roof`、`clock_tower`）；`parts_count == 0` 的一次性浇筑建筑会被 `audit_craft` 以 `NO_NAMED_PARTS` 直接判 `FAIL`，且无法局部返修或使用 `see(mode="parts_color")`。
   - **`96×96` 是精细单体与紧凑院落的甜点尺寸；`512×512` 大尺度群落必须逐栋保证 `ENCLOSURE_LEAKS == 0` 与 `UNREACHABLE_SEALED_INTERIOR == 0`**，严禁用大面平墙 + 随机散色噪点敷衍立面（`FLAT_BLANK_WALL_PANEL` 与低连续度 `LOCAL_MATERIAL_NOISE` 均阻断通过）。
   - 默认单主 Agent 分阶段推进（地形 → 骨架 → 细节 → 街区室内 → 植被风化终审）；仅明确要求多 Agent 时用 `claim_region`。
   - 看图发现缺陷立即 `ouranix_undo` 或局部手术刀修正，不在坏几何上叠补丁。
3. **高度上限与地形笔刷**：
   - 高塔/高山提前在 `new_world` 设 `max_y = 511` 或 `1023`，避免 `Y=319` 被切平；海面 `terrain_brush(mode="lower")` 控制 `strength <= 18` 防挖穿海底。
4. **Python `OuranixCanvas` 编码避坑**：
   - 使用 Skill 自带 [`scripts/ouranix_canvas.py`](../scripts/ouranix_canvas.py)，**务必传与 `new_world` 一致的 `world_id`**；每个 `flush(label=...)` 为独立 Undo 步。
   - 贴地先调 `ouranix_query_surface` 取高程；**严禁对 Python `bool` 用按位取反 `~`**（用 `not`）；跨阶段挖空/下沉水渠显式写 `minecraft:air`；**严禁全局 `np.maximum(h, land_y)` 误抬海洋**（用局部平滑权重插值）。
5. **资产库与原地写回安全**：
   - 复用资产先 `search` → `preview`；`scatter` 至少 3 变体且 `min_spacing > 最大外接宽`；缓坡 `foundation_max_drop <= 6`，陡崖手工改拱券或吊脚。
   - `export_world(patch_world_dir=..., backup=true)` 仅在用户明确要求原地写回时调用，并提醒先关闭游戏中该存档。
