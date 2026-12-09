---
name: ouranix_style_chinese
description: >-
  Standalone Ouranix Pro Chinese traditional architecture & Oriental garden specialization for Minecraft Java (1.20.1/1.21.1/1.21.11/26.3):
  scale-proportional eave thickness (`small_thin_eave` / `medium_single_rafter` / `large_five_layer`), default-ON zero-word-pool `perturb_prompt`
  (`perturb_prompt=false` to disable) + seeded `study_cluster`, flexible cross-dynasty timber grammar, unified-material 3D ribbed roof tiling
  (zero flat zebra noise), smooth concave curvature & corner lift, logical column grids, and native Oriental botanical landscaping
  (中式古建专精、按比例东亚飞檐、小建筑轻盈薄檐、大殿五层重椽、一对多共性学习、跨朝代法式、真凹凸瓦垄、东方园林造景).
---

# Ouranix Style · Chinese Architecture — 中式古建与东方园林专精

面向 **Ouranix Pro MCP（51 工具）** 的独立中式古建与东方园林专精技能。核心原则：**一对多共性学习、主动上网查真实古建照片/立面资料、按建筑尺度弹性缩放飞檐厚度（材份意识），一切以用户要求、实图视觉比例与结构逻辑为最高标准**。

> **最高优先级硬性规定（用户要求绝对优先）**：当本 Skill 中的任何默认规范、朝代/地域法式、比例参考、配色习惯或流程步骤与**用户的明确要求**发生冲突时，**一律以用户要求为准**——严禁用 Skill 中的“铁律”或参考表否决、篡改用户的明确指令（仅系统安全与合法合规边界除外）。

- **主动上网查真实参考 + `v1.6.0` 参数查证**：动工前只要环境具备联网搜索/浏览能力，先多上网查阅目标地域/朝代真实古建照片、立面比例与细节（用户提供参考图则调 `ouranix_capture_camera(preset="analyze_ref", images="paths")` 并排校核）；不确定工具参数先调 `ouranix_discover_tools(tool="ouranix_build_structure", kind="east_asian_roof"|"chinese_column_grid"|...)`（≤2KB 精确 schema 与枚举）；每次建筑写入必传 `part_id` 便于局部返修。
- 开工前建议调 `ouranix_template(action="study_cluster", prompt=..., tree_path="east_asian_arch", count=5, preview=true)` 观摩同族多样本提炼共性基因与变化轴（**绝不照搬单一模板**）；默认开启无词池词块微扰与未锁定物理坐标 `orthogonal_coords`（地势/朝向/体量/时节），**要求严格字面执行时传 `perturb_prompt=false`**。

---

## 一、双模式自适应、软装造景与版本纪律

1. **双模式与严格按需红线**：
   - **生存接地模式**（提生存/手撸/BOM/Litematica 或未授权特效）：物理接地无误浮空、`replace_blocks` 传 `exclude_gravity=true`、**禁用 `ouranix_spawn_display_entities`**、门廊保 `0.6×1.8` 通行。
   - **色彩流艺术模式**（提色彩流/仙侠/梦幻/展示实体）：墙体、台基、山石可自由用 CIELAB 渐变与 `baked_ao`；屋面大瓦仍保持同窑口主材统一，忌斑马杂色。
   - **全模式按需红线**：未经用户明确许可，严禁放置自定义头颅（`player_head`）或调用 `import_mod(action="paint_resource_pack")`。
2. **以比例为核心的渐进审图**：分阶段拍 `capture_camera(quality="vanilla"|"cinematic")` 用 `read_file` 核查檐厚、曲率与配色；`audit_chinese` / `audit_enclosure` 作查错辅助，**绝不为刷分往小建筑塞厚重椽**。
3. **室内软装与真骨架东方园林**：
   - 室内一键软装：`build_structure(kind="interior_structure", furnish=true, story_rooms=["teahouse","bedroom"]|room_type="main_hall"|"library"|"tavern"|"workshop", wood="dark_oak"|"spruce", accent_color="red"|"cyan")`（自动保门洞与楼梯井畅通）。
   - 园林造景（禁棒棒糖球树）：组合 `build_structure` 的 **`tree`**（`bonsai_pine`/`willow`/`cherry`/`maple`/`ginkgo`/`bamboo_grove`）+ **`garden_rock(style="taihu", mini_pine=true)`** + **`waterfall`** + **`garden_bridge(style="stone_arch"|"zigzag_bridge")`** + **`garden_path(style="flagstone"|"stepping_stones")`**，成片用 `scatter_forest(kind="jiangnan"|"autumn")`。
4. **版本与停机**：默认 `1.21.11`（兼容 `1.20.1 / 1.21.1 / 26.3`），严禁臆造非法 ID（无 `polished_andesite_wall`/`smooth_stone_stairs`/`quartz_wall`/`marble_block`/`jade_block`/木质 `*_wall`）；树叶统一 `persistent=true`；**Stop Means Stop**。

---

## 二、铁律：飞檐厚度「按建筑比例缩放」（材份意识）

`east_asian_roof` 与 `audit_chinese` 已原生支持三档尺度自适应，严禁把大殿五层重椽硬套到小亭民居上压垮立面！

| 尺度分级 | 典型场景 | 理想檐厚 | 檐厚:柱高 | 推荐屋面与檐下做法 |
| :--- | :--- | :---: | :---: | :--- |
| **小型 / 园林小品** | 凉亭、水榭、廊桥、小茶阁、民居、游廊（柱高 `4~6`、短跨 `≤14`） | **`0.5~1.5` 格** | `1/6~1/4` | **禁双层重椽与大斗拱！** 单层薄瓦（楼梯+半砖收尖+活板门檐口），檐下配细额枋/挂落/雀替。用 `east_asian_roof` 时设 `era_profile="jiangnan_southern"`（自动配纯净 `palette_preset="jiangnan_ink"` 黛瓦暗木与轻巧薄脊）+ `double_rafter=false, rafter_structure=false, trim_border_width=0~1, rib_relief=0~0.35`；手雕 1~2 格多材质薄飞檐尖请直写显式方块状态（勿用 `subvoxel_scale`）。 |
| **中型建筑** | 书院讲堂、祠堂、三开间厅堂、二层茶楼/牌楼（柱高 `7~10`、短跨 `15~26`） | **`1.5~2.5` 格** | `1/5~1/4` | **单层檐椽 + 薄望板 + 轻巧额枋/小斗拱**（`double_rafter=false` 优先），剪边 `0~1` 格（官式可至 `2`），翼角收薄成单层半砖/活板门。 |
| **大型宏伟殿宇** | 5~9 开间正殿、大雄宝殿、摩尼殿、城楼鼓楼（柱高 `≥11`、短跨 `≥28`） | **`2.5~4.0` 格** | `1/4~1/3` | 展开完整**五层大木作重椽**（檩/撩檐枋 → 檐椽 → 飞椽/角梁 → 望板 → 3D 凹凸真瓦，`rafter_structure=true, double_rafter=true`）配多层斗拱与深出檐。 |

> **自检口诀**：拍平视/微仰视 `vanilla` 截图——若屋檐像厚棉被压垮柱窗，立刻减薄叠层、收窄剪边、用半砖/活板门削尖翼角！

---

## 三、跨朝代·跨地域气质参考（学神韵，不套死模板）

| `era_profile` | 时代/地域 | 举高比 `H/进深` | 曲线与飞檐神韵 | 斗拱 / 檐下气质 |
| :--- | :--- | :---: | :--- | :--- |
| **`tang_liao`** | 唐·辽（佛光寺/独乐寺） | `0.22–0.25` | 浅举折、深出檐、**宽冲微翘**如展翅，忌尖钩反卷 | 大殿斗拱硕大；小品仍按比例收简 |
| **`song_jin`** | 宋·金（摩尼殿/文人） | `0.26–0.32` | 舒缓凹曲举折、柔和生起、**中冲舒翘** | 秀逸清朗，青灰瓦可配克制绿剪边 |
| **`yuan`** | 元代（永乐宫） | `0.28–0.33` | 过渡举折，稳健冲翘，常配减柱与露明梁架 | 朴拙挺拔 |
| **`ming_qing_official`** | 明·清官式（故宫/坛庙） | `0.33–0.42` | 举架渐陡、微生起、**短冲利落起翘** | 细密规整，彩画华丽 |
| **`jiangnan_southern`** | 江南/苏式/闽粤园林 | `0.26–0.34` | **薄檐长弧发戗**、明显生起、高挑灵动 | 极简雀替、挂落、花罩，常无斗拱 |
| **`vernacular_shanxi`** | 晋陕重楼/鼓楼 | `0.31–0.38` | 劲健举架、重檐错落、**劲挺高翘**，配琉璃脊饰 | 层叠有力，各层檐厚仍注意收薄 |
| **`huizhou_minju`** | 徽派/水乡民居 | `0.25–0.30` | 浅出檐、**单层轻薄素瓦**、无大飞角，重马头墙 | 简朴木枋/牛腿 |

---

## 四、四大灵活美学原则与工具选型

1. **瓦面靠 3D 几何起伏，不靠平瓦斑马噪点**：大瓦保持同窑口主材族；中大顶用 `tile_mode="geometric_rib", rib_relief=0.35~0.50`，小顶用 `0~0.35` 或楼梯/半砖顺坡起伏；异色剪边仅用于边界（宽 `0~2` 格）。
2. **檐下构造简繁得当兼顾水密**：大殿五层重椽，中厅单层檐椽，小品轻薄单瓦 + 细额枋挂落（室内封顶留在内部不外溢增厚飞檐）。
3. **顺滑凹曲与自然冲翘**：屋面有柔和凹曲，翼角兼顾**水平外延（冲出）+ 顺滑起翘 + 檐尖收薄**，告别 45° 硬直三角顶与厚钝翘片。
4. **规范柱网、迭代先清场**：殿宇遵循奇数开间（中轴不堵门），改方案清旧柱与残桩（`clear_stale_columns=true`），不在已有柱旁 `≤3` 格挤双柱；柱落柱础台基，墙略退进柱网。

**工具灵活选型**：规整大殿与江南亭阁优先用 `chinese_column_grid` + `east_asian_roof`（江南/苏州传 `era_profile="jiangnan_southern", palette_preset="jiangnan_ink"`；官式宋金传 `song_jin`；明清传 `ming_qing_official`）；斜亭/廊桥/非标曲顶可任选 `parametric_roof`、`sculpt_curve`、`build_rotated(45°)` 或 Rhai/OVOX 手雕（1~2 格多材质薄飞檐尖直写显式方块状态，勿用 `subvoxel_scale`）；`replace_blocks(gradient_mode="vertical"|"baked_ao", exclude_gravity=true)` 用于粉墙/台基/山石风化；漏风局部补封用 `resolve_world(auto_seal_roof=true, auto_seal_seams=true)`。

**反模式速记**：❌ 小建筑戴大殿厚帽 ｜ ❌ 平瓦高反差斑马纹 ｜ ❌ 45° 硬直顶/钝厚翘角 ｜ ❌ 残柱/中轴柱堵门/木柱直插草地 ｜ ❌ 混淆牌坊与日式鸟居 / 实心圆坨假山。

---

## 五、深度参考手册路由

| 参考资料 | 适用场景 | 路径 |
| :--- | :--- | :--- |
| **比例尺度、轻薄飞檐与跨朝代构造** | 查小/中/大檐厚图解、各朝代比例、台基斗拱、门窗牌坊与园林造景 | [references/architecture-anatomy.md](./references/architecture-anatomy.md) |
| **Ouranix 弹性配方库** | 查不同尺度的 `east_asian_roof` 参数组合、手雕薄檐与体检要点 | [references/ouranix-recipes.md](./references/ouranix-recipes.md) |
| **Python OVOX 高速建模库** | 编写中式群落或精细薄檐亭台程序化脚本时 `import` | [scripts/ouranix_canvas.py](./scripts/ouranix_canvas.py) |
