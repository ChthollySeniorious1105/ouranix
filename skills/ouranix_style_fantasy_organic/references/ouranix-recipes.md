# Ouranix 奇幻精灵与童话有机建筑可选工具配方库（Ouranix Recipes）

以下工具参数与 Rhai 脚本均使用合法 **MC `1.21.11`** 方块 ID。`parametric_roof` / `parametric_vault` 适合快速起型，前沿模型同样可直接用 `ouranix_eval_sculpt`（Rhai 曲线/放样/旋转体/SDF）或 `set_blocks` / `OuranixCanvas` 自由塑形并混搭组合。

---

## 一、精灵 Ogee 尖顶与童话歪斜翘檐（`ouranix_build_structure` · `parametric_roof`）

### 配方 1 · 精灵六角流线 Ogee 尖顶 & 童话高翘檐复折屋顶
```json
// 1A: 精灵六角 Ogee 反曲尖塔（下凹起翘 → 中段外鼓 → 尖顶锐收）
{"world_id":"fantasy_realm","kind":"parametric_roof","cx":0,"y":104,"cz":0,"w":15,"d":15,"h":24,"overhang":3,
 "footprint":"polygon","sides":6,"roof_type":"pyramid","profile":"ogee","curvature":0.44,"inflection":0.52,"corner_lift":3,
 "roof":"oxidized_cut_copper","trim":"pale_oak_planks","ridge":"gold_block","soffit":"birch_planks","auto_subblocks":true}

// 1B: 童话歪斜高翘檐人字歇山顶（适合林间小屋与魔法工坊）
{"world_id":"fantasy_realm","kind":"parametric_roof","cx":28,"y":74,"cz":14,"w":11,"d":15,"h":12,"overhang":3,
 "footprint":"rect","roof_type":"hip_and_gable","profile":"concave","curvature":0.42,"inflection":0.5,"corner_lift":4,
 "ridge_ratio":0.65,"ridge_axis":"z","roof":"dark_prismarine","trim":"spruce_planks","ridge":"weathered_cut_copper",
 "gable_wall":"white_terracotta","soffit":"stripped_spruce_log","auto_subblocks":true}
```

---

## 二、精灵星穹花窗穹顶与 Ogee 尖弧长廊（`parametric_vault`）

### 配方 2 · 带中央观星天窗的椭圆 Ogee 穹顶 & 紫晶花格星窗
```json
// 2A: 浮空魔法塔顶层观星穹顶（中央留出半径 3 格观星天窗 oculus_radius）
{"world_id":"fantasy_realm","kind":"parametric_vault","cx":0,"y":96,"cz":0,"vault_type":"dome","arch_profile":"ogee",
 "sharpness":0.62,"w":15,"d":15,"h":10,"spring_h":2,"sides":8,"oculus_radius":3,
 "web":"purple_terracotta","rib":"pale_oak_planks","trim":"amethyst_block"}

// 2B: 精灵水晶长廊尖弧肋拱（将 vault_type 改为 "rose_tracery" 可生成辐射晶花窗）
{"world_id":"fantasy_realm","kind":"parametric_vault","cx":0,"y":78,"cz":18,"vault_type":"ribbed","arch_profile":"elliptical",
 "sharpness":0.55,"w":9,"d":21,"h":8,"spring_h":3,"rib_spacing":6,
 "web":"calcite","rib":"smooth_sandstone","trim":"chiseled_quartz_block","glass":"cyan_stained_glass","glass_alt":"magenta_stained_glass"}
```

---

## 三、巨树旋转木梯、偏轴童话屋与 3D 曲线放样

### 配方 3 · 巨树塔内盘旋木梯（`interior_structure`）& 22.5° 歪斜童话屋（`ouranix_build_rotated`）
```json
// 3A: 活巨树主干内部盘旋楼板与轻盈木梯
{"world_id":"fantasy_realm","kind":"interior_structure","bounds":[-6,66,-6,6,95,6],"floor_height":5,"bay_size":4,"stair_type":"spiral",
 "floor":"pale_oak_planks","beam":"stripped_spruce_log","column":"pale_oak_log","column_base":"moss_block","light":"lantern"}

// 3B: 22.5° 偏轴水密童话小屋（树冠凌空拱桥用 kind="bridge_span"，整栋歪转用 "rotate_bounds"）
{"world_id":"fantasy_realm","kind":"pitched_hall","cx":28,"y":66,"cz":14,"yaw":22.5,"w":9,"d":13,"h":8,"watertight":true,"anti_alias":true,
 "wall":"white_terracotta","frame":"stripped_spruce_log","roof":"warped_planks","floor":"spruce_planks"}
```

### 配方 4 · 沿 3D 样条曲线生成弧形歪扭烟囱与树冠藤桥放样（`ouranix_sculpt_curve`）
```json
// 4A: S 形弧形歪扭烟囱（catmull_rom 顺滑穿出斜坡屋面）
{"world_id":"fantasy_realm","curve_type":"catmull_rom","points":[[31,72,16],[33,77,15],[32,82,14],[34,87,14]],"loft_bounds":[50,65,50,51,66,51],"step":0.4}

// 4B: 环绕巨树盘升的螺旋精灵空中步道（helix）
{"world_id":"fantasy_realm","curve_type":"helix","points":[[0,68,0],[0,94,0]],"radius":9.5,"turns":1.25,"loft_bounds":[55,65,50,57,66,50],"step":0.35}
```

---

## 四、CIELAB 油画色带求解与法线受光渐变涂装（`ouranix_replace_blocks`）

### 配方 5 · 求解 6 阶紫晶月光色带 & 向阳法线受光涂装（`directional_light`）
```json
// 5A: 实时读取图集求解 6 阶紫晶—白石油画渐变色带（生存模式改 exclude_gravity=true）
{"world_id":"fantasy_realm","solve_palette_only":true,"gradient_stops":["#241B44","#6F4F9A","#D8C8EA","#F4F0F8"],"gradient_steps":6,"exclude_gravity":false,"max_roughness":0.26,"face":"side"}

// 5B: 按 3D 法线与受光方向一键给精灵屋顶与菌伞画暖光冷影（换 "baked_ao" 可压暗檐底）
{"world_id":"fantasy_realm","bounds":[-20,64,-20,42,132,32],"gradient_stops":["#1E2E3B","#2F6E73","#5DB8A4","#D9E7C4"],"gradient_steps":6,
 "gradient_mode":"directional_light","sun_dir":[0.6,0.75,0.35],"only_exposed":true,"preserve_properties":true,
 "mask":{"surface_filter":"top_only","include_blocks":["oxidized_cut_copper","dark_prismarine","warped_planks","moss_block"]}}
```

---

## 五、Rhai 程序化雕刻脚本（`ouranix_eval_sculpt` × 2）

### 脚本 1 · 活巨树板根盘绕融合螺旋塔干（Living-Root Spiral Tower）
```rhai
// 在 (0,64,0) 雕出高 32 格、带 5 条扭曲抓地板根与螺旋空腔的活巨树塔干
let y0 = 64;
for dy in 0..=32 {
    let t = dy / 32.0;
    let cx = sin(t * 4.2) * 1.8;
    let cz = cos(t * 3.5) * 1.4;
    let r_base = 5.2 - t * 1.6 + if dy < 8 { (8 - dy) * 0.55 } else { 0.0 };
    let r_max = to_int(r_base) + 5;
    for dx in -r_max..=r_max {
        for dz in -r_max..=r_max {
            let fx = dx - cx; let fz = dz - cz;
            let dist = sqrt(fx * fx + fz * fz);
            let ang = atan2(fz, fx) + t * 2.4;
            let root_ridge = if dy < 12 { (1.0 - dy / 12.0) * 3.2 * max(0.0, sin(ang * 5.0)) } else { 0.45 * sin(ang * 5.0) };
            let r_outer = r_base + root_ridge + (fbm3(dx, y0 + dy, dz, 17) - 0.5) * 1.4;
            if dist <= r_outer && dist >= max(2.8, r_base - 2.0) {
                let b = if dy < 4 && root_ridge > 1.2 { "mangrove_roots" }
                    else if dy < 7 && hash2(dx, dz + dy * 7, 11) > 0.68 { "moss_block" }
                    else if hash2(dx * 5 + dy, dz * 3, 29) > 0.6 { "stripped_pale_oak_log" }
                    else { "pale_oak_log" };
                set(dx, y0 + dy, dz, b);
            }
        }
    }
}
```

### 脚本 2 · 浮空紫水晶簇与反重力荧光花藤云（Floating Crystal & Flora Cluster）
```rhai
// 在 (0,108,16) 悬空雕出凌空紫晶锥、混色粉樱浮空花云与垂吊发光浆果帘
let ox = 0; let oy = 108; let oz = 16;
for dy in -6..=8 {
    let r = max(0.0, (1.0 - abs(dy - 1) / 7.5) * 2.4);
    for dx in -3..=3 {
        for dz in -3..=3 {
            if sqrt(dx * dx + dz * dz) <= r {
                let b = if dy == 8 || dy == -6 { "amethyst_cluster" }
                    else if hash2(dx + dy * 5, dz, 31) > 0.72 { "crying_obsidian" } else { "amethyst_block" };
                set(ox + dx, oy + dy, oz + dz, b);
            }
        }
    }
}
// 环绕浮空混色花叶云与悬垂荧光浆果（树叶带 persistent=true 防自然凋落）
for k in 0..=5 {
    let ang = k * 1.047;
    let cx = ox + to_int(cos(ang) * 5.5); let cy = oy + (k % 3) - 1; let cz = oz + to_int(sin(ang) * 5.5);
    for dx in -2..=2 { for dy in -1..=2 { for dz in -2..=2 {
        if dx * dx + dy * dy * 2 + dz * dz <= 5 {
            let leaf = if dy > 0 { "cherry_leaves[persistent=true]" } else { "flowering_azalea_leaves[persistent=true]" };
            set(cx + dx, cy + dy, cz + dz, leaf);
        }
    }}}
    set(cx, cy - 2, cz, "spore_blossom");
    for v in 2..=(4 + k % 3) { set(cx + 1, cy - v, cz, "cave_vines[berries=true]"); }
}
```

---

## 六、按需展示实体点缀与生存交付

- **创意色彩模式（按需调用 `ouranix_spawn_display_entities`，统一打语义 `tag`）**：
  ```json
  {
    "world_id": "fantasy_realm",
    "entries": [
      {"kind": "block_display", "tag": "arcane_halo", "pos": [0.0, 129.5, 0.0], "block": "minecraft:amethyst_block", "scale": [0.25, 7.5, 0.25], "yaw": 25.0, "pitch": 32.0, "roll": 0.0, "bright": true},
      {"kind": "text_display", "tag": "elven_runes", "pos": [0.0, 114.2, 16.0], "text": "✦ AELORIA ✦", "text_color": "#E2B8FF", "background": 0, "billboard": "vertical", "scale": [1.4, 1.4, 1.4]}
    ]
  }
  ```
- **写实生存模式**：默认不调用 `ouranix_spawn_display_entities`，浮空花云改以 `copper_chain` / 弯枝与实体岩桥拉结，保持 `exclude_gravity=true`；终审运行 `audit_craft(physical_only=true)` / `audit_interior` / `audit_floating` 后执行 `ouranix_resolve_world` → `ouranix_save_world`，按需导出 `.litematic`、潜影盒 BOM 与逐层建造说明书 `.html`。
