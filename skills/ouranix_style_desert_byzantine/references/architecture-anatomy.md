# 荒漠 / 丝路 / 伊斯兰与拜占庭建筑解剖大师手册（Architecture Anatomy）

本手册逐块拆解洋葱穹顶、拜占庭帆拱与红白叠带、宣礼塔、深凹 *Iwan* 门龛、*Mashrabiya* 镂空花窗、四分水院、椰枣绿洲及 100% 合法 MC `1.21.11` 室内陈设配方，助你造出光影深邃、文化考据扎实的沙漠与丝路奇观。

---

## 一、饱满洋葱顶、拜占庭帆拱穹顶群与宣礼塔（Minaret）

### 1. 饱满伊斯兰洋葱穹顶（Bulbous Onion Dome）三段剖面
- **第 1 段 · 八角/圆形开窗鼓座（Drum，高 `4~6` 格）**：
  - 方形大殿四角向内切出斜角过渡为八角或圆环鼓墙（`smooth_sandstone` + 顶部 `chiseled_sandstone` 箍带）；
  - 鼓壁均匀开 `8` 或 `12` 扇 `1×3` 窄高采光窗（嵌 `cyan_stained_glass` 或留深影孔），顶沿用倒置 `smooth_sandstone_stairs` 挑出 `1` 格檐环。
- **第 2 段 · 鼓腹与瓜棱肋（Bulb，高 `H_bulb = 1.5~1.8 × H_drum`）**：
  - 颈口比鼓座微缩 `0.5` 格，随后在总高 `30~42%` 处饱满外鼓至 **`1.15~1.28 × R_drum`**，再以 S 形反曲柔顺收拢为细尖；
  - 大穹顶（`R >= 7`）主壳混铺 `prismarine_bricks` + `oxidized_copper` + `cyan_glazed_terracotta`，沿经线每 `30°/45°` 外凸嵌 `gold_block` / `cut_sandstone` 瓜棱肋。
- **第 3 段 · 金色刹尖（Alem Finial，高 `4~6` 格）**：
  - `gold_block` 莲花底座 → `lightning_rod[facing=up]` → `gold_block` / `bell` 金珠 → `end_rod[facing=up]` 细尖。

```text
饱满洋葱穹顶半侧垂直剖面（左为外侧，右为中轴）：
Y+18         [end_rod]                          <- 金色刹尖 Alem
Y+16        [gold_block]
Y+14       [oxidized_cut_copper_slab][oxidized_copper] <- S形反曲尖顶
Y+10    [prismarine_bricks]                     <- 饱满外鼓腹 (+24% R)
Y+6      [prismarine_bricks]                    <- 下收颈口 (-6% R)
Y+5     [smooth_sandstone_stairs(倒)]           <- 鼓座挑檐
Y+1      [smooth_sandstone + 窄拱窗]            <- 开窗鼓座 Drum
```

### 2. 拜占庭帆拱穹顶群与红白叠带砌法（Byzantine Basilica）
- **方厅转圆顶（帆拱 Pendentive）**：在方形大殿（如 `19×19`）四面各起一座巨型半圆承重主拱，四角墙体向上逐层内挑弧形三角曲面汇成一个完整圆环；圆环基部开一圈连续 `1×2` 窄高采光窗带，使上方较平缓的铅铜色半圆主穹顶（`weathered_copper` + `tuff_bricks`）在光影下宛如凌空漂浮。
- **级联半穹顶群**：沿主轴前后紧贴主拱外侧附建直径约 `0.55 D` 的大号半穹顶，再向外隅延展两级小壁龛半穹顶，叠出连绵起伏的帝国穹顶群。
- **红白叠带砌法（Banded Masonry）**：外墙严格循环 **`2` 层暖白石（`calcite` / `smooth_quartz` / `diorite`）+ `1` 层红砖（`bricks` / `terracotta`）**，拱券外圈采用红白放射块交替收边。

```text
拜占庭帆拱穹顶群纵向剖面（中轴从左至右）：
                 [_______ 主大穹顶 D (weathered_copper) _______]
                 [=窄高窗环=]  <- 底部1x2采光带营造悬浮光环
      [半穹顶 0.55D]  /   \  [半穹顶 0.55D]
      [小壁龛拱]     |     |     [小壁龛拱]
      [红白叠带外墙] |柱林 | [红白叠带外墙]  <- 2层calcite + 1层bricks循环
```

| 穹顶层级 | 直径比例 | 推荐材质组合（MC 1.21.11 合法） | 窗环与收边细节 |
| :--- | :---: | :--- | :--- |
| **中央主穹顶** | `1.00 D`（如 `21~25` 格） | `weathered_copper` + `tuff_bricks` + `gold_block` 顶十字/刹尖 | 底部连续 `1×2` 窄窗配 `yellow_stained_glass` |
| **主轴半穹顶** | `0.55 D`（如 `11~13` 格） | `exposed_copper` + `bricks` 檐口 + `calcite` 拱肋 | 紧贴主拱肩下移 `4~5` 格跌落衔接 |
| **角隅壁龛半穹** | `0.30 D`（如 `7` 格） | `terracotta` + `brick_stairs` 弧顶 + `smooth_sandstone` 线脚 | 内部涂 `yellow_terracotta` 暖金马赛克 |

### 3. 宣礼塔（Minaret）五段收分与 *Sherefe* 挑台标准表
| 分段 | 推荐高度 | 平面与收分 | 核心 MC 1.21.11 细部构造 |
| :--- | :---: | :--- | :--- |
| **1. 厚石方基座** | `8~10` 格 | `7×7` 方形 | `smooth_sandstone` + 四角 `cut_sandstone` 壁柱，单侧开高 `3` 格马蹄拱门进旋梯 |
| **2. 八角过渡肩** | `3` 格 | 方转八角 | 四角用 `smooth_sandstone_stairs` 倒正收坡，顶部绕一圈 `chiseled_sandstone` 箍环 |
| **3. 渐细主塔身** | `16~24` 格 | 直径 `5`→`4` | 每 `5~6` 格嵌一圈 `lapis_block` / `cyan_glazed_terracotta` 釉带；内藏中心 `sandstone_wall` + 半砖旋梯 |
| **4. *Sherefe* 阳台** | `3` 格 | 外挑 `+1~2` 格 | 底部 `2` 层倒置楼梯做蜂窝叠涩挑檐，上围 `sandstone_wall` / `bamboo_fence` 护栏并悬 `copper_lantern` |
| **5. 顶亭与刹尖** | `8~11` 格 | 直径 `3` 收尖 | 八角透空小拱亭 + `oxidized_copper` / `prismarine_bricks` 铅笔尖锥或小洋葱顶 + `gold_block` 刹尖 |

---

## 二、马蹄拱、反曲尖拱、深凹 *Iwan* 门龛与 *Muqarnas* 叠涩

### 1. 三类经典拱券精准体素拼法（以净宽 5~7 格为例）
- **马蹄拱（Horseshoe Arch，摩尔/科尔多瓦精髓）**：拱脚先向**门内侧**突进 `1` 格放倒置楼梯形成“内收喉口”，其上圆弧外扩再收顶；拱圈用 `red_sandstone_stairs` 与 `smooth_quartz_stairs` 红白交替，重现双色条纹拱神韵！
- **反曲尖拱（Ogee / Persian Arch，丝路精髓）**：拱腰宽阔上扬，上部先内凹再反弯尖起，顶部由 `smooth_sandstone_stairs` 背靠背收尖并竖 `sandstone_wall` 尖饰。
- **拜占庭联拱柱廊（Arcade）**：柱距 `3~4` 格，粗短 `quartz_pillar` / `cut_sandstone` 柱身顶托 `chiseled_sandstone` + 四向倒置 `smooth_sandstone_stairs` 斗形柱头。

```text
马蹄拱 vs 反曲尖拱 正面 ASCII 模板（宽 7 × 高 7，可直接用于 ouranix_set_blocks(plane="xy")）：
[马蹄拱 Horseshoe] (S=smooth_sandstone, R=red_sandstone, Q=smooth_quartz, ^=正梯, v=倒梯):
S S R Q R S S      <- 拱顶双色交错
S R v . v R S      <- 拱肩弧线外扩
S Q . . . Q S      <- 拱腹最宽处 (宽5)
S R v . v R S      <- 内收喉口！(倒置楼梯向内缩1格)
S P . . . P S      <- P=quartz_pillar 柱身
S P . . . P S
S C . . . C S      <- C=chiseled_sandstone 柱础

[波斯反曲尖拱 Ogee] (S=smooth_sandstone, W=sandstone_wall, ^=正梯, v=倒梯):
S S S W S S S      <- 尖顶竖石墙收锋
S S ^ . ^ S S      <- 反曲外翻尖弧
S ^ v . v ^ S      <- 拱腰柔和收分
S v . . . v S
S S . . . S S      <- 宽阔进门净空
```

### 2. 深凹 *Iwan*（伊万拱门龛）的 5 格光影纵深
- **高耸矩形外框 *Pishtaq***：比门洞宽 `4~6` 格、比两侧廊墙高 `5~7` 格，最外缘镶 `1` 格 `lapis_block` + `cyan_glazed_terracotta` + `gold_block` 浮雕边带；
- **纵深 `3~5` 格阴影龛与 *Muqarnas* 钟乳叠涩**：门框内向后深挖 `3~5` 格成半开放大拱室，顶角严禁做平顶——逐层向内收进并下挂对称倒置 `smooth_sandstone_stairs`、`sandstone_slab` 与 `end_stone_brick_wall` 蜂窝叠涩垂尖，背墙开双扇 `dark_oak_door` 与透光星窗，在烈日下切割出震撼的冷暖明暗。

---

## 三、镂空几何花窗（*Mashrabiya*）与彩色釉面拼花（Zellige）

- **遮阳滤光花窗构法（杜绝现代大玻璃幕墙）**：
  - **小型木格花窗（`3×4`）**：窗洞内缩 `1` 格，以 `bamboo_trapdoor`、`oak_trapdoor` 或 `acacia_trapdoor` 拼透光花格，或用 `4` 块 `sandstone_stairs` 背靠背拼出镂空十字星洞，内衬暖色 `orange_stained_glass_pane` / `yellow_stained_glass_pane`；
  - **大型几何星窗（`>= 5×5`）**：外围 `sandstone_stairs` 切出八角窗框，内填 `copper_grate` / `bamboo_fence` 格网并点缀 `cyan_stained_glass` + `blue_stained_glass`。
- **彩色釉面马赛克拼花（`2×2` 旋转四向八角星法）**：
  - 将 `cyan_glazed_terracotta` / `blue_glazed_terracotta` / `yellow_glazed_terracotta` 拼成真实八角星与伊斯兰几何连纹，点缀于水池壁、*Iwan* 框带与踢脚线（占总墙面积 `8~15%` 最显克制高雅）：

| 单元位 | 左上 `(x, z)` | 右上 `(x+1, z)` | 左下 `(x, z+1)` | 右下 `(x+1, z+1)` |
| :--- | :--- | :--- | :--- | :--- |
| **花瓣聚合八角星** | `facing=south` | `facing=west` | `facing=east` | `facing=north` |
| **向外放射几何星** | `facing=north` | `facing=east` | `facing=west` | `facing=south` |

---

## 四、四分水院（*Chahar Bagh*）、绿洲椰枣林与阶梯崖壁古城

### 1. 四分水院空间配比（荫水平衡）
- **十字水脉 + 八角喷泉**：四周环绕进深 `3~4` 格深阴拱廊（阴凉面积占庭院 **`35~45%`**）；正十字开宽 `2~3` 格、深 `1` 格的石砌浅水渠（渠底铺 `prismarine` + `cyan_terracotta` 映出清澈碧绿，沿边齐平嵌 `smooth_sandstone_slab`）；中央筑直径 `7~9` 格八角双层溢水喷泉。
- **下沉绿荫花坛**：十字水渠分割出的 4 块花坛比步道低 `0.5` 格，种修剪整齐的 `azalea_leaves[persistent=true]`、`flowering_azalea_leaves[persistent=true]`、`sweet_berry_bush[age=3]`（模拟石榴/柑橘丛）与 `fern`/`moss_carpet`。

```text
四分水院平面轴线示意（俯视 XZ，C=拱廊阴凉, P=石步道, ~=浅水渠, F=八角喷泉, G=下沉花坛）：
C C C C C [主 Iwan 门楼] C C C C C
C P P P P P   ~ ~   P P P P P C
C P G G G P   ~ ~   P G G G P C
C P G G G P  ~ F ~  P G G G P C  <- 中心双层八角喷泉池
C P ~ ~ ~ ~ ~ F F ~ ~ ~ ~ ~ P C  <- 十字对称水渠 (深1格, 渠底prismarine)
C P G G G P  ~ F ~  P G G G P C
C P G G G P   ~ ~   P G G G P C
C C C C C [礼拜大殿/水亭] C C C C C
```

### 2. 弯曲椰枣棕榈、丝路巴扎与阶梯崖城（*Casbah*）
- **绿洲椰枣棕榈（Date Palm，严禁种成圆球橡树！）**：
  - **微弧细干**：`jungle_log` / `stripped_jungle_log` 总高 `8~13` 格，每上升 `2~3` 格沿单一方向侧移 `1` 格（底部加 `jungle_fence` 或 `jungle_stairs` 树根过渡）；
  - **枣串与放射羽冠**：树干最顶 1 格四周贴 `2~3` 颗 `cocoa[age=2]`（成熟红棕椰枣），正上方朝 `6~8` 个方向各伸出长 `3~5` 格、先上扬 1 格再弧形下垂 2 格的 `jungle_leaves[persistent=true]` + `azalea_leaves[persistent=true]` 羽状叶。
- **丝路巴扎遮阳布棚**：宽 `5~7` 格窄巷上方距地 `5~6` 格斜拉条纹帆布棚——用 `red_wool`/`orange_wool`/`white_wool` + 对应 `*_carpet` 搭在 `spruce_trapdoor` 或 `string` 上，下垂 `red_banner`/`cyan_banner` 与 `copper_lantern[hanging=true]`。
- **阶梯崖壁沙漠古城（*Casbah*）**：
  - 依托风蚀红砂岩崖坡，每级台地高差 `4~6` 格，民居以 `mud_bricks` + `packed_mud` + `smooth_sandstone` 筑成错落方体并逐级后退 `3~5` 格；
  - 檐口每隔 `2` 格伸出 `stripped_spruce_log` 露椽头，平屋顶围 `sandstone_wall` 女儿墙并搭帆布凉棚，由贴崖折返石阶将下层屋顶露台与上层门廊无缝连通。

---

## 五、伊斯兰与拜占庭室内布局与 100% 合法 MC 1.21.11 家具配方

室内确保 `>= 2` 格净宽通道、常规层高 `>= 4` 格（主厅/穹顶殿挑空 `12~24` 格）与暖光层次：
- **苏丹软榻沙龙（Majlis Salon）**：
  - 地面中央以 `red_carpet`、`cyan_carpet`、`yellow_carpet`、`blue_carpet` 对称织出菱形波斯地毯，周边留 `smooth_sandstone` 抛光石沿；
  - 沿墙排布 `red_wool` + `magenta_carpet`（或隐头 `red_bed`）配 `acacia_trapdoor` 雕花靠背软榻；中央以 `spruce_slab` / `bamboo_mosaic_slab` 搭矮茶几，摆 `decorated_pot`（铜壶）、`candle[candles=3,lit=true]` 与 `flower_pot`；
  - 墙龛内缩 `1` 格置 `spruce_shelf`、`chiseled_bookshelf` 与 `potted_azalea_bush`。
- **礼拜大殿 / 拜占庭金箔穹顶厅（Hypostyle Hall & Basilica）**：
  - `quartz_pillar` / `smooth_sandstone` 柱林托举双色马蹄拱或红白叠带拱；
  - 主轴端墙做深凹 `2` 格的 **朝向龛（*Mihrab*）** 或 **圣像屏风（Iconostasis）**——以 `gold_block` + `lapis_block` + `yellow_glazed_terracotta` 镶嵌，前置 `lectern` 与 `ochre_froglight` 隐藏底光；
  - 顶垂 `iron_chain` + `copper_bars` 大圆环多头吊灯（挂 `8~12` 盏 `copper_lantern[hanging=true]` / `lantern[hanging=true]`）。
- **丝路商队旅馆（Caravanserai）与香料织毯铺**：
  - 一层拱廊栈房放 `barrel`、`chest`、`hay_block`（驼队草料）、`decorated_pot`、`loom`（织毯机），以及用 `oak_trapdoor[open=true]` 围住的 `yellow_concrete_powder` / `orange_concrete_powder` / `red_concrete_powder` 散装姜黄/藏红花/辣椒香料筐；
  - 二层回廊用 `bamboo_fence` 护栏俯瞰中庭，通向带窄拱窗、`white_bed` 与 `cartography_table`（丝路商图桌）的客栈雅间。
- **帝国浴场与清凉水亭（Hammam & Kiosk）**：
  - 穹顶开点状小采光孔（`white_stained_glass` 星光顶），地面铺 `smooth_quartz` + `calcite` 配下沉 `water` 温水池，池角放 `campfire[lit=true]`（藏于池底石板下透出氤氲热气）与 `smooth_quartz_stairs` 石坐阶。
