---
name: ouranix_style_gothic_medieval
description: >-
  Standalone Ouranix Pro architectural specialization for Medieval European & Gothic Minecraft Java builds (1.20.1–26.3):
  Gothic cathedrals with Latin-cross plans, pointed lancet arches, flying buttresses, ribbed/fan vaults, rose window tracery & pinnacles,
  half-timbered jettying houses with gable dormers, and stone fortress castles with battlements, machicolations & portcullis gates
  (中世纪欧式、哥特大教堂、尖券、飞扶壁、肋架拱顶、玫瑰窗、半木结构、悬挑二楼、中世纪城堡要塞、城堞吊闸).
---

# Ouranix Style · 中世纪欧式与哥特建筑专精

100% 独立的 **Ouranix Pro MCP** 风格专精技能，覆盖 **高哥特大教堂**（拉丁十字、尖券、双层飞扶壁、肋架/扇形拱顶、深凹玫瑰窗、镂空尖塔）、**中世纪半木结构民居**（石基、外凸木骨、逐层悬挑二楼 Jettying、老虎窗）与 **石砌要塞城堡**（护脚斜坡 Batter、马道、堞口挑台、城堞与吊闸门楼）。

---

## 一、独立运行铁律与双模式自适应

> **最高优先级硬性规定（用户要求绝对优先）**：当本 Skill 中的任何默认规范、风格比例、配色习惯或流程步骤与**用户的明确要求**发生冲突时，**一律以用户要求为准**——严禁用 Skill 中的建议否决或擅自改写用户的明确指令（仅系统安全与合法合规边界除外）。

0. **主动上网查真实资料、以实图定比例（不死套数值）**：动工前只要环境具备联网搜索/浏览能力，先多上网查阅目标历史时期/地域（高哥特大教堂、德法半木街区、诺曼/中世纪城堡等）的实景照片、立面测绘图与结构比例；下方尺寸与配方作为 MC 体素翻译参考而非死教条，应随真实参考与体量弹性调整；不确定参数先调 `ouranix_discover_tools(tool, kind)`，建筑写入必传 `part_id`。
1. **双模式自动切换**：
   - **生存接地模式**（提生存/手撸/BOM/逐层说明书/Litematica 或未授权特效）：真实重力方块、`replace_blocks` 强制 `exclude_gravity=true`、**禁用 `ouranix_spawn_display_entities`**、必跑 `audit_interior`+`audit_floating` 保 `0.6×1.8` 动线，按需交付 BOM + 逐层说明书 `.html` + `.litematic`。
   - **色彩流艺术模式**（提色彩流/油画渐变/暗黑哥特/展示微雕）：启用 CIELAB + `baked_ao`/`directional_light`、放开爬藤垂苔枯枝叶与铆钉微雕，按 `tag` 添置 `ouranix_spawn_display_entities`（彩窗光环/酒馆铁牌/纹章）。
   - **按需红线**：未获明确许可严禁放自定义头颅（`player_head`）或自绘材质包（`paint_resource_pack`）。
2. **渐进审图与版本纪律**：每完成底座、骨架、屋顶拱顶或渐变即拍 `capture_camera(quality="vanilla"|"cinematic")` 用 `read_file` 审图。默认 **`1.21.11`**（兼容 `1.20.1/1.21.1/26.3`），树叶必 `persistent=true`；**严禁臆造非法 ID**（无 `polished_andesite_wall`/`smooth_stone_stairs`/`oak_wall`/`marble_block`/`stained_glass_stairs`/`quartz_wall`）：
   - `1.21.11/26.3`：`iron_chain`/`copper_chain`、`pale_oak_*`/`calcite`、`tuff_bricks`/`resin_bricks`、`short_grass`；
   - `1.21.1`：`chain`、`birch_*`/`diorite`/`calcite`、`tuff_bricks`/`bricks`、`short_grass`；
   - `1.20.1`：`chain`、`birch_*`/`diorite`/`calcite`、`stone_bricks`/`bricks`、`grass`。
3. **收口与停机**：终审后 `ouranix_resolve_world` → `ouranix_save_world`；**Stop Means Stop**。

---

## 二、正统建筑解剖与尺度比例（1 格 = 1 米）

1. **高哥特大教堂**：
   - 拉丁十字平面：中殿宽 `13–17` 格，单侧廊宽 `6–8` 格（中殿:侧廊 ≈ `2:1`），开间 `7–9` 格，耳堂伸出 `10–14` 格，东端半圆圣坛回廊（Apse + Ambulatory）。
   - 立面三层高比：**主拱廊（Arcade）: 暗楼拱廊（Triforium）: 高侧窗（Clerestory）≈ `4:2:3`**（中殿净高 `28–42` 格）。
   - 承重与采光：尖券窗高宽比 `1.8–2.4:1`；外推 `7–10` 格立 `3×3` 阶梯外墩架双层飞扶壁，墩顶立 `6–9` 格小尖饰（Pinnacle）压重；室内四分/六分肋架拱或扇形拱；西立面双塔高 `75–130+` 格，玫瑰窗后退 `2–3` 格入深阴影券套。
2. **中世纪半木结构民居**：
   - 底层石基（`Y+0..4`）配墙角咬砌（Quoins）与缩进 `1` 格主门；
   - **悬挑二楼（Jettying，`Y+5..9`）** 向街外挑 `1` 格（底用倒梯+栅栏门托梁 Corbel），三层山墙可再挑 `1` 格；
   - 外凸木骨架（`d=+1`）+ 灰泥芯墙（`d=0`）+ 凹窗（`d=-1`）；陡坡顶 `55°–65°` 破山墙老虎窗（Gable Dormer）与外挂石烟囱。
3. **石砌要塞与山巅城堡**：
   - 幕墙厚 `4–5` 格（护脚斜坡 Batter + 顶宽 `2–3` 格马道 Allure），圆/八角塔距 `22–32` 格且凸出 `4–6` 格；
   - 墙顶外挑 `1` 格做落石孔挑台（Machicolations）+ 宽 `2` 格实心城堞与宽 `1` 格堞口；门楼高 `20–30` 格，宽 `5–7` 格尖拱嵌双道 `iron_bars` 吊闸与二层绞盘室。

---

## 三、四大时代情绪色板（CIELAB Hex × MC 1.21.11，零禁色）

| 流派 | CIELAB Hex（暗 → 中 → 亮） | MC 1.21.11 合法实材 |
| :--- | :--- | :--- |
| **1. 法兰西高哥特石灰岩** | `["#4A4946","#7A766E","#ABA393","#D8D2C5","#EEEAE0"]` | 勒脚 `tuff_bricks`/`andesite` → 墙 `stone_bricks`/`tuff`/`light_gray_terracotta` → 线脚 `smooth_sandstone`/`calcite`；顶 `deepslate_tiles`+`oxidized_cut_copper` 脊冠；彩窗 `blue`/`red`/`purple`/`yellow_stained_glass` |
| **2. 暗黑哥特黑曜大教堂** | `["#14121A","#2A2736","#464253","#6B6775","#9B96A4"]` | 基座 `polished_blackstone_bricks`/`obsidian` → 主体 `deepslate_bricks`/`cobbled_deepslate`/`gray_terracotta` → 尖肋 `polished_deepslate_wall`/`tuff_brick_wall`；顶 `deepslate_tile_stairs`/`weathered_cut_copper_slab`；光源 `soul_lantern` |
| **3. 巴伐利亚半木暖城** | `["#3B261A","#78533B","#C5B49A","#E5D8C1","#B24C37"]` | 石基 `cobblestone`/`stone_bricks`/`mossy_cobblestone`；外凸木构 `dark_oak_log`/`spruce_planks`/`spruce_trapdoor`；灰泥 `white_terracotta`/`calcite`/`packed_mud`；红瓦顶 `bricks`/`granite`/`terracotta`/`resin_brick_stairs` |
| **4. 诺曼/英格兰湿冷石堡** | `["#2F332E","#525750","#767B75","#999D98","#5E6D55"]` | 潮湿基脚 `mossy_stone_bricks`/`mossy_cobblestone`/`tuff` → 墙 `stone_bricks`/`cracked_stone_bricks`/`andesite`/`stone`；城堞 `stone_brick_wall`/`andesite_wall`；顶 `dark_oak_stairs`/`spruce_stairs`；旗帜 `red_banner`/`blue_banner` |

---

## 四、Ouranix 工具速查与 6 大反模式

**核心工具配方**：
- 陡坡双坡顶/八角尖塔：`build_structure(kind="parametric_roof", roof_type="gable"|"pyramid"|"hip_and_gable", profile="concave"|"linear", curvature=0.30, overhang=2, auto_subblocks=true)`；
- 肋架拱/扇形拱/玫瑰窗：`parametric_vault(vault_type="ribbed"|"fan"|"rose_tracery", arch_profile="pointed", sharpness=0.72)`；旋梯楼板：`interior_structure(floor_height=6, bay_size=5, stair_type="spiral")`；
- 斜向城墙/半木屋/吊桥：`build_rotated(yaw=30, watertight=true, anti_alias=true)`；飞扶壁石肋放样：`sculpt_curve(curve_type="bezier"|"catmull_rom", loft_bounds=[...])`；
- 烘培涂装与精雕：`replace_blocks(solve_palette_only=true)` → `gradient_mode="baked_ao", only_exposed=true`；小尖饰与堞口吊闸用 `eval_sculpt`（Rhai）或 `scripts/ouranix_canvas.py`。

**6 大致命反模式**：
1. ❌ 高哥特错用低矮半圆拱（尖券高宽比须 `>= 1.8:1`）；
2. ❌ 单材灰砖大光板盒（连续外墙超 `7` 格必设外凸扶壁、水平腰线与深凹窗）；
3. ❌ 半木结构木梁与白墙齐平（木骨架必外凸 `1` 格，二楼须悬挑 `1` 格配倒梯托梁）；
4. ❌ 秃顶直筒圆塔与无堞口平墙顶（必做护脚斜坡 → 箭窗 → 挑台落石孔 → 城堞或凹尖顶）；
5. ❌ 空白山墙与平贴假玫瑰窗（山墙设拱廊/三联尖窗；玫瑰窗后退 `2` 格配山花）；
6. ❌ 复制双胞胎民居与实心石墩丑地基（每栋错开屋脊方向与高度；坡地城堡嵌崖或开放拱券底层）。

---

## 五、4 步建造流与参考手册路由

1. **Step 1 · 地势定锚与轴线骨架**：建独立 `world_id`（预留尖塔 `max_y >= 511`）→ 造坡立拉丁十字柱网/石基/折线城墙 → 拍 `vanilla` 验体量剪影。
2. **Step 2 · 屋顶、拱顶与飞扶壁成骨**：`parametric_roof/vault` + `build_rotated` + `eval_sculpt` → 拍 `preset="ortho_elevations"` 与 `preset="underside"` 验缝隙坡度。
3. **Step 3 · 烘培上色、街景与室内精装**：`replace_blocks(gradient_mode="baked_ao")` 扫檐影青苔 → `interior_structure`、长椅/管风琴/壁炉/绞盘室、碎石道与藤蔓。
4. **Step 4 · 终审交付**：生存跑 `audit_interior`+`audit_floating`，色彩按需加展示实体 → `vanilla`+`cinematic` → `resolve_world` → `save_world`。

| 阶段 | 何时阅读 | 路径 |
| :--- | :--- | :--- |
| **建筑解剖与室内精雕** | 拆解哥特尖券、飞扶壁、扇形拱、半木悬挑、城堡堞口与室内前（**必读**） | [references/architecture-anatomy.md](./references/architecture-anatomy.md) |
| **Ouranix 工具与 Rhai 配方** | 调用参数化工具、斜转、涂装与飞扶壁/吊闸脚本前（**必读**） | [references/ouranix-recipes.md](./references/ouranix-recipes.md) |
| **Python 高速体素流** | 程序化生成中世纪错落城镇或递归哥特花格时 | [scripts/ouranix_canvas.py](./scripts/ouranix_canvas.py) |
