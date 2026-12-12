# 赛博朋克与科幻巨构 Ouranix 可选工具配方与 Rhai 脚本

以下工具参数起点与 Rhai 脚本均使用合法 **Minecraft Java `1.21.11`** 方块 ID（低版本按 `SKILL.md` 替换）。前沿模型既可调用以下预设组合，也可直接用 `ouranix_eval_sculpt`（Rhai）或 `OuranixCanvas` 自由塑形。

---

## 一、CIELAB 色号求解与烘培 AO 涂装（`ouranix_replace_blocks`）

```json
// 1. 实时图集平滑色带求解（生存模式设 exclude_gravity=true 防粉末塌方）
{
  "world_id": "neo_kowloon_01", "solve_palette_only": true,
  "gradient_stops": ["#0D1017", "#1F2633", "#364152", "#526072", "#6C7D8E", "#9BB1C2"],
  "gradient_steps": 6, "exclude_gravity": true, "max_roughness": 0.28, "face": "side"
}
```
```json
// 2. 一键烘培 AO 压暗暗巷与雨渍立面（保留门窗/灯带不被覆盖）
{
  "world_id": "neo_kowloon_01", "bounds": [-40, 64, -40, 40, 140, 40],
  "gradient_stops": ["#0E1118", "#1F2530", "#323C4A", "#4A5566", "#647282"],
  "gradient_steps": 5, "gradient_mode": "baked_ao",
  "only_exposed": true, "preserve_properties": true, "gradient_jitter": 0.14,
  "mask": {
    "surface_filter": "sides_only",
    "include_blocks": ["minecraft:gray_concrete", "minecraft:deepslate_bricks", "minecraft:tuff_bricks"],
    "exclude_blocks": ["minecraft:sea_lantern", "minecraft:tinted_glass", "minecraft:copper_bulb"]
  }
}
```

---

## 二、斜切巨企摩天塔与跨街天桥（`ouranix_build_rotated`）

```json
// 1. 22.5° 偏航 + 8° 前倾悬挑巨企副塔（水密抗锯齿）
{
  "world_id": "neo_kowloon_01", "kind": "hollow_box",
  "cx": 22, "y": 92, "cz": -18, "width": 16, "height": 42, "depth": 14,
  "yaw": 22.5, "pitch": 8.0, "roll": 0.0,
  "wall_block": "minecraft:deepslate_bricks", "roof_block": "minecraft:polished_deepslate",
  "floor_block": "minecraft:gray_concrete", "watertight": true, "anti_alias": true
}
```
```json
// 2. 30° 斜跨暗巷封闭霓虹天桥（bridge_span）
{
  "world_id": "neo_kowloon_01", "kind": "bridge_span",
  "cx": 0, "y": 86, "cz": 4, "width": 5, "height": 5, "depth": 26,
  "yaw": 30.0, "pitch": 0.0, "roll": 0.0,
  "wall_block": "minecraft:tinted_glass", "floor_block": "minecraft:polished_deepslate",
  "roof_block": "minecraft:deepslate_tiles", "watertight": true, "anti_alias": true
}
```

---

## 三、高架单轨与电缆束截面放样（`ouranix_sculpt_curve`）

先在空地 `[80, 64, 80, 84, 67, 80]` 手雕 1 格厚单轨箱梁+导光灯带断面，再沿 3D `catmull_rom` 曲线放样：
```json
{
  "world_id": "neo_kowloon_01", "curve_type": "catmull_rom",
  "points": [[-55, 82, -28], [-20, 84, -10], [12, 86, 6], [48, 84, 24]],
  "loft_bounds": [80, 64, 80, 84, 67, 80], "slice_axis": "auto",
  "support_pillars_every": 16, "pillar_block": "minecraft:deepslate_bricks", "auto_resolve": true
}
```

---

## 四、星际肋拱穹顶与巨构楼板柱网（`ouranix_build_structure`）

```json
// 1. 星际基地双层肋拱穹顶（parametric_vault）
{
  "world_id": "orbital_outpost_01", "kind": "parametric_vault",
  "cx": 0, "y": 66, "cz": 0, "radius": 22, "height": 14,
  "rib_block": "minecraft:light_gray_concrete", "shell_block": "minecraft:tinted_glass",
  "accent_block": "minecraft:sea_lantern", "rib_count": 8
}
```
```json
// 2. Megablock 多层楼板与工业柱网（interior_structure）
{
  "world_id": "neo_kowloon_01", "kind": "interior_structure",
  "bounds": [-28, 65, -24, -4, 118, 0], "floor_height": 6,
  "floor_block": "minecraft:polished_deepslate", "column_block": "minecraft:polished_basalt",
  "column_spacing": 7
}
```

---

## 五、两套 Rhai 程序化雕刻脚本（`ouranix_eval_sculpt`）

### 脚本 1 · 粗野巨企斜切摩天塔（凹陷散热百叶槽 + 垂直霓虹通道）
```rhai
let cx = 0; let cz = 0; let y0 = 64; let h = 68;
for dy in 0..=h {
    let y = y0 + dy; let tier = dy / 18;
    let hw = 14 - tier * 2; let hd = 12 - tier; let sx = tier * 2;
    for x in (cx - hw + sx)..=(cx + hw + sx) {
        for z in (cz - hd)..=(cz + hd) {
            let ax = abs(x - (cx + sx)); let az = abs(z - cz);
            let on_edge = (ax == hw) || (az == hd);
            let is_corner = (ax >= hw - 1) && (az >= hd - 1);
            if dy % 6 == 0 && ax < hw && az < hd { set(x, y, z, "polished_deepslate"); }
            else if is_corner {
                set(x, y, z, if ax == hw && az == hd && dy % 12 < 9 { "sea_lantern" } else { "polished_basalt" });
            } else if on_edge {
                if dy % 6 == 5 { set(x, y, z, "copper_grate"); }
                else if (ax == hw && az % 4 == 0) || (az == hd && ax % 4 == 0) { set(x, y, z, "deepslate_tiles"); }
                else if dy % 6 >= 1 && dy % 6 <= 3 { set(x, y, z, "tinted_glass"); }
                else {
                    let n = hash2(x * 13 + dy, z * 17, 42);
                    set(x, y, z, if n > 0.65 { "tuff_bricks" } else { "deepslate_bricks" });
                }
            }
        }
    }
}
```

### 脚本 2 · 悬挑星际八角停机坪 + 警示环与航空导引灯阵
```rhai
let cx = 24; let cy = 104; let cz = 0; let r = 11;
for dx in -r..=r {
    for dz in -r..=r {
        let adx = abs(dx); let adz = abs(dz);
        if adx + adz > r + 5 { continue; }
        let x = cx + dx; let z = cz + dz;
        let is_rim = (adx == r) || (adz == r) || (adx + adz == r + 5);
        set(x, cy - 2, z, "deepslate_bricks");
        set(x, cy - 1, z, if (dx + dz) % 4 == 0 { "copper_grate" } else { "polished_deepslate" });
        if is_rim {
            set(x, cy, z, if (dx + dz) % 2 == 0 { "yellow_concrete" } else { "black_concrete" });
            if (adx == r && adz == 0) || (adz == r && adx == 0) {
                set(x, cy + 1, z, "sea_lantern"); set(x, cy + 2, z, "cyan_stained_glass");
            } else if (dx + dz) % 3 == 0 { set(x, cy + 1, z, "iron_bars"); }
        } else {
            let is_h = (adx == 4 && adz <= 5) || (adz == 0 && adx <= 4);
            set(x, cy, z, if is_h { "white_concrete" } else { "deepslate_tiles" });
        }
    }
}
```

---

## 六、全息霓虹灯牌与星环微雕（`ouranix_spawn_display_entities`）

> **按需开关**：生存可手撸模式默认关闭；仅在艺术表现模式或用户明确授权时调用，同组共用 `tag` 便于清理重排。

```json
{
  "world_id": "neo_kowloon_01",
  "entries": [
    { "kind": "text_display", "tag": "cyber_neon_signs", "pos": [15.6, 94.0, -6.0],
      "text": "九龙重工 · KOWLOON CORP", "text_color": "#00F0FF", "background": 1610612736,
      "scale": [3.2, 3.2, 3.2], "yaw": 90.0, "pitch": 0.0, "roll": 0.0, "billboard": "fixed", "bright": true },
    { "kind": "text_display", "tag": "cyber_neon_signs", "pos": [-15.6, 82.0, 8.0],
      "text": "夜城拉面 · CYBER NOODLES", "text_color": "#FF2A85", "background": 1610612736,
      "scale": [2.4, 2.4, 2.4], "yaw": -90.0, "pitch": 0.0, "roll": 0.0, "billboard": "fixed", "bright": true },
    { "kind": "block_display", "tag": "cyber_holo_ring", "pos": [0.0, 136.0, 0.0],
      "block": "minecraft:cyan_stained_glass", "scale": [14.0, 0.25, 0.45],
      "yaw": 35.0, "pitch": 18.0, "roll": 0.0, "bright": true },
    { "kind": "block_display", "tag": "cyber_neon_signs", "pos": [15.4, 91.5, -10.5],
      "block": "minecraft:magenta_stained_glass", "scale": [0.25, 9.5, 0.28],
      "yaw": 0.0, "pitch": 0.0, "roll": 12.0, "bright": true },
    { "kind": "item_display", "tag": "cyber_holo_ring", "pos": [0.0, 139.0, 0.0],
      "item": "minecraft:nether_star", "display_transform": "fixed",
      "scale": [3.5, 3.5, 3.5], "yaw": 45.0, "pitch": 0.0, "roll": 0.0, "bright": true }
  ]
}
```
