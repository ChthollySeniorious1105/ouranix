---
name: ouranix_style_steampunk_victorian
description: >-
  Standalone Ouranix architectural skill for Steampunk & Victorian Industrial Minecraft Java builds (1.20.1–26.3, default 1.21.11):
  oxidized copper-brass pipe networks, riveted steam boilers, clockwork gear facades, Victorian red-brick clocktowers,
  cast-iron glass conservatory domes, elevated steam viaducts, airship sky-docks, wind-swept steam plumes,
  and programmable Rhai (`ouranix_eval_sculpt`) + `parametric_roof`/`parametric_vault` recipes
  (蒸汽朋克、维多利亚工业、飞艇船坞、齿轮钟楼、铜管锅炉、铸铁温室、蒸汽高架桥).
---

# Ouranix Style · 蒸汽朋克与维多利亚工业建筑专精参考

面向 **Ouranix MCP** 的独立风格专精参考，覆盖维多利亚红砖钟楼、铸铁玻璃温室、铜管锅炉、立体齿轮立面、高架蒸汽桥与飞艇船坞。

---

## 一、边界与双模式说明

> **用户意图优先**：本 Skill 提供的是维多利亚工业与蒸汽朋克的比例、机械构件词典与可选工具起点，不是硬性审美规则。任何默认比例、配色或工具路线与用户明确要求冲突时，以用户要求为准（仅合法方块 ID、物理落地与按需扩展开关除外）。立体齿轮、飞艇气囊、定制管网与穹顶可直接用 `ouranix_eval_sculpt`（Rhai 旋转体/放样/曲线/SDF）编写。

0. **真实参考与参数查询**：动工前如环境支持联网搜索，查阅维多利亚车站、铸铁温室、工业钟楼、高架桥与蒸汽机械实景照片往往最直观；不确定参数先调 `ouranix_discover_tools(tool, kind)`，主体建筑写入建议携带 `part_id`。
1. **双模式与按需扩展开关**：
   - **生存接地模式**（提生存/手撸/BOM/逐层说明书/原存档写回或未授权特效）：蒸汽主管/高架桥/栈桥带真实承重柱墩与斜撑落地、`replace_blocks` 设 `exclude_gravity=true`、跑 `audit_interior` + `audit_floating` 验 `0.6×1.8` 走道旋梯、默认不调用 `ouranix_spawn_display_entities`。
   - **色彩流艺术模式**（提色彩流/渐变/烘培光影/展示微雕）：启用 CIELAB + `baked_ao`/`directional_light` 绘煤烟熏黑与红铜→铜绿氧化过渡、顺风蒸汽羽流与外悬铆钉，按 `tag` 点缀 `ouranix_spawn_display_entities`（黄铜钟针/细辐条/厂牌）。
   - **四条系统安全红线（禁止 / MUST NOT）**：未获用户明确授权，**禁止**调用 `export_world(patch_world_dir=...)` 原地改存档、**禁止**放置自定义 `player_head` 或调用 `paint_resource_pack` / `paint_block_texture`、**禁止**在生存模式下调用 `ouranix_spawn_display_entities`；**禁止**模型自行审批 `appeal_audit`（须由用户在 Studio 签发 `approval_token`）。其余艺术表达 100% 自由发挥。
2. **版本方块差异与收口**：默认 `1.21.11`（兼容 `1.20.1 / 1.21.1 / 26.3`），树叶带 `persistent=true`，**禁止（MUST NOT）**臆造非法 ID（无 `brass_block` / `polished_andesite_wall` / `smooth_stone_stairs` / `cut_copper_wall` / `brick_fence`）：
   - `1.21.11 / 26.3`：`iron_chain`/`copper_chain`/`copper_bars`、`copper_grate`/`copper_bulb`/`copper_lantern`/`copper_chest`、`resin_bricks`/`tuff_bricks`/`deepslate_tiles`；
   - `1.21.1`：`chain`/`iron_bars`、`copper_grate`/`copper_bulb`/`lantern`/`barrel`、`bricks`/`tuff_bricks`/`deepslate_tiles`；
   - `1.20.1`：`chain`/`iron_bars`、`cut_copper`/`ochre_froglight`/`lantern`/`barrel`、`bricks`/`stone_bricks`/`deepslate_tiles`。
   - 分阶段拍 `capture_camera(quality="vanilla"|"cinematic")` 审图纠偏；用户要求停止或直接导出时立即 `resolve_world` → `save_world` 导出。

---

## 二、建筑解剖与机械尺度参考

1. **三段式工业立面与 5 层景深**：重基座 : 铸铁拱廊主墙 : 氧化铜孟莎/玻璃穹顶 ≈ `1 : 1.4 : 1.1`；5 层景深由外至内为外露蒸汽主管/扶壁（`0`）→ 外挑天桥栏杆（`+1`）→ 红砖壁柱拱窗框（`+2`）→ 工业格子窗与铜格栅百叶（`+3`）→ 锅炉/齿轮内景（`+4`）。
2. **立体齿轮机械立面**：半径 `R = 5~14` 格，齿数 `N = 8~16`，齿深 `1.5~2.5` 格，轮厚 `2~3` 格；含凸出轴毂 + 镂空 `4/6/8` 辐条 + 外圈铆钉按钮；啮合双齿轮中心距 `≈ R1 + R2 + 1.2` 且错开半齿距。
3. **蒸汽管网与铆钉锅炉**：主干 `3×3` 切角管每 `4~6` 格套外凸 `polished_deepslate`/`chiseled_copper` 法兰环与 `grindstone`/`lever` 阀门，支管 `2×2`/`1×1` 末端接 `lightning_rod`/`copper_chain`；锅炉配铸铁鞍座、`polished_blackstone_button` 铆钉带与内凹 `iron_bars` 炉火窗。
4. **维多利亚红砖钟楼与铸铁温室**：钟楼高宽比 `3.5:1 ~ 4.5:1`，表盘占塔宽 `60~70%`，四角深板岩壁柱 + 孟莎铜顶避雷针；温室用 `polished_deepslate` + `iron_bars` 径向肋（距 `4~6` 格）嵌浅灰玻璃穹顶与抬高气楼。
5. **高空飞艇船坞与齐柏林飞艇**：经典流线气囊长径比约 `3:1`（如 `48×16×16`），每 `7~8` 格绕黄铜肋带，配十字尾翼与悬链吊舱；停泊塔高 `>= 36` 格，设双层外挑 `copper_grate` 栈桥与悬链锚索。

---

## 三、4 套时代色板参考（CIELAB Hex × MC 1.21.11）

1. **雾都红砖与氧化铜**：`["#2B262B","#6D3B32","#B86B43","#5A9E8F"]` — `deepslate_tiles`/`tuff_bricks` + `bricks`/`granite`/`resin_bricks`/`terracotta` + 四阶铜 `copper_block`→`oxidized_copper`/`prismarine_bricks` + `honeycomb_block`/`copper_bulb`/`ochre_froglight`。
2. **煤烟铸铁与琥珀炉火**：`["#1A1B20","#3F4147","#7D6A56","#F0A848"]` — `polished_blackstone_bricks`/`polished_deepslate`/`basalt` + `tuff_bricks`/`mud_bricks`/`gray_terracotta` + `blast_furnace`/`anvil`/`iron_bars`/`copper_grate` + `campfire[lit=true]`/`shroomlight`/`orange_stained_glass`。
3. **天空之城黄铜船坞**：`["#3E352F","#8E6F4E","#D6B06C","#ECE6D8"]` — `dark_oak_planks`/`stripped_spruce_log` + `honeycomb_block`/`gold_block`/`copper_block`/`yellow_terracotta` + `calcite`/`smooth_quartz`/`white_wool` + `cyan_stained_glass`/`copper_lantern`。
4. **维多利亚温室与蓝灰雾岚**：`["#262D38","#506473","#8BA8A8","#DDE8E4"]` — `polished_deepslate`/`deepslate_brick_wall` + `oxidized_cut_copper`/`warped_planks`/`cyan_terracotta` + `tinted_glass`/`light_gray_stained_glass`/`white_stained_glass` + `moss_block`/`azalea_leaves[persistent=true]`/`flowering_azalea_leaves[persistent=true]`。

---

## 四、可选工具路径与常见走形提醒

**可选工具路径**（`eval_sculpt` Rhai 自由脚本与 `build_structure` 预设可自由混用）：
- **可编程雕刻（Rhai）**：立体齿轮、3:1 流线飞艇气囊、铆钉锅炉与自定义拱肋可直接用 `ouranix_eval_sculpt` 编写；大型工业城配 `scripts/ouranix_canvas.py`。
- **可选预设起点**：孟莎铜顶 `parametric_roof(roof_type="mansard", profile="concave", roof="weathered_cut_copper", trim="polished_deepslate", auto_subblocks=true)`；温室穹顶/12 刻表盘 `parametric_vault(vault_type="dome"|"rose_tracery", sides=12)`；斜向高架桥/短舱 `build_rotated`；弯曲铜管/悬链锚索 `sculpt_curve(curve_type="catmull_rom"|"catenary")`；氧化烟熏涂装 `replace_blocks(gradient_mode="baked_ao", only_exposed=true)`。

**常见走形自查点**：纯铜方盒缺深色铸铁肋骨与天桥层次 ｜ 管道悬空缺法兰环与支架 ｜ 1 格薄纸片齿轮缺轮厚与辐条 ｜ 直筒方盒飞艇缺 3:1 流线与尾翼吊舱 ｜ 烟囱顶孤插两块蜘蛛网缺顺风渐散烟羽 ｜ 工业大厅内部空壳缺格栅天桥与锅炉暖火。

---

## 五、推荐 4 步建造流与参考手册路由

1. **Step 1 · 立体场址与重型基座**：拉出运河驳岸、鹅卵石街与高架 3 层高差，筑拱墩主梁 → 拍 `vanilla` 验体量。
2. **Step 2 · 砖铁主墙、孟莎顶与钟楼温室**：组合 `eval_sculpt` / `parametric_roof` / `parametric_vault` 搭厂房、钟楼与玻璃穹顶 → 截图验剪影。
3. **Step 3 · 管网、齿轮、锅炉与飞艇**：`sculpt_curve` 贯通管网、`eval_sculpt` 雕齿轮/锅炉/飞艇，叠加室内精装与顺风蒸汽羽流。
4. **Step 4 · 铜绿烟熏涂装与终审**：`replace_blocks(gradient_mode="baked_ao")` → `vanilla` + `cinematic`（生存跑 `audit_craft(physical_only=true)` / `audit_interior` / `audit_floating`）→ `resolve_world` → `save_world`。

| 主题 | 路径 | 核心内容 |
| :--- | :--- | :--- |
| **建筑解剖与室内精装** | [references/architecture-anatomy.md](./references/architecture-anatomy.md) | 孟莎顶、铸铁穹顶、四级管网、锅炉烟羽、立体齿轮、飞艇船坞与 1.21.11 室内 |
| **Ouranix 可选配方与 Rhai 脚本** | [references/ouranix-recipes.md](./references/ouranix-recipes.md) | 参数起点、3D 齿轮与齐柏林飞艇 Rhai 脚本及按需展示实体 |
| **高速 Python 体素库** | [scripts/ouranix_canvas.py](./scripts/ouranix_canvas.py) | 大型维多利亚工业城/船坞群的 `OuranixCanvas` 写入工具 |
