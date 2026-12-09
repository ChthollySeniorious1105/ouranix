---
name: ouranix_architect_complex
description: >-
  Ouranix Pro Master Building-Complex & Urban-District Specialization Skill for Minecraft Java (1.20.1/1.21.1/1.21.11/26.3 + Litematica v7, default 1.21.11).
  Covers multi-building masterplanning across all major architectural complex archetypes (Imperial palaces & courtyard compounds, Medieval castle-towns & cathedral precincts,
  Victorian/Steampunk station & canal industrial quarters, Jiangnan water-towns & mountain temples, hillside/cliffside terraced citadels, campuses/abbeys/civic forums,
  and Cyberpunk/Sci-Fi vertical megablocks). Enforces anti-pancake figure-ground ratios (55%-75% built/landscape mass, <=14x14 open plaza bays),
  3-tier massing & skyline hierarchy (Hero 100% / Secondary 65% / Modular L3 Infill 40% with zero flat shoebox background houses),
  true street-section anatomy (curbs, sidewalks, drainage/canals, aligned lighting), district 60/30/10 palette cohesion,
  mod-block structural safety (`shape="full_cube"`, `render_block_states` visual inspection, `resolve_world` auto-connection),
  coherent streetscape vignettes (zero random ground clutter or jagged 45-degree vehicles), and mandatory eye-level 1.62m vanilla visual gates.
  Use whenever building towns, cities, quarters, compounds, palaces, campuses, fortresses, ports, industrial districts, or multi-building clusters via Ouranix MCP
  (建筑群、城镇、城邦、街区、宫殿群、城堡城镇、教堂院落、维多利亚街区、蒸汽工业区、江南水乡、山寺群、悬崖堡垒、校园院落、科幻巨构群、反摊大饼、反火柴盒、街道断面、模块化配楼、多建筑协同、城市规划).
---

# Ouranix Architect · Complex & District Edition — 建筑群总体规划 · 反摊大饼 · 街景质感专精指南

面向 **Ouranix Pro MCP**（支持 **MC Java `1.20.1 / 1.21.1 / 1.21.11 / 26.3` + Litematica v6/v7，默认 `1.21.11`**，51 原生工具 + Python `OuranixCanvas`）的**多建筑群、城邦、街区、院落、工业区与复合地标群专精工作流**。

> 单栋建筑可只盯“单体造型”，但**建筑群的成败 70% 决定于图底密度、街道断面、体量分级与次级配楼完成度**——只要出现大片光板石砖广场、远处 2012 式火柴盒配楼、满地随机方块垃圾或未检模组断开件，再精致的主地标也会被整体拖垮。本技能从规划源头根除建筑群十大通病。

---

## 建筑群八大铁律（绝对红线）

> **最高优先级硬性规定（用户要求绝对优先）**：当本 Skill 中的任何默认规范、图底占比、风格建议、比例参考、配色习惯或流程步骤与**用户的明确要求**发生冲突时，**一律以用户要求为准**——严禁用 Skill 中的“铁律”否决或擅自篡改用户的明确指令（仅系统安全与合法合规边界除外）。

0. **主动上网查真实案例格局 + `v1.6.0` 精确契约**：
   - 规划古镇、宫殿群、中世纪城镇、维多利亚街区、校园或特定地域建筑群前，**只要环境具备联网搜索/浏览能力，应主动多上网查阅对应历史/地域的真实总平面图、街巷断面、水系高差与建筑群实景照片**，以真实格局与比例为准、按题材弹性调整，不死套硬编码数字（离线环境按常识推进）。
   - 不确定结构参数先调 `ouranix_discover_tools(tool=..., kind|action=...)`（≤2KB 精确 schema + 示例）；每栋核心建筑、桥梁与配楼组必传清晰 `part_id`，写工具支持 `op_id` / `dry_run: true` / `expected_revision`。

1. **反“摊大饼”图底密度预算（Anti-Pancake Figure-Ground Budget）**：
   - 建筑占地 + 围合庭院 + 水系/运河 + 乔木绿地必须占全区总面积的 **`55% ~ 75%`**；硬质铺装广场总占比**严禁超过 `22%`**。
   - **单一无遮挡硬质空地跨度严禁超过 `14×14` 格**！超过即必须插入视觉锚点（喷泉/钟塔/雕像基座/带棚集市亭/下沉台阶/列植花坛）或收窄为有围合感的街道与桥面，彻底杜绝一眼望穿的灰圆石水泥操场。
   - 地面必须做**肌理分区**：车道、人行道、台阶踏步、排水沟/河岸与广场纹样严禁全铺同一块灰色圆石或安山岩。

2. **三阶体量分级与零“火柴盒配楼”（3-Tier Massing Hierarchy & Zero Shoeboxes）**：
   - **Tier 1 核心地标（Hero Landmark，1~2 栋，高度 100%）**：车站大厅 / 主教堂 / 天守阁 / 主殿 / 堡垒主塔——定制独有剪影、深进深扶壁与入口焦点、标志性屋顶/穹顶/塔尖。
   - **Tier 2 次级群楼（Secondary Anchors，2~4 栋，高度 60%~75%）**：拱桥/高架桥、市场大厅、钟楼、仓库、配殿、门楼——通过连廊、拱廊、运河堤岸或阶梯与主地标形成强结构咬合。
   - **Tier 3 肌理配楼（Infill Fabric，6~24+ 栋，高度 35%~50%）**：**严禁把背景建筑糊成“纯平单色方墙 + 三角屋顶 + 挖两排黑洞”的火柴盒！**每一栋可见背景配楼都必须使用通过质检的 **L3 模块化立面套件**（至少 `2` 格石质勒脚 + 水平腰线 + 凹进带窗台/窗楣/窗棂的立窗 + 外挑 `≥1` 格带托木/椽子的屋檐 + 老虎窗/烟囱/雨棚 + 脊高错落 `±2~5` 格 + 退线错位 `±1~3` 格）。

3. **真实街道断面与微高差台地（Street-Section Anatomy & Elevation Tiers）**：
   - 街道绝不是一条平铺的条带！主街必须具备真实断面：`下沉车行道 (y=0)` → `高起 0.5~1 格石路缘` → `纹理人行道` → `抬高踏步与店面雨棚/拱廊` → `沿路缘规律排布的路灯（每 8~10 格一盏）`。
   - 除特定水乡/平川礼制院落外，全区必须设计 **2~3 层明确高差（`ΔY ≥ 3~8` 格）**，以真砌体挡土墙、石阶、运河驳岸与拱桥过渡，禁止用光滑直墙水泥墩拉平坡地。

4. **全区统一 60/30/10 建筑群色谱（District Palette Cohesion）**：
   - 开工前为整个建筑群锁定唯一母色板 `PAL`：**60% 主墙基调**（砖/石/灰泥家族）、**30% 屋顶与结构骨架**（深板岩/黛瓦/铜绿/深木/铁件）、**10% 暖点缀**（灯火/黄铜/旗帜/雨棚/植栽）。
   - 配楼仅允许在**同色温、同明度带内微调**（例如红砖 / 棕褐砖 / 暖灰泥 / 风化石材混搭），**严禁在统一写实街区背景里突然冒出高饱和粉红/亮紫糖果色方块房**！

5. **有节制的朝向熵与「斜向载具/微缩物」红线**：
   - 除非明确要求故宫式严整礼制中轴，否则应借曲线水系、街角转折、`macro_massing(yaw=...)`、`urban_parcel_fabric` 或 `build_rotated(yaw=±15°/22.5°/30°/45°)` 制造建筑群错落朝向与空间收放，告别死板棋盘格。
   - **斜向载具严禁手砌锯齿**：有轨电车、蒸汽火车、马车、船只等含车窗与机械细节的载具，**严禁用整块方块手撸 45° 阶梯锯齿**！必须沿正交轨道/航道轴线精细建造（配真路基、轨枕、转向架车轮、通透玻璃窗、车顶弓架/烟囱），如需斜置仅允许正交精建后经 `build_rotated` 旋转并强制近景验收。

6. **禁止“地面垃圾堆式”伪细节（Zero Street-Clutter Vomit）**：
   - 严禁在广场或路中央随机散放粗铜矿块、煤炭块、孤立单根铁栅栏柱、两格高土块/木头方块充当“街景装饰”！
   - 所有街景道具必须成组构成**具象可读的微型叙事场景（Vignette）**并贴靠路缘、墙脚或码头：遮阳棚货摊（棚顶+木箱+桶+告示牌）、砌体花池与灌木、成对铸铁灯柱、码头吊机与绑扎货垛、车站长椅与站牌。

7. **模组方块「三步防翻车协议」（Mod-Block Safety Protocol）**：
   - 建筑群启用 Create / Yuushya / Macaw 等模组时，必须严格遵守：
     1. **严禁盲搜盲铺**：墙体/地面只从 `list_mod_blocks(shape="full_cube")` 挑选真正完整的实心砌体方块；`solve_gradient` / `replace_blocks` 刷大墙必须保持 `full_cubes_only=true`，彻底防止椅子、凳子、音响、细柱子混入墙面！
     2. **先看贴图再施工**：凡拟大面积使用的模组方块与连接件，开工前必调 `capture_camera(preset="render_block_states", states=[...], tile_size=256)` 逐个验明几何体与材质，见 `MISSING` 或异常矮小模型立即剔除。
     3. **连贯件必解算 + 近拍核验**：铺设管道（`create:fluid_pipe`）、桁架（`create:metal_girder`）、栏杆（`create:brass_bars`）、Yuushya 栅栏/幕墙（`pos=left/middle/right` / `xpos+zpos`）后，必调 `ouranix_resolve_world` 并以 10~18 格近景图核验无缝衔接。

8. **强制「四尺度 + 1.62m 街景近拍」分阶段看图门控（Mandatory Street-Level Gate）**：
   - 远景鸟瞰图会掩盖 90% 的立面平庸、断栏杆、火柴盒配楼与地面垃圾！
   - 每完成一个大阶段，必须同时看：
     - `capture_camera(preset="multiscale", quality="vanilla", time_of_day="day")`（宏观轮廓 + 第五立面 + 中观立面 + 1.62m 人视）；
     - **至少 2 张 `y = 地面 + 2..4`、距离 `10~22` 格的街道/广场/桥面近景原版图**（`quality="vanilla", time_of_day="day"`）。
   - 发现任意一处：平墙光板、火柴盒配楼、大于 `14×14` 的死灰空地、断开栏杆/管道、丑陋锯齿载具或随机地面杂物——**必须立刻就地返工清零，绝不带着瑕疵进入下一阶段！**

---

## 生存 / 艺术双模式兼容与三大按需红线

- **默认模式（生存写实建筑群）**：100% 重力落地、真室内可步行（`0.6×1.8` 净空）或完整闭环外立面、支持 BOM 潜影盒总账 + 乐高说明书 + Litematica v7；**默认禁止**调用 `spawn_display_entities`、自定义 `player_head` 及 `paint_resource_pack`（除非用户明确许可）。
- **艺术色彩模式（当用户明确要求油画渐变/奇观艺术展示时）**：可叠加 CIELAB 宏观三段上色（`macro_tripartite` / `baked_ao` / `directional_light`）与克制的展示实体点缀，但上述**图底密度、街道断面、三阶体量、零火柴盒配楼与街景近拍门控**同样 100% 强制生效。
- **默认单 Agent 渐进施工**：未经用户明确要求多代理并行，不擅自拆分多子代理。**Stop Means Stop**：用户喊停或要求直接导出时立即收口交付。

---

## 参考手册路由（按阶段按需读取）

| 阶段 | 何时阅读 | 手册路径 |
| :--- | :--- | :--- |
| **七大建筑群原型图谱** | 规划宫殿群、中世纪城、维多利亚蒸汽街区、江南水乡、山城堡垒、校园院落或科幻巨构前（**必读**） | [references/complex-archetypes-atlas.md](./references/complex-archetypes-atlas.md) |
| **街道断面、L3配楼套件与排雷清单** | 设计道路/运河/广场断面、编写模块化配楼生成器、排布街景小品与排查八大致命雷区前（**必读**） | [references/streetscape-and-modular-kits.md](./references/streetscape-and-modular-kits.md) |
| **立面进深与反光板平墙** | 做厚墙浮雕、屋顶破形、退台接地与消除 `FLAT_BLANK_WALL_PANEL` 时 | [references/depth-and-anti-flatness.md](./references/depth-and-anti-flatness.md) |
| **主奇观与高阶构图** | 拔高核心地标天际线戏剧性与视觉焦点时 | [references/spectacle-and-signature-craft.md](./references/spectacle-and-signature-craft.md) |
| **双引擎 51 工具选型** | 查 `macro_massing` / `urban_parcel_fabric` / `cga_facade` / `build_rotated` / `resolve_world` 详细参数时 | [references/ouranix-mcp-playbook.md](./references/ouranix-mcp-playbook.md) |
| **参考图并排校核** | 用户提供城市/街区参考图复刻时 | [references/reference-vision-protocol.md](./references/reference-vision-protocol.md) |
| **Python 批量编排库** | 编写模块化建筑群 Python 脚本时直接 `import` | [scripts/ouranix_canvas.py](./scripts/ouranix_canvas.py) |

---

## 建筑群标准 6 步建造工作流

1. **Step 0 · 选型、色谱与图底规划（Masterplan & Budget）**：
   - 建独立 `world_id` 与目标 `mc_version`（默认 `1.21.11`）；先按目标风格读 [references/complex-archetypes-atlas.md](./references/complex-archetypes-atlas.md)。
   - 先用 `ouranix_template(action="study_cluster", ...)`（除非 `perturb_prompt=false`）抽取共性与变化轴；若启用模组，先执行**模组三步安全预检**（`list_mod_blocks(shape="full_cube")` + `render_block_states`）。
   - 在脑中与草图里硬性写死：地块边界、高差台地（2~3 层）、水系/道路骨架、图底占比（建筑+绿水 `55~75%`，广场 `≤22%`）、三阶体量清单（Hero / Secondary / Infill）以及唯一母色板 `PAL`。

2. **Step 1 · 地形台地、水系驳岸与街道断面骨架 + 第一眼验收**：
   - `sculpt_terrain` / `erode_terrain` / `site_grounding` 塑造高差台地与河道/运河；随后立即落**完整街道断面**（下沉路面 + 石路缘 + 纹理人行道 + 驳岸 + 拱桥骨架 + 挡土墙与大台阶）。
   - `capture_camera` 验地形落差与街道尺度，确认没有无边无际的灰色平地。

3. **Step 2 · 全区体量灰模（Greybox Massing）+ 天际线门控**：
   - 用 `macro_massing(phase="greybox", wings=[...])`（配合非正交 `yaw` 偏转）落全区 Hero + Secondary + Infill 体块，检查三阶高度梯度、街道围合度（高宽比 `H:W ≈ 1:1 ~ 2:1`）与对景焦点。
   - 调 `capture_camera(preset="multiscale", quality="vanilla")`：若广场太宽、楼距太散或天际线扁平，在灰模阶段立即收紧布局，**切勿等到精修后才发现摊大饼！**

4. **Step 3 · 核心地标（Hero）与次级锚点（Secondary）精建 + 默认分支拍板**：
   - 优先完成 1~2 栋 Hero 地标与跨河拱桥/门楼/拱廊：深进深柱廊、多层屋顶/穹顶/塔尖、可步行主大厅或门厅。**除非用户明确要求「全自动一次性完成」，在地标屋顶、立面材质或天际线取舍点默认调用 `ouranix_design_choice`（引擎侧 `draft` → `ask` → `await`，Studio 离线时降级聊天选项 + `answer`），让人选定方向后再批量展开配楼，轮次由用户决定。**
   - 立刻拍 **2 张近景原版图**（主立面 + 桥面/入口）+ `audit_enclosure` / `audit_macro`，核验零光板墙、零漏风、零断杆。

5. **Step 4 · L3 模块化肌理配楼（Infill）与街景叙事小品（Vignettes）**：
   - 读 [references/streetscape-and-modular-kits.md](./references/streetscape-and-modular-kits.md)，用 Python `OuranixCanvas` 或 `cga_facade` / `urban_parcel_fabric` 批量生成 **4~6 种母板变体**的 Tier-3 配楼（全部带石勒脚、凹窗框、腰线、挑檐、屋顶烟囱/老虎窗、同色系微调），严禁出现任何火柴盒。
   - 按街区功能布置成组街景 Vignette（集市棚摊、路灯、花池、乔木/行道树、货栈码头、正交对齐的轨道载具），清除一切孤立散乱方块。

6. **Step 5 · 统一风化、自动解算、1.62m 街景终审与交付**：
   - 用 `replace_blocks(macro_painting=true, exclude_gravity=true, full_cubes_only=true)` 对石墙/砖墙/屋顶做大笔触自然风化与底脚 AO 压暗；调用 `ouranix_resolve_world` 一次性对齐全部楼梯、栏杆、桁架、管道、墙体与模组连接件。
   - **终审四连检**：① `quality="vanilla"` 鸟瞰四联图；② **2~3 张 1.62m 街道人视近拍**（专查背景配楼、桥栏杆、广场锚点、地面小品）；③ `inspect_region(mode="audit_macro"|"text_audit"|"audit_floating")`；④ `quality="cinematic"`（日间/黄昏）验氛围灯火。
   - 全部清零缺陷后 `ouranix_save_world`，按需导出 `.litematic` / `.schem` / 存档 `.zip` / BOM / 乐高说明书 / Studio 延时轨道视频。
