# 中世纪欧式与哥特建筑解剖及细部宝典（Architecture Anatomy）

本手册以 **MC 1.21.11 100% 合法原版方块** 逐部位拆解高哥特大教堂、中世纪欧式半木结构民居与石砌要塞城堡的体素构造法，确保建筑四面均具 `4–6` 格真实雕塑纵深、结构力学逻辑与可游览室内空间。

---

## 一、屋顶、尖塔与拱顶构造法（Roofs, Spires & Vaults）

### 1. 高哥特陡坡屋顶与八角镂空尖塔（Spire & Pinnacles）
- **中殿 Steep Roof（坡度 60°–65°）**：
  - 截面按「**1 格全块 + 1 格楼梯**」交替爬升，形成约 `63°` 锐利坡面，彻底告别 `45°` 矮胖民居比例。
  - 檐口向外挑出 `2` 格，底层用倒置 `deepslate_tile_stairs[half=top]` + `tuff_brick_wall` 做滴水檐口托脚。
  - 屋脊顶以 `oxidized_cut_copper_slab` + `iron_bars` + `lightning_rod` 组成通长青铜氧化脊冠（Roof Cresting），在天际线形成细腻剪影齿痕。
- **西立面双塔 & 交叉尖塔（Crossing Spire）四段阶梯退台**：
  1. **厚壁方塔底段**：角柱外凸 `1` 格，窄长双联百叶钟窗用 `spruce_trapdoor[open=true]` 倾斜遮光；
  2. **雕花女儿墙环廊**：挑出 `1` 格，以 `stone_brick_wall` + `stone_brick_slab` 围成镂空栏杆，四角立起小尖饰；
  3. **八边形灯笼鼓座（Lantern Drum）**：向内收窄 `1–2` 格，八面开窄尖窗透光；
  4. **微凹收分尖塔（Concave Spire）**：每升 `3–4` 格沿八道斜棱反贴半砖或倒梯形成棘刺状**卷叶饰（Crockets）**。
- **标准小尖饰（Pinnacle）竖向拼法（总高 7 格）**：
  - `Y+0..1`：`stone_bricks` 底座 + 四侧 `stone_brick_stairs` 咬合收腰；
  - `Y+2..3`：`stone_brick_wall`（双层石柱）；
  - `Y+4..5`：`andesite_wall`（细收尖身）；
  - `Y+6`：`iron_bars` + `lightning_rod`（金属十字尖针）。

### 2. 哥特肋架拱顶与扇形拱顶（Ribbed & Fan Vaulting）
- **四分 / 六分肋架拱顶（Quadripartite / Sexpartite Rib Vault）**：
  - 单开间建议 `7×13` 或 `9×15` 格；先沿柱顶起拱线 `spring_h` 砌出**横向尖拱（Transverse Arch）**与**对角交叉尖肋（Diagonal Ribs）**。
  - 肋条选用比拱腹深 `1` 阶的 `tuff_bricks` / `polished_deepslate` + 倒置 `tuff_brick_stairs[half=top]` 顺滑过渡。
  - 拱腹（Web）后退 `1` 格填浅色 `smooth_sandstone` / `diorite` / `calcite`，形成“暗肋托亮腹”的经典哥特结构读数。
  - 中央交叉点嵌 `chiseled_stone_bricks` 雕花穹顶石（Boss Stone），向下悬垂 `iron_chain` 铁艺吊灯。
- **英式垂直哥特扇形拱顶（Fan Vault）**：
  - 柱头呈倒圆锥喇叭形向四周放射 `8` 道等角肋线，相邻喇叭顶缘彼此相切，中央平菱形区域下挂 `chiseled_tuff_bricks` 雕花垂饰（Pendant），适合王家礼拜堂与修道院回廊。

### 3. 中世纪半木屋陡顶、复折顶与老虎窗（Gables & Dormers）
- **陡坡双坡顶与复折顶（Steep Gable / Gambrel）**：
  - 主坡面用 `deepslate_tile_stairs` / `spruce_stairs` 或 `brick_stairs` + `granite_stairs` + `resin_brick_stairs` 混拼出风化瓦片层次。
  - 山墙两端用深色对比框 `dark_oak_stairs`（正梯 + 倒梯咬合）向外挑出 `1–2` 格风檐板（Bargeboard），顶脊交叉伸出 `dark_oak_fence` 仿木雕雀尾。
- **凸出式山墙老虎窗（Gable Dormer）**：
  - 在长坡面中段破开宽 `3–5` 格的小山墙：两侧以 `spruce_trapdoor[open=true]` 嵌框、窗下 `spruce_slab` 窗台摆 `potted_poppy` / `flowering_azalea`，小坡顶直接与主坡面斜交咬合。
- **歪斜外挂石烟囱**：
  - 贴山墙落地砌 `2×2` `cobblestone` + `stone_bricks`，行至檐口收束为 `1×2`，高过屋脊 `3–4` 格后收顶为 `brick_wall` + `campfire[lit=true]`（四周用 `spruce_trapdoor[open=true]` 围挡生烟）。

---

## 二、墙体、飞扶壁、花格窗与城堡防御体系（Walls, Buttresses & Castles）

### 1. 哥特立面 5 层雕塑纵深模板（内 → 外 `d = -2 .. +2`）
```text
内 ◄────────────────────────────────────────────────────────────► 外
d=-2           d=-1           d=0          d=+1            d=+2..+9
彩绘玻璃阴影腔   细石花格中挺    净石主墙芯    贴壁束柱/尖券套  外推扶壁墩+双层飞拱
stained_glass  stone_brick_   stone_bricks chiseled_stone  3x3阶梯墩 + 凌空斜飞拱
tinted_glass   wall/iron_bars tuff_bricks  正倒楼梯尖券框   墩顶 7 格高 Pinnacle
```

- **双层飞扶壁（Double-Tier Flying Buttress）力学构造**：
  - 外墩宽 `3×3` 且按教堂开间（每隔 `7–9` 格）排列；下层飞拱撑住侧廊屋架，上层飞拱凌空跨过侧廊斜坡屋顶，直抵中殿高侧窗墙肩（真实抵消高肋架拱顶的水平侧推力）。
  - 飞拱下方保持镂空透光负空间（或沿拱腹插 `stone_brick_wall` 细石小券列），墩顶必须压一座小尖饰稳定重心。
- **西立面深凹玫瑰窗（Rose Window）**：
  - 直径必取奇数（`9 / 11 / 13 / 15` 格）；整面窗盘**后退 `2` 格**置于厚壁尖拱阴影内。
  - 外圈筑厚重石圆框与顶部高耸三角尖山花（Wimperg），内部用 `stone_brick_wall` + `stone_brick_stairs` 编织放射辐条，核心嵌暖色 `yellow_stained_glass` + `orange_stained_glass`，外环渐变过渡蓝、红、紫彩玻。

### 哥特尖券窗（Lancet Arch，宽 5 格 × 高 11 格）逐格立面蓝图
```text
Y+10     .   .   ^   .   .     ^ = stone_brick_stairs 顶尖 + stone_brick_slab 脊尖
Y+09     .   /   G   \   .     /,\ = 正倒交替 stone_brick_stairs 尖券框(d=+1)
Y+08     /   G   M   G   \     G = stained_glass_pane 彩绘玻璃(d=-2)
Y+07     |   G   M   G   |     M = stone_brick_wall 垂直花格中挺(d=-1)
Y+06     |   G   M   G   |     | = stone_bricks 外凸束柱(d=+1)
Y+05     |   G   T   G   |     T = chiseled_stone_bricks 横梁石饰
Y+02..4  |   G   M   G   |     下段窄长采光柱槽，保持 2:1 以上高宽比
Y+01     =   =   =   =   =     = = tuff_brick_stairs 倾斜排水窗台
```
- **高侧窗与玫瑰窗布光诀窍**：严禁在彩玻外侧直接贴露馅的发光块！在彩玻后方室内深处 `2–3` 格隐藏 `ochre_froglight` / `lantern` 或垂吊轮形大吊灯，令夜晚彩玻由内向外透出温暖教堂圣光。

### 2. 中世纪半木结构与 1 格悬挑二楼（Half-Timbered Jettying）
```text
悬挑二楼剖面示意图（右侧为临街外侧）：
Y+9  [屋檐挑出]  dark_oak_stairs(挑檐)  ← 倒梯封底
Y+8  [二层木框]  white_terracotta(d=0) | dark_oak_log(d=+1)  ← 外凸1格木骨!
Y+6  [二层窗台]  glass_pane(d=-1)      | spruce_trapdoor(百叶)
Y+5  [悬挑托梁]  stripped_dark_oak_log | spruce_stairs[half=top](倒梯托梁)
Y+4  [底层石壁]  stone_bricks(d=0)     | cobblestone(墙角咬砌 Quoins)
Y+0  [潮湿勒脚]  mossy_cobblestone + andesite_stairs(护脚斜坡)
```
- **灰泥墙做旧层次**：`d=0` 墙芯混搭 `white_terracotta`、`calcite`、`diorite`、`packed_mud`，窗侧挂 `spruce_trapdoor[open=true]` 实木百叶窗，窗下倒梯花箱栽 `oak_leaves[persistent=true]` 或 `flower_pot`。
- **木骨斜撑（Diagonal Bracing）**：大跨度灰泥框内用 `dark_oak_stairs` 正倒咬合或 `spruce_fence` 嵌出经典 `X` 形或人字形木桁斜撑，打破僵硬井字格。

### 3. 石砌要塞城堡城防解剖（Castle Curtain Wall & Gatehouse）
- **城墙与巡逻马道（Curtain Wall & Allure）**：
  - 底部加 `1` 格斜坡石护脚（Batter：`cobblestone_stairs` / `andesite_stairs` 抵御撞城槌与坑道挖掘）；
  - 墙顶总宽 `4–5` 格，保留 `2–3` 格净宽马道（`stone_brick_slab` + `gravel`），内侧用石阶通向院内与塔楼门。
- **堞口挑台与城堞（Machicolations & Crenellations）**：
  - 墙顶先向外挑 `1` 格：每隔 `1` 格放置倒置 `stone_brick_stairs[half=top]` 作悬臂石托，空档处即为向下投石浇油的真实**落石孔（Murder Holes）**；
  - 挑台之上砌连贯护胸墙，按「**宽 2 格高 2 格实心垛口（Merlon，顶盖 `stone_brick_slab`）+ 宽 1 格凹口（Embrasure，设 `stone_brick_wall` 矮垛）**」循环排列。
- **双塔吊闸城门（Portcullis Gatehouse）**：
  - 门洞宽 `5–7` 格，左右紧贴凸出 `4` 格的八角或半圆箭塔（开竖向窄箭窗 Arrowslits：`stone_brick_wall` 夹缝）；
  - 门道前后设双层悬降 `iron_bars` + `spruce_fence` 铁木吊闸，下方留 `4` 格高通车净空；门道石顶嵌 `iron_bars` 杀敌孔直通二层绞盘室（`grindstone` + `iron_chain` + `oak_fence` 卷扬轴）。

### 城堡幕墙与堞口挑台（Machicolation）纵剖面图
```text
城内马道(右) ◄────────────────────────► 城外护城河(左)
Y+16  [  .  ] [  .  ] [  .  ] [Merlon]  ← stone_brick_slab 顶盖 + stone_bricks 垛口
Y+15  [栏杆]  [马道]  [马道]  [护胸墙]  ← 凹口放 stone_brick_wall，马道宽 2–3 格
Y+14  [slab]  [slab]  [stone] [悬挑梁]  ← 挑出 1 格石梁，隔格留出落石孔(空气)
Y+13  [墙芯]  [墙芯]  [墙芯]  [倒梯托]  ← stone_brick_stairs[half=top] 挑台承托
Y+03  [墙芯]  [墙芯]  [墙芯]  [外石皮]  ← stone_bricks + cracked/andesite 混砌
Y+00  [墙芯]  [墙芯]  [墙芯]  [斜护脚]  ← cobblestone_stairs + mossy_cobblestone
```

### 中世纪城镇单体建筑尺度速查表
| 建筑类型 | 推荐占地 `W × D` | 层数与檐高 | 特色破形组件（每栋至少选 2 项） |
| :--- | :--- | :--- | :--- |
| **联排半木工坊/商铺** | `7×9` ~ `9×13` | `2–3` 层（`H=14–20`） | 二楼 `1` 格悬挑、底层木雨棚货摊、山墙老虎窗、斜挂铁招牌 |
| **角楼酒馆/旅驿** | `13×15`（L 形） | `3` 层（`H=20–26`） | 双方向交叉陡坡顶、突出石壁炉大烟囱、转角悬挑木阳台 |
| **乡间石砌小礼拜堂** | `11×21` | 单殿 + 钟亭（`H=22–30`） | 西侧小型尖券门廊、侧墙 3 组小扶壁、东端三联窄尖窗 |
| **城堡核心主堡（Keep）** | `19×19` ~ `25×25` | `4–5` 层（`H=34–48`） | 四角外凸方/八角角塔、二层独立石阶入口、全周堞口挑台 |

---

## 三、中世纪街景、庭院与氛围植被（Streetscape & Gardens）

- **蜿蜒碎石主道与石板暗巷**：
  - 绝不铺单一圆石直路！按 `3:3:2:1:1` 斑块混拼 `cobblestone`、`andesite`、`gravel`、`stone_bricks`、`mossy_cobblestone`，零星点缀 `stone_button` 模拟凸起卵石，路边下沉半格 `cobblestone_slab` 做排水明沟。
- **市集广场与生活小品**：
  - **彩条布棚摊位**：`oak_fence` 四柱 + 交替 `red_wool` / `white_wool`（或 `blue_wool` / `yellow_wool`）斜坡地毯棚顶 + `barrel`、`hay_block`、`chest`、`composter` 堆叠货柜；
  - **广场石水井**：八角 `cobblestone_wall` 井栏 + `iron_chain` 垂吊 `cauldron` + 人字 `spruce_stairs` 小瓦亭；
  - **悬挑铁艺街灯**：`stone_brick_wall` 柱脚 + `spruce_fence` 挑臂 + `iron_chain` 挂 `lantern[hanging=true]` + `oak_hanging_sign` 铁环招牌。
- **修道院回廊庭院与自然植被**：
  - 回廊中庭铺十字 `stone_brick_slab` 步道，四象限填 `moss_block` + `short_grass` + `poppy` / `cornflower`，中央设石砌八角洗手池；
  - 城堡背阴潮湿墙根用 `vine`、`mossy_stone_bricks`、`glow_lichen`、`fern`、`azalea` 自然爬附；城外山林混植高耸针叶 `spruce` 与苍老 `dark_oak`（全部树叶 `persistent=true`）。

---

## 四、正统室内空间布局与合法方块家具配方（Interiors）

> 生存向务必保证所有通道 `>= 2` 格宽、单层净高 `>= 4` 格、楼梯踏步上方净空 `>= 3` 格，经 `audit_interior` 全屋连通无死角。

### 1. 大教堂主殿与圣坛（Nave, Choir & Sanctuary）
- **大理石拼花地坪**：斜向或方格交替铺设 `polished_diorite` 与 `polished_deepslate`，中轴过道铺 `red_carpet` 仪仗长毯。
- **木质礼拜长椅（Pews）**：成排 `dark_oak_stairs`，两端贴 `dark_oak_sign` 或 `spruce_trapdoor[open=true]` 扶手，每排前后留 `1` 格步距，中央留 `3–5` 格主道。
- **圣坛与哥特管风琴**：高出 `2` 格铺 `smooth_quartz_stairs` 阶台，圣坛主体用 `polished_deepslate` + `red_carpet` + `gold_block` 圣龛 + `candle[candles=3,lit=true]`；侧廊设巨型管风琴——高低错落排布 `iron_bars`、`copper_bars` 与 `lightning_rod` 音管，底座配 `dark_oak_planks` 琴箱与 `lectern` 琴谱台。
- **悬垂铁艺轮状吊灯**：自拱顶肋交点垂 `iron_chain` 吊起 `iron_bars` / `dark_oak_fence` 环形灯架，均布 `8` 盏 `lantern[hanging=true]` 或 `candle[candles=4,lit=true]`。

### 2. 中世纪酒馆与领主大厅（Great Hall & Tavern）
- **巨型石壁炉（Hearth）**：嵌入山墙深 `2` 格，`cobblestone` + `stone_bricks` 逐层收窄砌烟罩，炉膛燃 `campfire[lit=true]` + `iron_bars` 炉栅，壁炉架用 `spruce_slab` 置 `flower_pot` 与 `candle`。
- **领主长宴桌与高背椅**：`spruce_fence` 桌腿架 `spruce_slab[type=top]` 或 `dark_oak_trapdoor[half=top]` 桌面，摆 `heavy_weighted_pressure_plate`（银餐盘）、`flower_pot`（锡酒杯）、`cake`、`candle`；两侧摆 `dark_oak_stairs` 座椅 + 背后立 `dark_oak_door` 成高背椅。
- **酒馆橡木吧台与酒窖**：`barrel` 叠架贴 `tripwire_hook` 仿放酒龙头，吧台用 `stripped_spruce_log` + `spruce_slab`，墙挂 `oak_hanging_sign` 与 `red_banner` / `yellow_banner`。

### 3. 抄经室、城防军械库与守卫绞盘室（Scriptorium & Armory）
- **修道院抄经室**：整墙错落嵌装 `bookshelf` 与 `chiseled_bookshelf`，临窗设 `lectern`、`cartography_table`、`green_carpet` 桌布与 `candle[lit=true]`。
- **堡垒铁匠铺与军械室**：组合 `blast_furnace`、`anvil`、`grindstone`、`smithing_table`、`water_cauldron`（淬火槽）、`armor_stand` 与竖排 `iron_bars` 武器架，墙挂 `lantern` 与 `iron_chain` 铁钩。
