---
name: ouranix_style_japanese
description: >-
  Standalone Ouranix Japanese traditional architecture specialization for Minecraft Java (1.20.1/1.21.1/1.21.11/26.3):
  Tenshukaku castles with parabolic ishigaki stone walls and chidori/karahafu gables, Shinto shrines with senbon torii and shimenawa,
  Kyoto machiya townhouses with mushiko-mado lattices, irimoya/kirizuma/yosemune roofs, engawa verandas, shoji interiors, karesansui Zen gardens,
  and programmable Rhai (`ouranix_eval_sculpt`) + `parametric_roof` recipes
  (日式古建、天守阁、石垣、神社鸟居、京都町家、枯山水、和风建筑).
---

# Ouranix Style · Japanese Architecture — 日式和风古建专精参考

面向 **Ouranix MCP** 的独立日式和风古建参考，覆盖 **天守阁、神社与千本鸟居、京都町家、数寄屋茶室与枯山水庭园** 的传统比例、色板、工具起点与和室营造。

---

## 一、边界与双模式说明

> **用户意图优先**：本 Skill 提供的是日式传统建筑比例、法式词汇与可选工具配方，不是强制规则。任何默认比例、配色或工具路线与用户明确要求冲突时，以用户要求为准（仅合法方块 ID、物理落地与按需扩展开关除外）。需要自定义入母屋/破风曲率或复杂石垣时，可直接用 `ouranix_eval_sculpt`（Rhai 镜像/曲线/旋转体/SDF）编写几何。

0. **真实参考与参数查询**：动工前如环境支持联网搜索，查阅目标日式建筑（天守阁、神社、京都町家、数寄屋茶室等）的真实照片与比例通常比套固定数值更准；不确定参数先调 `ouranix_discover_tools(tool, kind)`，主体建筑写入建议携带 `part_id`。
1. **双模式与按需扩展开关**：
   - **生存接地模式**（提生存/手撸/BOM/逐层说明书/Litematica 或未授权展示实体）：物理接地无误浮空、`replace_blocks` 传 `exclude_gravity=true`、默认不调用 `ouranix_spawn_display_entities`、保障缘侧/参道/和室 `0.6×1.8` 通行。
   - **色彩流艺术模式**（提色彩流/红枫/幽玄/展示实体/海报）：可叠加 CIELAB + `baked_ao`/`directional_light` 烘培光影、分层红枫枝垂樱，并在视觉焦点（注连绳纸垂/暖帘/神额/金鯱鉾）按 `tag` 点缀 `ouranix_spawn_display_entities`。
   - **四条系统安全红线（禁止 / MUST NOT）**：未获用户明确授权，**禁止**调用 `export_world(patch_world_dir=...)` 原地改存档、**禁止**放置自定义 `player_head` 或调用 `paint_resource_pack` / `paint_block_texture`、**禁止**在生存模式下调用 `ouranix_spawn_display_entities`；**禁止**模型自行审批 `appeal_audit`（须由用户在 Studio 签发 `approval_token`）。其余艺术表达 100% 自由发挥。
2. **版本方块差异与收口**：默认 `1.21.11`（兼容 `1.20.1 / 1.21.1 / 26.3`），树叶带 `persistent=true`，**禁止（MUST NOT）**臆造非法 ID（无 `polished_andesite_wall` / `smooth_stone_stairs` / `oak_wall` / `tatami_block` / `shoji_door` / `thatch_block` / `roof_tile`）：
   - `1.21.11 / 26.3`：`iron_chain`/`copper_chain`/`copper_lantern` + `pale_oak_*`/`tuff_bricks`/`resin_bricks`/`*_shelf`/`copper_bars`；
   - `1.21.1`：`chain`/`lantern` + `tuff_bricks`/`copper_bulb`/`copper_grate`/`short_grass`（`pale_oak`/`resin`/`*_shelf` 改 `birch_*`/`bricks`/`chiseled_bookshelf`）；
   - `1.20.1`：`chain`/`lantern`/`grass`（`tuff_bricks`→`stone_bricks`，`copper_bulb`→`ochre_froglight`）。
   - 分阶段拍 `capture_camera(quality="vanilla"|"cinematic")` 核查曲率与比例；用户要求停止或直接导出时立即 `resolve_world` → `save_world` 导出。

---

## 二、和风法式与尺度比例参考

| 建筑类型 | 常见结构比例与曲率 | 平面开间与层高 | 屋顶与破风 | 标志构件 |
| :--- | :--- | :--- | :--- | :--- |
| **天守阁** | 石垣:望楼 ≈ `1:1.7`；「扇の勾配」底 `~45°` 渐陡至 `75°~80°`；每重内收 `2~3` 格（`1.0→0.80→0.62→0.46`） | 3重5阶或5重6阶，层高 `5~6` 格 | 顶层大**入母屋**（`hip_and_gable`），腰檐嵌**千鸟破风**与**唐破风**（`ogee`） | 算木积转角、白漆喰墙、狭间、白灰瓦缝、金鯱鉾 |
| **神社与千本鸟居** | 鸟居 `笠木:岛木:贯:柱中距 = 1.45:1.32:1.22:1.0`，柱高 ≈ `1.2×` 柱距；千本鸟居距 `3` 格 | 阶梯参道，拜殿 `5~7` 间通透柱廊配赛钱箱 | **入母屋** / **流造** / **神明造**（千木/鲣木） | 微翘笠木、额束、注连绳纸垂、石灯笼 |
| **京都町家** | 「鳗鱼寝床」`面阔:进深 ≈ 1:2.5~3.5`（宽 `5~9`×深 `15~26`）；一楼高 `4`、二楼厨子二阶 `3~4` 格 | 临街连排，中段嵌袖珍**坪庭**采光 | 熏瓦**切妻（`gable`）**，一二楼间挑 `1~2` 格低矮**庇檐** | 出格子户、犬矢来、暖帘、厚泥**虫笼窗** |
| **数寄屋与枯山水** | 地板抬高 `1~2` 格、外挑 `2~3` 格悬空**缘侧**；榻榻米 `1畳≈1×2` 或 `2×4` 格 | 非对称 L 型，大面**障子**引枯山水入画 | 轻薄平远**寄栋（`hip`）**或入母屋，微翘克制 | 榻榻米、床の間挂轴、白砂耙纹、三尊石组、蹲踞 |

- **3 重天守标高参考（基座 `33×27`）**：`Y+0..11` 抛物石垣与算木积 → `Y+12..17` 一重白墙/狭间/千鸟破风 → `Y+18..22` 二重收分与唐破风玄关 → `Y+23..31` 三重望楼与入母屋顶+金鯱鉾。
- **中日风格区分要点**：日式传统屋顶偏平远、素净、低重心、克制微翘（`corner_lift ≈ 0.8~1.5`），通常不同于明清官式的高举折大翘角与浓彩重檐。
- **空间意境词汇**：侘寂（裸木土壁苔石）、缘侧（半室外廊台）、借景（引红枫竹林远山）、间（留白榻榻米与白砂）。

---

## 三、四大时代色板参考（Hex × MC 1.21.11）

- **1. 战国·江户白鹭天守**：本瓦 `["#21242B","#3A3F4B","#5B6270"]`（`deepslate_tile_stairs` + `polished_blackstone_slab` + `calcite`/`smooth_quartz_slab` 白灰缝 + `gold_block` 金鯱鉾）；白漆喰 `["#CBC8C0","#E4E1DA","#F3F1EC"]`（`diorite`→`calcite`→`white_concrete`/`white_wool`）；石垣 `["#4A4D4B","#6F726B","#95978E"]`（`tuff`/`andesite`/`cobblestone`/`mossy_cobblestone`）；窗格 `dark_oak_trapdoor`/`spruce_fence`。
- **2. 朱漆神社与千本鸟居**：青铜/桧皮顶 `["#254842","#467A6E","#6EA493"]`（`dark_prismarine`→`waxed_oxidized_cut_copper_stairs`→`prismarine_bricks`，桧皮用 `dark_oak_stairs`/`spruce_slab`）；朱漆 `["#6E1B16","#A62920","#D2452F"]`（`red_nether_bricks`→`red_terracotta`→`mangrove_planks`→`red_concrete`）；素桧 `stripped_birch_log`/`pale_oak_planks` + `hay_block`/`white_banner` 注连绳。
- **3. 京都町家与数寄屋茶室**：熏瓦 `["#262930","#424752","#666D79"]`（`deepslate_brick_stairs`/`tuff_brick_slab` + `spruce_slab` 庇檐）；烧杉 `["#2A231E","#4A3B31","#6F5848"]`（`dark_oak_planks`/`dark_oak_fence`/`spruce_trapdoor`）；聚乐壁 `["#7F6E59","#A9957A","#C7B496"]`（`mud_bricks`→`packed_mud`→`smooth_sandstone`）；榻榻米 `bamboo_mosaic`/`hay_block` + 障子 `white_stained_glass_pane`/`birch_trapdoor`。
- **4. 深秋红枫枯山水 / 幽玄神域**：暮紫瓦 `["#2B2742","#4A4066","#7C6A8C"]`（`deepslate_tiles`→`purple_terracotta`→`tuff_bricks`）；白砂 `["#B8B8B4","#D9D9D5","#EFEFED"]`（`gravel`/`diorite`/`calcite` 沟纹）+ `moss_block`；红枫 `["#7C1E1B","#C24322","#E8832A","#F3BE48"]`（`nether_wart_block`/`red_wool`/`orange_terracotta`/`resin_bricks`/`yellow_wool`）+ `copper_lantern`。

---

## 四、可选工具配方与常见走形提醒

**可选工具路径**（`eval_sculpt` Rhai 自由脚本与 `build_structure` 预设可自由混用）：
- **可编程雕刻（Rhai）**：抛物石垣、枯山水耙纹、自定义破风曲线与千本鸟居阵列均可用 `ouranix_eval_sculpt` 精确生成；大城下町可配 `scripts/ouranix_canvas.py`。
- **可选预设起点**：入母屋 `parametric_roof(roof_type="hip_and_gable", profile="concave", curvature=0.30, inflection=0.30, corner_lift=1.2, ridge_ratio=0.54, auto_subblocks=true)`；唐破风 `roof_type="gable", profile="ogee", curvature=0.55, inflection=0.50, corner_lift=0.5`；町家切妻 `curvature=0.22, corner_lift=0.4`；太鼓桥 `parametric_vault` / `build_rotated`；蛇行参道 `sculpt_curve(loft_bounds=...)`；表面风化 `replace_blocks(gradient_mode="baked_ao"|"directional_light", exclude_gravity=true)`。

**常见走形自查点**：天守基座做成垂直方盒而缺「扇の勾配」与算木积 ｜ 日式屋顶误用中式高举折大翘角 ｜ 鸟居漏额束/笠木微翘或混成中式牌坊 ｜ 町家过宽缺低矮厨子二阶与虫笼窗 ｜ 和室缺抬高缘侧、榻榻米、障子与床の間 ｜ 枯山水种满杂花失去白砂留白。

---

## 五、推荐 4 步施工流与参考手册路由

1. **Step 1 · 场址与石垣/参道**：定模式与色板 → 雕弧面石垣/阶梯参道/町家狭长地块 → 拍 `vanilla` 验曲率比例。
2. **Step 2 · 柱架缘侧与入母屋/破风**：架柱网与缘侧 → 用 `eval_sculpt` 或 `parametric_roof` 铺主顶嵌千鸟/唐破风与白灰脊 → 审图验收分韵律。
3. **Step 3 · 格子虫笼、和室与枯山水**：雕格子户/障子/虫笼窗、榻榻米/床の間/围炉里，铺白砂三尊石与红枫竹林 → 按需用 `replace_blocks(gradient_mode="baked_ao")` 扫檐影青苔。
4. **Step 4 · 终审交付**：按需添展示实体 → `vanilla` + `cinematic` + `audit_craft(physical_only=true)` 复核 → `resolve_world` → `save_world` 导出。

| 深度参考资料 | 查阅时机 | 路径 |
| :--- | :--- | :--- |
| **日式法式与和室逐块参考** | 查入母屋/唐破风/石垣算木积/鸟居/町家/枯山水/和室做法时 | [references/architecture-anatomy.md](./references/architecture-anatomy.md) |
| **Ouranix 可选配方与 Rhai 脚本** | 查参数起点及石垣/枯山水 Rhai 脚本时 | [references/ouranix-recipes.md](./references/ouranix-recipes.md) |
| **Python OVOX 高速建模库** | 建大型城郭天守群、千本鸟居山道或京都老街时 | [scripts/ouranix_canvas.py](./scripts/ouranix_canvas.py) |
