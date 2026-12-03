---
name: ouranos_style_japanese
description: >-
  Standalone Ouranos v1.0.0 Pro Japanese traditional architecture specialization for Minecraft Java
  (1.20.1/1.21.1/1.21.11/26.3): Tenshukaku castles with flared parabolic ishigaki stone walls and chidori/karahafu
  gables, Shinto shrines with senbon torii and shimenawa, Kyoto machiya townhouses with lattice mushiko-mado,
  irimoya/kirizuma/yosemune roofs, engawa verandas, shoji interiors, and karesansui Zen gardens (日式古建、天守阁、石垣、神社鸟居、京都町家、枯山水、和风建筑).
---

# Ouranos Style · Japanese Architecture — 日式和风古建专精 (v1.0.0 Pro 独立版)

面向 **Ouranos v1.0.0 Pro MCP** 的 100% 独立日式和风古建体素建筑技能（无需安装任何其他前置技能），系统覆盖 **战国/江户天守阁、神道教神社与千本鸟居、京都町家街屋、数寄屋茶室与枯山水庭园** 的正统法式、色彩渐变、工具配方与和室营造。

---

## 一、独立施工铁律与双模式自适应（Ouranos v1.0.0）

1. **按用户意图自动切换双模式**：
   - **写实生存接地模式**（用户提“生存 / 可手撸 / 材料表 / 逐层说明书 / Litematica”或未授权展示实体）：
     - 石垣、鸟居、町家、枯池 100% 重力落地构筑，杜绝非意图浮空块；
     - 调用 `ouranos_replace_blocks` 时强制 `exclude_gravity=true`，避免砂砾/混凝土粉塌陷；
     - **严禁调用 `ouranos_spawn_display_entities`**，全部使用可手撸原版方块与方块实体；
     - 保障缘侧台阶、鸟居参道与和室门框满足 `0.6×1.8` 畅通步行；交付配套 **生存 BOM 潜影盒总账 + 乐高式逐层建造说明书 `.html` + Litematica v7 `.litematic`**。
   - **色彩流艺术表现模式**（用户提“色彩流 / 深秋红枫 / 幽玄神域 / 展示实体微雕 / 海报氛围”）：
     - 主动运用 **CIELAB 色号求解 + `baked_ao` / `directional_light` 烘培光影**，零禁色自由混色；
     - 允许层次丰富的丹枫绯金树冠、枝垂樱花瀑、浮空落叶与按钮/铁链微雕；
     - 在视觉焦点（拜殿注连绳纸垂、店铺暖帘、神额金匾、屋脊金鯱鉾）按需调用 `ouranos_spawn_display_entities`（统一 `tag` 管理）。
2. **「建一点、看一眼」渐进审图与原版验色**：
   - 严禁盲建整座天守阁或整条京都町家街后再首次看图！每完成弧面石垣、入母屋与破风叠层、鸟居参道或枯山水砂纹即调 `ouranos_capture_camera`（传明确 `cam` 与 `look_at`）并用 `read_file` 审图；
   - 交替使用 `quality="vanilla"`（核验白漆喰与墨本瓦素雅色阶）与 `quality="cinematic"`（验障子暖光与红枫氛围）。
3. **MC 多版本与严禁臆造方块纪律**：
   - 支持 `1.20.1` / `1.21.1` / `1.21.11` / `26.3`（未指定默认 **`1.21.11`**）。
   - **严禁臆造不存在的原版 ID**：全版本绝无 `polished_andesite_wall`、`smooth_stone_stairs`、`oak_wall`、`tatami_block`、`shoji_door`、`thatch_block` 或 `roof_tile`！树叶一律设 `persistent=true`。

| 目标版本 | 锁链 / 灯笼 | 新增特色和风建材 | 向下替代建议 |
| :--- | :--- | :--- | :--- |
| **`1.21.11` / `26.3`**（默认） | `iron_chain` / `copper_chain` / `copper_lantern` | `pale_oak_*`、`tuff_bricks`、`resin_bricks`、`*_shelf`、`copper_bars` | 优先全特性使用 |
| **`1.21.1`** | `chain` / `lantern` | `tuff_bricks`、`copper_bulb`、`copper_grate`、`short_grass` | 无 `pale_oak`/`resin`/`*_shelf`，改用 `birch_*`/`bricks`/`chiseled_bookshelf` |
| **`1.20.1`** | `chain` / `lantern` | 矮草为 `grass`（非 `short_grass`） | `tuff_bricks`→`stone_bricks`，`copper_bulb`→`ochre_froglight` |

4. **交付收尾与 Stop Means Stop**：
   - 终审后按序执行 `ouranos_resolve_world` → `ouranos_save_world` → 导出独立存档 / `.litematic` / `.schem` / 展厅 `.html`；
   - **Stop Means Stop**：用户要求停止检查、停止迭代或直接导出时立即收口交付。

---

## 二、日式和风建筑法式解剖与体素尺度比例

| 建筑类型 | 核心结构比例与收分曲率 | 平面开间进深与层高 | 屋顶与破风形制 | 必配标志构件 |
| :--- | :--- | :--- | :--- | :--- |
| **天守阁（城郭）** | 石垣 : 望楼本体 ≈ `1 : 1.7`；石垣呈「扇の勾配」（底坡 `~45°` 渐陡至顶 `75°~80°`）；重檐每层内收 `2~3` 格（`1.0 → 0.80 → 0.62 → 0.46`） | 矩形逐层收分（`3` 重 `5` 阶或 `5` 重 `6` 阶），层高 `5~6` 格 | 顶层大**入母屋**（`hip_and_gable`），腰檐错落嵌**千鸟破风**与**唐破风**（`ogee`） | 算木积转角、白漆喰墙、狭间箭孔、白灰瓦缝、金鯱鉾 |
| **神社与千本鸟居** | 鸟居比例 `笠木 : 岛木 : 贯 : 柱中距 = 1.45 : 1.32 : 1.22 : 1.0`，柱高 ≈ 柱中距 `1.2×`；千本鸟居中心距 `3` 格成朱廊 | 阶梯参道拾级而上，拜殿面阔 `5~7` 间、柱廊通透配赛钱箱 | **入母屋** / **流造**（长前坡罩阶梯） / **神明造**（素木切妻 + 千木/鲣木） | 笠木微翘、中央「额束」、**注连绳**与白纸垂、石灯笼 |
| **京都町家（街屋）** | 「鳗鱼寝床」`面阔 : 进深 ≈ 1 : 2.5~3.5`（宽 `5~9` × 深 `15~26` 格）；一楼净高 `4` 格，二楼低矮「厨子二阶」仅 `3~4` 格 | 临街连排紧贴，中段必嵌袖珍**坪庭**中庭枯景采光 | 熏瓦**切妻（`gable`）**双坡，一二楼间出挑 `1~2` 格低矮**庇檐** | 一楼出格子户、犬矢来、暖帘；二楼厚泥**虫笼窗** |
| **数寄屋茶室与枯山水** | 地板抬高 `1~2` 格，外挑 `2~3` 格悬空**缘侧**廊台配沓脱石；和室按榻榻米模数（`1 畳 ≈ 1×2` 或 `2×4` 格，6/8 叠厅） | 非对称 L 型布局，以大面推拉**障子**将白砂枯山水引入画框 | 轻薄平远**寄栋（`hip`）**或**入母屋**，翼角克制微翘 | 榻榻米、床の間凹龛挂轴、白砂耙纹、三尊石组、蹲踞 |

- **实战天守阁标高示例（3 重天守，基座 `33×27` 格）**：
  - `Y+0..+11` 抛物线「扇の勾配」石垣与算木积转角；`Y+12..+17` 一重白漆喰城垣、狭间与宽大入母屋下檐（正中嵌千鸟破风）；`Y+18..+22` 二重收分塔身配弓形唐破风玄关；`Y+23..+31` 三重望楼回廊与入母屋主顶 + 白灰正脊与金鯱鉾。
- **中日屋顶防串味铁律**：日式屋面强调**平远、素净、低重心、克制微翘**（`corner_lift ≈ 0.8~1.5` 格），绝不可照搬明清大殿夸张的高举折大翘角与满身大红大金。
- **和风空间美学四法则（造园与民居必循）**：
  - **侘寂（Wabi-Sabi）**：拥抱裸木、聚乐土壁、石垣青苔与克制做旧，不强求对称光滑；
  - **缘侧灰空间（Engawa）**：在深出檐与外挑木廊间制造半室内半室外过渡，连接障子与枯山水；
  - **借景（Shakkei）**：低矮土塀之外巧置红枫、竹林或远山天守阁作为枯山水的活背景；
  - **间（Ma 留白）**：和室家具极简克制，大面积留白榻榻米与白砂波纹让视线聚焦于床の間与三尊石。

---

## 三、四大时代正统色板（Hex 渐变色标 × MC 1.21.11 合法方块，零禁色）

> 零色彩禁令！所有 Hex 色标均可直接传入 `ouranos_replace_blocks(solve_palette_only=true, gradient_stops=[...])` 自动求解实时图集方块，或直接选用下列 MC `1.21.11` 合法方块组合：

- **1. 战国·江户白鹭天守阁（白漆喰 · 墨本瓦 · 扇形石垣）**
  - 本瓦屋顶：`["#21242B", "#3A3F4B", "#5B6270"]` → `deepslate_tile_stairs` + `polished_blackstone_slab`，屋脊嵌 `calcite` / `smooth_quartz_slab` 白灰缝与 `gold_block` 金鯱鉾；
  - 白漆喰与石垣：墙面 `["#CBC8C0", "#E4E1DA", "#F3F1EC"]`（`diorite` → `calcite` → `white_concrete` / `white_wool`）；石垣 `["#4A4D4B", "#6F726B", "#95978E"]`（`tuff` + `andesite` + `cobblestone` + 底部 `mossy_cobblestone`）；窗格 `dark_oak_trapdoor` / `spruce_fence`。
- **2. 朱漆神社与千本鸟居（朱丹 · 素桧 · 绿青铜瓦）**
  - 屋顶青铜/桧皮：`["#254842", "#467A6E", "#6EA493"]` → `dark_prismarine` → `waxed_oxidized_cut_copper_stairs` → `prismarine_bricks`（桧皮葺改用 `dark_oak_stairs` + `spruce_slab`）；
  - 朱漆与素木：鸟居与柱身 `["#6E1B16", "#A62920", "#D2452F"]`（`red_nether_bricks` → `red_terracotta` → `mangrove_planks` → `red_concrete`）；素桧拜殿 `stripped_birch_log` / `pale_oak_planks`；注连绳 `hay_block` + `white_banner` 纸垂 + `andesite_wall` 石灯笼。
- **3. 京都町家与数寄屋茶室（烧杉煤黑 · 聚乐土壁 · 枯竹榻榻米）**
  - 熏瓦屋顶：`["#262930", "#424752", "#666D79"]` → `deepslate_brick_stairs` + `tuff_brick_slab` 配 `spruce_slab` 低矮庇檐；
  - 木构与土壁：烧杉格子 `["#2A231E", "#4A3B31", "#6F5848"]`（`dark_oak_planks` / `dark_oak_fence` / `spruce_trapdoor`）；聚乐壁 `["#7F6E59", "#A9957A", "#C7B496"]`（`mud_bricks` → `packed_mud` → `smooth_sandstone`）；榻榻米 `bamboo_mosaic` / `hay_block` + 障子 `white_stained_glass_pane` + `birch_trapdoor`。
- **4. 深秋红枫枯山水 / 幽玄神域（丹枫绯金 · 白砂苍苔 · 暮紫影）**
  - 暮紫瓦顶与冷影：`["#2B2742", "#4A4066", "#7C6A8C"]` → `deepslate_tiles` → `purple_terracotta` → `tuff_bricks`；
  - 枯山水与丹枫：白砂耙纹 `["#B8B8B4", "#D9D9D5", "#EFEFED"]`（`gravel` / `diorite` / `calcite` 交替沟纹）+ `moss_block` 苍苔石组；红枫树冠 `["#7C1E1B", "#C24322", "#E8832A", "#F3BE48"]`（`nether_wart_block` / `red_wool` / `orange_terracotta` / `resin_bricks` / `yellow_wool`）+ `copper_lantern`。

---

## 四、Ouranos v1.0.0 速查工具配方

- **入母屋 / 切妻 / 寄栋与弓形唐破风**：
  - 主殿/天守入母屋：`ouranos_build_structure(kind="parametric_roof", footprint="rect", roof_type="hip_and_gable", profile="concave", curvature=0.30, inflection=0.30, corner_lift=1.2, ridge_ratio=0.54, auto_subblocks=true)`；
  - 玄关弓形唐破风：`roof_type="gable", profile="ogee", curvature=0.55, inflection=0.50, corner_lift=0.5`；町家切妻改 `curvature=0.22, corner_lift=0.4`。
- **太鼓桥拱跨与天守/町家木构**：
  - `ouranos_build_structure(kind="parametric_vault", ...)` 起高弧木/石拱桥；
  - `kind="interior_structure"`（`floor_height=5`, `bay_size=4`, `stair_type="straight"`, `floor`, `beam`, `column`, `column_base`, `light`）搭多层柱网。
- **斜向千本鸟居与朱红太鼓桥**：
  - `ouranos_build_rotated(kind="pitched_hall"|"bridge_span"|"rotate_bounds", yaw=30.0, watertight=true, anti_alias=true)`，保证斜角无破洞。
- **蛇行石阶参道与弧形笠木放样**：
  - 手雕 1 截石阶/鸟居截面后 `ouranos_sculpt_curve(curve_type="catmull_rom"|"bezier", points=[...], loft_bounds=[x0,y0,z0,x1,y1,z1], slice_axis="auto", auto_resolve=true)`。
- **CIELAB 色带求解 & 烘培 AO 做旧**：
  - 求解色带：`ouranos_replace_blocks(solve_palette_only=true, gradient_stops=[...], gradient_steps=6, exclude_gravity=true, max_roughness=0.26)`；
  - 实景涂装：`gradient_mode="baked_ao"|"directional_light"|"vertical"` + `only_exposed=true` + `mask={surface_filter, include_blocks, exclude_blocks}` 刷白漆喰檐影、石垣青苔与红枫受光。
- **程序化精雕、审图与成片城下町**：
  - 抛物线「扇の勾配」石垣与枯山水砂纹石庭用 `ouranos_eval_sculpt`（Rhai）；阶段验色用 `ouranos_capture_camera(quality="vanilla"|"cinematic")`；大型城下町或京都古街搭配 `scripts/ovox_studio.py` 分段 `flush`。

---

## 五、6 大日式和风 AI 致命反模式（严禁踩坑！）

1. **垂直方盒城墙底座盖天守阁**：正统日本城石垣必呈下缓上陡的**「扇の勾配」抛物弧面**，且四角必以长短石交错砌出**「算木积」**锐利棱线，严禁砌成直上直下欧式方基座！
2. **日式屋顶做成中式高翘重彩琉璃大殿**：日式古建崇尚素雅低平，除朱漆神社外以墨瓦白漆喰或烧杉素木为主，屋角起翘克制（`1~1.5` 格），严禁滥用中式高举折飞檐与满身大金大红。
3. **鸟居与中式牌坊混淆（或漏额束与笠木微翘）**：鸟居是极简双柱单跨门框（顶设微翘黑帽 `笠木+岛木`、下穿 `贯`、正中夹 `额束`），严禁加中式重檐琉璃瓦顶或四柱三楼额枋！
4. **町家建得又宽又高像西式联排别墅**：京都町家必窄面阔深进深（`5~9` × `15~26` 格），二楼「厨子二阶」低矮仅 `3~4` 格并设竖条厚泥**虫笼窗**，不可做成两层等高方盒子。
5. **和室直铺圆石地板配西式大壁炉**：和室地面必高出室外 `1~2` 格并外挑悬空**缘侧**廊台，室内以榻榻米模块配**障子**拉门与**床の間**凹龛，严禁安插欧式石壁炉。
6. **枯山水庭院种成鲜花草坪**：枯山水精髓在于白砂耙纹喻波、青苔三尊石组喻仙岛，辅以土塀低墙与单株红枫借景，严禁铺满杂草碎花破坏留白禅意。

---

## 六、4 步和风古建施工流与参考手册路由

1. **Step 1 · 场域定型与地基石垣**：确认双模式（生存接地 vs 色彩艺术）、时代色板与地势高差 → 雕「扇の勾配」弧面石垣 / 神社阶梯参道 / 町家狭长街块 → **`ouranos_capture_camera(quality="vanilla")` 核验曲率与比例**。
2. **Step 2 · 柱架缘侧与入母屋/破风屋顶**：架立柱网与悬空缘侧 → 用 `parametric_roof` 铺入母屋/切妻屋面并穿插千鸟破风、唐破风与白灰脊线（或排布千本鸟居）→ **审图核验收分与屋檐平远韵律**。
3. **Step 3 · 格子虫笼、和室榻榻米与枯山水造景**：精雕格子户/障子/虫笼窗与和室榻榻米/床の間/围炉里（保障 `0.6×1.8` 通行），铺白砂波纹枯山水、叠三尊石组、置石灯笼与红枫竹林 → 用 `ouranos_replace_blocks(gradient_mode="baked_ao")` 扫出檐影与石垣青苔。
4. **Step 4 · 双模式验图与安全交付**：按需添创意 `ouranos_spawn_display_entities`（神额/暖帘/纸垂），拍 `vanilla` + `cinematic` 终审 → `ouranos_resolve_world` → `ouranos_save_world` → 导出存档 / `.litematic` / 生存 BOM 与逐层说明书。

| 深度参考资料 | 查阅时机 | 文件路径 |
| :--- | :--- | :--- |
| **日式古建法式与和室逐块精讲** | 细化入母屋/唐破风/千鸟破风、扇形石垣与算木积、明神鸟居、町家格子虫笼窗、枯山水与榻榻米床の間前 | [references/architecture-anatomy.md](./references/architecture-anatomy.md) |
| **Ouranos v1.0.0 实战配方与 Rhai 脚本** | 调用 `parametric_roof` / `interior_structure` / `build_rotated` / `sculpt_curve` / `replace_blocks` 及石垣与枯山水 Rhai 脚本前 | [references/ouranos-recipes.md](./references/ouranos-recipes.md) |
| **Python OVOX 高速建模库** | 编写大型城郭天守群、绵延千本鸟居山道或整条京都町家老街脚本时直接 `import` | [scripts/ovox_studio.py](./scripts/ovox_studio.py) |
