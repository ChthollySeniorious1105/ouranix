---
name: ouranos_style_gothic_medieval
description: >-
  Standalone Ouranos v1.0.0 Pro architectural specialization for Medieval European & Gothic Minecraft Java builds (1.20.1–26.3):
  Gothic cathedrals, Latin-cross plans, pointed lancet arches, flying buttresses, ribbed/fan vaults, rose window tracery, spires & pinnacles,
  half-timbered jettying houses, gable dormers, and stone fortress castles with battlements, machicolations & portcullis gates.
  Triggers: 中世纪欧式、哥特大教堂、尖券、飞扶壁、肋架拱顶、玫瑰窗、半木结构、悬挑二楼、中世纪城堡要塞、城堞吊闸.
---

# Ouranos Style · 中世纪欧式与哥特建筑专精 (`ouranos_style_gothic_medieval` · v1.0.0 Pro)

本技能为 **100% 独立可安装** 的 Ouranos v1.0.0 Pro 建筑专精包（无需预先安装任何其他技能），深度覆盖三大中世纪欧陆与哥特经典体系：
- **高哥特大教堂**：拉丁十字平面、陡峭尖券（Pointed Lancet）、双层飞扶壁（Flying Buttress）、肋架与扇形拱顶、深凹玫瑰窗花格、镂空尖塔与小尖饰（Pinnacles）；
- **中世纪欧式半木结构民居**：石砌底层、外凸 1 格木骨框架、逐层 1 格悬挑二楼（Jettying）与凸出山墙老虎窗（Gable Dormers）；
- **石砌要塞与山巅城堡**：斜坡护脚（Batter）、厚墙马道（Allure）、挑台落石孔（Machicolations）、城堞堞口（Crenellations）与双塔吊闸城门（Portcullis Gatehouse）。

---

## 一、独立运行铁律（Ouranos v1.0.0 Pro 双模式自适应）

1. **按用户意图自动切换施工模态（零强迫教条）**：
   - **写实生存接地模式**（用户提“生存/可手撸/BOM/逐层说明书/Litematica”或未显式开启创意微雕）：
     - 100% 采用真实重力落地方块，**严禁调用 `ouranos_spawn_display_entities`**；
     - 调用 `ouranos_replace_blocks` 时强制开启 `exclude_gravity=true`，杜绝沙砾/混凝土粉末塌方；
     - 保障真实 `0.6×1.8` 史蒂夫室内防碰头动线，并按需导出 `.litematic`、潜影盒 BOM 总账与乐高逐层建造说明书 `.html`。
   - **色彩流艺术表现模式**（用户提“色彩流/油画渐变/暗黑哥特氛围/创意微雕/展示向”）：
     - 全量启用 CIELAB 感知色号求解与 `gradient_mode="baked_ao"|"directional_light"` 绘画式暗角烘培；
     - 放开装饰向爬藤、垂苔、浮空枯枝叶与按钮铆钉肌理，并按语义 `tag` 适量添置 `ouranos_spawn_display_entities`（彩窗悬浮光环、斜挂酒馆铁牌、壁挂纹章）。
2. **「建一点、看一眼」双着色器实拍验收**：
   - 每完成地形底座、建筑骨架、屋顶拱顶或表面渐变阶段，立即调用 `ouranos_capture_camera(quality="vanilla")` 在无滤镜原版六向明暗下核验体积与对比度，再切 `quality="cinematic"` 验收光影氛围。
3. **MC 多版本与 100% 合法原版方块纪律**：
   - 支持 **`1.20.1 / 1.21.1 / 1.21.11 / 26.3`**（未指定默认 `1.21.11`）；全部树叶必设 `persistent=true`。
   - **严禁臆造原版不存在的方块**：无 `polished_andesite_wall`、`smooth_stone_stairs`、`oak_wall`、`marble_block`、`stained_glass_stairs`、`quartz_wall`。

| 目标 MC 版本 | 锁链 ID | 浅色木/灰泥替代 | 凝灰岩/树脂砖替代 | 矮草 ID |
| :--- | :--- | :--- | :--- | :--- |
| **`1.21.11 / 26.3`（默认）** | `iron_chain` / `copper_chain` | `pale_oak_*`、`calcite` | `tuff_bricks`、`resin_bricks` | `short_grass` |
| **`1.21.1`** | `chain` | `birch_*`、`diorite`、`calcite` | `tuff_bricks`、`bricks` | `short_grass` |
| **`1.20.1`** | `chain` | `birch_*`、`diorite`、`calcite` | `stone_bricks`、`bricks` | `grass` |

4. **双模式切换速查 & 安全落盘与 Stop Means Stop**：
   - **生存接地**：禁用展示实体、`exclude_gravity=true`、必跑 `audit_interior` + `audit_floating`、按需输出潜影盒 BOM 与乐高逐层说明书 `.html`。
   - **色彩艺术**：启用 CIELAB + `baked_ao`/`directional_light`、允许反重力悬垂藤叶与按 `tag` 管理的展示实体微雕。
   - 终审完毕依次调用 `ouranos_resolve_world` → `ouranos_save_world`；用户喊停（Stop Means Stop）立即收口导出。

---

## 二、正统建筑解剖与方块尺度比例（1 格 = 1 米）

### 1. 高哥特大教堂（High Gothic Cathedral）
- **拉丁十字平面比例**：中殿宽 `W_nave = 13–17` 格，单侧廊宽 `W_aisle = 6–8` 格（中殿 : 侧廊 ≈ `2 : 1`），开间进深 `Bay = 7–9` 格，耳堂（Transept）伸出 `10–14` 格，东端半圆形圣坛回廊（Apse + Ambulatory）。
- **立面三层经典高比**：**主拱廊（Arcade）: 暗楼拱廊（Triforium）: 高侧窗（Clerestory）≈ `4 : 2 : 3`**（室内中殿总净高 `28–42` 格）。
- **核心承重与采光特征**：
  - 全部主窗与拱门采用高耸**尖券（Pointed Lancet，高宽比 `1.8–2.4 : 1`）**；
  - 两侧外推 `7–10` 格立起 `3×3` 阶梯外墩，架设**双层凌空飞扶壁**斜抵中殿高侧窗墙肩，墩顶必立高 `6–9` 格尖顶**小尖饰（Pinnacle）**压重；
  - 室内覆盖四分/六分**肋架拱顶（Ribbed Vault）**或垂直哥特**扇形拱顶（Fan Vault）**；
  - 西立面双塔总高 `75–130+` 格，中央玫瑰窗后退 `2–3` 格隐藏在深阴影券套内。

### 2. 中世纪欧式半木结构民居（Medieval Half-Timbered House）
- **底层石基（Y+0..Y+4）**：厚重毛石/圆石墙角咬砌（Quoins），抗潮防撞；主门缩进 `1` 格。
- **悬挑二楼（Jettying，Y+5..Y+9）**：二层向街面与侧翼整体**外挑 `1` 格**，底部用倒置木楼梯 + 栅栏门作承重托梁（Corbel）；三层山墙可再外挑 `1` 格。
- **外凸木骨架 + 陡坡老虎窗**：承重原木柱梁置于 `d = +1`，灰泥抹灰芯墙退居 `d = 0`，窗框玻璃退居 `d = -1`；双坡屋顶坡度 `55°–65°`，长坡面破出**山墙老虎窗（Gable Dormer）**与贴山墙外挂石烟囱。

### 3. 石砌要塞与山巅城堡（Fortress Castle）
- **幕墙与马道（Curtain Wall & Allure）**：幕墙总厚 `4–5` 格（外皮 + 护脚斜坡 Batter + 顶宽 `2–3` 格巡逻马道）；防御圆塔/八角塔间距 `22–32` 格且凸出墙面 `4–6` 格。
- **堞口挑台与吊闸门楼**：墙顶外挑 `1` 格做间隔落石孔的**堞口挑台（Machicolations）**，其上排布宽 `2` 格实心**城堞（Merlons）**与宽 `1` 格**堞口（Embrasures）**；门楼高 `20–30` 格，宽 `5–7` 格尖拱门洞内嵌双道 `iron_bars` 悬降**吊闸（Portcullis）**与二层绞盘室。

---

## 三、四大时代情绪色板（CIELAB Hex × MC 1.21.11 实材）

> 零色彩禁令！以下 Hex 色标均可直接输入 `ouranos_replace_blocks(solve_palette_only=true, gradient_stops=[...])` 自动求解实时无断层色带。

| 时代与氛围流派 | CIELAB 渐变 Hex 色标（暗影 → 中调 → 高光） | MC 1.21.11 合法实材搭配 |
| :--- | :--- | :--- |
| **1. 法兰西高哥特石灰岩（沙特尔/巴黎圣母院）** | `["#4A4946", "#7A766E", "#ABA393", "#D8D2C5", "#EEEAE0"]` | 勒脚 `tuff_bricks` / `andesite` → 墙身 `stone_bricks` + `tuff` + `light_gray_terracotta` → 线脚 `smooth_sandstone` + `calcite`；屋顶 `deepslate_tiles` 配 `oxidized_cut_copper` 脊冠；彩窗 `blue`/`red`/`purple`/`yellow_stained_glass` |
| **2. 暗黑哥特黑曜大教堂（魂系/冷月尖塔）** | `["#14121A", "#2A2736", "#464253", "#6B6775", "#9B96A4"]` | 基座 `polished_blackstone_bricks` + `obsidian` → 主体 `deepslate_bricks` + `cobbled_deepslate` + `gray_terracotta` → 尖肋 `polished_deepslate_wall` + `tuff_brick_wall`；屋顶 `deepslate_tile_stairs` + `weathered_cut_copper_slab`；光源 `soul_lantern` |
| **3. 德意志巴伐利亚半木暖城（罗滕堡商街）** | `["#3B261A", "#78533B", "#C5B49A", "#E5D8C1", "#B24C37"]` | 石基 `cobblestone` + `stone_bricks` + `mossy_cobblestone`；外凸木构 `dark_oak_log` + `spruce_planks` + `spruce_trapdoor`；灰泥芯 `white_terracotta` + `calcite` + `packed_mud`；红瓦坡顶 `bricks` + `granite` + `terracotta` + `resin_brick_stairs` |
| **4. 诺曼/英格兰边塞湿冷石堡（高地要塞）** | `["#2F332E", "#525750", "#767B75", "#999D98", "#5E6D55"]` | 潮湿基脚 `mossy_stone_bricks` + `mossy_cobblestone` + `tuff` → 墙体 `stone_bricks` + `cracked_stone_bricks` + `andesite` + `stone`；城堞 `stone_brick_wall` + `andesite_wall`；箭楼屋顶 `dark_oak_stairs` / `spruce_stairs`；旗帜 `red_banner` / `blue_banner` |

---

## 四、Ouranos v1.0.0 MCP 工具速查配方

- **陡坡双坡顶 & 八角微凹尖塔**：`ouranos_build_structure(kind="parametric_roof", roof_type="gable"|"pyramid"|"hip_and_gable", profile="concave"|"linear", curvature=0.30, overhang=2, auto_subblocks=true)`
- **尖券肋架拱 / 扇形拱 / 玫瑰窗花格**：`ouranos_build_structure(kind="parametric_vault", vault_type="ribbed"|"fan"|"rose_tracery", arch_profile="pointed", sharpness=0.72, ...)`
- **塔楼与大厅室内楼板/柱网/旋转石梯**：`ouranos_build_structure(kind="interior_structure", bounds=[...], floor_height=6, bay_size=5, stair_type="spiral", ...)`
- **斜向城墙段 / 30° 转角半木屋 / 吊桥跨**：`ouranos_build_rotated(kind="pitched_hall"|"arch_wall"|"bridge_span"|"rotate_bounds", yaw=30, watertight=true, anti_alias=true)`
- **沿 3D 贝塞尔曲线放样飞扶壁石肋**：`ouranos_sculpt_curve(curve_type="bezier"|"catmull_rom", points=[...], loft_bounds=[...])`
- **CIELAB 色带求解与烘培 AO 压暗涂装**：`ouranos_replace_blocks(solve_palette_only=true, gradient_stops=[...], gradient_steps=6)` → `ouranos_replace_blocks(bounds=[...], gradient_stops=[...], gradient_mode="baked_ao", only_exposed=true, mask={...})`
- **自定义复杂结构**：`ouranos_eval_sculpt`（Rhai 批量雕飞扶壁小尖饰/堞口吊闸）或调用 `./scripts/ovox_studio.py` 分阶段 `flush`。

---

## 五、中世纪与哥特建筑 6 大 AI 致命反模式（严禁触发）

1. **高哥特教堂错用低矮罗马半圆拱**：哥特灵魂在尖锐升腾的**尖券（Pointed Arch）**，开窗与主拱高宽比须 `>= 1.8:1`，严禁在中殿塞平缓半圆洞。
2. **单材灰砖大光板盒（缺失扶壁与进深）**：连续外墙超 `7` 格不设外凸扶壁（`d=+1/+2`）、水平腰线与深凹窗洞（`d=-1/-2`），立体感瞬间塌陷成灰仓库。
3. **半木结构木梁与白墙齐平在同一平面**：承重木框架必须比灰泥芯墙**外凸 `1` 格**，且二楼必须具备 `1` 格悬挑（Jettying）与倒梯托梁，杜绝平面斑马贴纸墙。
4. **秃顶直筒光板圆塔 & 无堞口平墙顶**：城堡塔楼严禁圆柱直筒平切封顶！必做斜坡基脚 → 深凹箭窗 → 挑出 `1` 格堞口挑台（Machicolation）→ 错落城堞或凹面尖顶。
5. **空白大三角山墙与平贴墙面的“假玫瑰窗”**：山墙三角必设国王列柱拱廊与三联尖窗；玫瑰窗必须后退 `2` 格置于多层尖券阴影中并配高耸山花（Wimperg）。
6. **复制粘贴双胞胎民居 & 实心石墩丑地基**：中世纪老街每栋屋须错开屋脊方向、高度与材质；坡地城堡严禁向下浇筑实心光板大石墩，必用嵌入崖体或开放深拱券底层。

---

## 六、4 步建造工作流与参考手册路由

1. **Step 1 · 地势定锚与轴线骨架**：
   - 新建独立 `world_id` 并锁定目标 `mc_version`（预留尖塔高度 `max_y >= 511`）；
   - 用 `sculpt_terrain` / 崖脊造坡后，立起拉丁十字柱网、半木石基或锯齿折线城墙骨架，**立刻拍 `ouranos_capture_camera(quality="vanilla")` 验体量剪影**。
2. **Step 2 · 屋顶、拱顶与飞扶壁成骨**：
   - 组合 `parametric_roof`、`parametric_vault`、`ouranos_build_rotated` 与 Rhai `eval_sculpt` 完成陡坡尖顶、肋架/扇形拱、双层飞扶壁、深凹玫瑰窗与悬挑二楼；
   - **拍正交立面（`preset="ortho_elevations"`）与檐底（`preset="underside"`）验缝隙与坡度**。
3. **Step 3 · CIELAB 烘培上色、街景与室内精装**：
   - 用 `ouranos_replace_blocks(gradient_mode="baked_ao")` 画出檐下暗影与基脚潮湿青苔，杜绝单调灰墙；
   - 布置 `interior_structure`、礼拜长椅/管风琴/酒馆壁炉/绞盘室、蜿蜒碎石主道、市集布棚与攀墙藤蔓。
4. **Step 4 · 动线体检与双着色器终审交付**：
   - 生存向运行 `audit_interior` + `audit_floating`（确保 `0.6×1.8` 全房可达且无误悬空块），色彩向按需点缀展示实体微雕；
   - 交替实拍 `quality="vanilla"`（验真色）与 `quality="cinematic"`（验氛围），执行 `ouranos_resolve_world` → `ouranos_save_world` 导出交付。

| 阶段 | 何时阅读 | 手册 / 脚本路径 |
| :--- | :--- | :--- |
| **建筑解剖与室内精雕** | 拆解哥特尖券、飞扶壁、扇形拱、半木悬挑、城堡堞口与室内家具前（**必读**） | [references/architecture-anatomy.md](./references/architecture-anatomy.md) |
| **Ouranos 工具与 Rhai 配方** | 调用 `parametric_roof/vault`、斜转、CIELAB 涂装与飞扶壁/吊闸脚本前（**必读**） | [references/ouranos-recipes.md](./references/ouranos-recipes.md) |
| **Python 高速体素流** | 程序化生成大型中世纪错落城镇或多层递归哥特花格时 | [scripts/ovox_studio.py](./scripts/ovox_studio.py) |
