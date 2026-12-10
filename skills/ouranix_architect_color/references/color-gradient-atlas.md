# 色彩优先取色与多段渐变图谱（Color-First Gradient Atlas）

> **核心原则**：本表仅作为 **Hex / 明度 / 色相跨材质取色速查表**，**绝不是限制清单**！Minecraft 的全部 1,000+ 方块（含陶瓦、带釉陶瓦、混凝土、混凝土粉末、羊毛、去皮原木、珊瑚块、铜块各氧化态、海晶石、凝灰岩、深板岩、方解石、紫珀、紫水晶、菌岩、蛙明灯、矿石、制图台/锻造台/高炉/木桶肌理、海绵、幽匿块、树脂砖、苍白橡木等）皆可按**真实视觉 RGB 色值与颗粒感**自由混编。

---

## 一、告别“按 MC 标签配材”，学会按「色彩三要素」选方块

| 传统按类别选块 | 按目标 Hex/明度跨类别选块 |
| :--- | :--- |
| 只用石砖/木板砌墙 | 明度接近时，可将 `white_wool` + `calcite` + `diorite` + `pale_oak_planks` + `smooth_quartz` 混入同一面浅色粉刷墙 |
| 排除紫/粉/青等色系 | 按明度选用极暗的 `purple_terracotta` / `blue_terracotta` / `cyan_terracotta` 做冷调阴影底色，与暖石形成冷暖对比 |
| 屋顶全铺单一深板岩瓦 | 用 5~6 阶明度或邻近色相渐变铺屋顶（檐口深紫灰 → 主坡蓝灰/铜绿 → 脊线青白），在原版着色下也有明暗层次 |

---

## 二、常见色相连续明度色带示例（暗 → 中 → 亮，跨材质混编）

以下色带展示如何**跨石材、陶瓦、混凝土粉末、羊毛、原木、铜、珊瑚、菌岩**拼出连续明度渐变（可按体量任选其中 4~7 阶连续过渡）：

### 1. 冷炭黑 → 蓝灰 → 银白（阴影结构 / 雾气石墙 / 现代冷调）
`black_concrete` → `obsidian` / `black_wool` → `deepslate_tiles` / `polished_blackstone` → `deepslate_bricks` / `gray_terracotta` → `basalt` / `cyan_terracotta` → `tuff` / `gray_concrete_powder` → `andesite` / `stone` → `light_gray_concrete_powder` / `clay` → `diorite` / `light_gray_wool` → `calcite` / `smooth_quartz` → `white_concrete_powder` / `snow_block`

### 2. 深褐木/泥 → 暖灰褐 → 奶油象牙（暖石墙 / 古旧灰泥 / 阳光砂岩）
`dark_oak_log` / `brown_terracotta` → `mud_bricks` / `packed_mud` → `brown_mushroom_block` / `stripped_spruce_log` → `dripstone_block` / `light_gray_terracotta` → `stripped_oak_log` / `oak_planks` → `smooth_sandstone` / `stripped_birch_log` → `sand` / `birch_planks` → `bone_block` / `end_stone` → `white_terracotta` / `calcite` → `ochre_froglight` / `pearlescent_froglight`

### 3. 深绛紫 → 紫陶 → 薰衣草 → 浅紫白（紫色系 / 暮色阴影 / 奇幻宫殿）
`obsidian` / `crying_obsidian` → `black_terracotta` / `blue_terracotta` → `purple_terracotta` / `purple_concrete` → `amethyst_block` / `purple_wool` → `magenta_terracotta` / `stripped_crimson_hyphae` → `purpur_block` / `magenta_concrete_powder` → `pink_terracotta` / `pink_concrete_powder` → `cherry_planks` / `white_terracotta` → `pearlescent_froglight`

### 4. 深酒红 → 陶土赤褐 → 赭橙 → 蜜金（赤陶瓦 / 秋景 / 暖砖墙 / 暖色调）
`nether_bricks` / `red_nether_bricks` → `red_terracotta` / `mangrove_planks` → `bricks` / `granite` → `terracotta` / `polished_granite` → `resin_bricks` / `copper_block` → `orange_terracotta` / `acacia_planks` → `orange_concrete_powder` / `red_sandstone` → `yellow_terracotta` / `honeycomb_block` → `yellow_concrete_powder` → `gold_block` / `ochre_froglight`

### 5. 深松针 → 苔藓橄榄 → 嫩草青柠（绘画式植被 / 绿荫屋顶 / 森林建筑）
`green_terracotta` / `spruce_leaves` → `dark_prismarine` / `green_concrete` → `green_wool` / `green_concrete_powder` → `moss_block` / `azalea_leaves` → `lime_terracotta` / `melon` → `lime_concrete_powder` / `lime_wool` → `verdant_froglight`

### 6. 深海蓝 → 氧化铜青绿 → 冰青（穹顶 / 铜瓦 / 水景 / 高冷亮色）
`blue_concrete` / `dark_prismarine` → `warped_nylium` / `cyan_concrete` → `warped_planks` / `oxidized_copper` → `prismarine_bricks` / `weathered_copper` → `cyan_concrete_powder` / `cyan_wool` → `exposed_copper` / `light_blue_terracotta` → `light_blue_concrete_powder` / `packed_ice` → `blue_ice` / `sea_lantern`

### 7. 低饱和主调与明度跨度控制（避免多色杂乱）
保持 **60-30-10 面积预算 + 色相跨度 `ΔHue ≤ 50°` + 明度跨度 `ΔL* = 40~65`**：
- **避免反模式**：
  - ❌ 在同一面墙或同一屋顶上把 `blue_concrete` + `red_terracotta` + `gold_block` + `warped_planks` + `pink_wool` 硬切成多色横条；
  - ❌ 大面积铺高饱和 `gold_block` / `yellow_concrete` / `lime_concrete` 做粗边或满墙条纹（暖金提亮改用 `smooth_sandstone` / `stripped_oak_log` / `birch_planks` / `ochre_froglight` / 局部 `exposed_copper`）；
  - ❌ 不加 `mask` 直接全建筑刷 `vertical` 渐变，把柱子、檐口、窗框一起覆盖。
- **6 套低饱和大明度跨度参考色带**：
  - **暮蓝石板 → 雾白石灰岩（哥特/古堡/现代冷暖）**：`deepslate_bricks` → `cyan_terracotta` → `tuff` → `andesite` → `light_gray_terracotta` → `calcite`（Hex: `#2B303A → #5B616E → #A4A19A → #EAE6DE`）
  - **深青玉 → 雾青铜 → 柔象牙（中式仙侠/穹顶/铜顶）**：`deepslate_tiles` → `dark_prismarine` → `oxidized_copper` → `weathered_copper` → `prismarine_bricks` → `pale_oak_planks`（Hex: `#1F3338 → #4B7872 → #8FB4A5 → #DCE3DC`）
  - **深褐泥砖 → 莫兰迪红陶 → 奶杏砂岩（暖阳/丝路/赤陶现代馆）**：`mud_bricks` → `brown_terracotta` → `terracotta` → `packed_mud` → `white_terracotta` → `smooth_sandstone`（Hex: `#4A342E → #8D5B4C → #C59B82 → #EDE1CE`）
  - **暮紫灰 → 柔薰衣草陶 → 樱粉奶白（奇幻精灵/暮樱神社）**：`blue_terracotta` → `purple_terracotta` → `magenta_terracotta` → `pink_terracotta` → `white_terracotta` → `calcite`（Hex: `#39324B → #78556E → #C99AA4 → #F0E6E4`）
  - **古旧深木 → 暖焦糖 → 蜂蜜原木（和风/童话/蒸汽工业木构）**：`dark_oak_planks` → `spruce_planks` → `stripped_spruce_log` → `stripped_oak_log` → `oak_planks` → `stripped_birch_log`
  - **暗岩蓝灰 → 幽冷暗青（赛博雨夜深色巨构主立面，霓虹仅占 ≤10%！）**：`blackstone` → `deepslate_bricks` → `polished_basalt` → `cyan_terracotta` → `gray_terracotta`（霓虹仅用细嵌 `sea_lantern` / `pearlescent_froglight` / 窄玻璃条点缀，绝不把整栋楼刷成荧光紫红！）

---

## 三、如何精准落笔：3 种实战混色渐变技法

### 技法 A · Rhai / Python 3D 连续噪声羽化渐变（最推荐，零条纹感！）
不要用硬 `if y < 70 ... else if y < 75 ...`（会切出难看的横条纹！），而是给归一化高度 `t ∈ [0, 1]` 叠加 **低频 + 中频 3D 噪声偏移**，再映射到渐变数组 `RAMP[0..N-1]`：

```rhai
// Rhai (ouranix_eval_sculpt) 多段噪声羽化渐变范式
let ramp = [
    "deepslate_bricks",
    "purple_terracotta",
    "mud_bricks",
    "packed_mud",
    "light_gray_terracotta",
    "smooth_sandstone",
    "calcite"
];
// 对每个表层体素 (x, y, z):
let t_raw = clamp((y - y_min) / max(y_max - y_min, 1.0), 0.0, 1.0);
// 叠加 3D 低频噪声羽化（幅度 ±0.14）+ 细颗粒抖动（±0.05）
let n_macro = (fbm3(x, y, z, 42) - 0.5) * 0.28;
let n_grain = (hash2(x * 31 + y * 17, z * 13, 99) - 0.5) * 0.10;
let t = clamp(t_raw + n_macro + n_grain, 0.0, 0.999);
let idx = to_int(t * ramp.len());
set(x, y, z, ramp[idx]);
```

### 技法 B · 烘培阴影（Painted Ambient Occlusion）
在立面、拱顶与屋檐施工完成后，对**檐口下 1~2 格、窗洞内框、柱脚与墙角交界处**额外给 `t` 减去 `0.20~0.35`（或直接用深 1~2 阶的冷暗色方块描边），对**屋脊、挑檐尖角与朝南向阳面**加上 `+0.15~0.25`：
- 效果：在纯原版着色器（`quality="vanilla"`）下也能直接区分受光面与阴角转折。

### 技法 C · 原生 `ouranix_replace_blocks` 表层后处理渐变
已有白模/灰模体块后，可直接调用 `ouranix_replace_blocks`：
- 传 `only_exposed: true`（只改露在空气中的表皮，不破坏内部结构）、`preserve_properties: true`（保留所有楼梯/半砖/原木朝向！）、`y_gradient: [y_bot, y_top]` + 多阶 `palette` + `noise_scale: 3.5`，秒出自然风化与垂直渐变！

### 技法 D · 纹理颗粒节奏控制（防麻子脸）
- **大块笔触（Patch Blending）**：同一渐变阶内混 2~3 种相近色块时，用 `noise_scale = 3.0~6.0` 的连续斑块（而非纯随机单格杂点），像墙皮剥落或颜料厚涂一样成片呼应。
- **质感呼应**：光滑面（混凝土/陶瓦/石英）配细颗粒过渡（混凝土粉末/羊毛/方解石），粗犷面（圆石/凝灰岩/安山岩/泥砖）配粗颗粒过渡。
