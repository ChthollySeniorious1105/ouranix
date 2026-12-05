---
name: ouranix_style_cyberpunk_scifi
description: >-
  Standalone Ouranix v1.0.0 Pro Minecraft Java skill specializing in Cyberpunk & Sci-Fi Megastructure architecture:
  3-tier vertical Megablocks, rain-slicked dark alleys, elevated monorails, cantilevered neon skybridges,
  brutalist corporate spires, industrial HVAC/pipe greebling, holographic Display Entity billboards, ribbed sci-fi domes,
  and landing pads (赛博朋克、科幻巨构、垂直都市、霓虹城寨、高架单轨、巨企摩天塔、星际基地、穹顶停机坪).
---

# Ouranix Style · Cyberpunk & Sci-Fi Megastructures — 赛博朋克与科幻巨构建筑专精 (v1.0.0 Pro)

本技能是 **100% 独立可安装**的 **Ouranix v1.0.0 Pro MCP** 风格专精技能，无需依赖任何其他技能即可直接指挥 **Minecraft Java `1.20.1 / 1.21.1 / 1.21.11 / 26.3` + Litematica v7（默认 `1.21.11`）** 下的赛博朋克垂直叠层都市、高密度 Megablock 城寨、巨企斜塔、高架单轨与星际穹顶停机坪建造。

---

## 一、独立运行规范与双模式自适应（Standalone Ouranix v1.0.0 Rules）

### 1. 双模式自动适配（按用户意图无缝切换）
- **写实生存接地模式（Survival-Faithful）**：
  - 触发信号：用户要求生存、可手撸建造、材料表 BOM、乐高逐层建造说明书或 Litematica 投影；
  - 物理约束：所有天桥、单轨与悬臂停机坪必配粗壮工业钢柱与斜撑桁架落地；`ouranix_replace_blocks` 传 `exclude_gravity=true`（禁用易塌方混凝土粉/沙砾）；
  - 展示实体红线：**默认禁用 `ouranix_spawn_display_entities`**，改用原版发光体 + 染色玻璃板 + 发光告示牌做霓虹招牌；
  - 交付增强：按需导出 **生存 BOM 潜影盒总账 + 乐高单文件逐层建造说明书 `.html` + Litematica v7 `.litematic`**。
- **色彩流艺术表现模式（Color-Artistry / Showcase）**：
  - 触发信号：用户追求夜景大片、霓虹油画渐变、全息广告或科幻概念展演；
  - 涂装与微雕：全面启用 **CIELAB 色号渐变求解 + `baked_ao` / `directional_light` 烘培光影**，并**主动调用 `ouranix_spawn_display_entities`** 打造巨幅双语悬浮全息霓虹灯牌、斜置全息光环、激光灯刃与漂浮徽标（按语义 `tag` 分组，支持随时 `clear` 迭代）。

### 2. 「建一点、看一眼」双时段渐进验收 + 版本与停机纪律
- **分阶段双渲染器审图**：每完成一阶体量（暗巷底座 / 单轨与天桥 / 主塔与穹顶 / Greebling 与霓虹）立即调用 `ouranix_capture_camera` + `read_file`：
  - 先拍 `quality="vanilla", time_of_day="day"` 客观校验暗工业体块明度层次、轮廓剪影与机械密度，防止夜景泛光掩盖白模空洞；
  - 再拍 `quality="cinematic", time_of_day="night"` 或 `"dusk"` 验收霓虹光瀑、雨夜积水反光与暗部负空间张力；查室内与天桥底用 `preset="interior_rooms"` / `"underside"` / `clip_y`。
- **MC 多版本精确适配与合法方块铁律**（未指定默认 `1.21.11`，树叶必设 `persistent=true`）：
  - `1.21.11`（默认）：`iron_chain`、`copper_chain`、`copper_bars`、`copper_lantern`、`tuff_bricks`、`copper_grate`、`copper_bulb[lit=true]`、`heavy_core`；
  - `1.21.1`：以 `chain` 替代 `iron_chain`，以 `iron_bars`/`lantern` 替代铜栏与铜灯；
  - `1.20.1`：以 `chain` + `polished_andesite`/`stone_bricks`/`ochre_froglight` 替代 `tuff_bricks`/`copper_grate`/`copper_bulb`；
  - **严禁臆造原版不存在的方块 ID**（绝不用 `steel_block`、`neon_block`、`concrete_stairs`、`smooth_stone_stairs`、`polished_andesite_wall`）。
- **收口与停机红线**：导出前必执行 `ouranix_resolve_world` → `ouranix_save_world`；**Stop Means Stop**——用户喊停或要求直接导出时立即收口交付。

---

## 二、赛博与科幻建筑解剖与体素比例铁律

### 1. 垂直三层叠层分区（3-Tier Megablock Zoning）
| 层级 | 标高区间（相对街面） | 空间骨架与构造重点 | 色彩与照明角色 |
| :--- | :--- | :--- | :--- |
| **L1 底层潮湿暗巷与排风管廊** | `Y+0 ~ Y+14` | 峡谷窄巷（宽高比 `1:3 ~ 1:5`，宽 `5–9` 格）、排水暗渠、双层玻璃反光积水路面、密布粗排风管、档口雨棚与蒸汽井盖 | 湿冷黑曜反光底色 + 局促暖橙/冷青近景店招点光 |
| **L2 中层霓虹天桥与高架单轨** | `Y+15 ~ Y+42` | 错层设备露台、双层斜拉跨街天桥、曲线高架单轨箱梁（断面 `5×4` 格）、密集外挑霓虹灯牌、高密度胶囊公寓立面 | **霓虹最高密度带**：纵横错落双语招牌 + 轨道导引光条 |
| **L3 上层巨企斜塔与星际停机坪** | `Y+43 ~ Y+120+` | 粗野阶梯退台塔身、`15°~22.5°` 斜切外骨骼翼楼、悬臂八角停机坪（直径 `19–31` 格）、双层肋拱星际穹顶与通讯针塔阵 | 克制冷白/青蓝轮廓洗墙光带 + 红白航空障碍信标 |

### 2. 核心视觉与比例数值锚点
- **暗部负空间 vs 霓虹预算（Dark-to-Neon Ratio）**：可见表皮 **70–75%** 须为低明度哑光工业肌理，**15–25%** 留作深炭黑凹槽/湿暗巷阴影负空间，**仅 10–15%** 集中爆发高饱和霓虹；高反差留黑是赛博夜景高级感的命门。
- **高密度 Greebling 节奏**：沿立面与设备夹层每 **`4–7` 格** 必植入机械微件（空调外机、散热鳍片、`copper_grate` 滤网、`iron_bars` 检修梯、`observer`/`blast_furnace`/`hopper`/`cauldron` 机箱、`iron_chain` 悬垂电缆束）。
- **4 层立面凹凸纵深**：`d=-1` 暗幕玻璃/散热深槽 → `d=0` 深板岩/凝灰岩/混凝土墙芯 → `d=+1` 外凸柱肋、排风管与空调机 → `d=+2` 外挑霓虹支架、猫道栏杆与垂直电缆。
- **星际穹顶与停机坪尺度**：肋拱穹顶高跨比 `0.45–0.65`（外骨骼主肋突出壳面 `1` 格）；停机坪外缘距相邻塔楼保留至少 `6` 格起降净空，边缘必布黑黄警示边纹与航空导向灯。

---

## 三、四大原生子风格与 CIELAB 渐变色板（零禁色原则）

全面拥抱高纯度撞色与跨材质色带（无任何色彩禁令），随时调用 `ouranix_replace_blocks(solve_palette_only=true, gradient_stops=...)` 实时求解平滑色阶：

1. **雨夜九龙霓虹城寨（Kowloon Neon Rain）**
   - `gradient_stops`: `["#0D1017", "#1F2633", "#364152", "#526072", "#00E5FF", "#FF2A85"]`
   - 工业暗基底：`black_concrete`、`deepslate_tiles`、`deepslate_bricks`、`polished_basalt`、`cyan_terracotta`、`tuff_bricks`
   - 玻璃与霓虹：`tinted_glass`、`black_stained_glass`、`copper_grate`、`iron_bars`、`sea_lantern`、`pearlescent_froglight`、`cyan_stained_glass_pane`、`magenta_stained_glass_pane`
2. **重工业废土巨构（Rust & Ochre Megablock）**
   - `gradient_stops`: `["#1A1615", "#3E2F2A", "#6F4632", "#A8633B", "#D98A42", "#F4C25B"]`
   - 锈蚀重工底：`polished_blackstone`、`deepslate_bricks`、`brown_terracotta`、`mud_bricks`、`exposed_cut_copper`、`cut_copper`、`resin_bricks`
   - 金属与余热光：`copper_grate`、`copper_chain`、`copper_bulb[lit=true]`、`ochre_froglight`、`shroomlight`、`orange_stained_glass`、`yellow_concrete`
3. **极地星际科研基地（Orbital Lunar White-Ops）**
   - `gradient_stops`: `["#1B2028", "#454E5B", "#8D96A3", "#CFD5DC", "#F0F2F5", "#5EEBFF"]`
   - 科研洁净壳：`gray_concrete`、`polished_deepslate`、`polished_andesite`、`light_gray_concrete`、`smooth_quartz`、`white_concrete`、`iron_block`
   - 幕墙与冷光：`tinted_glass`、`light_blue_stained_glass`、`sea_lantern`、`end_rod`、`lightning_rod`、`heavy_core`、`iron_trapdoor`
4. **幽匿暗网生态城（Bio-Sculk Abyssal Arcology）**
   - `gradient_stops`: `["#070D14", "#0E2530", "#134B54", "#1D7E7F", "#38B8A7", "#9BFCE8"]`
   - 幽深生态壳：`sculk`、`obsidian`、`dark_prismarine`、`warped_planks`、`oxidized_cut_copper`、`prismarine_bricks`
   - 网格与生物光：`oxidized_copper_grate`、`oxidized_copper_bulb[lit=true]`、`verdant_froglight`、`soul_lantern`、`cyan_stained_glass`、`sculk_vein`

---

## 四、Ouranix v1.0.0 核心工具速查配方

| 赛博/科幻构件 | 推荐 MCP 工具与关键参数 | 实战要点 |
| :--- | :--- | :--- |
| **立面油污/烘培阴影渐变** | `ouranix_replace_blocks(gradient_stops=..., gradient_mode="baked_ao"\|"vertical", only_exposed=true, mask={...})` | 檐底/暗巷自动压暗成油污阴角，上层棱角提亮 |
| **斜切巨企塔翼 / 跨街斜桥** | `ouranix_build_rotated(kind="hollow_box"\|"bridge_span", yaw=..., pitch=..., watertight=true, anti_alias=true)` | `15°~45°` 凌厉斜塔与跨街天桥水密无针孔 |
| **高架单轨 / 巨型电缆束** | `ouranix_sculpt_curve(curve_type="catmull_rom"\|"bezier", points=[...], loft_bounds=[...], slice_axis="auto", auto_resolve=true)` | 手雕 1 格厚轨道断面后沿 3D 样条一键放样 |
| **星际肋拱穹顶 / 巨构楼板** | `ouranix_build_structure(kind="parametric_vault"\|"interior_structure", ...)` | 精准生成无缝曲面肋穹与多层可通行楼板柱网 |
| **塔身散热槽 / 停机坪阵列** | `ouranix_eval_sculpt`（Rhai 实时雕刻）或 `OvoxCanvas` | 毫秒级雕出退台塔身、散热百叶与八角停机坪 |
| **巨幅全息灯牌 / 光环微雕** | `ouranix_spawn_display_entities`（`text_display` + `block_display` + `item_display`，艺术模式启用） | 悬浮双语霓虹巨牌、斜置全息星环、激光灯刃 |

---

## 五、6 大赛博/科幻 AI 建造反模式（严禁踩坑）

1. **绝不造“霓虹棋盘格发光大箱子”**：缺乏深炭灰承重骨骼、无底层排风管网与跨街连廊的彩色方盒不是赛博朋克，只是糖果积木。
2. **绝不让发光块铺满表面超过 20%**：霓虹泛滥会彻底抹平光影纵深；必须严守 70%+ 暗哑工业壳体与 15–25% 阴暗负空间衬托高纯光带。
3. **绝不造扁平单层摊大饼街区**：赛博都市灵魂是垂直叠层压迫感，必须同屏呈现 L1 湿暗巷、L2 跨街天桥/单轨与 L3 退台巨塔。
4. **绝不让单轨、天桥或停机坪无支撑浮空**：除非明确设计配反重力推进器的悬浮平台，否则必设粗壮 Y 型桥墩、斜撑钢架与拉索。
5. **绝不用纯光面黑色混凝土一糊到底**：大面积暗墙须用 `deepslate_tiles`/`polished_basalt`/`tuff_bricks` 混拼、设备凹槽与 Greebling 破面。
6. **绝不把所有霓虹招牌齐平嵌进墙面**：招牌必须用 `iron_bars`/`iron_chain` 外挑 `1–3` 格，横牌、竖牌与转角牌高低交错叠压才具真实感。

---

## 六、4 步专精建造工作流 & 参考手册路由

1. **Step 1 · 确立子风格色带与三层垂直标高**：
   - 选定 4 套子风格之一（或自定 Hex 色标），规划 L1 暗巷标高、L2 单轨/连廊动线与 L3 主塔/停机坪轮廓；
   - 新建独立 `world_id`（塔高超 180 格时提前在 `ouranix_new_world` 预留 `max_y=511`）。
2. **Step 2 · 搭建粗野巨构体块与高架动脉**：
   - 用 `ouranix_eval_sculpt` / `ouranix_build_rotated` / `ouranix_sculpt_curve(loft_bounds=...)` / `parametric_vault` 成型骨架与楼板；
   - **立刻拍 `quality="vanilla", time_of_day="day"` 检查体量层次、退台比例与负空间**。
3. **Step 3 · 立面深槽 Greebling、CIELAB 烘培涂装与室内**：
   - 安装空调外机/排风管/猫道/湿润反光街面与赛博室内；
   - 执行 `ouranix_replace_blocks(gradient_mode="baked_ao")` 烘培暗角油渍与风化色带。
4. **Step 4 · 霓虹招牌/全息展示实体点睛与双时段验收**：
   - 按生存或艺术模式布置霓虹灯带与 `ouranix_spawn_display_entities`；
   - 交替拍摄 `vanilla` + `cinematic (night/dusk)` 验收后 `ouranix_resolve_world` → `ouranix_save_world` 交付。

| 查阅场景 | 参考手册路径 |
| :--- | :--- |
| **三层巨构体量、立面 Greebling 逐格配方、湿润街景单轨、穹顶与赛博室内家具** | [references/architecture-anatomy.md](./references/architecture-anatomy.md) |
| **Ouranix v1.0.0 验证 JSON 配方、2 套 Rhai 程序化脚本与全息展示实体模板** | [references/ouranix-recipes.md](./references/ouranix-recipes.md) |
| **高速批量体素流式生成脚本库（大型赛博城区/密集管网推荐）** | [scripts/ovox_studio.py](./scripts/ovox_studio.py) |
