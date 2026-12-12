# 分层植被、细部构件与展示实体 / 展示框 / 盔甲架参考

本手册服务于 **`ouranix_architect_color`**（允许浮空装饰植被、非整块表面细件与展示实体）。

---

## 一、分层植被与悬垂植物（Creative Foliage）

### 1. 受光分层树冠参考
单棵树选用 **1 套同色系** 按底暗 → 中层主叶 → 顶阳亮分层（树叶占主、同色陶瓦/苔藓作内部暗部体积），通常比杂色实心方块球更通透自然：
- **春樱 / 绯樱系**：底 `mangrove_leaves[persistent=true]` / `pink_terracotta` → 中 `cherry_leaves[persistent=true]` → 顶 `cherry_leaves[persistent=true]` + 少量 `white_terracotta` / `pink_petals`；
- **苍翠 / 森系**：底 `spruce_leaves[persistent=true]` / `dark_oak_leaves[persistent=true]` → 中 `azalea_leaves[persistent=true]` + `moss_block` → 顶 `oak_leaves[persistent=true]` / `flowering_azalea_leaves[persistent=true]`；
- **秋枫 / 琥珀系**：底 `red_terracotta` / `mangrove_leaves[persistent=true]` → 中 `orange_terracotta` / `acacia_leaves[persistent=true]` → 顶 `yellow_terracotta` + 内藏 `ochre_froglight`；
- **青玉 / 奇幻仙树系**：底 `dark_prismarine` / `warped_wart_block` → 中 `azalea_leaves[persistent=true]` / `pale_oak_leaves[persistent=true]` → 顶 `pale_oak_leaves[persistent=true]` / `calcite`。
- **空气感与飘叶**：树冠外缘适当镂空，在外围 1~2 格点缀少量飘落叶簇与下垂 `weeping_vines` / `cave_vines[berries=true]` / `spore_blossom`。

### 2. 混杂原木与弯曲枝干
混合 `stripped_*_log` + 带皮 `*_wood` + `mangrove_roots` + `muddy_mangrove_roots` + 同色 `*_fence` / `*_wall` / `*_stairs` / `*_trapdoor`，可用 `ouranix_sculpt_curve` 或 Rhai `bezier_tube` 塑出盘绕或探崖的曲折枝干。

### 3. 浮空草花与悬垂植物清单
创意模式存档与投影均保留以下装饰植物方块态（若使用 `audit_floating` 清理误留砌体时留意勿误删装饰植物）：
- **草花与灌木**：`short_grass`、`tall_grass`、`fern`、`azalea`、`flowering_azalea`、`poppy`、`dandelion`、`cornflower`、`allium`、`blue_orchid`、`lily_of_the_valley`、`pink_petals`、`sweet_berry_bush[age=3]`、`moss_carpet`、`big_dripleaf`。
- **垂藤与微光**：`vine`、`cave_vines[berries=true]`、`cave_vines_plant[berries=true]`、`weeping_vines`、`twisting_vines`、`hanging_roots`、`spore_blossom`、`glow_lichen`。

---

## 二、非整块表面细件（Micro-Details）

- **木/石按钮作为铆钉、榫头与碎石**：各色 `*_button`（`face=floor|wall|ceiling, facing=north|east|south|west`）贴柱头、石墙、梁底、路面或柜门。
- **锁链与吊灯**：`iron_chain[axis=y|x|z]`、`copper_chain`（各氧化态）配 `lantern[hanging=true]` / `soul_lantern` / `copper_lantern` / `end_rod` / `lightning_rod`。
- **木作与镂空细件**：`*_fence`、`*_fence_gate[open=true]`、`*_trapdoor[open=true]`、`*_wall`、`iron_bars`、`*_sign` / `*_hanging_sign`、`campfire[lit=false]`（熄灭篝火搭花架/格栅）、`candle[candles=1..4,lit=true]`、`flower_pot` / `potted_*`、`bell`、`lever`、`tripwire_hook`、`grindstone`、`lectern`、`barrel`、`loom`。

---

## 三、展示实体高阶用法（`ouranix_spawn_display_entities`）

Ouranix 原生支持在 **Ouranix Studio 3D 视口实时预览**，并无损写入 **MC `1.20.1` / `1.21.1` / `1.21.11` / `26.3` `.mca` 存档与 `.litematic` 投影**，完整纳入 `ouranix_undo` 原子撤销。

### 1. `block_display` — 斜向与亚格体素构件
适合表现原版网格难以完成的斜木撑、拱肋、宝顶、纹章与彩玻饰片；截面保持约 `>= 0.25` 格并与主体木石材质协调，通常比极细高饱和针棍更耐看：
- **斜木撑/拱肋/宝顶**：`scale: [0.32, 2.2, 0.32]`，配 `stripped_spruce_log`、`deepslate_bricks`、`weathered_copper` 等协调材质；
- **彩玻/旗幡饰片**：`scale: [1.2, 1.8, 0.14]`；
- **微缩桌面摆件**：`scale: [0.35, 0.35, 0.35]`。

```json
{
  "world_id": "my_color_realm",
  "entries": [
    {
      "kind": "block_display",
      "tag": "eave_brace",
      "pos": [0.0, 74.2, 4.5],
      "block": "minecraft:stripped_spruce_log",
      "scale": [0.35, 2.2, 0.35],
      "yaw": 0.0,
      "pitch": 35.0,
      "roll": 0.0,
      "bright": false
    }
  ]
}
```

### 2. `item_display` — 悬浮器物、墙壁挂件与招牌图标
用 `item` + `display_transform`（`"fixed"` / `"ground"` / `"none"`）+ `scale` + `yaw/pitch/roll` 制作墙挂古剑、悬浮器物、店招与罗盘。

### 3. `text_display` — 匾额题字与路牌
用 `text` + `text_color` + `background`（支持半透明或 `0` 透明底）+ `billboard`（`"fixed"` / `"vertical"`）制作匾额、店招与路牌。

> **分组管理技巧**：同组构件共用语义 `tag`（如 `tag="gate_banners"`），调整时先 `ouranix_clear_display_entities(tag="gate_banners")` 再重新生成，避免残留。

---

## 四、隐形展示框 & 盔甲架命令参考（伴生 `.mcfunction`）

纯视觉摆件直接用 `ouranix_spawn_display_entities` 即可实时预览和渲染；若用户需要游戏内可交互隐形展示框或传统盔甲架命令，可附带 `.mcfunction`：

### 1. 隐形固定展示框（`1.21+` 用 `count:1`，`1.20.1` 写作 `Count:1b`）
```mcfunction
# 桌面水平平放（Facing: 1b上 0b下 2b北 3b南 4b西 5b东）
summon minecraft:item_frame 10.5 65.03 12.5 {Facing:1b,Invisible:1b,Fixed:1b,Invulnerable:1b,Item:{id:"minecraft:sweet_berries",count:1}}
# 发光隐形展示框
summon minecraft:glow_item_frame 10.5 67.5 9.03 {Facing:3b,Invisible:1b,Fixed:1b,Item:{id:"minecraft:clock",count:1},ItemRotation:2b}
```

### 2. 隐形 / 迷你可摆姿盔甲架
```mcfunction
# 悬浮迷你盔甲架手持发光物品
summon minecraft:armor_stand 10.5 66.2 12.5 {NoGravity:1b,Invisible:1b,Small:1b,ShowArms:1b,Marker:1b,Invulnerable:1b,Rotation:[35f,0f],Pose:{RightArm:[-75f,15f,20f]},HandItems:[{id:"minecraft:lantern",count:1},{}]}
# 头戴方块斜角小摆件
summon minecraft:armor_stand 12.5 64.6 12.5 {NoGravity:1b,Invisible:1b,Small:1b,Marker:1b,Rotation:[22.5f,0f],ArmorItems:[{},{},{},{id:"minecraft:amethyst_cluster",count:1}]}
```

---

## 五、按需启用：自绘 3D 立体分层自定义头颅（零预设）

> **按需开关**：未获用户明确要求或允许使用头颅装饰时，默认不调用 `ouranix_set_block_entity` 放置 `player_head` / `player_wall_head`。

用户明确需要自定义头颅摆件时，可现场绘制或导入外部 64×64 皮肤 / HeadDB（服务端无内置预设）：
1. **双层立体绘制**：底壳 `faces`（各面 8×8 字符画）搭配凸起 3D 浮雕外层 `hat_faces`（`.` 留透明镂空，用于雕刻耳朵、灯笼框、铜箍、表圈、瓦檐等立体层次），可选 `material` 与默认 `shading="craft"`；也可直接导入外部 64×64 PNG（`skin_png_path` / `skin_png_base64`，默认 `shading="raw"`）或 HeadDB / Mojang 贴图（`texture_hash` / `texture_url` / `texture_value`）。
2. **即时 3D 验质与纯原版导出**：传 `preview: true` 返回 320×320 3D 预览，支持 `rotation: 0..15` 落地与 `wall: true, facing` 贴墙；持久化保存至 `<root>/library/custom_heads/<head_id>.png`（`action="list_heads"` 查询复用），导出 `.mca` / `.litematic` / `.schem` 时自动写入标准 `SkullOwner` / `profile` NBT。
