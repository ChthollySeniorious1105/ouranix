---
name: ouranix_style_chinese
description: >-
  Standalone Ouranix Chinese traditional architecture & Oriental garden specialization for Minecraft Java (1.20.1/1.21.1/1.21.11/26.3):
  scale-proportional eave reference (`small_thin_eave` / `medium_single_rafter` / `large_five_layer`), cross-dynasty timber proportions,
  3D ribbed roof tiling, concave curvature & corner lift, column grids, programmable Rhai (`ouranix_eval_sculpt`) + `east_asian_roof` recipes,
  and Oriental garden landscaping
  (中式古建专精、按比例东亚飞檐、小建筑轻盈薄檐、大殿五层重椽、跨朝代法式、真凹凸瓦垄、东方园林造景).
---

# Ouranix Style · Chinese Architecture — 中式古建与东方园林专精参考

面向 **Ouranix MCP（51 工具）** 的中式古建与东方园林风格参考，涵盖跨朝代比例、按尺度缩放飞檐厚度（材份意识）、柱网台基、东方园林造景与工具配方。

> **用户意图优先**：本 Skill 提供的是中式营造法式、比例参考与可选工具配方，不是硬性审美规则。任何默认朝代比例、配色或工艺路线与用户明确要求冲突时，以用户要求为准（仅合法方块 ID、物理落地与按需扩展开关除外）。需要自定义曲线、异形飞檐或精致薄檐时，可直接用 `ouranix_eval_sculpt`（Rhai）或 `set_blocks` 手写几何，不必受限于预设参数。

- **查阅实景与查询参数**：遇具体朝代/地域古建（如晋陕重楼、苏州园林、唐辽大木作），如环境支持联网搜索，开工前查阅真实照片与立面比例往往最直观；不确定工具参数先调 `ouranix_discover_tools(tool="ouranix_build_structure", kind="east_asian_roof"|"chinese_column_grid"|...)`；写入主体构件建议带 `part_id` 方便隔离返修。
- **可选共性参考**：如需跨范例提炼结构共性可调 `ouranix_template(action="study_cluster", prompt=..., tree_path="east_asian_arch", count=5, preview=true)`；要求严格按原词执行传 `perturb_prompt=false`。

---

## 一、双模式、园林软装与版本兼容

1. **双模式与按需扩展开关**：
   - **生存接地模式**（提生存/手撸/BOM/Litematica 或未授权特效）：物理接地、无误浮空、`replace_blocks` 传 `exclude_gravity=true`、默认不调用 `ouranix_spawn_display_entities`、门廊保 `0.6×1.8` 通行。
   - **色彩流艺术模式**（提色彩流/仙侠/渐变/展示实体）：墙体、台基、山石可用 CIELAB 渐变与 `baked_ao`；屋面大瓦通常保持同窑口主材族更清爽。
   - **四条系统安全红线（禁止 / MUST NOT）**：未获用户明确授权，**禁止**调用 `export_world(patch_world_dir=...)` 原地改存档、**禁止**放置自定义 `player_head` 或调用 `import_mod(action="paint_resource_pack"|"paint_block_texture")`、**禁止**在生存模式下调用 `ouranix_spawn_display_entities`；**禁止**模型自行审批 `appeal_audit`（须由用户在 Studio 签发 `approval_token`）。其余艺术与法式表达 100% 自由发挥。
2. **以实拍比例为准**：分阶段拍 `capture_camera(quality="vanilla"|"cinematic")` 核查檐厚、曲率与配色；`audit_chinese` / `audit_enclosure` 作查错辅助，纯物理门禁可传 `audit_craft(physical_only=true)`，不为刷分往小亭塞厚重椽。
3. **室内软装与东方园林可选工具**：
   - 室内软装：`build_structure(kind="interior_structure", furnish=true, story_rooms=["teahouse","bedroom"]|room_type="main_hall"|"library"|"tavern"|"workshop", wood="dark_oak"|"spruce", accent_color="red"|"cyan")`；
   - 园林造景：可组合 `build_structure` 的 `tree`（`bonsai_pine`/`willow`/`cherry`/`maple`/`ginkgo`/`bamboo_grove`）+ `garden_rock(style="taihu", mini_pine=true)` + `waterfall` + `garden_bridge(style="stone_arch"|"zigzag_bridge")` + `garden_path(style="flagstone"|"stepping_stones")` 与 `scatter_forest(kind="jiangnan"|"autumn")`，也可用 `eval_sculpt` 手雕太湖石与古松。
4. **版本兼容与停止规则**：默认 `1.21.11`（兼容 `1.20.1 / 1.21.1 / 26.3`），**禁止（MUST NOT）**臆造非法 ID（无 `polished_andesite_wall` / `smooth_stone_stairs` / `quartz_wall` / `marble_block` / `jade_block` / 木质 `*_wall`）；树叶带 `persistent=true`；用户要求停止或直接导出时立即保存/导出。

---

## 二、飞檐厚度按建筑尺度缩放参考（材份意识）

中式体素观感最容易失衡的是用大殿五层重椽压垮矮柱小亭。参考以下三档尺度比例调节檐厚（`east_asian_roof` 与手雕 Rhai / `set_blocks` 均适用）：

| 尺度分级 | 典型场景 | 参考檐厚 | 檐厚:柱高 | 常见屋面与檐下做法 |
| :--- | :--- | :---: | :---: | :--- |
| **小型 / 园林小品** | 凉亭、水榭、廊桥、小茶阁、民居、游廊（柱高 `4~6`、短跨 `<=14`） | **`0.5~1.5` 格** | `1/6~1/4` | 单层薄瓦（楼梯 + 半砖收尖 + 活板门檐口），檐下用细额枋/挂落/雀替。如用 `east_asian_roof`，推荐 `era_profile="jiangnan_southern", palette_preset="jiangnan_ink", double_rafter=false, rafter_structure=false, trim_border_width=0~1, rib_relief=0~0.35`；1~2 格多材质薄翼角直接写显式方块状态更利落（勿用 `subvoxel_scale`）。 |
| **中型建筑** | 书院讲堂、祠堂、三开间厅堂、二层茶楼/牌楼（柱高 `7~10`、短跨 `15~26`） | **`1.5~2.5` 格** | `1/5~1/4` | 单层檐椽 + 薄望板 + 轻巧额枋/小斗拱（`double_rafter=false`），剪边 `0~1` 格（官式可至 `2`），翼角收薄成单层半砖/活板门。 |
| **大型宏伟殿宇** | 5~9 开间正殿、大雄宝殿、摩尼殿、城楼鼓楼（柱高 `>=11`、短跨 `>=28`） | **`2.5~4.0` 格** | `1/4~1/3` | 完整五层大木作重椽（檩/撩檐枋 → 檐椽 → 飞椽/角梁 → 望板 → 3D 凹凸瓦面，`rafter_structure=true, double_rafter=true`）配多层斗拱与深出檐。 |

> **自检方法**：拍平视/微仰视 `vanilla` 截图，如感觉屋檐压柱窗，减薄叠层、收窄剪边并用半砖/活板门削薄翼角即可。

---

## 三、跨朝代·跨地域比例参考

| `era_profile` | 时代/地域 | 举高比 `H/进深` | 屋面曲线与飞檐特征 | 斗拱 / 檐下构造 |
| :--- | :--- | :---: | :--- | :--- |
| **`tang_liao`** | 唐·辽（佛光寺/独乐寺） | `0.22–0.25` | 浅举折、深出檐、宽冲微翘，不过分尖卷 | 大殿斗拱硕大；小品按比例收简 |
| **`song_jin`** | 宋·金（摩尼殿/文人） | `0.26–0.32` | 舒缓凹曲举折、柔和生起、中冲舒翘 | 斗拱尺度中等，青灰瓦可配 0~1 格绿剪边 |
| **`yuan`** | 元代（永乐宫） | `0.28–0.33` | 过渡举折，稳健冲翘，常见减柱与露明梁架 | 减柱造、外露大木梁架 |
| **`ming_qing_official`** | 明·清官式（故宫/坛庙） | `0.33–0.42` | 举架渐陡、微生起、短冲利落起翘 | 细密规整斗拱与彩画额枋 |
| **`jiangnan_southern`** | 江南/苏式/闽粤园林 | `0.26–0.34` | 薄檐长弧发戗、明显生起、翼角高挑收尖 | 雀替、挂落、花罩，常无斗拱 |
| **`vernacular_shanxi`** | 晋陕重楼/鼓楼 | `0.31–0.38` | 较陡举架、重檐错落、高翘配琉璃脊饰 | 多层重檐，各层腰檐按跨度收薄 |
| **`huizhou_minju`** | 徽派/水乡民居 | `0.25–0.30` | 浅出檐、单层轻薄素瓦、无大飞角，重马头墙 | 简朴木枋/牛腿 |

---

## 四、构造要点与自由工具选型

1. **瓦面表现**：用同窑口主材族借 3D 几何凹凸拉出瓦垄阴影（中大顶 `rib_relief=0.35~0.50`，小顶 `0~0.35` 或楼梯/半砖顺坡），少在平瓦面上混贴高反差斑马色块；异色剪边留给脊边与山花边界。
2. **曲率与翼角**：屋面带柔和凹曲，四角兼顾水平冲出、顺滑起翘与檐尖收薄。
3. **柱网与台基**：规整殿堂多取奇数开间（中轴留门不堵柱），柱落柱础台基、墙略退进柱网；改方案前清理旧柱残桩（`clear_stale_columns=true`）。
4. **工具平等选用**：
   - 可用 `chinese_column_grid` + `east_asian_roof` 快速出规整大殿或江南亭阁；
   - 也可直接用 `ouranix_eval_sculpt`（Rhai 曲线/镜像/旋转体/SDF）、`parametric_roof`、`sculpt_curve`、`build_rotated(45°)`、`set_blocks` 或 Python `OuranixCanvas` 自由手写薄檐、卷棚顶、八角亭或廊桥；
   - 粉墙/台基/山石风化可用 `replace_blocks(gradient_mode="vertical"|"baked_ao", exclude_gravity=true)`；封闭厅堂漏缝可用 `resolve_world(auto_seal_roof=true, auto_seal_seams=true)` 局部补封。

**常见避坑速记**：小亭戴过厚重檐 ｜ 平瓦高反差斑马杂色 ｜ 45° 生硬直坡/厚钝翘角 ｜ 残柱或中轴柱堵门 ｜ 混淆中式牌坊与日式鸟居。

---

## 五、深度参考手册路由

| 参考资料 | 查阅时机 | 路径 |
| :--- | :--- | :--- |
| **比例尺度、轻薄飞檐与跨朝代构造** | 查小/中/大檐厚剖面、各朝代比例、台基斗拱、门窗牌坊与园林造景时 | [references/architecture-anatomy.md](./references/architecture-anatomy.md) |
| **Ouranix 弹性配方与 Rhai 脚本** | 查各尺度 `east_asian_roof` 参数起点、手雕薄檐、太湖石 Rhai 脚本与体检要点时 | [references/ouranix-recipes.md](./references/ouranix-recipes.md) |
| **Python OVOX 高速建模库** | 编写中式群落或精细亭台程序化脚本时 `import` | [scripts/ouranix_canvas.py](./scripts/ouranix_canvas.py) |
