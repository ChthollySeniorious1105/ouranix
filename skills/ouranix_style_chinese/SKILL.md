---
name: ouranix_style_chinese
description: >-
  Standalone Ouranix v1.1.4 Pro Chinese traditional architecture & Oriental garden specialization for Minecraft Java
  (1.20.1/1.21.1/1.21.11/26.3): engine-native scale-proportional eave thickness (`small_thin_eave` / `medium_single_rafter` /
  `large_five_layer`), Zero-Word-Pool Stochastic Prompt Chunk Perturbation (default-ON `perturb_prompt` + Ouranix Studio 0%..100% slider, disable via `perturb_prompt=false` for strict literal adherence), seeded One-to-Many Invariant Induction (`study_cluster` across Jiangnan/Song/Tang/Shanxi specimens without verbatim
  copy-paste), flexible timber-frame grammar across dynasties and regions, unified-material roof tiling (zero flat zebra noise),
  smooth concave curvature & corner lift, clean logical column grids, and pragmatic visual/structural auditing (中式古建专精、
  无词池词块微扰破趋同、飞檐厚度引擎级按比例自适应、一对多共性学习防僵化、小建筑轻盈薄檐与大殿五层重椽自适应、跨朝代灵活法式、真凹凸瓦垄、规范柱网、务实审图).
---

# Ouranix Style · Chinese Architecture — 中式古建与东方园林专精 (v1.1.4 弹性比例·共性归纳·真骨架园林版)

面向 **Ouranix v1.1.4 Pro MCP（49 工具）** 的中式古建与东方园林专精技能。本技能强调**一对多共性学习、无硬词池词块微扰+正交物理坐标破趋同与比例意识，而非死板查表教条**：开工前可用 `ouranix_template(action="study_cluster", prompt=..., tree_path="east_asian_arch", count=5, preview=true)` 一次观摩随机种子抽选的多个同族样本并提炼共性基因与变化轴（**绝不直接照搬单一模板**），同时默认自动启用 **v1.1.2 无硬词池词块微扰 + 正交物理坐标骰子**（原词无损拆块概率开槽/留白，由模型自主在开槽处扩充，并严格遵守抽取的未锁定纯物理坐标 `orthogonal_coords`——如地势平地/孤洲/水巷/陡崖、朝向东/南/西/北/斜向、体量围合/高阁/街巷、时节春夏秋冬——彻底跳出“清一色北崖瀑布”舒适区；用户要求严格按原词执行时传 `perturb_prompt=false` 或在 Ouranix Studio `🎲` 面板关闭）；所有构造手法（飞檐厚度、椽望层数、斗拱体量、瓦垄起伏、工具选型）都应**随建筑体量、朝代与地域气质弹性缩放**（`east_asian_roof` 与 `audit_chinese` 已在引擎层原生实现 `small_thin_eave` / `medium_single_rafter` / `large_five_layer` 三档默认尺度自适应！），一切以**实图视觉美感、结构逻辑与尺度协调**为最高标准。

---

## 一、核心原则与双模式自适应

1. **按用户意图自适应模式与严格按需红线**：
   - **写实生存接地模式**（未授权特效或用户提“生存 / 可手撸 / 材料表 / Litematica”）：台基、廊桥、山石物理接地，无非意图浮空块；`ouranix_replace_blocks` 开 `exclude_gravity=true`；**严禁调用 `ouranix_spawn_display_entities`**；主要门洞/廊道保 `0.6×1.8` 可通行。
   - **色彩流艺术表现模式**（用户提“色彩流 / 仙侠 / 梦幻 / 渐变上色 / 展示实体微雕”）：墙体、台基、假山与氛围造景可自由发挥 CIELAB 渐变与 `baked_ao`；屋面大瓦仍保持同窑口主材统一，避免高反差斑马噪点。
   - **严格按需双红线（全模式通用）**：未经用户明确许可，不擅自放置自定义装饰头颅（`player_head`）；未经明确许可，不调用 `ouranix_import_mod(action="paint_resource_pack")`。
2. **以视觉比例为核心的渐进审图**：
   - 分阶段调用 `ouranix_capture_camera(quality="vanilla"|"cinematic")` 用 `read_file` 看图，重点核查**屋檐厚薄是否压柱、轮廓曲率是否舒展、色彩材质是否干净**；大体量殿宇再按需补看檐下仰视与室内剖切。
   - `ouranix_inspect_region(mode="audit_chinese" | "audit_enclosure")` 作为**辅助体检工具**使用：用来快速定位斑马瓦噪、迭代残柱、明显漏风或生硬折角；**绝不要为了迎合大殿向的指标而往小建筑上硬塞厚重重椽或多余结构，视觉比例永远高于机械刷分！**
3. **室内生活烟火气（v1.1.3 语义软装）**：合围壳体与门洞完工后，调用 `ouranix_build_structure(kind="interior_structure", furnish=true, story_rooms=["teahouse","bedroom"] | room_type="main_hall"|"library"|"tavern"|"workshop", wood="dark_oak"|"spruce", accent_color="red"|"cyan")` 即可一键布置供案屏风、茶灶雅座、回廊书架或卧榻帷幔，自动避让门洞玄关与楼梯井保障 `0.6×1.8` 第一人称漫步畅通。
4. **东方园林真骨架造景（v1.1.4 原生求解器）**：禁止手糊球形棒棒糖树！直接调 `ouranix_build_structure` 组合 **`tree`（`bonsai_pine` 迎客松 / `willow` 垂柳 / `cherry` 古樱 / `maple` 红枫 / `ginkgo` 银杏 / `bamboo_grove` 竹林）** + **`garden_rock(style="taihu", mini_pine=true)` 太湖石假山** + **`waterfall` 叠水岩瀑** + **`garden_bridge(style="stone_arch"|"zigzag_bridge")` 石拱桥/九曲桥** + **`garden_path(style="flagstone"|"stepping_stones")` 曲径汀步**；成片园林造景可直调 `ouranix_scatter_forest(kind="jiangnan"|"autumn")`。
5. **MC 多版本合法方块与 Stop Means Stop**：
   - 默认 `1.21.11`（兼容 `1.20.1 / 1.21.1 / 26.3`），严禁臆造不存在的方块 ID（如 `polished_andesite_wall`、`smooth_stone_stairs`、`quartz_wall`、`marble_block`、`jade_block`、木质 `*_wall`）；树叶统一 `persistent=true`。用户喊停立即交付。

---

## 二、核心铁律：飞檐与檐口厚度「按建筑比例缩放」（材份意识）

> **为什么不能把大殿做法套到小建筑上？**
> 真实中式营造讲求「材份制 / 斗口制」——**构件体量随房屋跨度与柱高同比例缩放**。体素世界里，如果把 5~9 开间大雄宝殿用的「檩 + 檐椽 + 双层飞椽 + 厚望板 + 粗瓦垄 + 宽剪边 + 硕大斗拱」（总厚 3.5~5 格）直接套到柱高只有 4~6 格的小亭子、茶阁、廊桥或民居上，屋檐就会像厚棉被一样把建筑压垮，彻底失去中式飞檐“如鸟斯革、如翚斯飞”的灵动感！

### 屋檐厚度与构造层级比例参考（弹性区间，视风格微调）

| 建筑尺度分级 | 典型场景（参考范围） | 理想檐口视觉厚度 | 檐厚 : 柱高 | 推荐屋面与檐下做法（灵活组合） |
| :--- | :--- | :---: | :---: | :--- |
| **小型 / 园林小品** | 凉亭、水榭、廊桥、小茶阁、民居、游廊、小型山门（柱高约 `4~6` 格，或短跨 `≤ 14` 格） | **`0.5 ~ 1.5` 格**<br>（轻盈薄檐、檐尖收锋） | `≈ 1/6 ~ 1/4` | **严禁硬套厚重双层重椽与大斗拱！** 优先采用单层轻薄瓦面（楼梯 + 半砖起翘收尖 + 活板门点缀轻薄檐口/瓦当），檐下仅配纤细额枋、挂落或雀替。<br>• **鼓励精雕/手写薄檐**（OVOX / Rhai / `subvoxel_scale` / `parametric_roof`）；<br>• 若调用 `east_asian_roof`，务必显式减薄：`double_rafter=false`、小亭/民居可设 `rafter_structure=false`、`trim_border_width=0`（或 `1`）、`rib_relief=0~0.35`，并用半砖/活板门削薄翼角尖端！ |
| **中型建筑** | 书院讲堂、祠堂、三开间厅堂、二层茶楼/牌楼/阁楼（柱高约 `7~10` 格，短跨 `15~26` 格） | **`1.5 ~ 2.5` 格**<br>（清秀利落、檐口收薄） | `≈ 1/5 ~ 1/4` | 以**单层檐椽 + 薄望板 + 轻巧额枋/小斗拱**为主（`double_rafter=false` 优先；仅北方重楼或官式重檐按需选用克制双层椽）；剪边 `0~1` 格（官式可至 `2`）；翼角尖端同样收薄成单层半砖/活板门，不堆笨重厚墩。 |
| **大型宏伟殿宇** | 5~9 开间正殿、大雄宝殿、摩尼殿、城楼、大型重檐鼓楼（柱高 `≥ 11` 格，短跨 `≥ 28` 格） | **`2.5 ~ 4.0` 格**<br>（雄浑深远、层次饱满） | `≈ 1/4 ~ 1/3` | 此时才适合展开完整的**五层大木作重椽体系**（`檩/撩檐枋 → 檐椽 → 飞椽/老仔角梁 → 望板 → 3D 凹凸真瓦作`，`rafter_structure=true, double_rafter=true`），与高大柱身、多层斗拱和深远出檐形成稳重对称的宏观体量。 |

> **一句话自检**：拍一张平视或微仰视 `vanilla` 截图——如果屋檐边缘看起来像一块笨重厚板把柱子和门窗压得透不过气，就立刻**减薄檐口、去掉多余的椽/望板叠层、收窄剪边、用半砖/活板门削尖翼角**！

---

## 三、跨朝代·跨地域气质参考（学神韵，绝不死板套模版）

`era_profile` 与下列比例仅作为**气质起点与参考谱系**，随时可根据建筑体量、地形与创意自由调整参数（如 `purlin_ratios`、`wing_flare`、`wing_lift`、`shengqi`、`corner_zone`、`double_rafter`），或直接手雕融合风格：

| `era_profile` | 时代/地域气质 | 举高比 `H/进深` 参考 | 曲线与飞檐神韵 | 斗拱 / 檐下气质 |
| :--- | :--- | :---: | :--- | :--- |
| **`tang_liao`** | 唐·辽（佛光寺/独乐寺） | `0.22–0.25`（平缓雄浑） | 浅举折、深出檐、**宽冲微翘**如大鹏展翅，忌尖钩反卷 | 大殿斗拱硕大；小品仍按比例收简 |
| **`song_jin`** | 宋·金（摩尼殿/文人建筑） | `0.26–0.32`（柔美反宇） | 舒缓凹曲举折、柔和生起、**中冲舒翘** | 秀逸清朗，青灰瓦可配克制绿剪边 |
| **`yuan`** | 元代（永乐宫） | `0.28–0.33` | 过渡举折，稳健冲翘，常配减柱与露明梁架 | 朴拙挺拔 |
| **`ming_qing_official`** | 明·清官式（故宫/坛庙） | `0.33–0.42`（高峻端庄） | 举架渐陡、微生起、**短冲利落起翘** | 细密规整，彩画华丽 |
| **`jiangnan_southern`** | 江南/苏式/闽粤园林 | `0.26–0.34`（轻盈清秀） | **薄檐长弧发戗**、明显生起、高挑灵动如鸟翼 | 极简雀替、挂落、花罩，常无斗拱 |
| **`vernacular_shanxi`** | 晋陕重楼/鼓楼 | `0.31–0.38`（挺拔层叠） | 劲健举架、重檐错落、**劲挺高翘**，常配琉璃脊饰 | 层叠有力，小楼仍注意各层檐厚收薄 |
| **`huizhou_minju`** | 徽派/江南水乡民居 | `0.25–0.30`（朴雅平缓） | 浅出檐、**单层轻薄素瓦**、无大飞角，重粉墙阶梯马头墙 | 简朴木枋/牛腿 |

---

## 四、四大灵活美学原则（重神韵与结构，不绑手脚）

1. **瓦面靠 3D 几何起伏与真实光影，不靠平瓦斑马噪点**：
   - 大瓦面本体保持同一窑口主材族（青灰深板岩瓦 / 炭黑瓦 / 琉璃黄瓦 / 铜绿瓦等），**避免在同一平面高度交错乱贴高反差深浅方块冒充光影**。
   - **瓦垄立体度按尺度调节**：中大型屋顶可用 `tile_mode="geometric_rib"` + `rib_relief=0.35~0.50` 做出笔直凹凸瓦垄；小型精致屋顶可用较克制的 `rib_relief=0~0.35` 或纯楼梯+半砖顺坡起伏，避免小顶被高凸瓦垄切得过于厚重破碎。琉璃/异色剪边仅用于檐口或屋脊边界，宽度随体量取 `0~2` 格。
2. **檐下构造按尺度“简繁得当”，兼顾水密防穿帮**：
   - **大型殿宇**展开完整五层大木作（檩条 → 檐椽 → 飞椽/角梁 → 连续望板 → 瓦作）；
   - **中型厅堂**优先精炼单层檐椽 + 薄望板 + 瓦作；
   - **小型亭阁/茶寮/民居/廊桥**优先轻薄单层瓦顶 + 细额枋/挂落/雀替（室内天花或暗层只需在非檐口内部做好薄封顶，不让檐边变厚）。
3. **顺滑曲面与自然冲翘（告别硬直 45° 三角顶与“直角硬掰翘片”）**：
   - 无论用 `east_asian_roof`、`parametric_roof` 还是手写 OVOX/Rhai，屋面都应有柔和的凹曲弧度，飞檐翼角同时兼顾**水平外延（冲出）+ 顺滑起翘 + 檐尖收薄**，避免生硬折角或厚钝方坨。
4. **柱网清晰合逻辑、迭代先清场**：
   - 厅堂殿宇遵循奇数开间（中轴通畅不堵门），小亭、八角亭、扇形水榭或山坡不规则民居按实际形制合理布柱；
   - 改方案时先清除旧柱与残桩，不在已有柱旁 `≤ 3` 格挤双柱或贴无结构假柱；柱底落柱础与台基，墙体略退进柱网（留出窗槛、隔扇与门廊层次）。

---

## 五、工具灵活选用与常见反模式

### 按需选工具（都是手段，不强制单选）
- **规整中大型殿宇**：`chinese_column_grid(clear_stale_columns=true)` + `east_asian_roof(...)` 高效出规范柱网与水密曲顶；
- **小型亭阁 / 民居 / 廊桥 / 曲线游廊 / 异形水榭**：自由选用**减薄参数版 `east_asian_roof(double_rafter=false, rafter_structure=false, trim_border_width=0~1)`**、**`parametric_roof`**、**`sculpt_curve` 放样**、**`build_rotated`（45° 斜亭）**，或直接用 **Rhai / Python OVOX + `subvoxel_scale`** 手雕极薄灵动的半砖/楼梯/活板门飞檐！
- **风化水渍**：`ouranix_replace_blocks(gradient_mode="vertical"|"baked_ao", exclude_gravity=true)` 优先用于粉墙、青石台基、桥墩与山石，避免往瓦面乱刷高反差杂色。
- **体检与兜底**：`ouranix_inspect_region(mode="audit_chinese" | "audit_enclosure" | "audit_floating")` 辅助查错；局部室内漏风可用 `ouranix_resolve_world(auto_seal_roof=true, auto_seal_seams=true)` 补封（注意别让补封块溢出到薄飞檐外沿变厚）。

### 避坑要点（反模式速记）
- ❌ **小建筑戴厚大殿帽**：4~6 格矮柱配 3~4 格厚双层重椽 + 粗斗拱 + 宽剪边，头重脚轻；
- ❌ **平瓦深浅乱贴斑马纹**：同一高度混贴高反差块冒充立体阴影；
- ❌ **45° 硬直三角顶 / 直角干掰厚翘角**：缺凹曲、缺冲出、檐尖厚钝；
- ❌ **迭代残柱 / 挤柱堵门 / 木柱直插草地**：缺柱础台基、中轴柱堵大门；
- ❌ **混淆中式牌坊与日式鸟居** / **实心圆坨煤渣假山**（太湖石贵在“瘦皱漏透”与框景借景）。

---

## 六、深度参考手册路由

| 参考资料 | 适用场景 | 路径 |
| :--- | :--- | :--- |
| **比例尺度、轻薄飞檐与跨朝代构造精讲** | 查小/中/大三档檐厚图解、各朝代比例、台基斗拱、门窗牌坊与园林造景 | [references/architecture-anatomy.md](./references/architecture-anatomy.md) |
| **Ouranix 弹性配方库（小品薄檐 vs 大殿重椽）** | 查不同尺度的 `east_asian_roof` 参数组合、手雕薄檐思路与体检要点 | [references/ouranix-recipes.md](./references/ouranix-recipes.md) |
| **Python OVOX 高速建模库** | 编写中式群落或精细薄檐亭台楼阁程序化脚本时 `import` | [scripts/ovox_studio.py](./scripts/ovox_studio.py) |
