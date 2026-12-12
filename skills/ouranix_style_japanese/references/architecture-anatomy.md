# 日式和风古建 · 建筑法式与和室逐块参考 (MC 1.21.11)

> 本手册方块均为合法 Minecraft Java `1.21.11` 原版 ID（无 `polished_andesite_wall`、`smooth_stone_stairs`、`oak_wall`、`tatami_block`、`shoji_door`、`thatch_block` 或 `roof_tile`）。低版本兼容：`1.21.1` / `1.20.1` 将 `iron_chain`→`chain`、`pale_oak_*`→`birch_*`、`resin_bricks`→`bricks`、`copper_lantern`→`lantern`、`*_shelf`→`chiseled_bookshelf`。

---

## 一、屋顶法式：入母屋、切妻、寄栋与千鸟/唐破风

### 1. 三大传统屋顶与日式克制曲率
日式传统屋顶与中式官式殿宇的主要视觉区分在于**低平舒展、克制微翘与素雅白灰瓦缝**：
- **入母屋造（Irimoya，天守阁主顶与神社拜殿常见）**：
  - 上半切妻三角山花、下半四坡开合；
  - 坡度平缓流畅：檐口前 `2` 格用 `deepslate_tile_slab[type=bottom]` → `deepslate_tile_slab[type=top]` 拉出柔和浅弧，中段铺 `deepslate_tile_stairs`，近脊抬 `1` 格整块；
  - **白漆喰瓦缝、鬼瓦与金鯱鉾**：江户黑瓦正脊底层嵌 `calcite` / `smooth_quartz` 勾白线，顶盖 `deepslate_tile_slab[type=bottom]`；脊端立倒扣 `polished_blackstone_stairs` + `polished_blackstone_wall` 作鬼瓦；天守主脊两端加一对金鯱鉾（`gold_block` 底座 + `bamboo_stairs` 弯身 + `yellow_terracotta` / `honeycomb_block` 翘尾）。
- **切妻造（Kirizuma，京都町家与神明造神社）**：
  - **京都町家**：双坡平缓，`dark_oak_stairs` 露明破风板，正脊平铺 `deepslate_brick_slab`；一二楼间常挑 `1~2` 格庇檐（`spruce_slab` / `deepslate_tile_slab`）；
  - **神明造神社（伊势神宫系）**：素木直坡双面屋顶（`spruce_stairs` + `stripped_oak_log` 模拟茅葺），两山墙正脊伸出 X 形**千木（Chigi）**（`stripped_birch_log` + `birch_stairs`），正脊横排 `5~7` 根圆木**鲣木（Katsuogi）**（`stripped_oak_log[axis=z]` 或 `oak_slab`）。
- **寄栋造（Yosemune，数寄屋茶室与书院）**：
  - 四坡无山花、体量温润平远，适合深挑 `2~3` 格庇护下方悬空缘侧；檐底（`soffit`）用 `stripped_spruce_log` 间隔 `spruce_slab[type=top]` 呈现细密垂木。

### 2. 日式屋顶与破风速查表

| 形制名称 | 参数参考 | 视觉辨识标志 | 常见适用建筑 |
| :--- | :--- | :--- | :--- |
| **入母屋（Irimoya）** | `hip_and_gable`, `concave`, `corner_lift=1.2` | 上山花 + 下四坡 + 白灰正脊鬼瓦 | 天守阁主顶、神社拜殿、寺庙本堂 |
| **切妻（Kirizuma）** | `gable`, `concave`, `curvature=0.22` | 简洁人字双坡 + 露明破风板 + 庇檐 | 京都町家、仓敷土藏、农家住宅 |
| **神明造 / 流造** | `gable`（神明直坡）/ 不对称长前坡（流造） | 交叉千木 + 横排鲣木 / 极长前檐 | 伊势神宫系神社、稻荷大社本殿 |
| **寄栋（Yosemune）** | `hip`, `concave`, `corner_lift=0.8` | 四面平缓收拢、无山花、沉静内敛 | 数寄屋茶室、书院、枯山水僧房 |
| **千鸟破风 / 唐破风** | 三角山花 / `gable` + `profile="ogee"` | 坡面叠三角山花 / 弓形反曲圆拱檐 | 天守阁腰檐、大名玄关、神社唐门 |

### 3. 天守阁破风：千鸟破风与弓形唐破风
在天守阁重檐腰立面错位穿插千鸟破风与唐破风，能明显增强剪影韵律：
- **千鸟破风（Chidori-hafu，附于坡面的三角山花）**：在瓦坡中段垂直突出宽 `5~9` 格三角山花，山花板退进 `1` 格填 `calcite` + `white_terracotta` 白漆喰，顶角垂 `dark_oak_fence` + `spruce_trapdoor` 作悬鱼（Gegyo），斜边用 `deepslate_tile_stairs` 配 `smooth_quartz_slab` 白灰包边；常见一重居中 1 座大千鸟破风，二重左右对称各 1 座小千鸟破风。
- **唐破风（Karahafu，弓形波浪反曲檐）**：剖面为 `ogee` 反曲曲线（两翼平展微翘，向中轴圆拱隆起）；宽 `9` 格半侧拼法（外→中）：`*_slab[type=bottom]` → `*_slab[type=top]` → `*_stairs` → `*_slab[type=top]` → 中脊 `*_slab[type=bottom]` 抬高半格，弧形山花板填 `stripped_dark_oak_log` + `gold_block` 雕饰悬鱼。

```text
正面剪影对比 — 左：千鸟破风 (尖三角白漆喰山花)    右：唐破风 (弓形 ogee 波浪拱檐)
         /\                                          ____
        /|\                                       .-' || '-.
       / | \    ← 悬鱼(dark_oak_fence)         __/'   ||   '\__   ← 反曲微翘檐脚
      /  #  \   ← 白漆喰(calcite)              '------++------'   ← 雕花弓形玄关
```

---

## 二、扇形石垣、千本鸟居、町家立面与门窗

### 1. 天守阁「扇の勾配」弧面石垣与算木积转角
```text
城垣白漆喰(Y+12):      [calcite + 狭间箭孔]
顶段陡坡(~78°):        [tuff_bricks / polished_andesite] ← 近垂直
中段弧收(~63°):       [andesite / tuff / cobblestone]
底段外撇(~45°):     [mossy_cobblestone + moss_block]     ← 折扇状宽脚入护城河
```
- **算木积（Sangi-zumi）转角咬合**：石垣四角阳角用 `polished_andesite` 与 `tuff_bricks` 按“偶数层 X 宽 2 / Z 宽 1、奇数层 X 宽 1 / Z 宽 2”长短交错砌筑，拉出挺拔锐利的城角棱线。
- **石落与狭间**：石垣顶沿铺 `andesite_slab` 压顶；白漆喰墙上开**狭间（Sama）**射击孔（方形用倒正 `diorite_stairs` 拼小窗，三角用 `deepslate_brick_wall`）；转角墙体可外挑 `1` 格做**石落（Ishi-otoshi）**。
- **城郭外围配景参考**：
  - **水堀（护城河）与木桥**：石垣脚下开宽 `7~14` 格护城河（深 `3~4` 格，水底铺 `mud` + `gravel`），河岸植 `cherry_leaves` 樱树与白漆喰土塀；
  - **枡形虎口与橹门**：进城通道设 `90°` 折转石垣小院，内接二层箭楼城门；
  - **多闻橹与小天守**：用白漆喰低矮连廊箭楼串联大天守、小天守与角橹，组成连立式天守群。

### 2. 明神鸟居逐格构造、千本鸟居与拜殿注连绳
```text
Y+8 笠木(黑帽微翘): [stairs↗][bot_slab][bot_slab][bot_slab][bot_slab][bot_slab][bot_slab][bot_slab][↖stairs]
Y+7 岛木(朱红顶梁):         [red_terracotta × 7]
Y+6 额束(中轴神额):                        [black_concrete / sign]
Y+5 贯  (穿柱横梁):         [red_terracotta × 7]  (两端伸出柱外 1 格 + red_nether_brick_slab 楔木)
Y+1..4 朱柱(双立柱):               [red]                   [red]
Y+0 龟腹(黑石柱基):               [blackstone]            [blackstone]
```
- **常见比例**：宽 `7~9` 格、高 `8~10` 格；巨型鸟居立柱可用 `2×2` 粗柱微向内收分（转び），笠木两端外翘 `1` 格用 `polished_blackstone_stairs` 朝内斜扣，顶不加瓦顶（区别于中式牌坊）。
- **千本鸟居参道**：沿石阶每隔 `2~3` 格排布朱红鸟居，随山势弯折时可用 `ouranix_build_rotated` 或 `eval_sculpt` 微调偏航角。
- **拜殿注连绳与纸垂**：大殿明间檐下横悬 `hay_block[axis=x]`（两端收细换 `oak_fence` / `bamboo_fence` 显悬弧），等距下挂 `3~5` 条 `white_banner`（或 `end_rod`）作纸垂，下置赛钱箱与 `iron_chain` + `bell` 摇铃。
- **完整神社参拜序列参考**：一之鸟居 + 苔藓石阶参道（宽 `5~7` 格）→ 手水舍（四柱小切妻亭 + `2×3` 净手池）→ 石灯笼与狛犬台 → 拜殿 → 玉垣/瑞垣围栏 → 抬高 `2` 格的本殿。

### 3. 京都町家：出格子户、犬矢来、低矮厨子二阶与虫笼窗
```text
切妻熏瓦顶:       [deepslate_brick_stairs]
厨子二阶(高3~4):  [mud_bricks + 虫笼窗(竖排 tuff_wall / dark_oak_fence)] ← 经典压低层高
一二楼庇檐:      [spruce_slab 出挑 1~2 格]
一楼街面(高4):    [出格子户(dark_oak_fence + white_stained_glass_pane)] + [蓝染暖帘 blue_banner]
墙脚防溅:        [bamboo_stairs 犬矢来]
```
- **一楼格子户与夜灯**：深木细格（`dark_oak_fence` + `spruce_trapdoor[open=true]`）覆在 `white_stained_glass_pane` 外侧，室内紧贴暗藏 `ochre_froglight` 透出纸灯暖光；门廊悬 `3` 幅并排 `blue_banner` / `white_banner` 暖帘（下留净高 `>= 2` 格）。
- **中段坪庭（Tsuboniwa）**：深进深町家可在屋身中段挖出 `4×5` 格露天天井，铺白砂与 `moss_block`，置 `water_cauldron` 蹲踞与单株红枫/翠竹引光借景。

---

## 三、枯山水、缘侧廊台、太鼓桥与四季和风植被

### 1. 枯山水白砂波纹（砂紋）与三尊石组
- **白砂耙纹**：庭院以 `calcite`、`diorite`、`gravel`（生存防重力优先 `calcite` + `diorite` + `andesite` + `white_wool`）作 `1` 格宽交替明暗条纹——空阔处走平行涟波直纹，绕石 `3~4` 格内转为同心圆涡纹。
- **四种传统砂纹图式**：涟波纹（平行直纹）、涡纹（环石同心圈）、市松纹（`2×2` `calcite` 与 `moss_block`/`diorite` 交替）、青海波/流水曲纹（`sin(x * 0.45)` 偏移）。
- **三尊石组与土塀借景**：以一高主峰配两低胁石呈不等边三角形（非对称构图），用 `tuff` + `cobbled_deepslate` + `andesite_wall` + `tuff_slab` 削出瘦削立势，基座裹 `moss_block` + `moss_carpet`；外绕 `3` 格高土塀（`packed_mud` + `mud_bricks` + `deepslate_tile_slab` 瓦帽），墙外栽红枫借景。

### 2. 缘侧、蹲踞添水、石灯笼与朱红太鼓桥
- **悬空缘侧（Engawa）**：沿庭院侧高出地面 `1` 格架空，底立 `dark_oak_fence` 矮脚桩，廊板顺铺 `spruce_planks` / `oak_slab[type=top]`（宽 `2~3` 格），廊外摆 `polished_andesite_slab` 沓脱石与不规则 `andesite_slab` / `stone_pressure_plate` 飞石。
- **石灯笼（春日型 / 雪见型）逐格堆叠**：

| 标高 | 春日型高灯笼（参道/神社） | 雪见型宽伞灯笼（池畔/枯山水） |
| :--- | :--- | :--- |
| **Y+4** | `stone_button`（宝珠） | — |
| **Y+3** | `stone_brick_slab[type=bottom]`（笠伞） | `stone_button` 顶 + `3×3` `andesite_slab` 宽笠 |
| **Y+2** | `ochre_froglight` 四面贴 `spruce_trapdoor`（火袋） | `lantern` 或 `ochre_froglight` 贴 `birch_trapdoor` |
| **Y+1** | `andesite_wall`（中台与竿柱） | `andesite_slab[type=top]` 宽中台 |
| **Y+0** | `andesite_stairs` / `tuff_slab` 基座 | `3` 支 `andesite_wall` 三足入水/踏石 |

- **蹲踞与朱红太鼓桥**：`water_cauldron[level=3]` 配 `bamboo_fence` 惊鹿竹管与 `potted_fern`；太鼓桥跨 `9~15` 格高弧半圆拱，桥面铺 `spruce_slab` / `mangrove_stairs`，护栏用 `red_nether_brick_wall` / `mangrove_fence` 顶扣 `gold_block` / `yellow_terracotta` 模拟拟宝珠栏柱。

### 3. 四季和风植物配置（树叶带 `persistent=true`）
- **深秋红枫（Momiji）**：曲折深灰枝干（`dark_oak_fence` + `spruce_wood`），轻盈分层云片：`nether_wart_block` → `red_wool`/`red_terracotta` → `orange_terracotta`/`resin_bricks` → `yellow_wool`，地面零星点缀 `red_carpet`/`orange_carpet` 落叶。
- **枝垂樱、黑松与竹林**：樱树混 `cherry_leaves` + `pink_wool` + `pink_petals`；黑松用 `spruce_leaves` 剪平坦水平枝片；竹林错落种 `bamboo` 配 `podzol` + `fern` + `moss_carpet`。

---

## 四、和室室内布局与家具配方（兼顾 `0.6×1.8` 通行）

### 1. 六叠榻榻米回字拼法与障子/袄门
```text
[横][横][竖]  ← 用 bamboo_mosaic / hay_block 交错拼接，避免四格对齐成“十字缝”
[竖][中][竖]  ← 边缘压 1 圈 spruce_planks / dark_oak_slab 收边
[竖][横][横]  ← 庭院侧开障子纸拉门直通悬空缘侧与枯山水
```
- **障子（Shoji）与袄门（Fusuma）**：障子以 `stripped_birch_log` 立框、嵌 `birch_door` / `birch_trapdoor` / `white_stained_glass_pane` 拼田字格；袄门用 `pale_oak_planks` 贴 `painting` / `white_banner` 配 `spruce_trapdoor` 滑轨。

### 2. 常见和室家具配方
- **床の間（Tokonoma，视觉核心凹龛）**：主墙内退 `1~2` 格、底垫半格 `dark_oak_slab[type=bottom]`，侧立原木床柱（`stripped_spruce_log`），正中挂 `2×1` 或 `3×2` 竖幅 `painting` / `white_banner` 挂轴，旁置 `decorated_pot` + 盆栽生花。
- **围炉里（Irori）**：地面下沉 `1` 格围 `stone_bricks` 炉框，内嵌 `campfire[lit=true]`，梁正中垂 `iron_chain[axis=y]` 吊 `cauldron` 铁茶釜。
- **矮桌（Chabudai）与座布団**：`dark_oak_trapdoor` 桌面压 `oak_fence` / `spruce_slab[type=bottom]`，摆 `flower_pot` 茶碗与 `white_candle`，周铺地毯座垫并留足过道。
- **行灯（Andon）与竿缘天井**：`spruce_fence` 脚 + `ochre_froglight` 四面贴 `birch_trapdoor[open=true]`；顶棚用 `stripped_oak_log` 压 `spruce_slab[type=top]`。
- **四叠半草庵茶室（数寄屋参考）**：入口设土间玄关（`packed_mud` + `spruce_slab` 踏石）与外墙下地窗（`bamboo_fence` 露竹骨 + `mud_bricks`）；室内铺 `4.5` 叠榻榻米（中央嵌炭炉茶釜）、配 `pale_oak_shelf` 茶具架与缩微床の間，外推障子望露地竹庭。

### 3. 和风夜间布光参考
- **温润纸光**：在 `white_stained_glass_pane` / `birch_trapdoor` 内侧退进 `1` 格暗藏 `ochre_froglight` / `shroomlight`，窗棂透出柔和暖黄微光；
- **低位引路灯**：参道与飞石小径每隔 `6~8` 格错落放石灯笼或矮足行灯，比高空直插火把更有禅意；
- **水影倒映**：护城河与池面留出开阔倒影区，映出天守、太鼓桥与红枫灯影。
