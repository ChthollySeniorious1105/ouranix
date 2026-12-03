---
name: ouranos_style_chinese
description: >-
  Standalone Ouranos v1.0.10 Pro Chinese traditional architecture & Oriental garden specialization for Minecraft Java
  (1.20.1/1.21.1/1.21.11/26.3): cross-dynasty & regional timber-frame grammar (Tang-Liao, Song-Jin Yingzao Fashi 举折,
  Yuan, Ming-Qing Gongcheng Zuofa 举架, Jiangnan/Southern 发戗, Shanxi multi-eave towers, Huizhou minju), unified-material
  3D geometric fluted roof tiling (筒瓦/板瓦 relief, zero flat dark/light zebra paint), rigorous 5-layer timber roof carpentry
  (檩/撩檐枋 → 檐椽 → 飞椽/老仔角梁 → 望板 → 瓦作), canonical odd-bay deduplicated column grids (`chinese_column_grid`),
  and Chinese tectonic auditing (`audit_chinese` + `audit_enclosure`) (中式古建专精、跨朝代营造法式与工程做法、
  3D真瓦垄禁深浅混贴、望板檐椽飞椽重椽构造、C2顺滑飞檐、规范柱网清场、中式构造体检).
---

# Ouranos Style · Chinese Architecture — 中式古建与东方园林专精 (v1.0.10 Pro 专精版)

面向 **Ouranos v1.0.10 Pro MCP（49 工具）** 的 100% 独立中式古建与东方园林体素建筑专精技能，针对 AI 建中式古建最易出现的四大顽疾——**① 铺瓦深浅混贴伪造光影、② 无视望板与檐椽/飞椽叠压构造、③ 飞檐曲率生硬或被单一朝代法式绑死、④ 柱网混乱与迭代残柱未删干净**——提供引擎级工具配方、跨朝代参数化比例谱系与自动化构造体检（`audit_chinese`）闭环。

---

## 一、独立施工铁律与双模式自适应（Ouranos v1.0.10）

1. **按用户意图自动切换双模式与严格按需红线**：
   - **写实生存接地模式**（用户提“生存 / 可手撸 / 材料表 / 逐层说明书 / Litematica”或未授权特效）：
     - 全部台基、廊桥、山石物理接地受力，严禁非意图浮空块；
     - 调用 `ouranos_replace_blocks` 时强制 `exclude_gravity=true`；
     - **严禁调用 `ouranos_spawn_display_entities`**，100% 采用真实可放置方块与方块实体；
     - 确保门洞、月洞门与回廊满足 `0.6×1.8` 史蒂夫畅通步行；交付 **生存 BOM + 乐高逐层建造说明书 `.html` + Litematica v7**。
   - **色彩流艺术表现模式**（用户提“色彩流 / 仙侠 / 梦幻 / 渐变上色 / 展示实体微雕”）：
     - 墙体、台基、假山与仙景可主动调用 CIELAB 色号求解与 `baked_ao`；**但中式屋面大瓦面仍严禁把高反差深浅方块混贴在平瓦面上冒充光影**，必须用 3D 几何凹凸瓦垄 + 清晰结构剪边！
   - **严格按需双红线（全模式通用）**：
     - 未经用户明确许可，**严禁擅自放置自定义装饰头颅**（`ouranos_set_block_entity` player_head）；
     - 未经用户明确指出“可以自绘材质包 / 自己画贴图”，**严禁调用 `ouranos_import_mod(action="paint_resource_pack")`**。
2. **「建一点、看一眼」渐进审图 + 原版验色 + `audit_chinese` 强制闸门**：
   - 每完成「台基柱网 → 斗拱梁架 → 椽望大屋顶 → 门窗园林」各阶段，立刻调 `ouranos_capture_camera(quality="vanilla"|"cinematic")` 并**必须补拍檐下仰视近景**（核验双层重椽、角梁与望板）和**屋顶 3/4 透视**（核验飞檐曲率与瓦垄光影）！
   - 终审前**强制运行 `ouranos_inspect_region(mode="audit_chinese")`**，必须通过全部 5 项体检：`ROOF_COLOR_NOISE_ZEBRA = 0`、`MISSING_WANGBAN_SHEATHING = 0`、`MISSING_EAVE_RAFTERS = 0`、`UNNATURAL_FEIYAN_CURVE = 0`、`MESSY_COLUMN_GRID = 0` 与 `enclosure_summary.total_leaks = 0`！
3. **MC 多版本与严禁臆造方块纪律**：
   - 支持 `1.20.1 / 1.21.1 / 1.21.11 / 26.3`（默认 **`1.21.11`**）；严禁臆造 `polished_andesite_wall`、`smooth_stone_stairs`、`quartz_wall`、`marble_block`、`jade_block` 或任何木质 `*_wall`；树叶一律 `persistent=true`。
4. **Stop Means Stop**：用户要求停止检查、停止迭代或直接导出时立即停止并交付。

---

## 二、跨朝代·跨地域参数化法式谱系（学法式，但绝不绑死单一朝代！）

> **为什么不能只照搬《营造法式》？**
> 《营造法式》（北宋李诫，1103 年）的「材分制 + 自上而下 `1/10 → 1/20 → 1/40` 举折法」仅代表**宋金官式**；唐辽建筑更低平雄浑、出檐极深而起翘克制；明清《工程做法则例》改为「斗口制 + 自下而上 `五举 → 六五举 → 七五举 → 九举` 举架法」，屋顶更高峻端庄；江南/苏式/闽粤则盛行轻盈高挑的「水戗/嫩戗发戗」；晋陕北方鼓楼重楼（如霍州鼓楼）则重檐层叠、劲挺有力。
>
> Ouranos v1.0.10 将这些历史法式全部抽象为 **统一的参数化步架样条 + C² 翼角冲翘模型（`era_profile`）**，既可一键切换 7 大时代/地域法式，又支持用 `purlin_ratios` / `juzhe_fold` / `wing_flare` / `wing_lift` / `shengqi` / `corner_zone` 自由泛化到任意朝代、乡土或原创风格！

| `era_profile` | 时代/地域法式 | 举高比 `H/进深` | 屋面步架曲线 | 出檐与重椽 | 生起与飞檐冲翘 | 斗拱 : 柱高 |
| :--- | :--- | :---: | :--- | :--- | :--- | :---: |
| **`tang_liao`** | 唐·辽大木作（佛光寺/独乐寺） | `0.22–0.25`（低平雄浑） | 浅举折（4 步架折减 `0.075`） | 极深出檐（`0.29`）；粗圆檐椽+短飞子 | 明显生起；**宽冲微翘**如大鹏展翅，忌鱼钩反卷 | `1 : 2.0`（硕大） |
| **`song_jin`** | 宋·金《营造法式》（隆兴寺摩尼殿） | `0.26–0.32`（柔美反宇） | **正统举折法**（`1/10, 1/20, 1/40`） | 深远出檐（`0.24`）；清晰双层重椽 | 柔和生起；**中冲舒翘**（`corner_zone=0.38`） | `1 : 2.8–3.2` |
| **`yuan`** | 元代减柱大木作（永乐宫） | `0.28–0.33` | 过渡举折（`0.095`） | 较深；露明粗壮梁架 | 稳健冲翘 | `1 : 3.2–3.8` |
| **`ming_qing_official`** | 明·清《工程做法则例》（故宫太和殿） | `0.33–0.42`（高峻威严） | **正统举架法**（`[0.50, 0.65, 0.75, 0.90]`） | 端庄收敛（`0.19`）；严整双层重椽 | 微弱生起；**短冲利落起翘**（老/仔角梁） | `1 : 4.5–5.5`（细密） |
| **`jiangnan_southern`** | 江南/苏式/闽粤发戗（园林/江南寺观） | `0.26–0.34`（轻盈清秀） | 柔和深折（`0.115`） | 中深轻薄；长飞椽（`2.5~3` 格） | 显著生起；**大冲高翘**（`corner_zone=0.44` 长弧发戗） | `1 : 4.0+` 或无斗拱 |
| **`vernacular_shanxi`** | 晋陕北方重楼/鼓楼（霍州鼓楼/飞云楼） | `0.31–0.38`（挺拔层叠） | 劲健举架（`[0.50, 0.65, 0.80, 0.95]`） | 深挑有力；双层重椽+琉璃剪边 | 中生起；**劲挺中冲高翘** | `1 : 3.0–3.8` |
| **`huizhou_minju`** | 徽派/江南民居硬山马头墙 | `0.25–0.30` | 平缓三步架（`[0.45, 0.55, 0.65]`） | 浅出檐（`0.14`）；**单层素木檐椽**（无飞子） | 无大飞角，重阶梯马头墙 | 极简雀替牛腿 |

---

## 三、中式古建四大硬核专精铁律（彻底根除 AI 通病！）

### 铁律 1 · 铺瓦真凹凸，严禁深浅混贴伪造空间光影！
- **致命错误**：在平铺的灰瓦或绿瓦面上，把高反差深色块与浅色块（如 `polished_blackstone` 混 `deepslate_tiles`，或 `dark_prismarine` 混亮色铜）放在**同一高度**交替排列或噪点乱撒，妄图靠斑马纹“假装”立体明暗与光影！
- **正统做法**：
  1. **瓦面本体材质必须统一**：同一屋面大瓦面的筒瓦与板瓦来自同一窑口/同一主材质族（如宋灰瓦统一用 `deepslate_tiles / deepslate_tile_stairs / deepslate_tile_slab`；明清黄瓦统一用 `yellow_terracotta / smooth_sandstone_*`；晋陕翡翠琉璃统一用 `waxed_oxidized_cut_copper_*`）；
  2. **靠真实 3D 几何高差造光影（`tile_mode="geometric_rib"`, `rib_relief=0.45`）**：让**筒瓦垄物理凸起比相邻板瓦沟高出 `+0.45~0.5` 格**！在引擎真实阳光与 AO 下，物理高差自然投射出笔直有序、随光照变化的真瓦垄阴影；
  3. **色彩对比只属于建筑结构边界**：例如宋式「青灰筒瓦 + 绿琉璃**剪边**」，绿色琉璃只铺在檐口外沿 `2~3` 格（`trim_border_width=2`）及正脊/垂脊/戗脊上，绝不可散乱渗进青灰大瓦面！

### 铁律 2 · 屋面五层严密叠压构造（严禁无视望板与椽子！）
- **致命错误**：屋顶只铺一层瓦片壳子（或者下面胡乱塞一团黑木块、只在最外檐点几个白块充数），仰视檐下根本看不到真正的椽子层次，剖面也看不到望板与檩条，甚至到处透天漏风！
- **正统五层叠压（自下而上，缺一不可）**：
  1. **`槫 / 檩` 与 `撩檐枋`**：**平行檐口**布设于各步架节点与出檐承重处；
  2. **`檐椽`（下层圆椽）**：**垂直檐口**（翼角呈扇形发散），按 `1 格实椽 + 1 格凹空椽碗` 留出真实节奏空当，顺坡挑出撩檐枋；
  3. **`飞椽 / 飞子`（上层方椽）+ `老角梁 / 仔角梁`**：官式及重楼大殿在檐椽之上再叠压一层向外多挑 `2~3` 格的方飞椽（形成仰视一眼可见的**双层重椽台阶**，飞椽间同样留真阴影空当！），四角沿 45° 对角线贯通粗壮**老角梁**与上翘**仔角梁**；
  4. **`望板`（连续不透明木板层）**：**严密满铺在椽子背面、瓦作之下**（竖向覆盖 `min_nb_y - 1 .. y_tile - 1`），既真实承托灰背瓦作，又保证 100% 零针孔漏风、零檐底穿帮；
  5. **`瓦作`**：3D 凹凸真瓦垄 + `0.18` 格活板门**瓦当** + 正脊/垂脊/戗脊/鸱吻。
- 直接调用 `ouranos_build_structure(kind="east_asian_roof", rafter_structure=true, double_rafter=true, watertight=true)` 即可一步原生生成上述完整五层结构！室内若做「彻上露明造」，传 `coffered_ceiling=false` 即可仰望完整檩条、檐椽与望板；做平棊/藻井殿堂则传 `coffered_ceiling=true`。

### 铁律 3 · 跨朝代 C² 顺滑飞檐（彻底告别“硬折角 / 翘纸片”）
- **致命错误**：只在直方矩形屋角最后几格生硬把方块向上掰高（无水平外延 `冲出`），或在 `ax = rx` 处出现明显的折线折痕（C⁰ 硬折角）。
- **正统做法**：
  - 屋面纵向用历史步架点（宋金举折 / 明清举架 / 自定义 `purlin_ratios`）的**单调三次 Hermite 样条**生成平滑凹弧；
  - 檐口横向先有全檐柔和**生起**（`shengqi`），进入翼角影响区（`corner_zone = 0.32~0.44`，而非仅最后 2 格！）后用 `C²` 连续曲线同步展开 **水平外扫 `冲出`（`wing_flare`）+ 沿戗脊顺滑衔接的 `起翘`（`wing_lift`）**，让垂脊 → 戗脊 → 仔角梁尖端连成一气呵成的书法弧线！

### 铁律 4 · 柱网单源真理与迭代清场（彻底告别柱网混乱与未删干净残柱！）
- **致命错误**：
  - 多次迭代修改开间或抱厦时，没有先删除旧柱身/旧柱础，导致厅内或檐廊残留半截断柱、偏轴杂柱；
  - 主殿外檐柱、金柱与抱厦柱各自写循环且不做距离去重，在咽喉处撞出间距 `<= 3` 格的尴尬双排挤柱；
  - 后期为了应付立面凹凸指标，在已有檐柱外面强行贴一层无结构的“假附柱/重柱”！
- **正统做法**：
  1. 动工前先确立**唯一柱网轴线清单** `x_axes × z_axes`（严格奇数开间，中轴绝不落柱堵门；减柱造用 `jianzhu_omit` 显式列出；四出抱厦共享同一套轴线）；
  2. 首选 **`ouranos_build_structure(kind="chinese_column_grid", clear_stale_columns=true, ...)`**：引擎自动清空旧柱残留、按 `min_spacing` 防撞去重、逐柱落覆盆石柱础、按朝代自动加角柱 `生起`，并自动贯通外周 `阑额/额枋` 与内槽 `大梁/顺梁`（绝不留悬空光杆柱！）；
  3. 严禁为凑凹凸感贴假重柱——立面节奏应靠真实的柱身卷刹、出跳斗拱、退进格扇门窗、槛墙裙板与台基须弥座获得！

---

## 四、Ouranos v1.0.10 速查工具配方

- **1. 规范奇数开间柱网（自动清场防重柱）**：
  `ouranos_build_structure(kind="chinese_column_grid", era_profile="song_jin", cx=0, cz=0, y_floor=6, col_height=12, bays_x=5, mingjian_w=10, cijian_w=8, shaojian_w=6, bays_z=3, bay_depth=8, clear_stale_columns=true, add_lintels=true)`
- **2. 跨朝代水密五层大屋顶（3D 真瓦垄 + 檩/檐椽/飞椽/望板 + C² 飞檐）**：
  `ouranos_build_structure(kind="east_asian_roof", era_profile="song_jin"|"tang_liao"|"ming_qing_official"|"jiangnan_southern"|"vernacular_shanxi"|"huizhou_minju", roof_style="xieshan"|"cruciform_xieshan"|"wudian"|"cuanjian"|"yingshan", palette_preset="song_grey_green_trim"|"tang_charcoal"|"ming_imperial_gold"|"shanxi_jade", tile_mode="geometric_rib", rib_pitch=2, rib_relief=0.45, trim_border_width=2, rafter_structure=true, double_rafter=true, watertight=true, trapdoor_wadang=true, coffered_ceiling=true)`
- **3. 中式专项构造体检（一键查四大通病 + 气密性）**：
  `ouranos_inspect_region(mode="audit_chinese", bounds=[x0, y0, z0, x1, y1, z1])`
- **4. 气密漏风复查与兜底补封**：
  `ouranos_inspect_region(mode="audit_enclosure")` + `ouranos_resolve_world(auto_seal_roof=true, auto_seal_seams=true)`
- **5. 45° 角楼、游廊放样与墙体水渍 AO**：
  - `ouranos_build_rotated(..., yaw=45.0, watertight=true)`、`ouranos_sculpt_curve(..., loft_bounds=[...])`；
  - `ouranos_replace_blocks(gradient_mode="vertical"|"baked_ao", exclude_gravity=true, mask={"include_blocks": ["minecraft:calcite", "minecraft:stone_bricks"]})` —— **仅对粉墙/石台基做风化水渍，切勿给屋面大瓦打深浅花斑！**

---

## 五、10 大中式古建 AI 致命反模式（严禁踩坑！）

1. **平瓦面深浅混贴伪造光影**：同一高度用黑白/深浅色块交错铺瓦冒充瓦垄——必须用同材质 `geometric_rib` 3D 物理高差 + 结构剪边！
2. **跳过望板与双层重椽**：屋顶只有单层瓦壳或黑坨坨背板、仰视看不到檐椽/飞椽/角梁节奏——必须五层严密叠压！
3. **死守单一朝代比例或折纸片飞檐**：唐殿做成清朝陡顶，或在矩形角上硬掰翘角无 `冲出`——必须按 `era_profile` 或自定义 `purlin_ratios` + C² 冲翘！
4. **柱网混乱、双排重柱与未删残柱**：迭代改稿没清旧柱、抱厦咽喉撞柱、为刷凹凸外贴假柱——必须单源轴线 + `clear_stale_columns=true` + `audit_chinese`！
5. **硬直 45° 等腰三角顶**：无举折凹曲、无出檐、无起翘。
6. **偶数开间与中柱堵门**：必须奇数开间（`3/5/7/9`），明间居中畅通。
7. **欧式石砖厚墙冒充中式木构**：中式“墙倒屋不塌”，承重靠木柱梁枋，墙体退进柱网。
8. **混淆中式牌坊与日式鸟居**：中式牌坊必具重檐楼顶、雕花额枋、抱鼓石与奇数门洞。
9. **屋檐下零斗拱、立柱直插平草地**：柱底必设柱础与须弥座台基，柱顶必承额枋/斗拱。
10. **煤渣实心圆丘假山与棋盘方池**：太湖石必求“瘦皱漏透”，理水必求曲岸借景框景。

---

## 六、4 步中式古建专精施工流与参考手册路由

1. **Step 1 · 定朝代法式、台基与规范柱网**：确定时代/地域 `era_profile`、双模式与配色 → 筑须弥座台基月台 → 调 `chinese_column_grid(clear_stale_columns=true)` 落规范奇数开间柱网、柱础与大梁 → **`vanilla` 审图核对柱网零冲突**。
2. **Step 2 · 斗拱出跳与五层水密大屋顶**：按时代斗拱柱高比砌额枋/斗拱 → 调 `east_asian_roof(era_profile=..., tile_mode="geometric_rib", rafter_structure=true, double_rafter=true, watertight=true)` → **拍远景轮廓 + 檐下仰视重椽望板特写**！
3. **Step 3 · 门窗隔扇、藻井室内与园林叠山理水**：退进柱网砌槛墙/隔扇/冰裂纹窗与月洞门（保 `0.6×1.8` 通行），叠太湖石、放样抄手游廊，仅对粉墙与台基做克制 `vertical`/`baked_ao` 水渍。
4. **Step 4 · `audit_chinese` 专项闸门与安全交付**：跑 `ouranos_inspect_region(mode="audit_chinese")` + `audit_interior` + `audit_floating` → 全部 `S/A` 零 error → `ouranos_resolve_world` → `ouranos_save_world` → 导出。

| 深度参考资料 | 查阅时机 | 文件路径 |
| :--- | :--- | :--- |
| **中式古建跨朝代法式、五层椽望与室内逐块精讲** | 查 7 大朝代比例、五层檩椽望板剖面、真 3D 瓦垄、须弥座、斗拱、牌坊与园林家具前 | [references/architecture-anatomy.md](./references/architecture-anatomy.md) |
| **Ouranos v1.0.10 中式专精实战配方与 Rhai 脚本** | 调用 `chinese_column_grid` / `east_asian_roof` / `audit_chinese` / `build_rotated` / `sculpt_curve` 前 | [references/ouranos-recipes.md](./references/ouranos-recipes.md) |
| **Python OVOX 高速建模库** | 编写大型中式宫城群落或程序化园林批处理脚本时直接 `import` | [scripts/ovox_studio.py](./scripts/ovox_studio.py) |
