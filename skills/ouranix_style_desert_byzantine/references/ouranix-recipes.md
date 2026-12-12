# 荒漠 / 丝路 / 伊斯兰与拜占庭 · Ouranix 可选工具配方与 Rhai 脚本（Recipes）

以下参数起点与 Rhai 脚本均使用合法 MC `1.21.11` 方块 ID。`parametric_roof` / `parametric_vault` 适合快速出主体骨架，前沿模型同样可直接用 `ouranix_eval_sculpt`（Rhai 旋转体/曲线/镜像/SDF）或 `set_blocks` / `OuranixCanvas` 自由塑形并混搭组合。

---

## 一、参数化洋葱顶、拜占庭帆拱穹顶与中庭内构

### 1. 饱满松石鎏金洋葱穹顶（`ouranix_build_structure`）
```json
{
  "world_id": "silkroad_oasis", "kind": "parametric_roof",
  "cx": 0, "y": 86, "cz": 0, "w": 18, "d": 18, "h": 17, "overhang": 0.5,
  "footprint": "ellipse", "roof_type": "pyramid", "profile": "onion",
  "curvature": 0.95, "inflection": 0.42, "auto_subblocks": true,
  "roof": "prismarine_bricks", "trim": "gold_block", "ridge": "gold_block"
}
```
> **八角反曲丝路亭顶**：将 `footprint` 改为 `"polygon"`, `sides: 8`, `profile: "ogee"`, `curvature: 0.72`，即刻生成八脊金边水亭/宣礼塔顶盖。

### 2. 拜占庭帆拱大穹顶 / 马蹄拱廊 / 几何花窗（`ouranix_build_structure`）
```json
{
  "world_id": "silkroad_oasis", "kind": "parametric_vault",
  "cx": 0, "y": 78, "cz": -34, "w": 24, "d": 24, "h": 12, "spring_h": 2,
  "vault_type": "dome", "arch_profile": "semicircular", "sides": 0, "oculus_radius": 2.0,
  "web": "weathered_copper", "rib": "smooth_sandstone", "trim": "gold_block",
  "glass": "yellow_stained_glass", "glass_alt": "cyan_stained_glass"
}
```
> **马蹄拱筒廊 & 几何星窗**：中庭拱廊设 `vault_type: "barrel"`, `arch_profile: "horseshoe"`, `web: "smooth_sandstone"`, `rib: "red_sandstone"`；镂空星窗设 `vault_type: "rose_tracery"`, `sides: 8`, `rib: "cut_sandstone"`。

### 3. 商队旅馆 / 宫殿双层拱廊内构与旋梯（`ouranix_build_structure`）
```json
{
  "world_id": "silkroad_oasis", "kind": "interior_structure",
  "bounds": [-16, 65, -14, 16, 84, 14], "floor_height": 6, "bay_size": 5,
  "floors": true, "columns": true, "stairs": true, "trusses": false, "stair_type": "spiral",
  "floor": "smooth_sandstone", "beam": "stripped_spruce_log", "column": "sandstone_wall",
  "column_base": "chiseled_sandstone", "light": "copper_lantern[hanging=true]"
}
```

---

## 二、斜向巴扎亭阁 & 曲线沙漠渡槽 / 悬垂彩绸

### 4. 30° 斜向丝路巴扎亭阁与石拱渡槽跨（`ouranix_build_rotated`）
```json
{
  "world_id": "silkroad_oasis", "kind": "bridge_span",
  "cx": 28, "y": 74, "cz": 16, "yaw": 30.0, "pitch": 0.0, "roll": 0.0,
  "w": 7, "h": 11, "d": 32, "watertight": true, "anti_alias": true,
  "wall": "smooth_sandstone", "trim": "cut_sandstone", "floor": "prismarine_bricks", "roof": "sandstone_slab"
}
```

### 5. 沙漠高架石拱渡槽 & 巴扎悬链彩绸放样（`ouranix_sculpt_curve`）
```json
{
  "world_id": "silkroad_oasis", "curve_type": "catmull_rom",
  "points": [[-36, 78, 22], [-18, 78, 26], [0, 77, 24], [18, 77, 18], [34, 76, 10]],
  "cross_section": "arch_rib", "r_start": 2.2, "r_end": 2.0,
  "palette": ["smooth_sandstone", "cut_sandstone", "sandstone"],
  "support_pillars_every": 7, "support_block": "smooth_sandstone"
}
```
> **跨街巴扎彩幔悬链放样**：雕一段 `3×2×1` 彩色帆布灯笼截面 `loft_bounds`，调 `ouranix_sculpt_curve(curve_type="catenary", points=[[-6,73,8],[6,73,12]], sag=1.8, loft_bounds=[90,64,90,92,65,90], auto_resolve=true)`。

---

## 三、CIELAB 色号求解与烈日冷影涂装（`ouranix_replace_blocks`）

```json
// 1) 求解 6 阶撒马尔罕松石鎏金感知色带（exclude_gravity=true 保障生存不塌沙）
{ "world_id": "silkroad_oasis", "solve_palette_only": true, "gradient_stops": ["#1B3B6F", "#1F8A8C", "#D6A849", "#E9D9B4"], "gradient_steps": 6, "exclude_gravity": true, "max_roughness": 0.26, "face": "side" }

// 2) 对古城立面一键绘出沙漠烈日方向光（背阴拱龛冷紫褐，向阳面暖金砂岩）
{
  "world_id": "silkroad_oasis", "bounds": [-28, 64, -28, 28, 92, 28],
  "gradient_stops": ["#5E453B", "#B88A5E", "#DFC28D", "#EFE2BE"], "gradient_steps": 5,
  "gradient_mode": "directional_light", "sun_dir": [0.6, 0.7, 0.35], "only_exposed": true,
  "preserve_properties": true, "gradient_jitter": 0.15,
  "mask": { "surface_filter": "sides_only", "include_blocks": ["sandstone", "smooth_sandstone", "cut_sandstone", "mud_bricks"] }
}
```

---

## 四、2 套定制 Rhai 程序化雕刻脚本（`ouranix_eval_sculpt`）

### 脚本 1：阶梯 *Muqarnas* 钟乳叠涩深凹 *Iwan* 门楼（4 格深阴影龛 + 青金釉框）
```rhai
// params: cx=0, y0=65, cz=18, hw=8, h_frame=19, depth=5 (门面朝 +Z)
fill(cx - hw, y0, cz - depth, cx + hw, y0 + h_frame, cz, "smooth_sandstone");
for y in y0..=(y0 + h_frame) {
    set(cx - hw, y, cz, "lapis_block"); set(cx + hw, y, cz, "lapis_block");
    set(cx - hw + 1, y, cz, "cyan_glazed_terracotta[facing=south]"); set(cx + hw - 1, y, cz, "cyan_glazed_terracotta[facing=south]");
}
fill(cx - hw, y0 + h_frame, cz, cx + hw, y0 + h_frame, cz, "lapis_block");
fill(cx - hw + 1, y0 + h_frame - 1, cz, cx + hw - 1, y0 + h_frame - 1, cz, "gold_block");
let arch_w = hw - 3; let spring_y = y0 + 8; let arch_h = 8.0;
for dz in 0..=(depth - 1) {
    let shrink = to_float(dz) * 0.55;
    for dx in -arch_w..=arch_w {
        for y in y0..=(y0 + h_frame - 2) {
            let fx = abs(to_float(dx)); let fy = to_float(y - spring_y);
            let inside = if y < spring_y { fx <= (to_float(arch_w) - shrink * 0.45) } else {
                let su = to_float(to_int(clamp(fy / arch_h, 0.0, 1.0) * 4.0)) / 4.0;
                (fy <= arch_h - to_float(dz) * 0.7) && (fx <= (to_float(arch_w) - shrink) * (1.0 - su * su * 0.92))
            };
            if inside { set(cx + dx, y, cz - dz, "air"); }
        }
    }
}
fill(cx - 1, y0, cz - depth, cx + 1, y0 + 3, cz - depth, "air");
fill(cx - 2, y0 + 4, cz - depth, cx + 2, y0 + 5, cz - depth, "blue_glazed_terracotta[facing=south]");
set(cx, y0 + 6, cz - depth + 1, "copper_lantern[hanging=true]");
```

### 脚本 2：八角开窗鼓座 + 瓜棱松石鎏金洋葱穹顶与金刹尖
```rhai
// params: cx=0, y_drum=82, cz=0, r_drum=7.5, h_drum=5, h_dome=15
let ir = to_int(r_drum * 1.35) + 2;
for dy in 0..h_drum {
    for dx in -ir..=ir {
        for dz in -ir..=ir {
            let ax = abs(to_float(dx)); let az = abs(to_float(dz));
            let m1 = if ax > az { ax } else { az }; let m2 = (ax + az) * 0.7071;
            let oct = if m1 > m2 { m1 } else { m2 };
            if oct <= r_drum && oct >= r_drum - 1.3 {
                let sec = (atan2(to_float(dz), to_float(dx)) + PI) / (TAU / 8.0);
                let blk = if (dy >= 1 && dy <= h_drum - 2) && (abs(sec - to_float(to_int(sec - 0.5))) < 0.14) { "cyan_stained_glass" }
                    else if dy == h_drum - 1 { "chiseled_sandstone" } else { "smooth_sandstone" };
                set(cx + dx, y_drum + dy, cz + dz, blk);
            }
        }
    }
}
for dy in 0..=h_dome {
    let t = to_float(dy) / to_float(h_dome);
    let r_base = if t < 0.36 { r_drum * (0.94 + 0.30 * sin((t / 0.36) * PI * 0.5)) }
        else { let u = clamp(1.0 - (t - 0.36) / 0.64, 0.0, 1.0); r_drum * 1.24 * u * sqrt(u) };
    for dx in -ir..=ir {
        for dz in -ir..=ir {
            let r = hypot(to_float(dx), to_float(dz)); let rib = cos(atan2(to_float(dz), to_float(dx)) * 12.0);
            let rl = r_base + (if t < 0.85 { rib * 0.42 } else { 0.0 });
            if r <= rl && r >= clamp(rl - 1.45, 0.0, 99.0) {
                let blk = if rib > 0.78 && t > 0.08 && t < 0.88 { "gold_block" } else if t > 0.55 { "oxidized_copper" } else { "prismarine_bricks" };
                set(cx + dx, y_drum + h_drum + dy, cz + dz, blk);
            }
        }
    }
}
let yt = y_drum + h_drum + h_dome;
set(cx, yt + 1, cz, "gold_block"); set(cx, yt + 2, cz, "lightning_rod[facing=up]");
set(cx, yt + 3, cz, "gold_block"); set(cx, yt + 4, cz, "end_rod[facing=up]");
```

---

## 五、按需创意展示实体微雕（`ouranix_spawn_display_entities`）

> **按需开关**：仅在色彩流/创意模式或用户明确授权启用展示实体时调用（生存模式默认关闭），按语义 `tag` 分组管理。

```json
{
  "world_id": "silkroad_oasis",
  "entries": [
    { "kind": "block_display", "tag": "bazaar_awning", "pos": [8.0, 71.6, 12.0], "block": "minecraft:red_wool", "scale": [3.8, 0.14, 2.4], "yaw": 15.0, "pitch": 18.0, "roll": 0.0, "bright": false },
    { "kind": "block_display", "tag": "mosaic_lantern", "pos": [0.5, 72.8, 15.5], "block": "minecraft:ochre_froglight", "scale": [0.48, 0.72, 0.48], "yaw": 45.0, "pitch": 0.0, "roll": 0.0, "bright": true },
    { "kind": "block_display", "tag": "mosaic_lantern", "pos": [0.5, 72.8, 15.5], "block": "minecraft:gold_block", "scale": [0.56, 0.14, 0.56], "yaw": 0.0, "pitch": 0.0, "roll": 0.0, "bright": true }
  ]
}
```
