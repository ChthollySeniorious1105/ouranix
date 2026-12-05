# 装饰向反重力生态、神秘微雕与展示实体/展示框/盔甲架指南

本手册专服务于 **`ouranix_architect_color`**（创意艺术流建筑），全面解放物理重力与传统生存规则，让场景拥有画作般的灵动气息与微缩雕琢感。

---

## 一、装饰向反重力生态植被（Creative & Anti-Gravity Foliage）

### 1. 「受光分层」的画意树冠（Painterly Light-Shaded Canopies — 严禁杂色羊毛麻子球！）
把树冠当成**有统一色调、受光顶亮、背光底暗的蓬松水彩云团**，**严禁**把 4~5 种高饱和对比色羊毛/混凝土随机混撒成一个花斑马赛克方块球！
- **单色系受光三层法**（每棵树只选 1 套和谐色调，叶子占 ≥70% 保持通透，同色柔质陶瓦/苔藓仅用于内部体积暗部或柔和光晕）：
  - **春樱 / 绯樱系**：背光底 `mangrove_leaves[persistent=true]` / `pink_terracotta` → 中层主叶 `cherry_leaves[persistent=true]` → 向阳顶 `cherry_leaves[persistent=true]` + 少量 `white_terracotta` / `pink_petals` 柔光点缀；
  - **苍翠 / 森系**：背光底 `spruce_leaves[persistent=true]` / `dark_oak_leaves[persistent=true]` → 中层 `azalea_leaves[persistent=true]` + `moss_block` → 向阳顶 `oak_leaves[persistent=true]` / `flowering_azalea_leaves[persistent=true]`；
  - **秋枫 / 琥珀系**：背光底 `red_terracotta` / `mangrove_leaves[persistent=true]` → 中层 `orange_terracotta` / `acacia_leaves[persistent=true]` → 向阳顶 `yellow_terracotta` / `ochre_froglight` 隐藏暖芯；
  - **青玉 / 奇幻仙树系**：背光底 `dark_prismarine` / `warped_wart_block` → 中层 `azalea_leaves[persistent=true]` / `pale_oak_leaves[persistent=true]` → 向阳顶 `pale_oak_leaves[persistent=true]` / `calcite` 雾白微光。
- **空气感与反重力飘叶**：树冠外缘做 40% 镂空破形，在主冠外围 1~2 格点缀少量轻盈飘落叶片与下垂 `weeping_vines` / `cave_vines[berries=true]` / `spore_blossom`，轻盈通透而非实心实块！

### 2. 混杂原木与雕塑感枝干
- 混合 `stripped_*_log` + 带皮 `*_wood` + `mangrove_roots` + `muddy_mangrove_roots` + 对应色系 `*_fence` / `*_wall` / `*_stairs` / `*_trapdoor`，用 `ouranix_sculpt_curve` 或 Rhai 曲线拉出扭曲、盘绕建筑立面或从悬崖横探而出的优雅枝干。

### 3. 反重力浮空草、浮空花与悬垂生态清单
大胆将这些轻盈装饰植物点缀在屋顶、树冠下、石缝、拱廊与半空中（创意存档/投影均完美保留方块态，切勿用 `audit_floating` 误删！）：
- **浮空花草与灌木**：`short_grass`、`tall_grass`、`fern`、`azalea`、`flowering_azalea`、`poppy`、`dandelion`、`cornflower`、`allium`、`blue_orchid`、`lily_of_the_valley`、`pink_petals`、`sweet_berry_bush[age=3]`（点缀红果细节！）、`moss_carpet`、`big_dripleaf`。
- **垂吊藤蔓与飘带**：`vine`、`cave_vines[berries=true]`（暖黄发光浆果！）、`cave_vines_plant[berries=true]`、`weeping_vines`、`twisting_vines`、`hanging_roots`、`spore_blossom`（向下散发梦幻绿粉粒子）、`glow_lichen`（贴附墙面做星点微光苔藓）。

---

## 二、神秘微雕小构件与精致点缀（Tactile Micro-Details）

把小体积非完整方块当成建筑的**珠宝、铆钉与呼吸纹路**：
- **各种神秘小木头/石头按钮**：`oak_button`、`spruce_button`、`dark_oak_button`、`cherry_button`、`mangrove_button`、`crimson_button`、`warped_button`、`stone_button`、`polished_blackstone_button`（支持 `face=floor|wall|ceiling, facing=north|east|south|west`）——贴在柱头当雕花钉头、贴在石墙当凸起卵石/剥落灰泥、贴在梁底当斗拱暗榫、撒在路面当小石子、贴在柜子当抽屉拉手！
- **锁链与悬吊灯具（Ouranix v1.0.8 完整 Mojang 3D 渲染）**：
  - `iron_chain[axis=y|x|z]`、`copper_chain` / `exposed_copper_chain` / `weathered_copper_chain` / `oxidized_copper_chain` 做吊灯铁链、悬桥拉索、船桅索具与横向栏杆；
  - `lantern[hanging=true]`、`soul_lantern[hanging=true]`、`copper_lantern[hanging=true]` 配铁链/栅栏组成多层宏伟吊灯；
  - `end_rod[facing=...]`、`lightning_rod[facing=...]` 做纤细柱饰、天线、剑尖与灯柱。
- **木作与镂空细件**：`*_fence`、`*_fence_gate[open=true]`（打开的栅栏门做拱券顶饰与细横梁）、`*_trapdoor[open=true]`（百叶窗、花箱、木柱包边、挑檐托架）、`*_wall`、`iron_bars`、`*_sign` / `*_hanging_sign`、`campfire[lit=false]`（熄灭篝火搭中式/欧式花架与屋顶格栅）、`candle[candles=1..4,lit=true]`、`flower_pot` / `potted_*`、`bell`、`lever`、`tripwire_hook`（水龙头/壁灯架/挂钩）、`grindstone`、`lectern`、`barrel`、`loom`。

---

## 三、展示实体高阶操作（Ouranix 原生 `ouranix_spawn_display_entities`）

Ouranix 原生支持在 **Ouranix Studio 3D 视口实时预览**，并将展示实体无损写入 **MC `1.20.1` / `1.21.1` / `1.21.11` / `26.3` `.mca` 存档与 `.litematic` 投影**，且完整纳入 `ouranix_undo` 原子撤销！

### 1. `block_display` — 比例考究、克制精雕的亚格体素构件（严禁乱插细长针刺棍！）
只用于原版方块无法实现的精致斜向与微缩建筑部件，**单场景控制在 4~18 个精品构件内，保持扎实建筑体量感（截面 ≥ 0.25 格），严禁在立面/玫瑰窗/齿轮上乱插细长刺眼的亮黄/亮青针刺线条！**
- **比例扎实的斜木撑/拱肋/宝顶**：`scale: [0.32, 2.2, 0.32]`，材质与建筑主木/主石/氧化铜统一（如 `stripped_spruce_log`、`deepslate_bricks`、`weathered_copper`），绝不随意用刺眼 `gold_block` 细棍！
- **克制半透明彩玻/旗幡饰片**：`scale: [1.2, 1.8, 0.14]`，配和谐低饱和玻璃或陶瓦。
- **精致微缩模型与桌面道具**：`scale: [0.35, 0.35, 0.35]` 拼出花瓶、罗盘、拱心纹章。

```json
// 示例：通过 ouranix_spawn_display_entities 添置与主建筑材质协调的斜木撑（克制、扎实、不刺眼）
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
- 用 `item` + `display_transform`（`"fixed"` 贴墙 / `"ground"` / `"none"`）+ `scale` + `yaw/pitch/roll` 制作墙挂古剑、悬浮水晶球、酒馆啤酒杯招牌、时钟表盘、星盘罗盘与空中光晕器物。

### 3. `text_display` — 匾额题字与场景叙事牌
- 用 `text` + `text_color` + `background`（支持半透明或 `0` 透明底）+ `billboard`（`"fixed"` 固定贴匾额 / `"vertical"` 随玩家水平转动）制作精美建筑匾额、街巷路牌与诗意题字。

> **管理技巧**：所有同组特效共用一个语义 `tag`（如 `tag="gate_banners"`），调整或重做时先 `ouranix_clear_display_entities(tag="gate_banners")` 再重新生成，永不残留脏实体！

---

## 四、隐形展示框 & 盔甲架高阶微雕（游戏内命令 / 伴生 `.mcfunction`）

当用户希望在游戏内存档中进一步使用经典的 **隐形展示框（Invisible Item Frame）** 或 **造型盔甲架（Poseable Armor Stand）** 做极致生活细节时：
- **优先方案**：凡是纯视觉摆件（墙挂物品、悬浮道具、斜置方块），**优先直接用 `ouranix_spawn_display_entities`（`item_display` / `block_display`）**——因为 Ouranix Studio 视口可实时看见、GPU 渲染工坊也能直接拍出来，而且单实体零性能开销！
- **游戏内原生交互/经典命令方案**（当用户明确需要可交互隐形展示框或经典盔甲架摆件时，可附带一份即跑即用的 `.mcfunction` 命令清单）：

### 1. 隐形固定展示框（墙面挂件 / 桌面餐盘 / 门环 / 地图画框）
- **MC `1.21.1` / `1.21.11` / `26.3` 语法**（`count` 取代旧 `Count`）：
```mcfunction
# 桌面水平平放的隐形展示框（Facing:1b=朝上, 0b=朝下, 2b=北, 3b=南, 4b=西, 5b=东）
summon minecraft:item_frame 10.5 65.03 12.5 {Facing:1b,Invisible:1b,Fixed:1b,Invulnerable:1b,Item:{id:"minecraft:sweet_berries",count:1}}
# 发光隐形展示框（墙面时钟/古剑/星图，夜晚自带微光！）
summon minecraft:glow_item_frame 10.5 67.5 9.03 {Facing:3b,Invisible:1b,Fixed:1b,Item:{id:"minecraft:clock",count:1},ItemRotation:2b}
```
- **MC `1.20.1` 语法**：将 `count:1` 写作 `Count:1b`。

### 2. 隐形 / 迷你可摆姿盔甲架（斜插灯笼 / 坐姿雕像 / 倾斜武器与细道具）
```mcfunction
# 隐形悬浮迷你盔甲架手持发光物品（Marker:1b 无碰撞箱，NoGravity:1b 悬空固定）
summon minecraft:armor_stand 10.5 66.2 12.5 {NoGravity:1b,Invisible:1b,Small:1b,ShowArms:1b,Marker:1b,Invulnerable:1b,Rotation:[35f,0f],Pose:{RightArm:[-75f,15f,20f]},HandItems:[{id:"minecraft:lantern",count:1},{}]}
# 隐形盔甲架头戴方块做任意偏航角 45°/30° 精细小摆件（花盆/晶簇/微雕底座）
summon minecraft:armor_stand 12.5 64.6 12.5 {NoGravity:1b,Invisible:1b,Small:1b,Marker:1b,Rotation:[22.5f,0f],ArmorItems:[{},{},{},{id:"minecraft:amethyst_cluster",count:1}]}
```

> 交付时可将上述指令直接保存为伴生 `details_entities.mcfunction` 或告诉用户进游戏后复制执行，同时确保建筑主体与 `ouranix_spawn_display_entities` 已经 100% 完整导出。

---

## 五、严格按需的 AI 自绘 3D 立体分层自定义头颅（v1.0.8 · 零预设）

> **硬性红线**：**只要用户没有明确强调可以使用头颅作为装饰（例如用户未明说“可以用头颅装饰/画几个自定义头颅摆件/接入 HeadDB 头颅”），就严禁调用 `ouranix_set_block_entity` 绘制或放置任何 `player_head` / `player_wall_head`！**

仅在用户明确允许或主动要求使用自定义头颅摆件时，方可启用 v1.0.8 双层立体头颅工艺（**服务端已彻底移除 `preset` 预设，全部由 AI 现场原创手绘或导入外部 64×64 皮肤/HeadDB**）：
1. **必须双层立体绘制（对标 minecraft-heads.com 顶级工艺）**：
   - 底壳 `faces`（`top`/`bottom`/`front`/`back`/`left`/`right`/`side`/`all` 各 8×8 字符画，每种材质用 3~5 阶色相偏移明暗色标）；
   - **真实凸起 3D 实体浮雕外层 `hat_faces`**（`0.5625³` 外层通过贪心合并自动生成带厚实侧壁倒角的 3D 微棱柱，用 `.` 留透明镂空，专门雕刻耳朵、灯笼框、铜箍、表圈、瓦檐、花瓣、护角铆钉等立体结构，**严禁只画平面底壳！**）；
   - 选配 **`material`**（`auto`/`fur`/`wood`/`metal`/`ceramic`/`stone`/`glass`/`fabric`/`emissive`）与默认 **`shading="craft"`**，引擎自动叠加外层对底壳的接触投影（Contact Drop-Shadow）、像素级色相偏移顶光立体明暗与材质微颗粒；
   - 也可直接导入外部 64×64 皮肤 PNG（`skin_png_path` / `skin_png_base64`，默认 `shading="raw"`）或 HeadDB / Mojang 贴图（`texture_hash` / `texture_url` / `texture_value`）。
2. **即时 3D 验质与纯原版导出**：
   - 传 **`preview: true`** 返回 **320×320** 实时 3D GPU 预览图，确认立体层次与配色后再用 `positions` 批量摆放；支持 `rotation: 0..15`（22.5° 精细旋转）落地与 `wall: true, facing: "north|south|east|west"` 贴墙挂件；
   - 持久化保存至 `<root>/library/custom_heads/<head_id>.png`（标准 64×64 官方皮肤格式）与 `.json`（可用 `action="list_heads"` 查询并凭 `head_id` 复用），导出 `.mca` / `.litematic` / `.schem` 时自动写入纯原版 MC `1.20.1 SkullOwner` / `1.21+ profile` NBT。
