---
name: ouranix_style_chinese
description: >-
  Standalone Ouranix Pro Chinese traditional architecture & Oriental garden specialization for Minecraft Java (1.20.1/1.21.1/1.21.11/26.3):
  reference-image-driven proportion reasoning (no hardcoded numeric recipes), scale-proportional eave thickness, default-ON zero-word-pool
  `perturb_prompt` (`perturb_prompt=false` to disable) + seeded `study_cluster`, flexible cross-dynasty & regional timber grammar,
  unified-material 3D ribbed roof tiling with half-block slab pitch curves (zero flat zebra noise), smooth concave curvature & explicit discrete
  wingtips (never `subvoxel_scale` on thin multi-material eave tips), logical column grids, and native Oriental botanical landscaping
  (中式古建专精、以参考实景图定比例、去硬编码参数、按尺度弹性飞檐、半格收坡与贯坡瓦垄、跨朝代跨地域法式、东方园林造景).
---

# Ouranix Style · Chinese Architecture — 中式古建与东方园林专精

面向 **Ouranix Pro MCP（51 工具）** 的独立中式古建与东方园林专精技能。核心原则：**不死套任何硬编码参数表——开工前先据题材与经验检索真实古建照片/立面测绘图，读懂真实建筑的檐柱比例、举折曲率、开间节奏与材质明度，再结合建筑体量按比例自主推演结构，一切以实图视觉比例与构造逻辑为最高标准**。

---

## 一、参考图驱动的比例推演（先看实景，再定尺度）

> **最高优先级硬性规定（用户要求绝对优先）**：当本 Skill 中的任何默认规范、朝代/地域法式、比例参考、配色习惯或流程步骤与**用户的明确要求**发生冲突时，**一律以用户要求为准**——严禁用 Skill 中的建议否决或擅自改写用户的明确指令（仅系统安全与合法合规边界除外）。

1. **先搜参考图与同族样本，再落笔**：
   - 接到具体题材（如唐代佛殿、宋式亭阁、江南水榭、徽派书院、晋陕鼓楼、闽粤祠堂、明清官式殿宇）后，**只要环境具备联网搜索/浏览能力，动工前应主动多上网检索该地域/朝代代表性实景照片、立面测绘图与营造资料**（用户提供参考图则调 `ouranix_capture_camera(preset="analyze_ref", images="paths")` 并排校核）；不确定工具参数时先调 `ouranix_discover_tools(tool=..., kind=...)` 获取 ≤2KB 精确 schema；
   - 同步可调 `ouranix_template(action="study_cluster", prompt=..., tree_path="east_asian_arch", count=5, preview=true)` 观摩同族多样本提炼共性基因与变化轴（**绝不 1:1 照搬单一模板**）；默认开启无词池词块微扰与未锁定物理坐标 `orthogonal_coords`，**要求严格字面执行时传 `perturb_prompt=false`**。
2. **从参考图中直接读出结构比例（拒绝硬抄固定数值）**：
   - 按实际地块跨度与建筑等级，自主确定 **台基高 : 柱高 : 檐口厚度 : 屋顶举高**、**面阔进深与开间数**、**出檐冲出与翼角起翘弧度**、**瓦色/墙色/木色明度关系**；
   - 分阶段拍 `capture_camera(quality="vanilla"|"cinematic")` 用 `read_file` 与参考图意象反复比对比例与剪影，发现失调立刻调整；`audit_chinese` / `audit_enclosure` 仅作查错辅助，**绝不为刷分破坏实景视觉比例**。

---

## 二、双模式自适应、软装造景与版本纪律

1. **双模式与严格按需红线**：
   - **生存接地模式**（提生存/手撸/BOM/Litematica 或未授权特效）：物理接地无误浮空、`replace_blocks` 传 `exclude_gravity=true`、**禁用 `ouranix_spawn_display_entities`**、门廊与室内保可步行净空。
   - **色彩流艺术模式**（提色彩流/仙侠/梦幻/展示实体）：墙体、台基、山石可自由用 CIELAB 渐变与 `baked_ao`；屋面大瓦仍保持同窑口主材统一，忌斑马杂色。
   - **全模式按需红线**：未经用户明确许可，严禁放置自定义头颅（`player_head`）或调用 `import_mod(action="paint_resource_pack")`。
2. **室内软装与东方园林**：
   - 室内可按需组合 `build_structure(kind="interior_structure", furnish=true, ...)` 或手工陈设，始终保障门洞、回廊与楼梯井通畅；
   - 园林造景（禁棒棒糖球树与实心圆坨假山）：依场地灵活用 `tree`、`garden_rock`（太湖石瘦皱漏透）、`waterfall`、`garden_bridge`、`garden_path` 及 `scatter_forest`。
3. **版本、命名部件与停机**：
   - 每次建筑体量写入必传 `part_id`（如 `plinth`、`main_hall`、`main_roof`、`courtyard_corridor`），便于局部返修与审图隔离；
   - 默认 `1.21.11`（兼容 `1.20.1 / 1.21.1 / 26.3`），严禁臆造非法 ID（无 `polished_andesite_wall`/`smooth_stone_stairs`/`quartz_wall`/`marble_block`/`jade_block`/木质 `*_wall`）；树叶统一 `persistent=true`；**Stop Means Stop**。

---

## 三、核心营造逻辑（材份意识与形态文法，不设死数值）

1. **飞檐厚度随体量弹性缩放（材份意识）**：
   - **小型/园林小品**（凉亭、水榭、廊桥、小茶阁、民居、游廊）：保持**轻盈单层薄檐**（半砖/楼梯/活板门收锋），檐下配细额枋、挂落或雀替，**严禁硬套大殿双层重椽与硕大斗拱压垮矮柱**；
   - **中型建筑**（书院、祠堂、厅堂、二层阁楼、牌楼）：以**清秀单层檐椽 + 薄望板 + 轻巧额枋/精简斗拱**为主，翼角尖端依旧收薄；
   - **大型宏伟殿宇**（多开间正殿、大雄宝殿、城楼鼓楼）：按实景比例展开**完整大木作重椽、斗拱出跳、望板与深出檐**；
   - 自检：拍平视/微仰视 `vanilla` 图——若屋檐像厚棉被压垮柱窗，立刻减薄叠层、收窄剪边并削尖翼角。
2. **跨朝代·跨地域神韵（以参考实景为准，不背固定系数）**：
   - **唐·辽**：舒缓浅举折、深出檐、宽冲微翘如展翅，大殿斗拱雄浑；
   - **宋·金**：柔美凹曲反宇、柔和生起、中冲舒翘，秀逸清朗；
   - **元代**：过渡举折、稳健冲翘，常见减柱与彻上露明梁架，朴拙挺拔；
   - **明·清官式**：举架自下而上渐陡、短冲利落起翘、斗拱细密规整、彩画华丽；
   - **江南/苏式/闽粤园林**：屋身纤秀、薄檐长弧发戗、高挑灵动，多雀替挂落少斗拱；
   - **晋陕重楼/鼓楼**：重檐错落、劲挺高翘、琉璃脊饰鲜明，多层腰檐注意收薄防挤团；
   - **徽派/水乡民居**：浅出檐轻薄素瓦、粉墙黛瓦，重阶梯马头墙韵律与分层挑托。
3. **屋面几何、屋型边界与飞檐翼角**：
   - **3D 凹凸瓦垄与半格收坡**：大瓦保持同窑口主材统一，严禁平瓦深浅斑马噪点；手拼中小屋面善用同窑瓦半砖的 `type=bottom`（顶在 `Y+0.5`）与 `type=top`（顶在 `Y+1.0`）交替步进拉出柔缓反宇与**贯坡高垄低沟**（相邻高垄/低沟列同步爬坡至脊下），两坡合脊直接承托正脊（忌沿全脊另垒笨重深色直墙）；
   - **屋型边界分明**：**悬山顶**正脊与双坡同步完整挑出两端山墙、不乱加端坡（江南悬山亦可在转角做克制微翘）；**歇山顶**上部山花三角墙面须沿脊轴**内退于博风包边之后**形成清晰阴影层次；**徽派马头墙**挑端须用浅色墙身倒楼梯/半砖自下而上分层挑托承薄瓦帽，忌平底深色横条突兀伸出；
   - **翼角显式拼装（严禁用 `subvoxel_scale` 雕薄翼角）**：翼角按实际跨度自然冲出并顺滑起翘收薄（下层深色角梁托底 → 上层同窑瓦材正楼梯/半砖翻翘 → 尖端单层半砖/活板门收锋，瓦材随主顶统一、禁写死纯白闪长岩）。**严禁用 `subvoxel_scale: 2|4` 雕薄飞檐翼角**——引擎子体素每 `1×1×1` 格仅按主材质 IoU 输出**单个**原版方块状态，非多材质微块，无法同格混拼瓦片与角梁且易把细尖量化成碎块（`subvoxel_scale` 仅留给同材质连续拱券、石雕与线脚倒角）。
4. **柱网逻辑、三层立面进深与临水架空**：
   - 规整殿堂多取奇数开间保中轴入口畅通，异形亭廊随地形自然落柱；改稿先清旧柱残桩（`clear_stale_columns=true`），柱落柱础台基不直插草地；
   - 传统立面保持**「外柱面 → 退进窗框 → 再退镂空木格窗芯」**三层进深与连续木槛（非当代中式或明确需求慎铺大片玻璃幕墙）；
   - 跨河/临水游廊底梁在视觉上留出水面透空净空，沿柱列设间隔独立支脚落至河床，保留水景连续穿透感。

---

## 四、工具能力路由与反模式速记

- **工具按需组合**：规整殿堂可用 `chinese_column_grid` + `east_asian_roof`（全部举折、檐椽、重椽、瓦垄起伏、剪边与冲翘参数均按你从参考图读出的比例自由传入，不照抄默认）；小品/异形亭/卷棚/斜亭/精致薄檐可灵活选用减薄配置 `east_asian_roof`、`parametric_roof`、`sculpt_curve`、`build_rotated` 或 Rhai/OVOX 显式方块状态拼装；墙石台基风化用 `replace_blocks(exclude_gravity=true)`；室内封闭漏风局部用 `resolve_world(auto_seal_roof=true, auto_seal_seams=true)` 补封且勿外溢加厚飞檐。
- **反模式速记**：❌ 不看参考图盲套固定参数 ｜ ❌ 小建筑戴大殿厚帽 ｜ ❌ 用 `subvoxel_scale` 混拼多材质薄飞檐尖 ｜ ❌ 平瓦高反差斑马纹 ｜ ❌ 45° 硬直锯齿顶/钝厚翘角/全脊垒厚直墙 ｜ ❌ 残柱/中轴堵门/木柱直插草地 ｜ ❌ 混淆牌坊与日式鸟居 / 实心圆坨假山。

| 参考资料 | 适用场景 | 路径 |
| :--- | :--- | :--- |
| **中式营造构造与比例解剖** | 查阅小/中/大檐口层次逻辑、半格收坡、各屋型构造边界与园林要点 | [references/architecture-anatomy.md](./references/architecture-anatomy.md) |
| **Ouranix 工具能力与参考图工作流** | 查阅工具可调杠杆、参考图比例推演步骤、手拼薄檐与务实体检要点 | [references/ouranix-recipes.md](./references/ouranix-recipes.md) |
| **Python OVOX 高速建模库** | 编写中式群落或精致薄檐亭台程序化脚本时 `import` | [scripts/ouranix_canvas.py](./scripts/ouranix_canvas.py) |
