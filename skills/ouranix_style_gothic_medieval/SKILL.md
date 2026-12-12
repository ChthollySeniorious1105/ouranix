---
name: ouranix_style_gothic_medieval
description: >-
  Standalone Ouranix architectural specialization for Medieval European & Gothic Minecraft Java builds (1.20.1–26.3):
  Gothic cathedrals with Latin-cross plans, pointed lancet arches, flying buttresses, ribbed/fan vaults, rose window tracery & pinnacles,
  half-timbered jettying houses with gable dormers, stone fortress castles with battlements, machicolations & portcullis gates,
  and programmable Rhai (`ouranix_eval_sculpt`) + `parametric_roof`/`parametric_vault` recipes
  (中世纪欧式、哥特大教堂、尖券、飞扶壁、肋架拱顶、玫瑰窗、半木结构、悬挑二楼、中世纪城堡要塞、城堞吊闸).
---

# Ouranix Style · 中世纪欧式与哥特建筑专精参考

面向 **Ouranix MCP** 的独立风格专精参考，覆盖 **高哥特大教堂**（拉丁十字、尖券、双层飞扶壁、肋架/扇形拱顶、深凹玫瑰窗、镂空尖塔）、**中世纪半木结构民居**（石基、外凸木骨、悬挑二楼 Jettying、老虎窗）与 **石砌要塞城堡**（护脚斜坡 Batter、马道、堞口挑台、城堞与吊闸门楼）。

---

## 一、边界与双模式说明

> **用户意图优先**：本 Skill 提供的是哥特与中世纪建筑比例、构造词典与可选工具起点，不是硬性审美禁令。任何默认比例、配色或工具路径与用户明确要求冲突时，以用户要求为准（仅合法方块 ID、物理落地与按需扩展开关除外）。需要定制尖券、玫瑰窗、肋拱或城防结构时，可直接用 `ouranix_eval_sculpt`（Rhai 镜像/曲线/旋转体/SDF）自由编写几何。

0. **真实参考与参数查询**：动工前如环境支持联网搜索，查阅目标历史时期/地域（高哥特大教堂、德法半木街区、诺曼/中世纪城堡）的实景照片与立面比例通常更贴合题材；不确定参数先调 `ouranix_discover_tools(tool, kind)`，主体建筑写入建议携带 `part_id`。
1. **双模式与按需扩展开关**：
   - **生存接地模式**（提生存/手撸/BOM/逐层说明书/Litematica 或未授权特效）：真实重力方块、`replace_blocks` 传 `exclude_gravity=true`、默认不调用 `ouranix_spawn_display_entities`、用 `audit_interior` + `audit_floating` 保障 `0.6×1.8` 动线。
   - **色彩流艺术模式**（提色彩流/油画渐变/暗黑哥特/展示微雕）：启用 CIELAB + `baked_ao`/`directional_light`、爬藤垂苔与铆钉微雕，并按 `tag` 点缀 `ouranix_spawn_display_entities`（彩窗光环/酒馆铁牌/纹章）。
   - **四条系统安全红线（禁止 / MUST NOT）**：未获用户明确授权，**禁止**调用 `export_world(patch_world_dir=...)` 原地改存档、**禁止**放置自定义 `player_head` 或调用 `paint_resource_pack` / `paint_block_texture`、**禁止**在生存模式下调用 `ouranix_spawn_display_entities`；**禁止**模型自行审批 `appeal_audit`（须由用户在 Studio 签发 `approval_token`）。其余艺术表达 100% 自由发挥。
2. **版本方块差异与收口**：默认 `1.21.11`（兼容 `1.20.1 / 1.21.1 / 26.3`），树叶带 `persistent=true`，**禁止（MUST NOT）**臆造非法 ID（无 `polished_andesite_wall` / `smooth_stone_stairs` / `oak_wall` / `marble_block` / `stained_glass_stairs` / `quartz_wall`）：
   - `1.21.11 / 26.3`：`iron_chain`/`copper_chain`、`pale_oak_*`/`calcite`、`tuff_bricks`/`resin_bricks`、`short_grass`；
   - `1.21.1`：`chain`、`birch_*`/`diorite`/`calcite`、`tuff_bricks`/`bricks`、`short_grass`；
   - `1.20.1`：`chain`、`birch_*`/`diorite`/`calcite`、`stone_bricks`/`bricks`、`grass`。
   - 分阶段拍 `capture_camera(quality="vanilla"|"cinematic")` 审图纠偏；用户要求停止或直接导出时立即 `resolve_world` → `save_world` 导出。

---

## 二、建筑解剖与尺度比例参考（1 格 = 1 米）

1. **高哥特大教堂**：
   - 拉丁十字平面：中殿宽 `13–17` 格，单侧廊宽 `6–8` 格（中殿:侧廊 ≈ `2:1`），开间 `7–9` 格，耳堂伸出 `10–14` 格，东端半圆圣坛回廊（Apse + Ambulatory）。
   - 立面三层高比：主拱廊（Arcade）: 暗楼拱廊（Triforium）: 高侧窗（Clerestory）≈ `4:2:3`（中殿净高 `28–42` 格）。
   - 承重与采光：尖券窗高宽比约 `1.8–2.4:1`；外推 `7–10` 格立 `3×3` 阶梯外墩架双层飞扶壁，墩顶立 `6–9` 格小尖饰（Pinnacle）；室内四分/六分肋架拱或扇形拱；西立面双塔高 `75–130+` 格，玫瑰窗后退 `2–3` 格入深阴影券套。
2. **中世纪半木结构民居**：
   - 底层石基（`Y+0..4`）配墙角咬砌（Quoins）与缩进 `1` 格主门；
   - 悬挑二楼（Jettying，`Y+5..9`）向街外挑 `1` 格（底用倒梯 + 栅栏门托梁 Corbel），三层山墙可再挑 `1` 格；
   - 外凸木骨架（`d=+1`）+ 灰泥芯墙（`d=0`）+ 凹窗（`d=-1`）；陡坡顶 `55°–65°` 破山墙老虎窗与外挂石烟囱。
3. **石砌要塞与山巅城堡**：
   - 幕墙厚 `4–5` 格（护脚斜坡 Batter + 顶宽 `2–3` 格马道 Allure），圆/八角塔距 `22–32` 格且凸出 `4–6` 格；
   - 墙顶外挑 `1` 格做落石孔挑台（Machicolations）+ 宽 `2` 格实心城堞与宽 `1` 格堞口；门楼高 `20–30` 格，宽 `5–7` 格尖拱嵌双道 `iron_bars` 吊闸与二层绞盘室。

---

## 三、四大时代色板参考（CIELAB Hex × MC 1.21.11）

| 流派 | CIELAB Hex（暗 → 中 → 亮） | MC 1.21.11 合法实材 |
| :--- | :--- | :--- |
| **1. 法兰西高哥特石灰岩** | `["#4A4946","#7A766E","#ABA393","#D8D2C5","#EEEAE0"]` | 勒脚 `tuff_bricks`/`andesite` → 墙 `stone_bricks`/`tuff`/`light_gray_terracotta` → 线脚 `smooth_sandstone`/`calcite`；顶 `deepslate_tiles`+`oxidized_cut_copper` 脊冠；彩窗 `blue`/`red`/`purple`/`yellow_stained_glass` |
| **2. 暗黑哥特黑曜大教堂** | `["#14121A","#2A2736","#464253","#6B6775","#9B96A4"]` | 基座 `polished_blackstone_bricks`/`obsidian` → 主体 `deepslate_bricks`/`cobbled_deepslate`/`gray_terracotta` → 尖肋 `polished_deepslate_wall`/`tuff_brick_wall`；顶 `deepslate_tile_stairs`/`weathered_cut_copper_slab`；光源 `soul_lantern` |
| **3. 巴伐利亚半木暖城** | `["#3B261A","#78533B","#C5B49A","#E5D8C1","#B24C37"]` | 石基 `cobblestone`/`stone_bricks`/`mossy_cobblestone`；外凸木构 `dark_oak_log`/`spruce_planks`/`spruce_trapdoor`；灰泥 `white_terracotta`/`calcite`/`packed_mud`；红瓦顶 `bricks`/`granite`/`terracotta`/`resin_brick_stairs` |
| **4. 诺曼/英格兰湿冷石堡** | `["#2F332E","#525750","#767B75","#999D98","#5E6D55"]` | 潮湿基脚 `mossy_stone_bricks`/`mossy_cobblestone`/`tuff` → 墙 `stone_bricks`/`cracked_stone_bricks`/`andesite`/`stone`；城堞 `stone_brick_wall`/`andesite_wall`；顶 `dark_oak_stairs`/`spruce_stairs`；旗帜 `red_banner`/`blue_banner` |

---

## 四、可选工具路径与常见走形提醒

**可选工具路径**（`eval_sculpt` Rhai 自由脚本与 `build_structure` 预设可自由组合）：
- **可编程雕刻（Rhai）**：飞扶壁、小尖饰、玫瑰窗花格、堞口挑台与吊闸门楼均可直接用 `ouranix_eval_sculpt`（`mirror_x/z`、`bezier3`、`loft_y`、`sd_*`）编写；中世纪城镇群可配合 `scripts/ouranix_canvas.py`。
- **可选预设起点**：陡坡顶/八角尖塔 `parametric_roof(roof_type="gable"|"pyramid"|"hip_and_gable", profile="concave"|"linear", curvature=0.30, overhang=2, auto_subblocks=true)`；肋架拱/扇形拱/玫瑰窗 `parametric_vault(vault_type="ribbed"|"fan"|"rose_tracery", arch_profile="pointed", sharpness=0.72)`；旋梯楼板 `interior_structure(stair_type="spiral")`；斜向城墙/半木屋/吊桥 `build_rotated`；飞扶壁放样 `sculpt_curve(loft_bounds=...)`；烘培风化 `replace_blocks(gradient_mode="baked_ao", only_exposed=true)`。

**常见走形自查点**：高哥特误用矮胖半圆拱（尖券高宽比 `>= 1.8:1` 更挺拔）｜ 单材灰砖长墙缺扶壁与腰线 ｜ 半木屋木骨齐平无悬挑托梁 ｜ 圆塔直筒秃顶缺护脚斜坡与挑台城堞 ｜ 玫瑰窗平贴墙面缺退进阴影与山花 ｜ 陡坡城堡下糊实心光板石墩。

---

## 五、推荐 4 步建造流与参考手册路由

1. **Step 1 · 地势定锚与轴线骨架**：建独立 `world_id`（高尖塔预留 `max_y >= 511`）→ 造坡立拉丁十字柱网/石基/折线城墙 → 拍 `vanilla` 验体量剪影。
2. **Step 2 · 屋顶、拱顶与飞扶壁成骨**：组合 `eval_sculpt` / `parametric_roof` / `parametric_vault` / `build_rotated` → 拍 `preset="ortho_elevations"` 与 `preset="underside"` 验缝隙坡度。
3. **Step 3 · 烘培上色、街景与室内精装**：`replace_blocks(gradient_mode="baked_ao")` 扫檐影青苔 → `interior_structure`、长椅/管风琴/壁炉/绞盘室、碎石道与藤蔓。
4. **Step 4 · 终审交付**：生存跑 `audit_craft(physical_only=true)` / `audit_interior` / `audit_floating`，色彩按需加展示实体 → `vanilla` + `cinematic` → `resolve_world` → `save_world`。

| 主题 | 查阅时机 | 路径 |
| :--- | :--- | :--- |
| **建筑解剖与室内精雕** | 查哥特尖券、飞扶壁、扇形拱、半木悬挑、城堡堞口与室内配方时 | [references/architecture-anatomy.md](./references/architecture-anatomy.md) |
| **Ouranix 可选配方与 Rhai 脚本** | 查参数起点、斜转、涂装与飞扶壁/吊闸脚本时 | [references/ouranix-recipes.md](./references/ouranix-recipes.md) |
| **Python 高速体素流** | 程序化生成中世纪错落城镇或递归花格时 | [scripts/ouranix_canvas.py](./scripts/ouranix_canvas.py) |
