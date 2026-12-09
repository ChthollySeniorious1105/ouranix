---
name: ouranix_style_japanese
description: >-
  Standalone Ouranix Pro Japanese traditional architecture specialization for Minecraft Java (1.20.1/1.21.1/1.21.11/26.3):
  Tenshukaku castles with parabolic ishigaki stone walls and chidori/karahafu gables, Shinto shrines with senbon torii and shimenawa,
  Kyoto machiya townhouses with mushiko-mado lattices, irimoya/kirizuma/yosemune roofs, engawa verandas, shoji interiors, and karesansui Zen gardens
  (日式古建、天守阁、石垣、神社鸟居、京都町家、枯山水、和风建筑).
---

# Ouranix Style · Japanese Architecture — 日式和风古建专精

面向 **Ouranix Pro MCP** 的 100% 独立日式和风古建技能，覆盖 **天守阁、神社与千本鸟居、京都町家、数寄屋茶室与枯山水庭园** 的正统法式、色板、工具配方与和室营造。

---

## 一、独立施工铁律与双模式自适应

> **最高优先级硬性规定（用户要求绝对优先）**：当本 Skill 中的任何默认规范、法式比例、配色习惯或流程步骤与**用户的明确要求**发生冲突时，**一律以用户要求为准**——严禁用 Skill 中的建议否决或擅自改写用户的明确指令（仅系统安全与合法合规边界除外）。

0. **主动上网查真实资料、以实图定比例（不死套数值）**：动工前只要环境具备联网搜索/浏览能力，先多上网查阅目标日式流派/时代（天守阁、神社、京都町家、数寄屋茶室等）的真实照片、立面比例、屋面曲线与木构细节；下方尺度与配方作为 MC 体素翻译参考而非死教条，应随真实参考与实际跨度弹性调整；不确定参数先调 `ouranix_discover_tools(tool, kind)`，建筑写入必传 `part_id`。
1. **双模式自动切换**：
   - **生存接地模式**（提生存/手撸/BOM/逐层说明书/Litematica 或未授权展示实体）：物理接地无误浮空、`replace_blocks` 强制 `exclude_gravity=true`、**禁用 `ouranix_spawn_display_entities`**、保障缘侧/参道/和室 `0.6×1.8` 通行，按需交付 BOM + 逐层说明书 `.html` + `.litematic`。
   - **色彩流艺术模式**（提色彩流/红枫/幽玄/展示实体/海报）：启用 CIELAB + `baked_ao`/`directional_light` 烘培光影、允许丹枫枝垂樱与落叶微雕、在焦点（注连绳纸垂/暖帘/神额/金鯱鉾）按 `tag` 添置 `ouranix_spawn_display_entities`。
   - **按需红线**：未获明确许可严禁放自定义头颅（`player_head`）或自绘材质包（`paint_resource_pack`）。
2. **渐进审图与版本纪律**：每完成石垣、入母屋/破风、参道或枯山水即拍 `capture_camera(quality="vanilla"|"cinematic")` 用 `read_file` 审图。默认 **`1.21.11`**（兼容 `1.20.1/1.21.1/26.3`），树叶必 `persistent=true`；**严禁臆造非法 ID**（无 `polished_andesite_wall`/`smooth_stone_stairs`/`oak_wall`/`tatami_block`/`shoji_door`/`thatch_block`/`roof_tile`）：
   - `1.21.11/26.3`：`iron_chain`/`copper_chain`/`copper_lantern` + `pale_oak_*`/`tuff_bricks`/`resin_bricks`/`*_shelf`/`copper_bars`；
   - `1.21.1`：`chain`/`lantern` + `tuff_bricks`/`copper_bulb`/`copper_grate`/`short_grass`（`pale_oak`/`resin`/`*_shelf` 改 `birch_*`/`bricks`/`chiseled_bookshelf`）；
   - `1.20.1`：`chain`/`lantern`/`grass`（`tuff_bricks`→`stone_bricks`，`copper_bulb`→`ochre_froglight`）。
3. **收口与停机**：终审后 `ouranix_resolve_world` → `ouranix_save_world` 导出；**Stop Means Stop**。

---

## 二、和风法式解剖与尺度比例

| 建筑类型 | 核心结构比例与曲率 | 平面开间与层高 | 屋顶与破风 | 标志构件 |
| :--- | :--- | :--- | :--- | :--- |
| **天守阁** | 石垣:望楼 ≈ `1:1.7`；「扇の勾配」底 `~45°` 渐陡至 `75°~80°`；每重内收 `2~3` 格（`1.0→0.80→0.62→0.46`） | 3重5阶或5重6阶，层高 `5~6` 格 | 顶层大**入母屋**（`hip_and_gable`），腰檐嵌**千鸟破风**与**唐破风**（`ogee`） | 算木积转角、白漆喰墙、狭间、白灰瓦缝、金鯱鉾 |
| **神社与千本鸟居** | 鸟居 `笠木:岛木:贯:柱中距 = 1.45:1.32:1.22:1.0`，柱高 ≈ `1.2×` 柱距；千本鸟居距 `3` 格 | 阶梯参道，拜殿 `5~7` 间通透柱廊配赛钱箱 | **入母屋** / **流造** / **神明造**（千木/鲣木） | 微翘笠木、额束、注连绳纸垂、石灯笼 |
| **京都町家** | 「鳗鱼寝床」`面阔:进深 ≈ 1:2.5~3.5`（宽 `5~9`×深 `15~26`）；一楼高 `4`、二楼厨子二阶 `3~4` 格 | 临街连排，中段嵌袖珍**坪庭**采光 | 熏瓦**切妻（`gable`）**，一二楼间挑 `1~2` 格低矮**庇檐** | 出格子户、犬矢来、暖帘、厚泥**虫笼窗** |
| **数寄屋与枯山水** | 地板抬高 `1~2` 格、外挑 `2~3` 格悬空**缘侧**；榻榻米 `1畳≈1×2` 或 `2×4` 格 | 非对称 L 型，大面**障子**引枯山水入画 | 轻薄平远**寄栋（`hip`）**或入母屋，微翘克制 | 榻榻米、床の間挂轴、白砂耙纹、三尊石组、蹲踞 |

- **3 重天守标高锚点（基座 `33×27`）**：`Y+0..11` 抛物石垣与算木积 → `Y+12..17` 一重白墙/狭间/千鸟破风 → `Y+18..22` 二重收分与唐破风玄关 → `Y+23..31` 三重望楼与入母屋顶+金鯱鉾。
- **中日防串味**：日式屋顶重**平远、素净、低重心、克制微翘**（`corner_lift ≈ 0.8~1.5`），严禁照搬明清高举折大翘角与大红大金。
- **空间四法则**：**侘寂（Wabi-Sabi）** 裸木土壁苔石、**缘侧（Engawa）** 半室外灰空间、**借景（Shakkei）** 引红枫竹林远山、**间（Ma）** 留白榻榻米与白砂。

---

## 三、四大时代正统色板（Hex × MC 1.21.11，零禁色）

- **1. 战国·江户白鹭天守**：本瓦 `["#21242B","#3A3F4B","#5B6270"]`（`deepslate_tile_stairs` + `polished_blackstone_slab` + `calcite`/`smooth_quartz_slab` 白灰缝 + `gold_block` 金鯱鉾）；白漆喰 `["#CBC8C0","#E4E1DA","#F3F1EC"]`（`diorite`→`calcite`→`white_concrete`/`white_wool`）；石垣 `["#4A4D4B","#6F726B","#95978E"]`（`tuff`/`andesite`/`cobblestone`/`mossy_cobblestone`）；窗格 `dark_oak_trapdoor`/`spruce_fence`。
- **2. 朱漆神社与千本鸟居**：青铜/桧皮顶 `["#254842","#467A6E","#6EA493"]`（`dark_prismarine`→`waxed_oxidized_cut_copper_stairs`→`prismarine_bricks`，桧皮用 `dark_oak_stairs`/`spruce_slab`）；朱漆 `["#6E1B16","#A62920","#D2452F"]`（`red_nether_bricks`→`red_terracotta`→`mangrove_planks`→`red_concrete`）；素桧 `stripped_birch_log`/`pale_oak_planks` + `hay_block`/`white_banner` 注连绳。
- **3. 京都町家与数寄屋茶室**：熏瓦 `["#262930","#424752","#666D79"]`（`deepslate_brick_stairs`/`tuff_brick_slab` + `spruce_slab` 庇檐）；烧杉 `["#2A231E","#4A3B31","#6F5848"]`（`dark_oak_planks`/`dark_oak_fence`/`spruce_trapdoor`）；聚乐壁 `["#7F6E59","#A9957A","#C7B496"]`（`mud_bricks`→`packed_mud`→`smooth_sandstone`）；榻榻米 `bamboo_mosaic`/`hay_block` + 障子 `white_stained_glass_pane`/`birch_trapdoor`。
- **4. 深秋红枫枯山水 / 幽玄神域**：暮紫瓦 `["#2B2742","#4A4066","#7C6A8C"]`（`deepslate_tiles`→`purple_terracotta`→`tuff_bricks`）；白砂 `["#B8B8B4","#D9D9D5","#EFEFED"]`（`gravel`/`diorite`/`calcite` 沟纹）+ `moss_block`；红枫 `["#7C1E1B","#C24322","#E8832A","#F3BE48"]`（`nether_wart_block`/`red_wool`/`orange_terracotta`/`resin_bricks`/`yellow_wool`）+ `copper_lantern`。

---

## 四、Ouranix 速查配方与 6 大反模式

**核心工具配方**：
- 入母屋：`build_structure(kind="parametric_roof", footprint="rect", roof_type="hip_and_gable", profile="concave", curvature=0.30, inflection=0.30, corner_lift=1.2, ridge_ratio=0.54, auto_subblocks=true)`；唐破风 `roof_type="gable", profile="ogee", curvature=0.55, inflection=0.50, corner_lift=0.5`；町家切妻 `curvature=0.22, corner_lift=0.4`。
- 太鼓桥/柱网：`parametric_vault` + `interior_structure(floor_height=5, bay_size=4, stair_type="straight")`；斜向鸟居/桥：`build_rotated(yaw=30.0, watertight=true, anti_alias=true)`；蛇行参道/弧笠木：`sculpt_curve(curve_type="catmull_rom"|"bezier", loft_bounds=[...])`。
- 渐变与精雕：`replace_blocks(solve_palette_only=true, gradient_stops=[...], exclude_gravity=true)` + `gradient_mode="baked_ao"|"directional_light"`；抛物石垣与枯山水砂纹用 `eval_sculpt`（Rhai），大城下町配 `scripts/ouranix_canvas.py`。

**6 大致命反模式**：
1. ❌ 垂直方盒基座盖天守阁（必做抛物线「扇の勾配」+ 四角「算木积」）；
2. ❌ 日式屋顶做成中式高举折大翘角重彩大殿（翘角须克制 `1~1.5` 格）；
3. ❌ 鸟居混淆中式牌坊或漏额束与笠木微翘；
4. ❌ 町家建得宽矮像西式别墅（必窄宽深进、低厨子二阶 + 虫笼窗）；
5. ❌ 和室直铺圆石配欧式大壁炉（必抬高 `1~2` 格配悬空缘侧、榻榻米、障子与床の間）；
6. ❌ 枯山水铺满鲜花杂草（必保白砂耙纹与苍苔三尊石留白禅意）。

---

## 五、4 步施工流与参考手册路由

1. **Step 1 · 场址与石垣/参道**：定双模式与色板 → 雕弧面石垣/阶梯参道/町家狭长地块 → 拍 `vanilla` 验曲率比例。
2. **Step 2 · 柱架缘侧与入母屋/破风**：架柱网与缘侧 → `parametric_roof` 铺主顶嵌千鸟/唐破风与白灰脊 → 审图验收分韵律。
3. **Step 3 · 格子虫笼、和室与枯山水**：雕格子户/障子/虫笼窗、榻榻米/床の間/围炉里，铺白砂三尊石与红枫竹林 → `replace_blocks(gradient_mode="baked_ao")` 扫檐影青苔。
4. **Step 4 · 终审交付**：按需添展示实体 → `vanilla` + `cinematic` 终审 → `resolve_world` → `save_world` 导出。

| 深度参考资料 | 查阅时机 | 路径 |
| :--- | :--- | :--- |
| **日式法式与和室逐块精讲** | 细化入母屋/唐破风/石垣算木积/鸟居/町家/枯山水/和室前 | [references/architecture-anatomy.md](./references/architecture-anatomy.md) |
| **Ouranix 实战配方与 Rhai 脚本** | 调用参数化工具及石垣/枯山水 Rhai 脚本前 | [references/ouranix-recipes.md](./references/ouranix-recipes.md) |
| **Python OVOX 高速建模库** | 建大型城郭天守群、千本鸟居山道或京都老街时 | [scripts/ouranix_canvas.py](./scripts/ouranix_canvas.py) |
