# 角色化色板库、多版本方块对照与看图清单

本手册整理 `PAL` 材质角色思路、多版本原版合法色板对照与常用看图检查视角，按项目题材灵活选用。

---

## 一、配色与构图实用建议

1. **明度分层与肌理过渡**：暗基座 → 主墙体 → 结构骨架 → 屋顶渐变的明度分工通常最稳妥；主墙既可保持干净纯色，也可按高度/受光做 3–5 阶柔和风化（需要大跨度色彩渐变与浮空植被时可切 `ouranix_architect_color`）。
2. **配色服从题材与光源统一**：按题材和用户指定选色，统一冷暖光源色温；多栋建筑同屏时可分配 2–3 组相邻色板家族与不同高度/屋顶形态，拉出街区节奏。
3. **开工前约定 `PAL` 角色表**：常用角色为 `base`（基座）、`wall`（主墙）、`frame`（骨架）、`roof_lo/mi/hi`（屋顶）、`accent`（少量点缀）、`light`（统一光源）。

---

## 二、多版本风格色板参考（`1.20.1` / `1.21.1` / `1.21.11` / `26.3`）

> **跨版本提示**：`tuff_bricks` 在 `1.21.1+` 原生可用，`1.20.1` 可改用 `stone_bricks` / `andesite` / `deepslate_bricks`；`1.21.11+` 的 `pale_oak_*` / `resin_bricks` / `*_shelf` / `iron_chain` 在低版本对应改用 `birch_*` / `bricks` / `chiseled_bookshelf` / `chain`。

| 建筑风格 | 基座 `base` | 主墙 `wall` | 骨架饰边 `frame/trim` | 屋顶参考 `roof_lo → mi → hi` | 照明与点缀 `light / accent` |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **西幻 / 欧陆山城** | `deepslate_bricks`, `tuff_bricks`, `cobblestone` | `stone_bricks` / `calcite` / `smooth_sandstone` | `dark_oak_log`, `spruce_log`, `smooth_stone` | 民居：`dark_oak_planks → bricks → terracotta`<br>王城/教堂：`deepslate_tiles → blue_terracotta → oxidized_copper` | `ochre_froglight`, `lantern`, `yellow_stained_glass`, `gold_block` |
| **暗黑哥特 / 古堡** | `blackstone`, `polished_deepslate`, `deepslate` | `deepslate_bricks` + 少量 `tuff_bricks` | `polished_blackstone_bricks`, `iron_bars`, `tuff` | `blackstone → deepslate_tiles → cyan_terracotta` | `soul_lantern` / 少量 `ochre_froglight`, `red_stained_glass` |
| **东方仙侠 / 唐宋巨构** | `stone_bricks`, `polished_andesite`, `tuff` | `calcite` / `white_terracotta` / `smooth_quartz` | `stripped_mangrove_log` / `crimson_planks`, `dark_oak_planks` | `deepslate_tiles → dark_prismarine → oxidized_copper`（或青黑瓦配金脊） | `lantern`, `ochre_froglight`, `cherry_leaves[persistent=true]` |
| **蒸汽朋克 / 工业港** | `deepslate_bricks`, `blackstone`, `bricks` | `mud_bricks` / `packed_mud` / `brown_terracotta` | `copper_block`, `exposed_copper`, `iron_block`, `dark_oak_log` | `deepslate_tiles → oxidized_copper → weathered_copper` | `shroomlight`, `orange_stained_glass`, `iron_bars` |
| **地中海 / 滨海阳光城** | `sandstone`, `stone_bricks`, `cobblestone` | `calcite` + 少量 `white_concrete` | `smooth_sandstone`, `stripped_oak_log` | `bricks → orange_terracotta → terracotta` 或 `light_blue_concrete` 圆顶 | `lantern`, `blue_stained_glass`, `azalea_leaves[persistent=true]` |
| **现代 / 生态科幻** | `polished_deepslate`, `smooth_stone` | `white_concrete` / `smooth_quartz` / `light_gray_concrete` | `gray_concrete`, `black_concrete`, `tinted_glass` | 绿植屋面 `moss_block` / 阶梯玻璃幕墙 | `sea_lantern`, `end_rod`, `pearlescent_froglight`, `cyan_stained_glass` |
| **赛博霓虹城寨** | `polished_deepslate`, `blackstone`, `deepslate_bricks` | `gray_concrete`, `cyan_terracotta`, `light_gray_terracotta`, `bricks` | `deepslate_brick_wall`, `iron_bars`, `exposed_copper`, `iron_trapdoor` | `exposed_copper_slab` / `deepslate_tile_slab` + 水箱/天线/停机坪 | 霓虹招牌：`cyan/magenta/red/orange_stained_glass` + `sea_lantern`/`froglight`/`end_rod` + 发光悬挂告示牌 |
| **圣洁高魔 / 精灵白城** | `quartz_bricks`, `polished_diorite` | `smooth_quartz` + 少量 `calcite` | `quartz_pillar`, `gold_block`, `prismarine_bricks` | `blue_concrete → light_blue_concrete` 或 `purple_concrete` | `sea_lantern`, `ochre_froglight`, `cyan_stained_glass` |

> **常用石墙风化示例**：`ouranix_replace_blocks(from="stone_bricks", to_palette=[{"block":"stone_bricks","weight":72},{"block":"cracked_stone_bricks","weight":14},{"block":"andesite","weight":9},{"block":"mossy_stone_bricks","weight":5}], only_exposed=true, noise_scale=0.14, preserve_properties=true)`。
>
> **模组与按需展示实体提示**：使用模组 `.jar` 时保持主结构 `80%–90%` 色调统一、用模组家具点亮室内与沿街橱窗更易协调；展示实体在生存模式默认关闭，仅在用户明确许可时按 `tag` 局部启用。

---

## 三、施工快检与终盘视觉复核清单

### A. 施工过程快检（`960×540`）
阶段完成后显式传入 `cam` + `look_at` 对准刚建区域拍 1–2 张快检（不传时会框住整个世界，局部容易太小），重点核对地基落脚、门窗比例、体量咬合与有无意外穿模；有偏差时直接 `ouranix_undo` 或局部修整。

### B. 终盘多时段复核参考（`1280×720`）

| 视角 | 关注要点 |
| :--- | :--- |
| **1. 高空 3/4 鸟瞰（`day`）** | 整体布局与水陆地形边界是否自然、有无浮空残块或干海床 |
| **2. 主全景海报（`day`）** | 主地标与天际线比例是否舒适、顶部是否留有合适天空余量 |
| **3. 主地标 3/4 特写（`sunset`）** | 材质层次、窗洞进深、屋檐收口与坡地接缝是否自然 |
| **4. 低视角街道/人视（`day`）** | 1.62m 视角下门路、桥墩、码头是否扎实落地、视廊是否通透 |
| **5. 室内 / `clip_y` 剖面图** | 室内空间是否打通、动线是否顺畅，配合 `audit_micro` / `audit_interior` 清理物理硬伤 |
| **6. 暮色/夜景（`twilight`）** | 窗光、路灯与水面反光层次是否通透不过曝也不过暗 |

- **尊重用户节奏**：用户要求停止迭代或直接导出时立即结束修改，执行 `resolve_world` → `save_world` → 导出交付，并如实汇报方块数、区块数、导出路径与 `/tp` 坐标书签。
