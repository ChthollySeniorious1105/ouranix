# 蒸汽朋克与维多利亚工业 · Ouranix 可选工具配方与 Rhai 脚本（Recipes）

以下参数起点与 Rhai 脚本均使用合法 MC `1.21.11` 方块 ID。`parametric_roof` / `parametric_vault` 适合快速搭骨架，前沿模型同样可直接用 `ouranix_eval_sculpt`（Rhai 曲线/旋转体/SDF）或 `set_blocks` / `OuranixCanvas` 自由雕刻并混搭组合。

---

## 一、参数化屋顶、铸铁穹顶与工业内构

### 1. 维多利亚氧化铜孟莎顶（`ouranix_build_structure`）
```json
{
  "world_id": "steampunk_port", "kind": "parametric_roof",
  "cx": 0, "y": 84, "cz": 0, "w": 26, "d": 18, "h": 11, "overhang": 2.0,
  "footprint": "rect", "roof_type": "mansard", "profile": "concave",
  "curvature": 0.48, "inflection": 0.42, "auto_subblocks": true,
  "roof": "weathered_cut_copper", "trim": "polished_deepslate", "ridge": "oxidized_cut_copper"
}
```

### 2. 铸铁玻璃温室穹顶 & 钟楼表盘（`ouranix_build_structure`）
```json
{
  "world_id": "steampunk_port", "kind": "parametric_vault",
  "cx": 32, "y": 78, "cz": 0, "w": 22, "d": 22, "h": 13, "spring_h": 3,
  "vault_type": "dome", "arch_profile": "semicircular", "sides": 12, "oculus_radius": 2.5,
  "web": "light_gray_stained_glass", "rib": "polished_deepslate",
  "trim": "weathered_cut_copper", "glass": "glass", "glass_alt": "white_stained_glass"
}
```
> **钟楼发光表盘**：同工具改 `vault_type: "rose_tracery"`, `w: 10, h: 10, sides: 12`, `rib: "polished_deepslate"`, `trim: "gold_block"`, `glass: "ochre_froglight"`, `glass_alt: "white_stained_glass"`。

### 3. 工厂钢格栅楼板、柱网与螺旋钢梯（`ouranix_build_structure`）
```json
{
  "world_id": "steampunk_port", "kind": "interior_structure",
  "bounds": [-12, 66, -8, 12, 86, 8], "floor_height": 6, "bay_size": 6,
  "floors": true, "columns": true, "stairs": true, "trusses": true, "stair_type": "spiral",
  "floor": "copper_grate", "beam": "polished_deepslate", "column": "deepslate_brick_wall",
  "column_base": "chiseled_tuff_bricks", "light": "copper_lantern[hanging=true]"
}
```

---

## 二、斜向高架蒸汽桥 & 弯曲管道 / 悬链锚缆

### 4. 25° 斜向红砖铸铁蒸汽高架桥（`ouranix_build_rotated`）
```json
{
  "world_id": "steampunk_port", "kind": "bridge_span",
  "cx": -22, "y": 80, "cz": 18, "yaw": 25.0, "pitch": 0.0, "roll": 0.0,
  "w": 9, "h": 12, "d": 38, "watertight": true, "anti_alias": true,
  "wall": "bricks", "trim": "polished_deepslate", "floor": "deepslate_tiles", "roof": "copper_grate"
}
```

### 5. 大跨度弯曲氧化铜蒸汽主管 & 悬链线放样（`ouranix_sculpt_curve`）
```json
{
  "world_id": "steampunk_port", "curve_type": "catmull_rom",
  "points": [[-10, 72, 9], [-4, 78, 13], [6, 81, 13], [16, 76, 8], [24, 74, 2]],
  "cross_section": "circle", "r_start": 1.6, "r_end": 1.4,
  "palette": ["copper_block", "exposed_copper", "weathered_copper"],
  "support_pillars_every": 9, "support_block": "deepslate_brick_wall"
}
```
> **悬链线缆索 / 空中管廊放样**：雕一小段 `3×3×1` 截面 `loft_bounds`，调 `ouranix_sculpt_curve(curve_type="catenary", points=[[0,104,0],[24,100,18]], sag=4.5, loft_bounds=[90,64,90,92,66,90], auto_resolve=true)`。

---

## 三、CIELAB 色号求解与烘培烟熏 / 铜绿氧化（`ouranix_replace_blocks`）

```json
// 1) 求解 6 阶雾都红砖→铜绿感知色带（只求解不改块）
{ "world_id": "steampunk_port", "solve_palette_only": true, "gradient_stops": ["#2B262B", "#6D3B32", "#B86B43", "#5A9E8F"], "gradient_steps": 6, "exclude_gravity": true, "max_roughness": 0.28, "face": "side" }

// 2) 对铜顶与外露管网一键 baked_ao 上色（檐底烟熏暗红，迎雨顶面自然氧化变青）
{
  "world_id": "steampunk_port", "bounds": [-16, 83, -12, 16, 98, 12],
  "gradient_stops": ["#3B2B28", "#B56241", "#78967B", "#4F9B88"], "gradient_steps": 5,
  "gradient_mode": "baked_ao", "only_exposed": true, "preserve_properties": true, "gradient_jitter": 0.16,
  "mask": { "surface_filter": "any", "include_blocks": ["copper_block", "cut_copper", "exposed_copper", "weathered_cut_copper"] }
}
```

---

## 四、2 套定制 Rhai 程序化雕刻脚本（`ouranix_eval_sculpt`）

### 脚本 1：3D 立体黄铜齿轮（凸出轴毂 + 镂空辐条 + 斜齿 + 铆钉）
```rhai
// params: cx=0, cy=78, cz=-10, r_out=9.5, teeth=12, spokes=6, depth=3
let ir = to_int(r_out) + 3; let r_rim_in = r_out - 2.2; let r_hub = 2.4;
for dx in -ir..=ir {
    for dy in -ir..=ir {
        let r = hypot(to_float(dx), to_float(dy)); let ang = atan2(to_float(dy), to_float(dx));
        let in_tooth = (r >= r_out - 0.5) && (r <= r_out + 1.8) && (cos(ang * to_float(teeth)) > 0.22);
        let in_rim = (r >= r_rim_in) && (r <= r_out);
        let in_spoke = (r > r_hub - 0.4) && (r < r_rim_in + 0.4) && (cos(ang * to_float(spokes)) > 0.86);
        let in_hub = r <= r_hub;
        if in_tooth || in_rim || in_spoke || in_hub {
            let zh = if in_hub { depth / 2 + 1 } else if in_spoke { 0 } else { depth / 2 };
            for dz in -zh..=zh {
                let blk = if in_hub { if r < 1.1 { "iron_block" } else { "polished_deepslate" } }
                    else if in_tooth { "honeycomb_block" } else if in_spoke { "exposed_copper" }
                    else if (dz == zh || dz == -zh) && (hash2(dx * 7, dy * 11, 31) > 0.72) { "chiseled_copper" }
                    else { "copper_block" };
                set(cx + dx, cy + dy, cz + dz, blk);
            }
            if in_rim && (r > r_rim_in + 0.7) && (r < r_out - 0.7) && (abs(sin(ang * to_float(teeth))) < 0.14) {
                set(cx + dx, cy + dy, cz - (depth / 2) - 1, "polished_blackstone_button[face=wall,facing=north]");
            }
        }
    }
}
```

### 脚本 2：硬式齐柏林飞艇（3:1 流线椭球艇囊 + 黄铜肋带 + 十字尾翼 + 木铜吊舱）
```rhai
// params: cx=0, cy=114, cz=0, rx=24.0, ry=8.0, rz=8.0
let ix = to_int(rx) + 2; let iy = to_int(ry) + 2; let iz = to_int(rz) + 2;
for dx in -ix..=ix {
    let nx = to_float(dx) / rx;
    let edge_z = to_int(rz * sqrt(clamp(1.0 - nx * nx, 0.0, 1.0))) - 1;
    for dy in -iy..=iy {
        let ny = to_float(dy) / ry;
        for dz in -iz..=iz {
            let nz = to_float(dz) / rz; let d2 = nx * nx + ny * ny + nz * nz;
            if d2 <= 1.0 && d2 >= 0.78 {
                let az = if dz < 0 { -dz } else { dz };
                let blk = if (dx % 7 == 0) || (dy == 0 && az >= edge_z) { "copper_block" }
                    else if ny > 0.35 { "calcite" } else if ny > -0.2 { "white_wool" } else { "light_gray_terracotta" };
                set(cx + dx, cy + dy, cz + dz, blk);
            }
        }
    }
}
fill(cx - ix + 2, cy - 8, cz, cx - ix + 10, cy + 8, cz, "red_terracotta");
fill(cx - ix + 2, cy, cz - 8, cx - ix + 10, cy, cz + 8, "yellow_terracotta");
for sx in [-8, -2, 4, 10] {
    for sy in 1..=4 { set(cx + sx, cy - iy + 1 - sy, cz - 2, "copper_chain[axis=y]"); set(cx + sx, cy - iy + 1 - sy, cz + 2, "copper_chain[axis=y]"); }
}
let gy = cy - iy - 4;
fill(cx - 9, gy - 2, cz - 3, cx + 11, gy + 1, cz + 3, "dark_oak_planks");
fill(cx - 8, gy - 1, cz - 2, cx + 10, gy + 1, cz + 2, "air");
fill(cx + 6, gy, cz - 3, cx + 11, gy, cz + 3, "yellow_stained_glass");
fill(cx - 9, gy - 3, cz - 2, cx + 11, gy - 3, cz + 2, "copper_block");
set(cx + 12, gy - 2, cz, "lightning_rod[facing=east]"); set(cx + 8, gy, cz, "copper_lantern[hanging=false]");
```

---

## 五、按需创意展示实体微雕（`ouranix_spawn_display_entities`）

> **按需开关**：仅在色彩流/创意模式或用户明确授权启用展示实体时调用（生存模式默认关闭），按语义 `tag` 分组管理。

```json
{
  "world_id": "steampunk_port",
  "entries": [
    { "kind": "block_display", "tag": "clocktower_hands", "pos": [0.0, 96.5, -9.35], "block": "minecraft:gold_block", "scale": [0.22, 3.6, 0.14], "yaw": 0.0, "pitch": 0.0, "roll": 52.0, "bright": true },
    { "kind": "block_display", "tag": "clocktower_hands", "pos": [0.0, 96.5, -9.42], "block": "minecraft:polished_blackstone", "scale": [0.16, 4.8, 0.12], "yaw": 0.0, "pitch": 0.0, "roll": -38.0, "bright": true },
    { "kind": "text_display", "tag": "foundry_sign", "pos": [0.5, 76.4, -10.4], "text": "ROYAL AETHER FOUNDRY · EST. 1889", "text_color": "#F3C669", "bold": true, "background": 1610612736, "billboard": "fixed", "bright": true }
  ]
}
```
