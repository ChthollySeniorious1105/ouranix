# 日式和风古建 · 逐块建筑法式与和室精讲 (MC 1.21.11)

> 本手册全部方块均为 **100% 合法 Minecraft Java `1.21.11` 原版 ID**，严禁臆造 `polished_andesite_wall`、`smooth_stone_stairs`、`oak_wall`、`tatami_block`、`shoji_door`、`thatch_block` 或 `roof_tile`。低版本兼容：`1.21.1` / `1.20.1` 将 `iron_chain`→`chain`、`pale_oak_*`→`birch_*`、`resin_bricks`→`bricks`、`copper_lantern`→`lantern`、`*_shelf`→`chiseled_bookshelf`。

---

## 一、屋顶法式：入母屋、切妻、寄栋与千鸟/唐破风精讲

### 1. 三大传统屋顶与日式克制曲率
日式屋顶与中式官式殿宇最大的视觉分野在于**低平舒展、克制微翘与素雅白灰瓦缝**：
- **入母屋造（Irimoya，天守阁主顶与神社拜殿首选）**：
  - 上半切妻三角山花、下半四坡开合；
  - 坡度平缓流畅：檐口前 `2` 格用 `deepslate_tile_slab[type=bottom]` → `deepslate_tile_slab[type=top]` 拉出柔和浅弧，中段连铺 `deepslate_tile_stairs`，近脊仅抬 `1` 格整块，忌拉成明清式陡峭尖顶；
  - **白漆喰瓦缝、鬼瓦与金鯱鉾**：江户黑瓦正脊底层嵌 `calcite` / `smooth_quartz` 勾白线，顶盖 `deepslate_tile_slab[type=bottom]`；脊端立倒扣 `polished_blackstone_stairs` + `polished_blackstone_wall` 作**鬼瓦**；天守主脊两端加一对**金鯱鉾**（`gold_block` 底座 + `bamboo_stairs` 弯身 + `yellow_terracotta` / `honeycomb_block` 翘尾）。
- **切妻造（Kirizuma，京都町家与神社神明造）**：
  - **京都町家**：双坡平缓，`dark_oak_stairs` 露明破风板，正脊平铺 `deepslate_brick_slab`；一、二楼之间必设出挑 `1~2` 格的**庇檐（`spruce_slab` / `deepslate_tile_slab`）**；
  - **神明造神社（伊势神宫式）**：素木直坡双面屋顶（`spruce_stairs` + `stripped_oak_log` 模拟茅葺），两山墙正脊交错伸出 X 形**千木（Chigi）**（`stripped_birch_log` + `birch_stairs`），正脊之上垂直横排 `5~7` 根圆木**鲣木（Katsuogi）**（`stripped_oak_log[axis=z]` 或 `oak_slab`）。
- **寄栋造（Yosemune，数寄屋茶室与书院）**：
  - 四坡无山花、体量温润平远，适合深挑 `2~3` 格庇护下方悬空缘侧廊台；檐底（`soffit`）用 `stripped_spruce_log` 间隔 `spruce_slab[type=top]` 呈现整齐细密垂木（椽条）。

### 2. 日式屋顶与破风速查对照表

| 形制名称 | Ouranix 参数特征 | 视觉辨识标志 | 典型适用建筑 |
| :--- | :--- | :--- | :--- |
| **入母屋（Irimoya）** | `hip_and_gable`, `concave`, `corner_lift=1.2` | 上山花 + 下四坡 + 白灰正脊鬼瓦 | 天守阁主顶、神社拜殿、寺庙本堂 |
| **切妻（Kirizuma）** | `gable`, `concave`, `curvature=0.22` | 简洁人字双坡 + 露明破风板 + 庇檐 | 京都町家、仓敷土藏、农家住宅 |
| **神明造 / 流造** | `gable`（神明直坡）/ 不对称长前坡（流造） | 交叉千木 + 横排鲣木 / 极长前檐 | 伊势神宫系神社、稻荷大社本殿 |
| **寄栋（Yosemune）** | `hip`, `concave`, `corner_lift=0.8` | 四面平缓收拢、无山花、沉静内敛 | 数寄屋茶室、书院、枯山水僧房 |
| **千鸟破风 / 唐破风** | 三角山花 / `gable` + `profile="ogee"` | 坡面叠三角山花 / 弓形反曲圆拱檐 | 天守阁腰檐、大名玄关、神社唐门 |

### 3. 天守阁破风：千鸟破风与弓形唐破风
天守阁重檐绝不可单调堆叠方盒！必须在腰檐立面错位穿插两种破风打破对称：
- **千鸟破风（Chidori-hafu，附于坡面的三角山花）**：
  - 在宽大瓦坡中段垂直突出宽 `5~9` 格的三角山花：山花板退进 `1` 格填 `calcite` + `white_terracotta` 白漆喰，顶角垂 `dark_oak_fence` + `spruce_trapdoor` 作**悬鱼（Gegyo）**，斜边用 `deepslate_tile_stairs` 紧贴 `smooth_quartz_slab` 白灰包边；
  - 典型排布：一重居中 1 座大千鸟破风，二重左右对称各 1 座小千鸟破风，形成阶梯错落剪影。
- **唐破风（Karahafu，弓形波浪反曲檐，玄关门廊与御殿点睛）**：
  - 剖面为 **`ogee` 反曲曲线**（两翼平展微翘，向中轴圆拱隆起）；
  - 宽 `9` 格半侧拼法（外→中）：`*_slab[type=bottom]` → `*_slab[type=top]` → `*_stairs` → `*_slab[type=top]` → 中脊 `*_slab[type=bottom]` 抬高半格，弧形山花板填 `stripped_dark_oak_log` + `gold_block` 雕饰悬鱼。

```text
正面剪影对比 — 左：千鸟破风 (尖三角白漆喰山花)    右：唐破风 (弓形 ogee 波浪拱檐)
         /\                                          ____
        /|\                                       .-' || '-.
       / | \    ← 悬鱼(dark_oak_fence)         __/'   ||   '\__   ← 反曲微翘檐脚
      /  #  \   ← 白漆喰(calcite)              '------++------'   ← 雕花弓形玄关
```

---

## 二、扇形石垣、千本鸟居、町家立面与门窗精讲

### 1. 天守阁「扇の勾配」弧面石垣与算木积转角
```text
城垣白漆喰(Y+12):      [calcite + 狭间箭孔]
顶段陡坡(~78°):        [tuff_bricks / polished_andesite] ← 近垂直
中段弧收(~63°):       [andesite / tuff / cobblestone]
底段外撇(~45°):     [mossy_cobblestone + moss_block]     ← 折扇状宽脚入护城河
```
- **算木积（Sangi-zumi）转角咬合**：石垣四个阳角严禁糊圆！须用 `polished_andesite` 与 `tuff_bricks` 按“偶数层 X 宽 2 / Z 宽 1、奇数层 X 宽 1 / Z 宽 2”长短交错砌筑，勾出刀锋般挺拔的城角棱线。
- **石落与狭间（防御细部）**：石垣顶沿铺 `andesite_slab` 压顶；白漆喰城墙上开**狭间（Sama）**射击孔（方形用倒正 `diorite_stairs` 拼小窗，三角用 `deepslate_brick_wall`）；转角墙体可向外悬挑 `1` 格做**石落（Ishi-otoshi）**投石口。
- **日本城郭外围郭群配景（拒绝孤零零一根光秃主塔）**：
  - **水堀（护城河）与木桥**：石垣脚下必挖宽 `7~14` 格护城河（深 `3~4` 格，水底铺 `mud` + `gravel`），河岸广植 `cherry_leaves` 樱树与低矮白漆喰土塀；
  - **枡形虎口（曲折瓮城门）**：进城通道设 `90°` 直角折转石垣小院，内侧连**橹门（Yagura-mon，上建二层箭楼的城门）**，避免直通大平路；
  - **多闻橹与小天守**：用白漆喰低矮连廊箭楼（`calcite` + `deepslate_tile_stairs` 切妻长顶）将大天守与附设小天守、角橹连成高低错落的“连立式天守群”。

### 2. 明神鸟居逐格法式、千本鸟居与拜殿注连绳
```text
Y+8 笠木(黑帽微翘): [stairs↗][bot_slab][bot_slab][bot_slab][bot_slab][bot_slab][bot_slab][bot_slab][↖stairs]
Y+7 岛木(朱红顶梁):         [red_terracotta × 7]
Y+6 额束(中轴神额):                        [black_concrete / sign]
Y+5 贯  (穿柱横梁):         [red_terracotta × 7]  (两端伸出柱外 1 格 + red_nether_brick_slab 楔木)
Y+1..4 朱柱(双立柱):               [red]                   [red]
Y+0 龟腹(黑石柱基):               [blackstone]            [blackstone]
```
- **标准比例**：宽 `7~9` 格、高 `8~10` 格；巨型大鸟居立柱可用 `2×2` 粗柱并向内微倾收分（**转び**），笠木两端外翘 `1` 格用 `polished_blackstone_stairs` 朝内斜扣，顶部绝不盖瓦顶（区别于中式牌坊！）。
- **千本鸟居参道**：沿拾级石阶每隔 `2~3` 格（中心距 `3` 格）密集排布朱红鸟居，随山势弯折时调用 `ouranix_build_rotated` 微调 `yaw` 形成深邃朱色光廊。
- **拜殿注连绳与纸垂**：大殿明间檐下横悬 `hay_block[axis=x]`（大跨度两端收细换 `oak_fence` / `bamboo_fence` 显悬垂弧度），等距下挂 `3~5` 条 `white_banner`（或 `end_rod`）作白色锯齿**纸垂（Shide）**，下方置 `spruce_stairs` + `dark_oak_trapdoor` 赛钱箱与 `iron_chain` + `bell` 摇铃。
- **完整神社参拜中轴动线（由山麓至本殿）**：
  1. **一之鸟居 + 苔藓石阶参道**：`stone_brick_stairs` + `mossy_stone_brick_stairs` 宽 `5~7` 格拾级而上，两侧夹植高耸杉树与红灯笼；
  2. **手水舍（Chozuya）**：四柱开放小切妻亭，中央置 `2×3` `polished_andesite` + `water` 净手池，横搭 `bamboo_fence` 放木勺（`oak_trapdoor` / `lever`）；
  3. **石灯笼与狛犬台**：参道末段对称立一对石灯笼（见下表）与 `andesite_stairs` + `tuff_wall` 蹲狮石座；
  4. **拜殿 → 瑞垣围栏 → 本殿**：拜殿供参拜（挂注连绳与铃铛），后方由朱红或素木**玉垣/瑞垣**围栏（`mangrove_fence` + `spruce_slab` 压顶）拱卫抬高 `2` 格的神圣**本殿**（千木/鲣木屋脊）。

### 3. 京都町家：出格子户、犬矢来、低矮厨子二阶与虫笼窗
```text
切妻熏瓦顶:       [deepslate_brick_stairs]
厨子二阶(高3~4):  [mud_bricks + 虫笼窗(竖排 tuff_wall / dark_oak_fence)] ← 故意压低！
一二楼庇檐:      [spruce_slab 出挑 1~2 格]
一楼街面(高4):    [出格子户(dark_oak_fence + white_stained_glass_pane)] + [蓝染暖帘 blue_banner]
墙脚防溅:        [bamboo_stairs 犬矢来]
```
- **一楼格子户与夜灯**：深木细格（`dark_oak_fence` + `spruce_trapdoor[open=true]`）紧覆在 `white_stained_glass_pane` 外侧，室内紧贴放 `ochre_froglight` 透出温润纸灯暖光；门廊悬挂 `3` 幅并排 `blue_banner` / `white_banner` 暖帘（下留净高 `>= 2` 格畅通）。
- **中段坪庭（Tsuboniwa）**：深进深町家必须在屋身中段挖出 `4×5` 格露天天井，铺白砂与 `moss_block`，置 `water_cauldron` 蹲踞与单株红枫/翠竹，为前后和室引入天光与借景。

---

## 三、枯山水、缘侧廊台、太鼓桥与四季和风植被

### 1. 枯山水白砂波纹（砂紋）与三尊石组
- **白砂耙纹**：庭院以 `calcite`、`diorite`、`gravel`、`light_gray_concrete_powder`（生存防坠落优选 `calcite` + `diorite` + `andesite` + `white_wool`）作 `1` 格宽交替明暗条纹——空阔处走平行涟波直纹，围绕石组 `3~4` 格内转为同心圆涡纹，纯原版视角即可清晰辨识竹耙砂沟！
- **四大传统砂纹图式速查**：
  - **涟波纹（直纹）**：沿长轴隔列交替 `calcite` / `diorite`，寓意平静海面；
  - **涡纹（环石波纹）**：以石组为中心每距 `1` 格半径交替明暗圈，寓意礁石激起涟漪；
  - **市松纹（棋盘方格）**：`2×2` `calcite` 与 `moss_block`（或 `diorite`）交替（东福寺经典名园做法）；
  - **青海波 / 流水曲纹**：按正弦波 `sin(x * 0.45)` 偏移 `z` 坐标铺出柔美溪流弧带。
- **三尊石组与土塀借景**：严禁对称摆石！以一高主峰配两低胁石呈不等边三角形，用 `tuff` + `cobbled_deepslate` + `andesite_wall` + `tuff_slab` 削出瘦削立势，基座裹 `moss_block` + `moss_carpet` 象征蓬莱青苔孤岛；四周绕 `3` 格高土塀（`packed_mud` + `mud_bricks` + `deepslate_tile_slab` 瓦帽），墙外栽 1 株斜探红枫完成**借景**。

### 2. 缘侧、蹲踞添水、石灯笼与朱红太鼓桥
- **悬空缘侧（Engawa）**：沿和室庭院侧高出地面 `1` 格架空，底立 `dark_oak_fence` 矮脚桩，廊板顺铺 `spruce_planks` / `oak_slab[type=top]`（宽 `2~3` 格），廊外摆 `polished_andesite_slab` **沓脱石**，再以错落不规则 `andesite_slab` / `stone_pressure_plate` **飞石**引向石灯笼与茶室。
- **石灯笼（春日型 / 雪见型）逐格垂直堆叠**：

| 标高 | 春日型高灯笼（参道/神社） | 雪见型宽伞灯笼（池畔/枯山水） |
| :--- | :--- | :--- |
| **Y+4** | `stone_button`（宝珠） | — |
| **Y+3** | `stone_brick_slab[type=bottom]`（笠伞） | `stone_button` 顶 + `3×3` `andesite_slab` 宽笠 |
| **Y+2** | `ochre_froglight` 四面贴 `spruce_trapdoor`（火袋） | `lantern` 或 `ochre_froglight` 贴 `birch_trapdoor` |
| **Y+1** | `andesite_wall`（中台与竿柱） | `andesite_slab[type=top]` 宽中台 |
| **Y+0** | `andesite_stairs` / `tuff_slab` 基座 | `3` 支 `andesite_wall` 三足入水/踏石 |

- **蹲踞与朱红太鼓桥**：`water_cauldron[level=3]` 配 `bamboo_fence` 惊鹿竹管与 `potted_fern`；太鼓桥跨 `9~15` 格高弧半圆拱，桥面铺 `spruce_slab` / `mangrove_stairs`，护栏用 `red_nether_brick_wall` / `mangrove_fence` 顶扣 `gold_block` / `yellow_terracotta` 模拟**拟宝珠**栏柱。

### 3. 四季和风植物配置（树叶一律 `persistent=true`）
- **深秋红枫（Momiji）**：细长弯曲深灰树干（`dark_oak_fence` + `spruce_wood`），树冠作轻盈分层云片：`nether_wart_block`（底层暗红）→ `red_wool` / `red_terracotta` → `orange_terracotta` / `resin_bricks` → `yellow_wool`（受光顶叶），地面散撒少量 `red_carpet` / `orange_carpet` 落叶。
- **枝垂樱、黑松与竹林**：樱树混 `cherry_leaves` + `pink_wool` + `pink_petals` 悬垂花枝；黑松用 `spruce_leaves` 剪平坦水平枝片；竹林错落种 `bamboo` 配 `podzol` + `fern` + `moss_carpet`。

---

## 四、正统和室室内布局与家具配方（兼顾 `0.6×1.8` 通行）

### 1. 六叠榻榻米回字拼法与障子/袄门
```text
[横][横][竖]  ← 用 bamboo_mosaic / hay_block 交错拼接，忌四格对齐成“十字缝”！
[竖][中][竖]  ← 边缘压 1 圈 spruce_planks / dark_oak_slab 收边
[竖][横][横]  ← 东侧开障子纸拉门直通悬空缘侧与枯山水
```
- **障子（Shoji）与袄门（Fusuma）**：障子以 `stripped_birch_log` 立框、嵌 `birch_door` / `birch_trapdoor` / `white_stained_glass_pane` 拼田字格纸窗；袄门彩绘推拉门用 `pale_oak_planks` 贴 `painting` / `white_banner` 配 `spruce_trapdoor` 滑轨。

### 2. 和室必配家具逐块清单
- **床の間（Tokonoma，视觉核心凹龛）**：主墙内退 `1~2` 格、底垫半格 `dark_oak_slab[type=bottom]`，侧立原木**床柱**（`stripped_spruce_log`），正中挂 `2×1` 或 `3×2` 竖幅 `painting` / `white_banner` 挂轴，旁置 `decorated_pot` + `potted_cherry_sapling` / `potted_azalea_bush` 池坊生花。
- **围炉里（Irori，地炉）**：地面下沉 `1` 格围 `stone_bricks` 炉框，内嵌 `campfire[lit=true]`，屋梁正中垂 `iron_chain[axis=y]` 吊 `cauldron` 铁茶釜模拟自在钩。
- **矮桌（Chabudai）与座布団**：`dark_oak_trapdoor` 桌面压在 `oak_fence` / `spruce_slab[type=bottom]` 矮脚上，摆 `flower_pot` 茶碗与 `white_candle`，周铺 `red_carpet` / `blue_carpet` / `brown_carpet` 座垫，留足 `>= 2` 格室内动线。
- **行灯（Andon）与竿缘天井**：墙角立 `spruce_fence` 脚 + `ochre_froglight` 四面贴 `birch_trapdoor[open=true]` 柔光行灯；天花板用 `stripped_oak_log` 压细条 `spruce_slab[type=top]` 勾出素净木格天井。
- **四叠半草庵茶室（数寄屋专精配方）**：
  - 入口设**土间玄关**（`packed_mud` 泥地 + `spruce_slab` 脱鞋石阶）与外墙低矮方窗**下地窗**（`bamboo_fence` 露竹骨 + `mud_bricks` 残泥墙皮）；
  - 室内铺 `4.5` 叠回字榻榻米（中央半叠处嵌下沉 `campfire[lit=true]` + `cauldron` 炭炉茶釜）；
  - 主人坐席后置 `pale_oak_shelf` 摆茶筅茶碗（`flower_pot` + `decorated_pot`），墙角必设缩微**床の間**挂墨宝字轴与单枝红枫，外推 `birch_trapdoor` 障子直望露地竹庭！

### 3. 和风夜间布光与氛围收口原则
- **温润纸光（障子与格子户透光）**：在 `white_stained_glass_pane` 或 `birch_trapdoor` 内侧退进 `1` 格暗藏 `ochre_froglight` / `shroomlight`，夜晚窗棂透出柔和暖黄微光而非刺眼直晒灯泡；
- **低位引路灯**：参道与飞石小径每隔 `6~8` 格错落放石灯笼或矮足行灯（`lantern` 贴 `spruce_trapdoor`），切忌在高空插满火把或裸露冷白 `sea_lantern`；
- **水影倒映**：护城河与水池水面保持完整留白，让白漆喰天守、朱红太鼓桥与红枫灯影在水面形成清晰倒影。
