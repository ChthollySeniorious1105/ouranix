# 中式古建与东方园林 · Ouranix 弹性实战配方库

> 本手册提供**按建筑体量分级**的参数配方与灵活工艺路线。所有参数皆为推荐起点，请始终根据实际建筑跨度、柱高与 `vanilla` 审图比例自由微调，切忌生搬硬套！

---

## 一、按尺度分级选用屋顶方案（核心：薄檐 vs 厚檐！）

### 方案 A · 小体量轻盈薄檐（凉亭 / 茶阁 / 廊桥 / 民居 / 游廊，短跨 `≤ 14`、柱高 `4~6`）

**路子 1：调用 `east_asian_roof` 轻薄参数版（快速出骨架，再手修檐尖）**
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
> **薄檐精修建议**：生成后若檐口局部仍有 2 格偏厚，直接用 `ouranix_set_blocks` / Rhai 削掉外檐最底多余垫块，把四角翼角尖端收成**单层半砖 + 上翘楼梯 + 活板门锋刃**，檐下只保留纤细额枋、挂落与雀替，立显苏作“轻举如翼”！

**路子 2：直接手雕 / OVOX / Rhai / `parametric_roof` 极薄飞檐（96×96 精品小建筑最推荐！）**
- 对于小亭、茶阁、水榭、马头墙民居、八角亭或弧形廊桥，直接用 **单层楼梯 + 半砖 + 活板门（`0.5~1.2` 格厚）** 沿柔和凹曲方程自编薄屋顶（或先 `parametric_roof` 生成单壳曲顶，再沿 45° 角延伸半砖/楼梯翼角并贴薄活板门檐口），可控度最高、线条最纤巧精致！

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
> **要点**：关闭 `double_rafter`、剪边缩至 `0~1` 格，即可在保留檐椽韵律与防漏望板的同时，避免檐口厚重压迫 7~10 格柱身。

---

### 方案 C · 大体量宏伟殿宇五层重椽（5~9 开间正殿 / 大雄宝殿 / 摩尼殿 / 巨型鼓楼，短跨 `≥ 28`、柱高 `≥ 11`）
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

### 跨朝代 / 自定义风格快速参考（参数均可按体量自由覆写）
- **唐辽**：`era_profile="tang_liao"`, `palette_preset="tang_charcoal"`, `trim_border_width=0`（大殿 `coffered_ceiling=false` 呈彻上露明造）；
- **明清官式**：`era_profile="ming_qing_official"`, `palette_preset="ming_imperial_gold"`；
- **江南苏式**：`era_profile="jiangnan_southern"`, `palette_preset="jiangnan_ink"`（纯净黛瓦暗木，零绿边零红柱）, `trim_border_width=0`, `double_rafter=false`；
- **晋陕重楼**：`era_profile="vernacular_shanxi"`, `palette_preset="shanxi_jade"`（多檐重楼每层腰檐注意按层高减薄）；
- **徽派民居**：`era_profile="huizhou_minju"`, `roof_style="yingshan"`, `palette_preset="huizhou_slate"`, `double_rafter=false`, `wind_bells=false`；
- **完全自由定制**：任意覆写 `purlin_ratios`、`wing_flare`、`wing_lift`、`shengqi`、`corner_zone`、`eave_depth` 与自定义瓦/木材质方块。

---

## 二、规范柱网（适合规整中大型殿堂，小品与异形建筑可自由排布）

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
> 规整多开间建筑支持 `jianzhu_omit`（减柱造）与 `baosha_wings`（四出抱厦自动防重柱）；小型四方亭、八角亭、茶寮或折线游廊直接按实际平面清晰落细柱（1×1 柱身）即可，无需强套大柱网工具。

---

## 三、务实构造体检（辅助查错，不唯分数论！）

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
- **核心必修项**：`ROOF_COLOR_NOISE_ZEBRA`（平瓦斑马杂色）、`MESSY_COLUMN_GRID`（迭代残柱/无意义挤柱）、明显的室内漏风与折角硬弯；
- **按尺度理性取舍**：对于有意做成**轻薄单檐**的小亭、民居、廊桥，若 `audit_chinese` 提示 `MISSING_EAVE_RAFTERS` 或偏低 `wangban_coverage`（因檐尖收薄成单层），属于正常尺度权衡——以 **`vanilla` 审图的轻盈比例与室内不穿帮** 为准，切勿为了刷高分往薄飞檐底下强塞厚木层！
- 若封闭厅堂室内确有针孔漏风，可局部用 `ouranix_resolve_world(auto_seal_roof=true, auto_seal_seams=true)` 补封，但注意限定在室内投影范围、避免加厚外挑飞檐。

---

## 四、斜向构筑、曲线游廊与克制粉墙/台基水渍

- **45° 斜向角亭 / 小桥**：`ouranix_build_rotated(kind="rotate_bounds"|"bridge_span", yaw=45.0, watertight=true, anti_alias=true)`；
- **蜿蜒游廊放样**：雕 1 截轻薄卷棚游廊 → `ouranix_sculpt_curve(curve_type="catmull_rom", points=[...], loft_bounds=[...], auto_resolve=true)`；
- **粉墙/石台基自然风化（留给墙石，不乱刷大瓦面）**：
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
