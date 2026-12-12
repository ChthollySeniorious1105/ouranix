# 中式古建与东方园林 · Ouranix 可选工具配方与 Rhai 脚本

> 本手册提供**按体量分级的工具参数起点**与 Rhai 自由建模示例。`east_asian_roof` / `chinese_column_grid` 适合快速出规整骨架，但前沿模型同样可直接用 `ouranix_eval_sculpt`（Rhai 曲线/镜像/旋转体/SDF）或 `set_blocks` / `OuranixCanvas` 手写任意曲率屋顶、薄飞檐、卷棚游廊与八角亭，始终以实拍比例为准。

---

## 一、按尺度分级选用屋顶方案（薄檐 vs 厚檐）

### 方案 A · 小体量轻盈薄檐（凉亭 / 茶阁 / 廊桥 / 民居 / 游廊，短跨 `<= 14`、柱高 `4~6`）

**路子 1：用 `ouranix_eval_sculpt`（Rhai）或 `set_blocks` / `parametric_roof` 直接手雕极薄飞檐**
- 对小亭、茶阁、水榭、马头墙民居、八角亭或弧形廊桥，直接用单层楼梯 + 半砖 + 活板门（`0.5~1.2` 格厚）按柔和凹曲方程自编薄屋顶，可控度最高、翼角最纤巧。

**路子 2：调用 `east_asian_roof` 轻薄参数起点（快速出骨架，再局部修檐尖）**
```json
{
  "tool": "ouranix_build_structure",
  "args": {
    "world_id": "mini_garden",
    "part_id": "pavilion_roof",
    "kind": "east_asian_roof",
    "era_profile": "jiangnan_southern",
    "roof_style": "cuanjian",
    "palette_preset": "jiangnan_ink",
    "cx": 0, "y": 70, "cz": 0, "rx": 7, "rz": 7,
    "tile_mode": "geometric_rib",
    "rib_relief": 0.25,
    "trim_border_width": 0,
    "rafter_structure": false,
    "double_rafter": false,
    "watertight": true,
    "trapdoor_wadang": true,
    "coffered_ceiling": false,
    "wind_bells": false
  }
}
```
> 生成后若局部檐口仍偏厚，可直接用 `ouranix_set_blocks` / `eval_sculpt` 削掉外檐底垫块，把四角翼角尖端收成单层半砖 + 上翘楼梯 + 活板门锋刃。

---

### 方案 B · 中体量清秀单椽屋顶（书院讲堂 / 祠堂 / 三开间厅堂 / 二层阁楼，短跨 `15~26`、柱高 `7~10`）
```json
{
  "tool": "ouranix_build_structure",
  "args": {
    "world_id": "academy_hall",
    "part_id": "academy_roof",
    "kind": "east_asian_roof",
    "era_profile": "song_jin",
    "roof_style": "xieshan",
    "palette_preset": "song_grey_green_trim",
    "cx": 0, "y": 78, "cz": 0, "rx": 14, "rz": 10,
    "tile_mode": "geometric_rib",
    "rib_pitch": 2,
    "rib_relief": 0.35,
    "trim_border_width": 1,
    "rafter_structure": true,
    "double_rafter": false,
    "watertight": true,
    "trapdoor_wadang": true,
    "coffered_ceiling": false,
    "wind_bells": true
  }
}
```
> 关闭 `double_rafter`、剪边缩至 `0~1` 格，可在保留檐椽韵律与防漏望板的同时避免压迫 7~10 格柱身。

---

### 方案 C · 大体量宏伟殿宇五层重椽（5~9 开间正殿 / 大雄宝殿 / 摩尼殿 / 巨型鼓楼，短跨 `>= 28`、柱高 `>= 11`）
```json
{
  "tool": "ouranix_build_structure",
  "args": {
    "world_id": "grand_hall",
    "part_id": "grand_hall_roof",
    "kind": "east_asian_roof",
    "era_profile": "song_jin",
    "roof_style": "xieshan",
    "palette_preset": "song_grey_green_trim",
    "cx": 0, "y": 22, "cz": 0, "rx": 26, "rz": 18,
    "tile_mode": "geometric_rib",
    "rib_pitch": 2,
    "rib_relief": 0.45,
    "trim_border_width": 2,
    "rafter_structure": true,
    "double_rafter": true,
    "watertight": true,
    "trapdoor_wadang": true,
    "coffered_ceiling": true,
    "wind_bells": true
  }
}
```

### 跨朝代参数速查（均可自由覆写）
- **唐辽**：`era_profile="tang_liao"`, `palette_preset="tang_charcoal"`, `trim_border_width=0`（大殿 `coffered_ceiling=false` 呈彻上露明造）；
- **明清官式**：`era_profile="ming_qing_official"`, `palette_preset="ming_imperial_gold"`；
- **江南苏式**：`era_profile="jiangnan_southern"`, `palette_preset="jiangnan_ink"`, `trim_border_width=0`, `double_rafter=false`；
- **晋陕重楼**：`era_profile="vernacular_shanxi"`, `palette_preset="shanxi_jade"`（多层腰檐按层高减薄）；
- **徽派民居**：`era_profile="huizhou_minju"`, `roof_style="yingshan"`, `palette_preset="huizhou_slate"`, `double_rafter=false`, `wind_bells=false`；
- **完全自由定制**：可任意覆写 `purlin_ratios`、`wing_flare`、`wing_lift`、`shengqi`、`corner_zone`、`eave_depth` 与自定义瓦/木材质方块。

---

## 二、可选柱网生成器（规整中大型殿堂）

```json
{
  "tool": "ouranix_build_structure",
  "args": {
    "world_id": "grand_hall",
    "part_id": "grand_column_grid",
    "kind": "chinese_column_grid",
    "era_profile": "song_jin",
    "cx": 0, "cz": 0, "y_floor": 6, "col_height": 12,
    "bays_x": 5, "mingjian_w": 10, "cijian_w": 8, "shaojian_w": 6,
    "bays_z": 3, "bay_depth": 8,
    "radius_mode": 1,
    "clear_stale_columns": true,
    "add_lintels": true,
    "column": "stripped_mangrove_wood",
    "column_base": "polished_andesite",
    "beam": "mangrove_planks",
    "lintel_accent": "dark_prismarine"
  }
}
```
> 支持 `jianzhu_omit`（减柱造）与 `baosha_wings`（四出抱厦自动防重柱）；小型亭阁或折线游廊直接用 `set_blocks` / `eval_sculpt` 落 `1×1` 细柱更灵活。

---

## 三、构造体检用法（辅助查错，不唯分数论）

```json
{
  "tool": "ouranix_inspect_region",
  "args": {
    "world_id": "grand_hall",
    "mode": "audit_chinese",
    "bounds": [-36, 0, -28, 36, 52, 28]
  }
}
```
- 重点关注真实缺陷：`ROOF_COLOR_NOISE_ZEBRA`（平瓦斑马杂色）、`MESSY_COLUMN_GRID`（迭代残柱/挤柱）以及明显室内漏风。
- 对轻薄单檐小亭/民居，若 `audit_chinese` 提示 `MISSING_EAVE_RAFTERS` 或 `wangban_coverage` 偏低，属正常尺度权衡——以 `vanilla` 实拍比例与室内不漏风为准，不必为刷分增厚檐口。
- 封闭厅堂局部针孔补封可用 `ouranix_resolve_world(auto_seal_roof=true, auto_seal_seams=true)`（限定在室内投影范围避免加厚外挑飞檐）。

---

## 四、斜向构筑、曲线游廊与粉墙/台基水渍

- **45° 斜向角亭 / 小桥**：`ouranix_build_rotated(kind="rotate_bounds"|"bridge_span", yaw=45.0, watertight=true, anti_alias=true)`；
- **蜿蜒游廊放样**：雕 1 截轻薄卷棚游廊 → `ouranix_sculpt_curve(curve_type="catmull_rom", points=[...], loft_bounds=[...], auto_resolve=true)`；
- **粉墙/石台基自然风化**：
```json
{
  "tool": "ouranix_replace_blocks",
  "args": {
    "world_id": "academy_hall",
    "bounds": [-30, 0, -22, 30, 22, 22],
    "gradient_stops": ["#7C7C74", "#B6B4A9", "#DDDCD4", "#F0EFEA"],
    "gradient_steps": 5, "gradient_mode": "vertical",
    "only_exposed": true, "exclude_gravity": true,
    "mask": { "surface_filter": "sides_only", "include_blocks": ["minecraft:calcite", "minecraft:white_terracotta"] }
  }
}
```

---

## 五、太湖石“瘦皱漏透”程序化参考脚本（Rhai）

```rhai
// ouranix_eval_sculpt: 瘦皱漏透太湖石立峰（中上部掏穿石眼透孔）
let cx = 24; let y0 = 1; let cz = -16; let h = 11;
let stones = ["minecraft:tuff", "minecraft:andesite", "minecraft:cobblestone", "minecraft:mossy_cobblestone"];
for dy in 0..=h {
    let t = dy / (h * 1.0);
    let rx = 2.0 + 2.4 * sin(t * 2.4) + 0.8 * t; let rz = 1.8 + 1.9 * sin(t * 2.1 + 0.6); let lean = 1.6 * sin(t * 2.8);
    for dx in -6..=6 {
        for dz in -6..=6 {
            let x = cx + dx; let y = y0 + dy; let z = cz + dz;
            let dist = sqrt(pow((dx - lean) / rx, 2.0) + pow(dz / rz, 2.0));
            let wr = (fbm3(x * 0.25, y * 0.25, z * 0.25, 17) - 0.5) * 0.7;
            let hole = fbm3(x * 0.42, y * 0.42, z * 0.42, 83);
            if dist + wr < 1.0 && !(dy >= 2 && dy <= h - 2 && hole > 0.64) {
                let idx = to_int(clamp(fbm3(x * 0.3, y * 0.3, z * 0.3, 5) * 4.0, 0.0, 3.99));
                set(x, y, z, if dy <= 1 && hole < 0.45 { "minecraft:mossy_cobblestone" } else { stones[idx] });
                if dy == h || (dist + wr > 0.85 && hash2(x, z, 31) > 0.72) { set(x, y + 1, z, "minecraft:moss_carpet"); }
            }
        }
    }
}
```
