# Ouranix 中世纪欧式与哥特建筑可选工具配方库（Ouranix Recipes）

以下工具参数与 Rhai 脚本均使用合法 **MC `1.21.11`** 方块 ID。`parametric_roof` / `parametric_vault` 适合快速出主体骨架，前沿模型同样可直接用 `ouranix_eval_sculpt`（Rhai 镜像/曲线/旋转体/SDF）或 `set_blocks` / `OuranixCanvas` 自由塑形并混搭组合。

---

## 一、参数化屋顶与哥特尖塔（`ouranix_build_structure` · `parametric_roof`）

### 配方 1 · 哥特中殿凹面陡坡顶 & 八角收分尖塔（自动楼梯/半砖解算）
```json
// 1A: 哥特中殿凹面双坡顶
{"world_id":"gothic_realm","kind":"parametric_roof","cx":0,"y":92,"cz":0,"w":17,"d":43,"h":14,"overhang":2,
 "footprint":"rect","roof_type":"gable","profile":"concave","curvature":0.28,"inflection":0.5,"corner_lift":0,"ridge_ratio":1.0,"ridge_axis":"z",
 "roof":"deepslate_tiles","trim":"tuff_bricks","ridge":"oxidized_cut_copper","gable_wall":"stone_bricks","soffit":"spruce_planks","auto_subblocks":true}

// 1B: 西塔八角微凹收分尖塔（Octagonal Concave Spire）
{"world_id":"gothic_realm","kind":"parametric_roof","cx":-12,"y":114,"cz":-24,"w":11,"d":11,"h":26,"overhang":1,
 "footprint":"polygon","sides":8,"roof_type":"pyramid","profile":"concave","curvature":0.36,
 "roof":"deepslate_bricks","trim":"polished_deepslate","ridge":"weathered_cut_copper","soffit":"deepslate_bricks","auto_subblocks":true}
```

---

## 二、哥特肋架拱顶、扇形拱顶与玫瑰窗花格（`parametric_vault`）

### 配方 2 · 尖券肋架拱顶（换 `vault_type="fan"` 即得扇形拱）& 深凹玫瑰窗花格
```json
// 2A: 中殿高哥特尖券肋架拱顶
{"world_id":"gothic_realm","kind":"parametric_vault","cx":0,"y":76,"cz":0,"vault_type":"ribbed","arch_profile":"pointed",
 "sharpness":0.72,"w":15,"d":41,"h":14,"spring_h":4,"rib_spacing":8,"web":"smooth_sandstone","rib":"tuff_bricks","trim":"chiseled_stone_bricks"}

// 2B: 西立面深凹 13 格玫瑰窗花格（Rose Window Tracery）
{"world_id":"gothic_realm","kind":"parametric_vault","cx":0,"y":84,"cz":-22,"vault_type":"rose_tracery","arch_profile":"pointed",
 "radius":6,"spokes":12,"rings":2,"depth":3,"rib":"stone_bricks","trim":"tuff_brick_wall","glass":"blue_stained_glass","glass_alt":"red_stained_glass"}
```

---

## 三、室内柱网楼梯、无破洞斜向街区与 3D 曲线放样

### 配方 3 · 塔楼旋转石梯（`interior_structure`）& 30° 斜向半木屋（`ouranix_build_rotated`）
```json
// 3A: 自动楼板、承重柱网与旋转石梯
{"world_id":"gothic_realm","kind":"interior_structure","bounds":[-16,65,-28,-8,112,-20],"floor_height":6,"bay_size":4,"stair_type":"spiral",
 "floor":"spruce_planks","beam":"dark_oak_log","column":"stone_bricks","column_base":"polished_tuff","light":"lantern"}

// 3B: 30° 无破洞斜向半木屋（城墙拱廊用 arch_wall，护城桥用 bridge_span，整屋斜转用 rotate_bounds）
{"world_id":"gothic_realm","kind":"pitched_hall","cx":38,"y":66,"cz":18,"yaw":30.0,"w":9,"d":13,"h":8,"watertight":true,"anti_alias":true,
 "wall":"white_terracotta","frame":"dark_oak_log","roof":"bricks","floor":"spruce_planks"}
```

### 配方 4 · 沿 3D 贝塞尔曲线自定义截面放样飞扶壁石肋（`ouranix_sculpt_curve`）
```json
{"world_id":"gothic_realm","curve_type":"bezier","points":[[16,78,-8],[13,86,-8],[8,89,-8]],"loft_bounds":[40,65,40,42,68,40],"step":0.5}
```

---

## 四、CIELAB 感知色号求解与烘培 AO 风化涂装（`ouranix_replace_blocks`）

### 配方 5 · 实时求解 6 阶石灰岩色带 & 一键烘培 AO 压暗涂装
```json
// 5A: 先求解无断层 6 阶渐变色表（生存模式务必 exclude_gravity=true）
{"world_id":"gothic_realm","solve_palette_only":true,"gradient_stops":["#4A4946","#8B8477","#DDD7C9"],"gradient_steps":6,"exclude_gravity":true,"max_roughness":0.28,"face":"side"}

// 5B: 仅对暴露外墙石材绘制烘培 AO 压暗与底部风化（保留楼梯/半砖朝向）
{"world_id":"gothic_realm","bounds":[-24,64,-30,24,138,30],"gradient_stops":["#3E423C","#6E726B","#A29B8D","#D6CFC0"],"gradient_steps":6,
 "gradient_mode":"baked_ao","only_exposed":true,"preserve_properties":true,
 "mask":{"surface_filter":"sides_only","include_blocks":["stone_bricks","andesite","tuff_bricks","cobblestone"]}}
```

---

## 五、Rhai 程序化雕刻脚本（`ouranix_eval_sculpt` × 2）

### 脚本 1 · 哥特双层飞扶壁 + 压重墩与顶冠小尖饰（Flying Buttress & Pinnacle）
```rhai
// 沿中殿两侧 X = ±17 按 8 格开间生成双层飞扶壁、退台外墩与 7 格高 Pinnacle
let y_base = 64;
for side in [-1, 1] {
    for bz in [-16, -8, 0, 8, 16] {
        let px = side * 17;
        for dy in 0..=26 {
            let r = if dy < 4 { 2 } else { 1 };
            for dx in -r..=r {
                for dz in -1..=1 {
                    let b = if dy < 3 { "tuff_bricks" } else if (dx + dy + dz) % 5 == 0 { "cracked_stone_bricks" } else { "stone_bricks" };
                    set(px + dx, y_base + dy, bz + dz, b);
                }
            }
        }
        for dy in 27..=29 { set(px, y_base + dy, bz, "stone_brick_wall"); }
        for dy in 30..=31 { set(px, y_base + dy, bz, "andesite_wall"); }
        set(px, y_base + 32, bz, "iron_bars");
        set(px, y_base + 33, bz, "lightning_rod");
        for tier in [14, 21] {
            for step in 0..=10 {
                let t = step / 10.0;
                let ax = px - side * step;
                let ay = y_base + tier + to_int(6.5 * sin(t * 1.5708));
                set(ax, ay, bz, "stone_bricks");
                set(ax, ay + 1, bz, "tuff_brick_slab");
                if step % 2 == 1 { set(ax, ay - 1, bz, "stone_brick_wall"); }
            }
        }
    }
}
```

### 脚本 2 · 中世纪城堡悬挑堞口马道 + 尖券吊闸城门（Machicolation & Portcullis）
```rhai
// 沿 Z=0 雕出宽 25 格城堡门墙：护脚潮湿苔石、挑台落石孔、交替城堞与半降铁吊闸
let y0 = 64;
for x in -12..=12 {
    for y in y0..=(y0 + 13) {
        for z in -1..=2 {
            let in_gate = abs(x) <= 2 && (y - y0) < (7 - abs(x));
            if !in_gate {
                let b = if y < y0 + 2 { "mossy_stone_bricks" } else if hash2(x, y * 13 + z, 7) > 0.82 { "andesite" } else { "stone_bricks" };
                set(x, y, z, b);
            }
        }
    }
    set(x, y0 + 14, 0, "stone_brick_slab");
    set(x, y0 + 14, 1, "stone_brick_slab");
    if abs(x) % 2 == 0 { set(x, y0 + 13, -2, "stone_brick_stairs[facing=south,half=top]"); }
    set(x, y0 + 14, -2, "stone_bricks");
    if (x + 12) % 3 != 2 {
        set(x, y0 + 15, -2, "stone_bricks"); set(x, y0 + 16, -2, "stone_brick_slab");
    } else { set(x, y0 + 15, -2, "stone_brick_wall"); }
}
for gx in -2..=2 {
    for gy in (y0 + 4)..=(y0 + 7 - abs(gx)) { set(gx, gy, -1, "iron_bars"); }
}
```

---

## 六、按需展示实体点缀与生存交付

- **创意色彩模式（按需调用 `ouranix_spawn_display_entities`，统一打语义 `tag`）**：
  ```json
  {
    "world_id": "gothic_realm",
    "entries": [
      {"kind": "block_display", "tag": "cathedral_halo", "pos": [0.0, 84.5, -23.4], "block": "minecraft:gold_block", "scale": [0.25, 11.0, 0.25], "yaw": 0.0, "pitch": 0.0, "roll": 45.0, "bright": true},
      {"kind": "item_display", "tag": "tavern_sign", "pos": [36.2, 70.6, 14.5], "item": "minecraft:honey_bottle", "display_transform": "fixed", "scale": [0.85, 0.85, 0.85], "yaw": 30.0, "pitch": 0.0, "roll": -6.0}
    ]
  }
  ```
- **写实生存模式**：默认不调用 `ouranix_spawn_display_entities`，改用 `iron_chain` + `oak_hanging_sign` 与 `lantern[hanging=true]`；渐变替换保持 `exclude_gravity=true`；终审运行 `audit_craft(physical_only=true)` / `audit_interior` / `audit_floating` 后执行 `ouranix_resolve_world` → `ouranix_save_world`，按需导出 `.litematic`、潜影盒 BOM 总账与逐层说明书 `.html`。
