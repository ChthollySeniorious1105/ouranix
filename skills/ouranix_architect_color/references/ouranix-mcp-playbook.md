# Ouranix v1.1.0 Pro 双引擎协作手册（色彩艺术流 × 49 原生 MCP 工具 × 弹性比例东亚曲檐 & 气密审计 × Morphogen 感知编译 & L0.5 山地 18 手法 × 三级树状库 246/357 × Python OVOX）

Ouranix v1.1.0 Pro 是基于 Rust + 硬件 GPU（Windows DX12/Vulkan & macOS Metal）的实时无限尺度 Minecraft Java 多版本编辑器（支持 **`1.20.1` / `1.21.1` / `1.21.11` / `26.3`，未指定时默认 `1.21.11`**，同步 Ouranix Studio `http://127.0.0.1:7860`）。它既有 **49 个高阶原生绘画/零漏风气密审计与弹性比例东亚曲檐/CIELAB 色号与宏观大笔触渐变/Morphogen 感知编译/L0.5 山地 18 手法接地/三级树状视觉（246 词条 7 维）与 357 全文明微结构库（18 主干 · 弹性组合不写死）/6 套入门资产种子/原地写回/多版本/三系列模组/展示实体与严格按需头颅、AI 自绘材质包方块 MCP 工具**（全状态原子 Undo/Redo 覆盖方块、方块实体、展示实体与群系），也提供面向高速批量注入的 **Python `OvoxCanvas` + `ouranix_apply_voxel_bin`**。选型的核心不是“非黑即白地二选一”，而是**让两套能力各司其职、协同配合，并且始终坚持“建一点看一眼”**！

---

## 零、黄金准则：分工协同 + 建一点看一眼

### 1. 原生工具 vs Python 脚本怎么选？（各展所长，拒绝走极端）

| 你正在做的任务 | 更趁手的引擎选择 | 原因与实战搭配建议 |
| :--- | :--- | :--- |
| **捏山脉、峡谷、悬崖、海湾、河道** | **优先 Ouranix 原生工具**：`ouranix_sculpt_terrain` → `ouranix_erode_terrain` → `ouranix_terrain_brush` | 原生 GPU 水力侵蚀会自动冲出锐利山脊与碎石沟壑，远比手写几行 `sin/cos` 山包自然；配合 `ouranix_query_surface` 贴合地形。 |
| **造多瓣不规则浮空岛群** | **优先 Ouranix 原生工具**：`ouranix_sky_island` + `ouranix_terrain_brush` | 自带钟乳垂岩、裂瓣轮廓与实时刷崖修坎。 |
| **建拱桥、飞扶壁、渡槽、盘山路、巨龙** | **优先 Ouranix 原生工具**：`ouranix_sculpt_curve` | 原生 `bezier`/`catmull_rom`/`catenary`/`helix` + 渐变半径与自动等距桥墩，几乎不需要 Python 自己算采样球。 |
| **做斜向房屋、倾斜屋顶、折线城墙** | **优先 Ouranix 原生工具**：`ouranix_build_rotated` | 任意 `yaw/pitch/roll` 水密结构；若成片复杂斜角街区要高度变化，也可用 Python 旋转光栅化协同。 |
| **定制复杂建筑、大型多翼地标、差异化街区** | **按复杂度灵活选用**：<br>• 局部单栋/中等体量 → **`ouranix_eval_sculpt`（Rhai，400万块/次，支持 `subvoxel_scale: 2|4` + `origin` + `merge_existing` 子体素自动编译）**<br>• 复杂参数化算法 / 多栋一楼一貌城区 / 巨量细部结构 → **Python + `OvoxCanvas` (`ouranix_apply_voxel_bin`)** | 复杂多层递归几何、建筑文法循环或跨区精密坐标关系，用 Python 写往往比硬塞单一表达式更优雅精准！按模块切小段注入即可。 |
| **成片植树、表层做旧、群系、方块实体** | **优先 Ouranix 原生工具**：`ouranix_scatter_forest`（v1.1.4 真骨架多树种 + `jiangnan`/`autumn`/`alpine` 混合预设；单体树/假山/瀑布/曲径/拱桥调 `ouranix_build_structure(kind="tree"|"garden_rock"|"waterfall"|"garden_path"|"garden_bridge")`） / `ouranix_replace_blocks` / `ouranix_set_biome` / `ouranix_set_block_entity` | `replace_blocks` 自带 `only_exposed=true` + 3D 噪点结块 + **保留楼梯/半砖朝向**，即使建筑主体是 Python 建的，后处理交还原生工具也事半功倍！ |
| **壁画、像素海报、挂画地图画** | **优先 Ouranix 原生工具**：`ouranix_build_mapart` | 原生 Oklab 3D 阶梯地图画与谷底压缩算法，免去手搓算法。 |
| **高吞吐大底盘 / 外部图像视频数据转换** | **Python + `OvoxCanvas` → `ouranix_apply_voxel_bin`** | 用 NumPy/PIL/OpenCV 计算、X 向 RLE `boxes` 压包流式写入，毫秒级吞吐。 |
| **看图后局部微调、补洞、改山坡或修错面** | **优先 Ouranix 原生局部工具**：`ouranix_undo` / `ouranix_terrain_brush` / `ouranix_fill_box` / `ouranix_replace_blocks` | 像手术刀一样就地微调即可，不必每次小修都推翻重来。 |

### 2. 「建一点，看一眼」核心节奏（严禁闭眼闷头造完全图！）
无论用原生工具还是 Python `.ovox`，都必须采用 **分步构建 → 即时 `ouranix_capture_camera` + `read_file` 看图检查 → 微调确认后再往下建** 的短闭环：
- **为什么必须建一点看一眼？** 在体素建造中，一旦第一步地形海陆错位、地基悬空/水泥墩、或者主塔比例失调，后面铺上去的所有屋顶、道路、细部全都会跟着一起废掉。
- **推荐检查锚点**：
  1. **地形定型后**：拍 `1` 张高空鸟瞰看一眼高差与水陆留白；
  2. **主骨架/地基落定后**：拍 `1–2` 张看看比例、贴坡咬合与剪影方向；
  3. **屋檐/立面/街区展开每加一批就看一眼**：发现“平板墙/对称呆板/穿模”立即 `ouranix_undo` 或当场修正；
  4. **如果用 Python 写脚本**：**拆成小阶段/分片区小脚本**（每跑完一阶段写入就截图看一眼），不要闭眼写完一整套巨无霸脚本一次性跑完都不看中间画面！
  *(注：若用户明确要求“不用每次看图/加速直出”，则遵从用户节奏。)*

---

## 一、Ouranix 49 工具分层路由表（与 Python 协同用法）

| 优先级与任务场景 | 推荐工具组合 | 实战技巧 |
| :--- | :--- | :--- |
| **1. 地形/峡湾/断崖/浮空岛** | `ouranix_sculpt_terrain` → `ouranix_erode_terrain` → `ouranix_terrain_brush` / `ouranix_sky_island` | GPU 水力侵蚀（`erosion_droplets`）自动冲出真实沟壑与碎石坡；`terrain_brush` 局部抬山/切崖/`paint_strata`；`ouranix_query_surface` 查高程；**落定后先拍图看一眼**。 |
| **2. 曲线飞拱/盘山路/拱桥/渡槽/巨龙** | `ouranix_sculpt_curve` | 原生 3D `bezier / catmull_rom / catenary / helix`，支持渐变半径、异形截面与自动等距桥墩 `support_pillars_every`。 |
| **3. 斜向建筑/倾斜屋顶/折线城墙** | `ouranix_build_rotated` | 任意欧拉角 `yaw / pitch / roll` 水密结构，快速打破 90° 棋盘僵硬感。 |
| **4. 复杂建筑、中宏观大建筑编译与曲线街区（v1.0.9 核心破局！）** | • **L0.5 地形约束 & 山地 18 手法接地**：`ouranix_survey_map(include_constraints=true)` → `ouranix_build_structure(kind="site_grounding", technique="auto"\|"plinth"\|"terrace"\|"drop_floor"\|"stilts"\|"cantilever")`<br>• **白模→中观→精雕多翼大建筑**：`ouranix_build_structure(kind="macro_massing", phase="greybox"\|"meso"\|"detailed", wings=[...])` / `kind="cga_facade"`（4~8格大进深三段式巨柱立面）/ `kind="multi_wing_roof"`（精确 L/T/U/十字 3D 天沟屋顶）<br>• **曲线街区共享山墙肌理**：`ouranix_build_structure(kind="urban_parcel_fabric", road_points=[...], style=..., seed=...)`<br>• **自由精雕与超大规模**：`ouranix_eval_sculpt`（Rhai + `subvoxel_scale: 2\|4`）+ **分阶段 Python `OvoxCanvas` → `ouranix_apply_voxel_bin`** | `>=32` 格大建筑先跑 `macro_massing(phase="greybox")` + `capture_camera(preset="multiscale")` 审剪影与第五立面，再编译中观 CGA 立面与天沟屋顶，街区改用 `urban_parcel_fabric` 共享山墙贴路生长，配合 `replace_blocks(macro_painting=true)` 大笔触泼色与 `audit_macro` 验收！ |
| **5. 持久化 3D 资产库适度复用（v1.0.8 三级目录树）** | `ouranix_template`（`search`（支持 `tree_path` 多级目录树）→ `preview` 看图 → `paste`+`palette_remap` / `snap` / `scatter` / `save` / `export_pack`） | **适度复用、绝不全抄**：优先用于精品树木变体、路灯/木箱/摊位/小舟等配饰（`scatter` 传 ≥3 变体+随机旋转镜像），以及城墙/拱廊段（`snap` 接口对接，每 2–3 段穿插定制塔门破形）。**严禁全抄主角地标或把同一栋大房子复制贴满全城**；粘贴既有资产必用 `palette_remap`（如 `wood:oak->spruce`、`copper:copper->oxidized`、`color:white->cyan`）换色融入当前色彩剧本，并叠加渐变与局部手改！ |
| **6. 精细点绘/水平+垂直立面 ASCII 蓝图/门窗凹凸/室内陈设** | `ouranix_set_blocks`（支持 `blocks` + **`origin`+`legend`+`layers` + `plane="xz"\|"xy"\|"zy"` + `subvoxel_scale: 2\|4`**）+ `ouranix_fill_box` + `ouranix_set_block_entity` | **微型建筑、多视角复刻与室内强烈优先用 `ouranix_set_blocks` 的 `legend`+`layers`**：`plane="xz"` 画水平平面与室内，**`plane="xy"`（前后立面）/`"zy"`（左右立面）按照片自上而下直接竖画立面与多层凹凸景深**，加 `subvoxel_scale: 2` 即可直接用半格 ASCII 字符自动编译楼梯山花、倒角窗框与半砖挑檐！`set_block_entity` 写入兼容目标版本的告示牌、旗帜、书架与容器。 |
| **6.5 三级树「一对多共性学习」+ 无硬词池词块微扰与正交物理坐标（v1.1.2 双层反僵化核心！）** | • **无词池词块微扰 + 正交物理坐标骰子（默认开启）**：`ouranix_template(action="perturb_prompt", prompt=...)` 或直接传 `prompt` 进 `study_cluster`（默认随 Ouranix Studio `🎲` 滑块 45% 开启：无损开槽留白 + 未锁定地势/朝向/体量/时节物理坐标；严格字面执行时传 **`perturb_prompt=false`**）<br>• **一级 7 维材质家族分布（246 精标）**：`ouranix_list_mod_blocks(tree_path=""\|"by_role/..."\|"by_terrain/..."\|"by_culture/...", semantic_query="...")`（自动附带 `family_cluster_summary` 共性与变化轴）<br>• **二级随机种子一对多共性归纳（357 套 / 18 主干）**：`ouranix_template(action="study_cluster", prompt=..., tree_path\|style\|semantic_query, count=5, preview=true)`（自动熵种子轮换 MMR 起点、故意省略原始体素、输出 `shared_invariants` + `variation_axes` + `prompt_perturbation`！）<br>• **三级资产库只读共性对比（6 套种子）**：`ouranix_template(action="study_library_cluster"\|"seed_starter_library"\|"save"\|"search", ...)` | **破除“一对一树映射”与构图舒适区**：① `perturb_prompt` / `study_cluster` 零预设风格词池，仅无损拆块概率开槽/留白并抽取未锁定的**纯物理正交坐标 `orthogonal_coords`**（地势/朝向/轮廓/时节），由模型自主在开槽处扩充并严格落位物理坐标（严格按原词执行时传 `perturb_prompt=false`）；② `study_cluster` / `study_library_cluster` 一次看 3~6 个差异样本，**绝不照搬其中任一原样**，提炼 **`shared_invariants` + `variation_axes`** 后融入当前 CIELAB 色彩剧本原创第 `N+1` 个作品；格式塔四律仅作启发，**绝不写死“禁用随机组合”**！ |
| **7. CIELAB 色号渐变、大尺幅宏观绘画、烘培 AO 与高级遮罩涂装（v1.0.9）** | `ouranix_replace_blocks` | **`solve_palette_only=true` 实时求解 N 阶色带** + `gradient_mode="macro_tripartite"\|"baked_ao"\|"directional_light"\|"vertical"\|"radial"` + 大面传 **`macro_painting=true`**（自动启用 `noise_scale=0.055` 约 18 格级宽幅油画笔触 + `gradient_jitter=0.26`）+ `mask={include_blocks, exclude_blocks}` 分部位上色并保护结构骨架线！ |
| **8. 林木生态与原生生物群系** | `ouranix_scatter_forest` + `ouranix_set_biome` | `scatter_forest` 严格在合法土壤植树并支持自定义木/叶材质；`set_biome` 涂装 `cherry_grove`/`warm_ocean`/`taiga`/`snowy_peaks`/`badlands` 等真实 4×4 群系（`pale_garden` 在低版本自动替代为 `dark_forest`）。 |
| **9. 3D 阶梯地图画与挂画像素艺术** | `ouranix_build_mapart` | 把任意本地图片直接转为 MC 3D 立体/谷底压缩地图画（支持 `survival_carpet`/`full` 预设）。 |
| **10. 改造导入地图 / 响应用户 3D 图钉** | `ouranix_import_world` → `ouranix_survey_map` → `ouranix_get_annotations` → `ouranix_inspect_region` | **先勘测再动手**：`survey_map` 定位空地与地标高程；`get_annotations` 读取用户在 Ouranix Studio 视口点的精确坐标与笔记；改完调 `resolve_annotation`。 |
| **11. 视觉闭环、四尺度联检、原版验色、体检编译器与异步拍片（v1.0.9）** | `ouranix_capture_camera(preset="multiscale"\|"analyze_ref"\|"analyze_multiview"\|"visual_hull"\|"multiview_diff"\|"ortho_elevations"\|"render_block_states"\|"ascii_views"\|"studio_timelapse"\|"studio_orbit"\|"studio_keyframe"\|"studio_status", quality="vanilla"\|"cinematic", projection="ortho", transparent=true, async_job=true, ...)` + `ouranix_inspect_region(mode="text_audit"\|"audit_macro"\|"audit_micro")` | **多模态 & 纯文本双路径全链路视觉闭环**：<br>• **大建筑四尺度联检（v1.0.9）**：调 `preset="multiscale"` 一次出 2×2 标号板（远景剪影 + 俯视第五立面 + 中观立面进深 + 1.62m 贴脸人视），彻底杜绝“远看像画、近看糊墙”！<br>• **色彩流必做双模式验色 + 宏观审计**：每完成渐变面立即拍 `quality="vanilla"` 审无滤镜色阶是否高级顺滑，再拍 `quality="cinematic"` 验收光影与氛围；导出前跑 `audit_macro` / `text_audit` 抓浅进深、蜂窝重复窗与平板第五立面；<br>• **异步拍片防超时**：拍 1080p/4K MP4 时务必传 `async_job=true` 并轮询 `preset="studio_status"`。 |
| **12. MC 多版本切换与原版方块替代** | `ouranix_new_world(mc_version=..., mod_loader=...)` / `ouranix_set_mc_version` | **默认 `1.21.11`**；玩家明确指定 `1.20.1`、`1.21.1` 或 `26.3` 时立即设定版本。`set_mc_version(convert_existing=true)` 可一键热转换已有世界中不兼容的原版方块、生物群系与展示实体，同时完好保留模组方块！ |
| **13. NeoForge / Fabric / Forge 模组混搭与看图预检** | `ouranix_import_mod` → `ouranix_list_mods` → `ouranix_list_mod_blocks` → `ouranix_capture_camera(preset="render_block_states", states=[...], tile_size=256)` | 支持 **NeoForge / Fabric / Quilt / Forge**（含 `1.20.1` 早期 NeoForge、`forge:composite` 组合模型、`.png.mcmeta` 动态纹理与 Jar-in-Jar）单 `.jar` 或整目录 `mods/` 导入；**放块前先用 `list_mod_blocks` 查真实 ID/属性与 `visual` 摘要，并用 `render_block_states` 出透明底 256×256 编号拼图（自动标出 `MOD 3D` 与紫黑 `MISSING` 块）看清花纹与色相再落笔！** |
| **14. 展示实体艺术微雕（色彩流主动克制启用）** | `ouranix_spawn_display_entities` / `ouranix_list_display_entities` / `ouranix_clear_display_entities` | **色彩艺术流鼓励在视觉焦点克制使用**：比例扎实（截面 ≥ `0.25` 格，严禁乱插细长刺眼针刺棍），支持 `block_display`（原版/模组方块）、`text_display`、`item_display`，自动匹配 `1.20.1`/`1.21.1`/`1.21.11`/`26.3` NBT 差异，按 `tag` 分组管理并纳入全状态 `ouranix_undo`。 |
| **14b. 按需自定义 3D 立体分层头颅（v1.0.10 自包含网页修复 · 严格按需 · 零预设）** | `ouranix_set_block_entity`（`action="list_heads"` / `head_id`+`material`+`shading="craft"\|"raw"`+`palette`+`faces`+**`hat_faces`**+`emissive` / `texture_hash`\|`texture_url`\|`texture_value`\|`skin_png_path` / `preview=true`） | **默认禁止使用！即使在色彩流下，只要用户未明确强调可以使用头颅装饰，就严禁调用头颅作为装饰。** 仅当用户明确允许或要求自定义头颅摆件时使用：**严禁依赖预设（服务端无 `preset`）**，必须同时画底壳 `faces` + **真实凸起带厚侧壁倒角的 3D 浮雕外层 `hat_faces`** + 指定 `material` 自动生成接触投影、色相偏移顶光与材质微颗粒，或直接接入 HeadDB/Mojang 贴图哈希（v1.0.10 自动拉取解码真实皮肤）与本地 64×64 皮肤 PNG；v1.0.10 自动内嵌进 `.ouranix` 存档且网页无缓存热重载，导出 100% 纯原版方块与 `1.20.1 SkullOwner` / `1.21+ profile` NBT。 |
| **14c. 按需 AI 自绘材质包方块（v1.0.10 · 严格按需 · 零默认篡改）** | `ouranix_import_mod(action="paint_resource_pack"\|"list_resource_packs"\|"activate_resource_pack"\|"delete_resource_pack", pack_name=..., resolution=16\|32\|64, blocks=[...], preview=true)` | **默认禁止使用！即使在色彩流下，仅当用户明确指出“可以自绘材质包 / 自绘材质包方块”时方可调用！** 支持批量或同名 `.zip` 增量绘制 `16×/32×/64×` 无缝平铺方块贴图（ASCII `palette`+`pixels`/`faces` 多面、`png_base64`/`png_path`、多帧动画 `frames`+`.png.mcmeta`），自动编译标准可导出 MC Java 资源包 `.zip`（含 `pack.mcmeta` + `pack.png`），热生效全链路且支持 `preview=true` 3D 预览与 Ouranix Studio 一键下载；传 `action="activate_resource_pack", filename=""` 随时恢复纯原版 16×。 |
| **15. 零漏风气密审计、中式古建弹性比例专精与全格式导出（v1.1.0）** | `ouranix_build_structure(kind="chinese_column_grid", clear_stale_columns=true)` + `kind="east_asian_roof"\|"cruciform_xieshan"`（按体量分级：小体量 `double_rafter=false, rafter_structure=false, trim_border_width=0~1` 或手雕半砖/活板门薄檐；中体量单层檐椽；仅大体量宏伟殿宇全开 `rafter_structure=true, double_rafter=true`）→ `ouranix_inspect_region(mode="audit_chinese"\|"audit_enclosure"\|"audit_macro"\|"audit_floating")` → `ouranix_resolve_world(auto_seal_roof=true, auto_seal_seams=true)` → `ouranix_save_world` → `ouranix_export_world` / `_litematic` / `_schem` | 中式飞檐厚度、椽望层数、斗拱与剪边宽度**按建筑尺度（柱高/跨度）成比例缩放**：小亭/茶阁/民居/廊桥保持 `0.5~1.5` 格轻盈薄檐，中体量 `1.5~2.5` 格单层檐椽，仅大型殿宇展开 `2.5~4` 格五层重椽；屋面大瓦忌平瓦深浅斑马噪点（把 CIELAB 渐变留给墙体/台基/山石！）；`audit_chinese` / `audit_enclosure` 作务实诊断助手，以实图比例优雅为最高标准！ |

> **慎用泛型原语**：`ouranix_build_structure` / `ouranix_build_blueprint` 仅适合极简单的辅助配房或快速占位骨架，切勿拿它直接堆砌主角建筑或成片雷同方盒；高层次建筑请用 **`ouranix_sculpt_curve` / `build_rotated` / `eval_sculpt` / `fill_box` / `set_blocks` / `replace_blocks` 或定制化的 Python `OvoxCanvas` 脚本**协同构建！

---

## 二、Ouranix 实战避坑铁律（血泪经验总结）

1. **多版本原版方块 ID 精准适配（`1.20.1` / `1.21.1` / `1.21.11` / `26.3`，杜绝进服缺块）**：
   - 全版本原版均**不存在** `polished_andesite_wall`、`polished_diorite_wall`、`polished_granite_wall`、`stone_wall`、`smooth_stone_wall`、`smooth_stone_stairs`、`quartz_wall`、`cut_copper_wall` 或任何木质 `*_wall`。
   - **版本间关键原版差异**：
     - **`26.3`**：兼容 `1.21.11` 全系方块并新增 `26.3` 原生石材/矿块（如 `chiseled_cinnabar`、`sulfur_block` 等，按 `mc_version="26.3"` 自动在视觉树解锁），采用新世界目录 `dimensions/minecraft/overworld/` 与 `DataVersion 5023`。
     - **`1.21.11`（默认）**：锁链叫 `iron_chain`；拥有 `pale_oak_*`、`resin_*`、`*_shelf`、`copper_bars`、`copper_lantern`、`copper_chest`、`copper_golem_statue`、`tuff_bricks`、`copper_bulb`、`short_grass`。
     - **`1.21.1`**：锁链叫 `chain`；拥有 `tuff_bricks`、`copper_bulb`、`copper_grate`、`short_grass`，**没有** `pale_oak_*`、`resin_*`、`*_shelf`、`copper_bars`/`copper_lantern`（请改用 `birch_*`/`bricks`/`chiseled_bookshelf`/`iron_bars`/`lantern`）。
     - **`1.20.1`**：锁链叫 `chain`、矮草叫 `grass`（不是 `short_grass`），**没有** 1.21 的 `tuff_bricks`/`polished_tuff`/`copper_bulb`/`copper_grate`/`copper_door`/`crafter` 及 1.21.4+ 所有方块（请改用 `stone_bricks`/`polished_andesite`/`ochre_froglight`/`cut_copper`/`iron_door`/`crafting_table`）。
   - Ouranix v1.0.8 底层已针对四个版本分别内置精确替代与归一化映射（且正确区分 `minecraft:grass` 与裸名 `grass`、`minecraft:snow` 与 `snow`），并在一级视觉词典与二级微结构库中自动按 `mc_version` 过滤和报告 `version_fallbacks`，但在规划色板阶段就直接按目标版本选准原版方块效果最贴切自然！
2. **阶段顺序、单 Agent 施工与回滚策略**：
   - **默认单主 Agent 顺序施工**：不要在未获要求时主动或强制拆分 4 个子代理并发施工；由单一主 Agent 按阶段推进并边建边看，风格统一、接缝干净且省 Token。
   - 保持清晰施工顺序：`地形与水力侵蚀（看图）→ 城防/道路/渡槽/桥与地标骨架（看图）→ 主地标立面与屋顶细节（看图）→ 街区/港口与室内（看图）→ 植被/风化/灯光/方块实体（终审）`。
   - 看图发现某层有缺陷时，用 `ouranix_undo` 精准回退或用 `terrain_brush`/`replace_blocks`/`fill_box` 局部手术刀修正，不要在坏几何体上反复叠补丁。
   - 仅当用户**明确要求多 Agent 协作**时，才按需使用 `ouranix_claim_region` 划定互不重叠的独占区块锁。
3. **地形笔刷与高度上限避坑**：
   - 建世界前先估算最高尖塔/山峰海拔，在 `ouranix_new_world` 时预留充足天空余量（`max_y = 511` 或 `1023`），避免山峰或塔尖在 `Y=319` 被一刀切平。
   - 在海面使用 `ouranix_terrain_brush(mode="lower")` 时控制 `strength <= 18`，防止把海底意外挖穿成深坑甚至直抵 `Y=-64` 底部。
   - 使用 `ouranix_template(paste, auto_ground=true)` 摆放道具/建筑时，相邻点位间距须严格大于外接宽，防止叠罗汉。
4. **使用 Python + `.ovox` 协同时的编码避坑**：
   - **用 Skill 自带的 [`scripts/ovox_studio.py`](../scripts/ovox_studio.py)**，并且 **`OvoxCanvas(world_id=...)` 必须与 `ouranix_new_world` 的 `world_id` 一致**（不传则写入当前激活工作流，常见“建到别的世界里去了”事故）。
   - 每个 `flush(label=...)` 都是一次独立 Undo 步，label 写清阶段名，看图不满意可直接 `ouranix_undo` 精准回退该阶段。
   - 需要贴地时先 `canvas.mcp_call("ouranix_query_surface", {...})` 取真实高程，别在脚本里假设固定地面 `y`。
   - **严禁对 Python `bool` 使用按位取反 `~`**（如 `mask & ~is_cornice`）！NumPy 会把布尔掩码升级为 `int32` 触发花式索引爆炸；务必改用 `if not is_cornice:` 分支。
   - **跨阶段开洞/下沉水渠必须显式填 `minecraft:air`**，避免前序阶段顶盖把下沉内饰捂死。
   - **绝对禁止全局 `np.maximum(h, land_y)` 误抬海洋**：台地抬升必须乘以局部平滑权重 `h = h * (1 - t) + target * t`，切勿把整片海湾抬成草坪。
   - 实体地形/海面优先用 Z 行扫描 X 向 RLE `boxes` 合并写入，保持轻快高速；并且**按小阶段拆分提交，每段跑完立刻 `ouranix_capture_camera` 看一眼再继续**！
5. **持久化资产库适度使用与原地写回避坑（v1.0.8）**：
   - **先看图再复刻**：调用资产库前先 `ouranix_template(action="search")` → `action="preview"` 看编号缩略图，避免把风格/尺度完全不搭的资产误贴进场景。
   - **拒绝机械复刻**：用 `scatter` 撒树/摊位/路灯时尽量选 **3 个以上变体** + `random_rotate=true` + 合理 `min_spacing`（严格大于最大外接宽）；用 `snap` 接城墙/拱廊时每 2–3 段穿插手雕塔楼/门楼/错层破形；粘贴建筑模块必用 `palette_remap` 换肤融入主色板 `PAL`，并在粘贴后补一轮 `replace_blocks` 渐变与局部手改。
   - **坡地地基克制**：缓坡可用 `foundation_block`（`foundation_max_drop <= 6`）自然吃土，陡崖严禁靠拉长 `foundation_max_drop` 糊出光板高墩，仍需手工改拱券底层或斜撑吊脚。
   - **原地写回必须获准**：`ouranix_export_world(patch_world_dir=..., backup=true)` 仅在用户明确要求写回既有存档时调用；切勿擅自覆盖原盘存档，并提醒用户先关闭游戏中的该存档。
