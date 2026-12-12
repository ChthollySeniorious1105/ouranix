# 现代极简与野兽派建筑 Ouranix 可选工具配方与 Rhai 脚本

以下工具参数起点与 Rhai 脚本均使用合法 **Minecraft Java `1.21.11`** 方块 ID（低版本按 `SKILL.md` 替换）。前沿模型既可调用以下预设组合，也可直接用 `ouranix_eval_sculpt`（Rhai）或 `OuranixCanvas` 自由塑形。

---

## 一、CIELAB 清水混凝土微渐变与受光涂装（`ouranix_replace_blocks`）

```json
// 1. 实时图集求解低反差清水混凝土平滑色带（生存模式设 exclude_gravity=true）
{
  "world_id": "cliff_villa_01", "solve_palette_only": true,
  "gradient_stops": ["#3A3E44", "#5F646B", "#888E96", "#B3B8BE", "#D6D8DC", "#EEECE8"],
  "gradient_steps": 6, "exclude_gravity": true, "max_roughness": 0.20, "face": "side"
}
```
```json
// 2. 一键定向受光涂装（向阳面微暖提亮、悬挑板底与凹腔自然压暗，保护玻璃与暖木）
{
  "world_id": "cliff_villa_01", "bounds": [-36, 60, -28, 36, 98, 28],
  "gradient_stops": ["#494E54", "#72777E", "#9FA4AA", "#C8CACD", "#ECEAE4"],
  "gradient_steps": 5, "gradient_mode": "directional_light", "sun_dir": [0.55, 0.72, 0.42],
  "only_exposed": true, "preserve_properties": true, "gradient_jitter": 0.08,
  "mask": {
    "surface_filter": "all",
    "include_blocks": ["minecraft:light_gray_concrete", "minecraft:white_concrete", "minecraft:polished_andesite"],
    "exclude_blocks": ["minecraft:tinted_glass", "minecraft:stripped_oak_log", "minecraft:water"]
  }
}
```

---

## 二、斜交大跨度悬挑翼与旋转展馆（`ouranix_build_rotated`）

```json
// 1. 28° 斜向悬挑悬崖观景盒体（水密抗锯齿，与正交底层错角穿插）
{
  "world_id": "cliff_villa_01", "kind": "hollow_box",
  "cx": 8, "y": 76, "cz": -4, "width": 24, "height": 7, "depth": 11,
  "yaw": 28.0, "pitch": 0.0, "roll": 0.0,
  "wall_block": "minecraft:tinted_glass", "roof_block": "minecraft:white_concrete",
  "floor_block": "minecraft:smooth_quartz", "watertight": true, "anti_alias": true
}
```
```json
// 2. 将手雕野兽派展厅选区整体斜转 15°（rotate_bounds）
{
  "world_id": "brutalist_museum_01", "kind": "rotate_bounds",
  "bounds": [-14, 64, -10, 14, 80, 10], "cx": 0, "y": 64, "cz": 0,
  "yaw": 15.0, "pitch": 0.0, "roll": 0.0, "watertight": true, "anti_alias": true
}
```

---

## 三、曲面清水雨棚与弧形水景缘放样（`ouranix_sculpt_curve`）

先在空地 `[60, 64, 60, 66, 65, 60]` 雕 1 格厚薄壳混凝土折板截面（`white_concrete` + 暖木底 `stripped_oak_log`），再沿 3D `bezier` 曲线放样入口雨棚：
```json
{
  "world_id": "cliff_villa_01", "curve_type": "bezier",
  "points": [[-18, 72, 14], [-6, 75, 22], [10, 74, 22], [22, 71, 12]],
  "loft_bounds": [60, 64, 60, 66, 65, 60], "slice_axis": "auto", "auto_resolve": true
}
```

---

## 四、野兽派清水筒拱/折面顶与开放柱网（`ouranix_build_structure`）

```json
// 1. 安藤忠雄式清水混凝土筒拱展厅（parametric_vault；现代单坡/蝶形顶可改用 kind="parametric_roof"）
{
  "world_id": "brutalist_museum_01", "kind": "parametric_vault",
  "cx": 0, "y": 65, "cz": 0, "radius": 14, "height": 11,
  "rib_block": "minecraft:polished_tuff", "shell_block": "minecraft:light_gray_concrete",
  "accent_block": "minecraft:tinted_glass", "rib_count": 6
}
```
```json
// 2. 极简现代无阻挡开放楼板与纤细结构柱（interior_structure）
{
  "world_id": "cliff_villa_01", "kind": "interior_structure",
  "bounds": [-20, 65, -12, 18, 84, 12], "floor_height": 6,
  "floor_block": "minecraft:smooth_quartz", "column_block": "minecraft:polished_deepslate",
  "column_spacing": 9
}
```

---

## 五、两套 Rhai 程序化雕刻脚本（`ouranix_eval_sculpt`）

### 脚本 1 · 悬崖大跨度悬挑别墅（阶梯遮阳百叶 + 下沉刀锋无边泳池）
```rhai
let y0 = 64;
for x in -18..=22 {
    for z in -12..=14 {
        if x <= -6 && z <= 6 { for y in y0..=(y0 + 13) { set(x, y, z, "polished_andesite"); } }
        if x >= 4 && x <= 20 && z >= -8 && z <= 8 {
            set(x, y0, z, "light_blue_concrete");
            if x == 4 || x == 20 || z == -8 || z == 8 {
                set(x, y0 + 1, z, "white_concrete");
                set(x, y0 + 2, z, if x == 20 { "smooth_quartz_slab[type=bottom]" } else { "white_concrete" });
            } else { set(x, y0 + 1, z, "water"); set(x, y0 + 2, z, "water"); }
        }
    }
}
for x in -14..=16 {
    for z in -10..=6 {
        set(x, y0 + 7, z, "white_concrete");
        set(x, y0 + 13, z, if x > -12 && x < 14 && z > -8 && z < 4 { "stripped_oak_log" } else { "white_concrete" });
        set(x, y0 + 14, z, "white_concrete");
        let on_glass = (x == 15 || z == 5 || z == -9) && x >= -13 && x <= 15 && z >= -9 && z <= 5;
        for y in (y0 + 8)..=(y0 + 12) {
            if on_glass { set(x, y, z, "tinted_glass"); }
            if z == 6 && x >= -6 && x <= 14 && x % 2 == 0 { set(x, y, z, "spruce_trapdoor[open=true]"); }
        }
    }
}
```

### 脚本 2 · 野兽派清水混凝土光影美术馆（模板接缝韵律 + 斜切天窗光井）
```rhai
let y0 = 64;
for x in -16..=16 {
    for z in -10..=10 {
        set(x, y0, z, "polished_deepslate");
        let wall = (abs(x) == 16 || abs(z) == 10);
        for dy in 1..=12 {
            let y = y0 + dy;
            if wall {
                if z == 10 && abs(x) <= 6 && dy >= 2 && dy <= 5 { set(x, y, z, "tinted_glass"); }
                else if dy % 4 == 0 { set(x, y, z, "polished_tuff"); }
                else {
                    let n = hash2(x * 7 + dy, z * 11, 19);
                    set(x, y, z, if n > 0.72 { "tuff" } else { "light_gray_concrete" });
                }
            }
        }
        let saw = (x + 16) % 6; let roof_y = y0 + 12 + (saw / 2);
        if saw == 0 && abs(z) < 9 { set(x, roof_y, z, "tinted_glass"); set(x, roof_y + 1, z, "tinted_glass"); }
        else { set(x, roof_y, z, "light_gray_concrete"); }
    }
}
```

---

## 六、超薄无框玻栏与线性悬浮灯带（`ouranix_spawn_display_entities`）

> **按需开关**：生存可手撸模式默认关闭；仅在艺术表现模式或用户明确授权时调用，同组共用 `tag` 便于清理微调。

```json
{
  "world_id": "cliff_villa_01",
  "entries": [
    { "kind": "block_display", "tag": "modern_glass_rail", "pos": [4.0, 78.0, 6.45],
      "block": "minecraft:light_gray_stained_glass", "scale": [12.0, 1.05, 0.05],
      "yaw": 0.0, "pitch": 0.0, "roll": 0.0, "bright": false },
    { "kind": "block_display", "tag": "modern_cove_lights", "pos": [-10.0, 76.92, -2.0],
      "block": "minecraft:ochre_froglight", "scale": [22.0, 0.08, 0.16],
      "yaw": 0.0, "pitch": 0.0, "roll": 0.0, "bright": true },
    { "kind": "block_display", "tag": "modern_mullions", "pos": [15.5, 72.0, 5.5],
      "block": "minecraft:black_concrete", "scale": [0.10, 5.2, 0.10],
      "yaw": 0.0, "pitch": 0.0, "roll": 0.0, "bright": false },
    { "kind": "text_display", "tag": "modern_plaque", "pos": [-15.8, 68.2, 10.1],
      "text": "GALLERY 01 · 光影清水馆", "text_color": "#EAE8E3", "background": 1610612736,
      "scale": [1.1, 1.1, 1.1], "yaw": 0.0, "pitch": 0.0, "roll": 0.0, "billboard": "fixed", "bright": true }
  ]
}
```
