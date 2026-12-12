# 日式和风古建 · Ouranix 可选工具配方与 Rhai 脚本库

> 参数与方块 ID 均对齐 **Ouranix MCP** 与 **MC Java `1.21.11`**（默认版本）。以下 `build_structure` / `sculpt_curve` 调用为可选快速起点——前沿模型同样可直接用 `ouranix_eval_sculpt`（Rhai 曲线/镜像/旋转体/SDF）或 `set_blocks` / `OuranixCanvas` 自由塑形，分阶段用 `capture_camera(quality="vanilla")` 核验比例。

---

## 一、可选参数化入母屋/唐破风与柱网起点（`ouranix_build_structure`）

### 1. 天守阁入母屋主顶（低平微翘）+ 玄关弓形唐破风（`profile="ogee"`）
```json
// 天守阁主顶 (入母屋 hip_and_gable + 柔和凹曲 concave)
{ "tool": "ouranix_build_structure", "args": {
  "world_id": "shirasagi_castle", "part_id": "main_roof", "kind": "parametric_roof",
  "cx": 0, "y": 86, "cz": 0, "w": 21, "d": 15, "h": 7, "overhang": 3,
  "footprint": "rect", "roof_type": "hip_and_gable", "profile": "concave", "curvature": 0.30, "inflection": 0.30,
  "corner_lift": 1.2, "ridge_ratio": 0.54, "ridge_axis": "x", "roof": "minecraft:deepslate_tiles", "trim": "minecraft:calcite",
  "ridge": "minecraft:polished_blackstone", "gable_wall": "minecraft:calcite", "soffit": "minecraft:stripped_spruce_log", "auto_subblocks": true
}}
// 玄关弓形唐破风 (gable + 反曲波浪 ogee) — 町家切妻改 profile="concave", curvature=0.22, corner_lift=0.4
{ "tool": "ouranix_build_structure", "args": {
  "world_id": "shirasagi_castle", "part_id": "karahafu_porch", "kind": "parametric_roof",
  "cx": 0, "y": 76, "cz": 10, "w": 9, "d": 5, "h": 4, "overhang": 2,
  "footprint": "rect", "roof_type": "gable", "profile": "ogee", "curvature": 0.55, "inflection": 0.50,
  "corner_lift": 0.5, "ridge_ratio": 1.0, "ridge_axis": "z", "roof": "minecraft:deepslate_tiles", "trim": "minecraft:calcite",
  "ridge": "minecraft:gold_block", "gable_wall": "minecraft:stripped_dark_oak_log", "soffit": "minecraft:spruce_planks", "auto_subblocks": true
}}
```

### 2. 朱红太鼓桥拱跨（`parametric_vault`）与天守/町家多层柱网（`interior_structure`）
```json
{ "tool": "ouranix_build_structure", "args": {
  "world_id": "shirasagi_castle", "part_id": "taiko_bridge", "kind": "parametric_vault",
  "cx": 0, "y": 64, "cz": 26, "w": 11, "d": 5, "h": 5,
  "vault_type": "barrel", "material": "minecraft:spruce_planks", "rib_material": "minecraft:mangrove_planks"
}}
{ "tool": "ouranix_build_structure", "args": {
  "world_id": "shirasagi_castle", "part_id": "castle_interior", "kind": "interior_structure",
  "cx": 0, "y": 74, "cz": 0, "w": 19, "d": 13, "h": 12,
  "floor_height": 5, "bay_size": 4, "stair_type": "straight", "floor": "minecraft:bamboo_mosaic",
  "beam": "minecraft:stripped_dark_oak_log", "column": "minecraft:stripped_spruce_log",
  "column_base": "minecraft:polished_andesite", "light": "minecraft:lantern[hanging=true]"
}}
```

---

## 二、斜向鸟居/太鼓桥（`ouranix_build_rotated`）与参道放样（`ouranix_sculpt_curve`）

### 1. 30° 斜跨朱红太鼓桥 & 沿山道旋转排布千本鸟居
```json
{ "tool": "ouranix_build_rotated", "args": {
  "world_id": "shirasagi_castle", "kind": "bridge_span", "cx": -18, "y": 65, "cz": 16, "yaw": 30.0,
  "length": 13, "width": 4, "arch_height": 4, "watertight": true, "anti_alias": true,
  "deck": "minecraft:spruce_slab[type=top]", "arch": "minecraft:red_nether_bricks", "railing": "minecraft:mangrove_fence"
}}
```
> 斜向千本鸟居或斜街町家：先在正交区雕好单体，再调用 `ouranix_build_rotated(kind="rotate_bounds", bounds=[...], yaw=..., watertight=true, anti_alias=true)`，或直接在 `eval_sculpt` 中按旋转矩阵铺设。

### 2. 山腰蛇行石阶参道 / 鸟居弧形笠木放样（`loft_bounds`）
先雕 1 截石阶参道或鸟居截面，再沿 `catmull_rom` / `bezier` 曲线放样：
```json
{ "tool": "ouranix_sculpt_curve", "args": {
  "world_id": "shirasagi_castle", "curve_type": "catmull_rom",
  "points": [[0,64,34], [6,66,44], [14,69,52], [10,73,62], [2,77,70]],
  "loft_bounds": [90, 64, 90, 96, 71, 91], "slice_axis": "auto", "auto_resolve": true
}}
```

---

## 三、CIELAB 色号求解与白漆喰/石垣烘培 AO（`ouranix_replace_blocks`）

### 1. 按 Hex 自动求解平滑石垣/丹枫色带（生存向传 `exclude_gravity=true`）
```json
{ "tool": "ouranix_replace_blocks", "args": {
  "world_id": "shirasagi_castle", "solve_palette_only": true,
  "gradient_stops": ["#4A4D4B", "#6F726B", "#95978E"], "gradient_steps": 6,
  "exclude_gravity": true, "max_roughness": 0.26
}}
```

### 2. 给白漆喰墙面扫檐下阴影 AO & 石垣根部青苔渐变
```json
{ "tool": "ouranix_replace_blocks", "args": {
  "world_id": "shirasagi_castle", "bounds": [-22, 62, -18, 22, 95, 18],
  "gradient_stops": ["#B8B5AD", "#DCD9D1", "#F2F0EA"], "gradient_steps": 6,
  "gradient_mode": "baked_ao", "only_exposed": true,
  "mask": { "surface_filter": "sides_only", "include_blocks": ["minecraft:calcite", "minecraft:white_concrete"], "exclude_blocks": ["minecraft:deepslate_tiles"] }
}}
```
> 石垣底部青苔渐变改 `"gradient_mode": "vertical"`, `"gradient_stops": ["#3D4D33","#5E635A","#8B8D84"]`；红枫树冠受光改 `"gradient_mode": "directional_light"`, `"gradient_stops": ["#7C1E1B","#C24322","#E8832A","#F3BE48"]`。

---

## 四、日式专精 Rhai 程序化雕刻脚本（`ouranix_eval_sculpt`）

### 脚本 A：天守阁「扇の勾配」抛物线弧面石垣与算木积转角（Flared Parabolic *Ishigaki*）
```rhai
let cx = 0; let y0 = 62; let cz = 0; let h = 12; let top_hw = 11.0; let top_hd = 8.0; let flare = 5.5;
let stones = ["minecraft:tuff", "minecraft:andesite", "minecraft:cobblestone", "minecraft:stone"];
for dy in 0..=h {
    let t = dy / (h * 1.0);
    let spread = flare * pow(1.0 - t, 2.2); // 扇の勾配：下缓外撇，上段渐陡近垂直
    let hw = to_int(top_hw + spread); let hd = to_int(top_hd + spread);
    for dx in -hw..=hw {
        for dz in -hd..=hd {
            if abs(dx) == hw || abs(dz) == hd || dy == h {
                let x = cx + dx; let y = y0 + dy; let z = cz + dz;
                let qx = hw - abs(dx); let qz = hd - abs(dz); // 四角奇偶层长短交错“算木积”
                let quoin = ((dy % 2 == 0) && ((qx <= 2 && qz == 0) || (qz <= 1 && qx == 0)))
                         || ((dy % 2 == 1) && ((qz <= 2 && qx == 0) || (qx <= 1 && qz == 0)));
                let blk = if dy == h { "minecraft:polished_andesite" }
                          else if quoin { if dy % 2 == 0 { "minecraft:tuff_bricks" } else { "minecraft:polished_andesite" } }
                          else if dy <= 2 && fbm3(x * 0.3, y * 0.3, z * 0.3, 9) > 0.45 { "minecraft:mossy_cobblestone" }
                          else { stones[to_int(clamp(fbm3(x * 0.28, y * 0.28, z * 0.28, 21) * 4.0, 0.0, 3.99))] };
                set(x, y, z, blk);
            }
        }
    }
}
```

### 脚本 B：枯山水波纹白砂庭园与青苔三尊石组（*Karesansui* Raked Gravel & Moss Stones）
```rhai
let x0 = 16; let x1 = 36; let z0 = -10; let z1 = 10; let y0 = 64;
let rocks = [[23, -2, 3.2, 4], [27, 2, 2.2, 3], [21, 3, 1.8, 2]]; // [rx, rz, 半径, 高度]
for x in x0..=x1 {
    for z in z0..=z1 {
        let min_d = 99.0;
        for r in rocks { let d = sqrt(pow(x - r[0], 2.0) + pow(z - r[1], 2.0)) - r[2]; if d < min_d { min_d = d; } }
        let ridge = if min_d < 3.5 { to_int(floor(min_d * 1.15)) % 2 == 0 } else { (z % 2) == 0 }; // 绕石涡纹 + 外围直纹
        set(x, y0, z, if min_d < 0.8 { "minecraft:moss_block" } else if ridge { "minecraft:calcite" } else { "minecraft:diorite" });
        if min_d < 0.8 && min_d >= 0.0 && hash2(x, z, 7) > 0.55 { set(x, y0 + 1, z, "minecraft:moss_carpet"); }
    }
}
for r in rocks {
    let rx = r[0]; let rz = r[1]; let rad = r[2] - 0.6; let rh = r[3];
    for dy in 1..=rh {
        let s = 1.0 - (dy / (rh * 1.35));
        for dx in -3..=3 { for dz in -3..=3 {
            if sqrt(dx * dx + dz * dz) <= rad * s + (fbm3(rx + dx, y0 + dy, rz + dz, 41) - 0.5) * 0.8 {
                set(rx + dx, y0 + dy, rz + dz, if dy == 1 { "minecraft:cobbled_deepslate" } else { "minecraft:tuff" });
            }
        } }
    }
}
```

---

## 五、按需展示实体（仅创意/授权）与生存交付

- **仅在创意模式或用户明确授权时**调用 `ouranix_spawn_display_entities` 雕神社神额、暖帘与纸垂（生存模式默认关闭）：
```json
{ "tool": "ouranix_spawn_display_entities", "args": {
  "world_id": "shirasagi_castle", "entries": [
    { "kind": "text_display", "tag": "shrine_plaque", "pos": [0.5, 71.2, 34.0], "text": "稲荷大社", "text_color": "#F3D37A", "background": 1610612736, "scale": [1.5, 1.5, 1.5], "billboard": "fixed", "yaw": 0.0 },
    { "kind": "block_display", "tag": "shide_paper", "pos": [0.5, 70.1, 33.8], "block": "minecraft:white_concrete", "scale": [0.18, 0.55, 0.05], "yaw": 0.0, "pitch": 0.0, "roll": 18.0 }
  ]
}}
```
- **生存交付**：终审跑 `audit_craft(physical_only=true)` / `audit_interior` / `audit_floating` → `ouranix_resolve_world` → `ouranix_save_world` → 按需导出 `.litematic` + 生存材料总账 BOM + 逐层建造说明书 `.html`。
