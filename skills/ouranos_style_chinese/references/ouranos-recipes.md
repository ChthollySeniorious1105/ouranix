# 中式古建与东方园林 · Ouranos v1.0.10 专精实战配方库

> 全部 JSON 参数与方块 ID 严格对齐 **Ouranos v1.0.10 Pro MCP（49 工具）** 与 **MC Java `1.21.11`**。每执行 1~2 步即调 `ouranos_capture_camera(quality="vanilla")` 审图，终审必跑 `ouranos_inspect_region(mode="audit_chinese")`！

---

## 一、规范奇数开间柱网（自动清场防重柱，`chinese_column_grid`）

先落唯一规范柱网并自动清除迭代残留旧柱（`clear_stale_columns=true`），引擎会自动保证奇数开间、明间无阻挡柱、抱厦共享轴线不撞重柱，并贯通外周 `阑额/额枋` 与内槽 `大梁`：

```json
{
  "tool": "ouranos_build_structure",
  "args": {
    "world_id": "song_hall",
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
    "lintel_accent": "dark_prismarine",
    "jianzhu_omit": [[-5, 0], [5, 0]]
  }
}
```
> **四出抱厦/前廊扩展**：传入 `"baosha_wings": [{"x_axes": [-13, -5, 5, 13], "z_axes": [20]}]`，与主殿轴线自动按 `min_spacing` 去重，咽喉处绝不出现尴尬双排重柱！

---

## 二、跨朝代五层水密大屋顶（3D 真瓦垄 + 檩/檐椽/飞椽/望板 + C² 飞檐，`east_asian_roof`）

### 1. 宋金《营造法式》正统歇山 / 十字歇山（青灰 3D 真瓦垄 + 绿琉璃剪边）
```json
{
  "tool": "ouranos_build_structure",
  "args": {
    "world_id": "song_hall",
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

### 2. 跨朝代 / 跨地域一键切换对照（绝不绑死单一朝代！）
- **唐辽雄浑大殿（佛光寺/独乐寺）**：
  `"era_profile": "tang_liao", "roof_style": "wudian", "palette_preset": "tang_charcoal", "trim_border_width": 0, "coffered_ceiling": false`（`coffered_ceiling=false` 呈现正宗「彻上露明造」，室内抬头可见完整檩条、檐椽与望板！）
- **明清官式正殿（《工程做法则例》五举→九举高峻大顶）**：
  `"era_profile": "ming_qing_official", "roof_style": "wudian", "palette_preset": "ming_imperial_gold", "trim_border_width": 2`
- **江南/苏式/闽粤高挑发戗（长弧水戗/嫩戗）**：
  `"era_profile": "jiangnan_southern", "roof_style": "xieshan", "palette_preset": "tang_charcoal", "trim_border_width": 0`
- **晋陕重楼/鼓楼（霍州鼓楼十字歇山翡翠琉璃）**：
  `"era_profile": "vernacular_shanxi", "roof_style": "cruciform_xieshan", "palette_preset": "shanxi_jade", "trim_border_width": 2`
- **徽派民居硬山小青瓦（单层素木椽无飞子）**：
  `"era_profile": "huizhou_minju", "roof_style": "yingshan", "palette_preset": "huizhou_slate", "double_rafter": false, "wind_bells": false`
- **完全自定义任意地域/原创比例**：
  任意覆盖 `"purlin_ratios": [0.46, 0.62, 0.78, 0.94]`, `"wing_flare": 5.2`, `"wing_lift": 5.6`, `"shengqi": 1.8`, `"corner_zone": 0.42`, `"tile_full": "..."`, `"wangban": "spruce_planks"`, `"eave_rafter": "stripped_spruce_log"`, `"fly_rafter": "stripped_dark_oak_log"`, `"purlin": "stripped_mangrove_log"`！

---

## 三、中式专精构造体检闸门（`audit_chinese`）与漏风补封

每次建完柱网、屋顶或终审交付前，**必跑一次 `audit_chinese`**，一次性核验四大通病 + 气密性：

```json
{
  "tool": "ouranos_inspect_region",
  "args": {
    "world_id": "song_hall",
    "mode": "audit_chinese",
    "bounds": [-36, 0, -28, 36, 52, 28]
  }
}
```
- 检查返回字段：
  - `roof_tiling.flat_zebra_ratio_pct < 2.0` 且 `geometric_rib_pairs > 0`（严禁平瓦深浅混贴！）
  - `roof_carpentry.wangban_coverage_pct >= 95.0` 且 `rafter_rhythm_ok == true`（望板满铺 + 檐椽飞椽节奏！）
  - `feiyan_curve.curve_natural == true`（顺滑凹曲举折 + 合理朝代举高比 + 无折角！）
  - `column_grid.clean == true`（零挤柱、零偏轴杂柱、零悬空残柱！）
  - `enclosure_summary.total_leaks == 0`（零漏风！）
- 若手动精雕的局部屋面出现针孔漏风，可一键补封内侧望板：
  `ouranos_resolve_world(world_id="song_hall", auto_seal_roof=true, auto_seal_seams=true, seal_block="spruce_planks")`

---

## 四、斜向角楼、游廊放样与克制粉墙/台基水渍涂装

- **45° 斜向角亭 / 九曲桥**：`ouranos_build_rotated(kind="rotate_bounds"|"bridge_span", yaw=45.0, watertight=true, anti_alias=true)`；
- **蜿蜒抄手游廊放样**：先雕 1 截游廊（含美人靠、单椽望板卷棚），再 `ouranos_sculpt_curve(curve_type="catmull_rom", points=[...], loft_bounds=[...], auto_resolve=true)`；
- **粉墙潮湿水渍 / 台基风化（仅限墙石，严禁乱刷屋瓦大面！）**：
```json
{
  "tool": "ouranos_replace_blocks",
  "args": {
    "world_id": "song_hall",
    "bounds": [-30, 0, -22, 30, 22, 22],
    "gradient_stops": ["#7C7C74", "#B6B4A9", "#DDDCD4", "#F0EFEA"],
    "gradient_steps": 5, "gradient_mode": "vertical",
    "only_exposed": true, "exclude_gravity": true,
    "mask": { "surface_filter": "sides_only", "include_blocks": ["minecraft:calcite", "minecraft:white_terracotta"] }
  }
}
```
> ⚠️ **绝对禁止**对已经铺好的中式屋顶大瓦面盲目执行高反差 `replace_blocks` 噪点涂装！瓦面明暗必须依靠 3D 几何筒板瓦高差与真实光影呈现。

---

## 五、太湖石“瘦皱漏透”程序化叠山 Rhai 脚本与生存交付

```rhai
// ouranos_eval_sculpt: 瘦皱漏透太湖石立峰（中上部自动掏穿石眼透孔）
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
- **生存交付三件套**：终审跑 `audit_chinese` + `audit_interior` + `audit_floating` → `ouranos_resolve_world` → `ouranos_save_world` → 导出 Litematica v7 + 生存 BOM + 乐高式单文件逐层建造说明书 `.html`。
