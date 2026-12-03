# 蒸汽朋克与维多利亚工业建筑解剖大师手册（Architecture Anatomy）

本手册逐块拆解蒸汽朋克与维多利亚工业建筑的核心构法、立体工业港区规划与 100% 合法 MC `1.21.11` 室内机械/家具配方，确保建筑既具备远观剪影张力，又经得起 1.62 格第一人称贴面检视。

---

## 一、维多利亚孟莎屋顶、红砖钟楼与铸铁玻璃温室穹顶

### 1. 维多利亚双折孟莎顶（Mansard Roof）逐层解剖
维多利亚车站、市政厅与大型工坊标志性的**下陡上缓双折孟莎顶**须按 4 段逐层收口：
- **第 1 段 · 深挑齿饰檐口（Cornice，厚 2 格）**：
  - 下层用倒置 `polished_deepslate_stairs` 挑出 1 格，每隔 1 格穿插 `deepslate_brick_wall` 作铸铁托梁；
  - 上层通铺 `polished_deepslate_slab` 压顶，在红砖主墙与铜顶之间切出犀利的深暗水平阴影带。
- **第 2 段 · 下陡坡（`65°~75°`，高 5~8 格）**：
  - 主坡混铺 `weathered_cut_copper`、`exposed_cut_copper` 与 `oxidized_cut_copper`；
  - 沿水平每 4 格拉一道外凸半格的 `polished_deepslate` 金属立缝肋条；
  - 居中穿插 `1~3` 座**维多利亚老虎窗（Dormer）**：左右立 `deepslate_brick_wall` 小柱，上起 `cut_copper_stairs` 拱形/山花顶帽，窗洞内缩 1 格嵌 `glass_pane` 与 `spruce_trapdoor[open=true]` 护翼。
- **第 3 段 · 上缓坡（`25°~32°`，高 2~3 格）**：
  - 以 `oxidized_cut_copper_slab` + `oxidized_cut_copper_stairs` 缓坡收拢至顶平台，形成饱满的礼帽轮廓。
- **第 4 段 · 锻铁冠脊（Cresting）**：
  - 沿屋脊排布 `iron_bars` + `copper_bars` 镂空花边，四角与脊端竖立 `lightning_rod` 避雷针尖。

```text
孟莎顶半侧立面剖面（右为屋内，左为屋外）：
Y+9  ... [lightning_rod] [iron_bars]                   <- 锻铁冠脊
Y+8  ... [oxidized_cut_copper_slab] [oxidized_cut_copper] <- 上缓坡
Y+7  .. [weathered_cut_copper_stairs] [weathered_cut_copper]
Y+5  . [weathered_cut_copper] (嵌老虎窗 Dormer)        <- 下陡坡 (立缝肋每4格)
Y+2  . [exposed_cut_copper]
Y+1  [polished_deepslate_slab] [polished_deepslate]    <- 暗檐腰线
Y+0  [polished_deepslate_stairs(倒)] [bricks 主墙]     <- 挑檐齿饰
```

### 2. 铸铁玻璃温室穹顶（Cast-Iron Conservatory）
- **先立暗色铸铁骨，再嵌透光玻璃皮**：先用 `polished_deepslate`、`deepslate_brick_wall` 与 `iron_bars` 搭 `8` 或 `12` 道径向主拱肋（弧长间距 `4~6` 格）及 `2~3` 道水平铸铁圈梁；
- **多层次通透皮层**：肋间填充 `glass` + `light_gray_stained_glass` + `white_stained_glass`，向阳顶部点缀少量 `tinted_glass` 模拟铸铁温室玻璃高反光质感；
- **通风采光气楼（Cupola）**：穹顶中心留直径 `4~6` 格眼洞，向上抬升 `3` 格八角小亭，侧面嵌 `copper_grate` 排湿百叶，顶盖小铜帽与避雷针。

### 3. 维多利亚红砖大钟楼与 5 层景深工业开间模数
- **钟楼四段收分比例（总高宽比 `3.5:1 ~ 4.5:1`）**：
  1. **石砌拱门基座（高 `8~10` 格）**：`deepslate_tiles` + `tuff_bricks` 粗石勒脚，四面开半圆通行拱或大百叶通风口；
  2. **红砖主塔身（高 `18~24` 格）**：`bricks` + `granite` + `resin_bricks` + `terracotta` 垂直混色，四角外凸 `2×2` `polished_deepslate` 壁柱，每隔 `6` 格勒一圈 `polished_tuff_slab` 石腰线；
  3. **外挑钟表间（高 `9~11` 格）**：由倒梯托出 1 格，四面嵌直径占塔宽 `60~70%` 的大表盘——底板铺 `ochre_froglight` / `smooth_quartz` 柔和背光，前罩 `white_stained_glass` + `iron_bars` 刻度框与深板岩/黑石指针；
  4. **铜顶尖塔（高 `12~16` 格）**：四坡凹曲或八角孟莎 `oxidized_cut_copper` 尖顶，腰部设小阁楼钟铃亭（悬 `bell`），顶端插高耸 `lightning_rod`。
- **维多利亚工业立面 7 格宽标准开间（可直接供 `ouranos_set_blocks(plane="xy")` 分层绘制）**：

```text
正面立面单开间模数（宽 7 × 高 9；外柱 D=deepslate_bricks, B=bricks, C=copper_block, G=glass_pane, I=iron_bars, L=copper_lantern）：
dz=0 (最外层扶壁/外挂管):    dz=1 (砖墙与拱框):        dz=2 (内缩工业格窗):
D . . . . . D                D B B B B B D             . . . . . . .
D . . L . . D                D B C C C B D             . . G I G . .
D . . . . . D                D B . . . B D             . . G G G . .
C C . . . C C (水平铜管)     D B . . . B D             . . G I G . .
D . . . . . D                D B . . . B D             . . G G G . .
D . . . . . D                D B C C C B D (窗台石)    . . . . . . .
D T T T T T D (外挑格栅栈道) D D D D D D D             . . . . . . .
```

> 在相邻两个开间之间交替布置「高拱工业窗」与「外露铜管/啮合齿轮壁龛」，立面立刻呈现层次分明的重工业律动，彻底告别平贴墙面！

---

## 二、黄铜/红铜管道系统、铆钉蒸汽锅炉与顺风烟羽

### 1. 四级蒸汽管道规格标准（Pipe Hierarchy）
| 管级 | 截面规格 | 合法 MC 1.21.11 构造与法兰细节 | 典型场景 |
| :--- | :--- | :--- | :--- |
| **一级高压主管** | `3×3` 切角圆管 | `copper_block` → `exposed_copper` → `weathered_copper` 氧化渐变；每 `5` 格套一圈外凸 `polished_deepslate` / `chiseled_copper` 法兰环，配 `grindstone` 手轮 | 锅炉总站通往厂房与船坞的架空主干管 |
| **二级中压分管** | `2×2` 实心管 | `cut_copper` / `raw_gold_block` 水平或 45° 爬升；转弯处用 `cut_copper_stairs` 倒圆角，下接 `deepslate_brick_wall` + `anvil` 落地支架 | 沿红砖立面盘绕、跨街天桥伴行管 |
| **三级仪表支管** | `1×1` 铜方管 | `copper_block` / `exposed_copper` 直走，节点嵌 `copper_bulb`（压力指示灯）或 `observer`（仪表盒）与 `lever`（截断阀） | 接入工作台、蒸汽锤与气压分配箱 |
| **四级毛细细管** | 亚格精细连接件 | `lightning_rod[facing=...]` 首尾直连 + `copper_chain[axis=x/y/z]` + `iron_bars` + `tripwire_hook`（水龙头/压力喷嘴） | 锅炉表头、泄压哨管与墙面装饰细管 |

### 2. 卧式与立式铆钉蒸汽锅炉（Riveted Steam Boiler）
- **罐体构造（推荐尺寸 `7 × 7 × 13`）**：
  - 底部以 `2` 道 `deepslate_tiles` 铸铁鞍座支离地面 `2` 格，留出管沟与炉灰口；
  - 圆筒罐身以 `copper_block` + `exposed_copper` 交替，每 `3` 格绕一圈 `polished_deepslate` 加强箍带，箍带外侧面贴满 `polished_blackstone_button` 与 `oak_button` 铆钉；
  - 前端留 `3×3` 内凹燃烧室，前封 `iron_bars` 炉栅，内嵌 `campfire[lit=true]` + `magma_block` + `shroomlight` 形成炽热橙红透火效果；
  - 罐顶装 `cauldron` 蒸汽穹包、`anvil` 安全阀与双 `lightning_rod` 蒸汽鸣笛。
- **顺风渐消蒸汽羽流（Steam Plume）**：
  - 砖石大烟囱口内缩 `1` 格藏 `campfire[lit=true]`（下垫 `hay_block` 拉高游戏内动态烟柱）；
  - 体素云团沿同一风向（如 `+X, +Y, +Z` `45°`）斜升拓展：近口 `3` 格浓密 `white_wool` + `white_stained_glass` → 中段膨胀混合 `light_gray_stained_glass` + `cobweb` → 尾端拉散为飘浮 `cobweb` 与 `white_stained_glass_pane`，切忌笔直堆圆柱！

```text
卧式铆钉锅炉前端断面（宽 7 × 高 7；P=polished_deepslate, C=copper_block, B=iron_bars, F=campfire+shroomlight, R=lightning_rod）：
Y+6   . . R . R . .      <- 双蒸汽鸣笛与安全阀
Y+5   . . P C P . .      <- 顶蒸汽穹包 (cauldron)
Y+4   . P C C C P .      <- 铆钉箍带贴 polished_blackstone_button
Y+3   P C B F B C P      <- 内凹炉膛铁栅 + 炽热红橙火心
Y+2   P C B F B C P
Y+1   . P C C C P .      <- 铸铁鞍座支离地面
Y+0   . D D . D D .      <- deepslate_tiles 承重墩 + 排灰管沟
```

---

## 三、巨型机械齿轮立面与双轮啮合法则

绝不把齿轮拍成贴墙 1 格薄片！立面外挂大齿轮必须具备 **3 层纵深**：
1. **凸出中心轴毂（Hub，厚 `3~5` 格）**：`polished_deepslate` + `chiseled_tuff_bricks` 围绕中央 `iron_block` 轴芯，后端延伸一根粗铜/玄武岩传动轴深深插入砖墙孔洞。
2. **凹陷镂空辐条（Spokes，厚 `1` 格居中）**：半径 `R >= 7` 的大齿轮轮芯务必镂空！以 `4` 或 `6` 根 `exposed_copper` / `dark_oak_fence` 放射辐条连接轮缘，让背后红砖墙与暖窗若隐若现。
3. **厚重铆钉齿圈（Rim & Teeth，厚 `2~3` 格）**：轮缘用 `copper_block` + `chiseled_copper` 混拼，外圈每隔等角步长凸出 `2` 格 `raw_gold_block` 轮齿（辅以 `cut_copper_stairs` 削出梯形齿角），正面点缀 `polished_blackstone_button` 铆钉。

| 齿轮级别 | 外半径 `R` | 推荐齿数 `N` | 辐条数 | 轮缘厚 | 双轮啮合中心距与相位法则 |
| :--- | :---: | :---: | :---: | :---: | :--- |
| **壁挂装饰小轮** | `4~5` 格 | `8` | 实心/4 孔 | `2` 格 | 相邻中心距 `R1 + R2 + 1.0`，从动轮旋转 `180° / N` |
| **立面主驱动轮** | `8~11` 格 | `12` | `6` 辐条 | `3` 格 | 与小轮错位啮合，外侧架 `polished_deepslate` 轴承臂 |
| **大钟楼/动力巨轮** | `12~16` 格 | `16` | `8` 辐条 | `3~4` 格 | 半嵌入砖墙拱洞内，上下配链条 `iron_chain` 传动带 |

---

## 四、高空飞艇船坞、硬式齐柏林飞艇与停泊塔

### 1. 硬式齐柏林飞艇（Dirigible，严格 `3 : 1` 流线长径比）
- **流线气囊（例：`L = 48, W = 16, H = 16`）**：头端微钝、尾端略尖收；蒙皮按垂直受光渐变——顶脊 `calcite` → 侧腹 `white_wool` → 背光下腹 `light_gray_terracotta`；每 `7~8` 格环绕一圈 `copper_block` 金属龙骨箍带，两侧中腰设外挑 `1` 格 `dark_oak_slab` 检修走道。
- **十字安定尾翼与侧挂引擎**：尾端十字安装 `red_terracotta` + `yellow_terracotta` 帆布尾舵（骨架配 `spruce_fence`）；气囊左右两侧由 `stripped_spruce_log` 悬臂吊挂 `3×5` 铜铁推进短舱，尾端以 `dark_oak_trapdoor` + `oak_slab` 拼出四叶旋转螺旋桨。
- **下悬木铜吊舱（Gondola）**：以 `copper_chain` / `iron_chain` 及斜拉 `spruce_fence` 从艇腹下吊 `3~4` 格；艇舱长 `18` 格、宽 `5~7` 格，底龙骨包 `copper_block`，前部做 `yellow_stained_glass` 弧形舰桥驾驶室，船首伸出 `gold_block` + `lightning_rod` 破风撞针。

### 2. 高空停泊塔与双层登艇船坞（Sky-Dock）
- 塔基用厚重 `deepslate_bricks` + `bricks` 拱墩扎实吃土，中上部过渡为 `polished_deepslate` 四角钢柱 + `iron_bars` 交叉斜撑的轻盈格构塔，中央留可乘坐/步入的竖向蒸汽升降井；
- 塔顶距地 `>= 36` 格，外挑 `10~14` 格双层登艇栈桥（下设三角斜拉桁架，上铺 `copper_grate` + `spruce_slab` 甲板与 `copper_bars` 护栏），以 `ouranos_sculpt_curve(curve_type="catenary")` 拉 `2~4` 根悬链锚缆拴住飞艇首尾。

---

## 五、立体工业港区、高架蒸汽桥与运河规划

拒绝把维多利亚工业城摊平在一张大草坪上！强制规划 **3 层立体标高**：
1. **下层运河与货轮码头（`Y = 62~66`）**：深切 `6~10` 格的 `cobbled_deepslate` + `mud_bricks` 驳岸（近水 `2` 格混入 `mossy_stone_bricks` 潮湿带），泊蒸汽明轮驳船，岸设 `dark_oak_log` + `iron_chain` 旋转港口起重机。
2. **中层砖石厂街与煤渣广场（`Y = 70~76`）**：沿微坡铺 `tuff` + `andesite` + `cobbled_deepslate` 鹅卵石路，立铸铁煤气路灯（`deepslate_brick_wall` 柱 + `iron_bars` 弯钩 + `lantern[hanging=true]`），堆放煤块、木桶与铸铁货箱。
- **高层砖拱蒸汽高架桥（`Y = 82~92`）**：
  - 桥墩宽度 `3~4` 格（`deepslate_tiles` 破冰墩座 + `bricks` 墩身 + `polished_tuff_slab` 墩帽），拱跨 `9~13` 格半圆砖拱（拱券外圈用 `deepslate_brick_stairs` 嵌深色承重肋）；
  - 桥面宽 `7~9` 格铺双轨 `rail` + `spruce_slab` 枕木 + `gravel` 道碴，两侧设 `bricks` 女儿墙与 `copper_bars` 检修护栏，每隔 `12` 格挑出一座信号灯塔（`copper_bulb` + `red_stained_glass`）。
- **空中连廊与蒸汽管桥**：楼与楼之间在 `2~3` 层高空架设 `copper_grate` 悬空连桥，两侧挂氧化铜蒸汽主管，让城市天际线形成立体的立体交通网。

---

## 六、维多利亚工业室内分区与 100% 合法 MC 1.21.11 家具配方

室内须保证 `>= 2` 格连续主走道、普通间净高 `>= 4` 格（涡轮大厅挑空 `8~14` 格配环廊天桥）且每间配暖光层次：
- **锅炉与涡轮大厅（Boiler & Turbine Hall）**：
  - 地面铺 `polished_tuff` + `deepslate_tiles` 棋盘防滑砖，机器四周嵌 `copper_grate` 检修地沟（沟底铺 `water` 冷却槽或 `magma_block` 蒸汽暗槽）；
  - 距地 `5` 格架环墙 `copper_grate` + `exposed_cut_copper_slab` 天桥，护栏用 `copper_bars` + `iron_bars`，悬 `copper_chain` + `copper_lantern[hanging=true]`；
  - 墙角设竖向 `copper_block` 蒸汽分气缸，接 `lever` 阀门与 `lightning_rod` 排汽支管穿出屋顶。
- **总控压力仪表室（Control Room）**：
  - 排布 `smithing_table` + `blast_furnace` + `crafter` + `observer` 金属控制台，台面放 `lever`（操纵杆）、`heavy_weighted_pressure_plate`（按键）、`flower_pot`（铜杯）；
  - 背墙嵌 `copper_bulb` 信号灯阵、`item_frame`（挂 `clock`/`compass` 作气压表）与 `chiseled_copper` 配电箱。
- **钟表与发明家工坊（Clockmaker's Atelier）**：
  - 长操作台用 `spruce_trapdoor` + `barrel` + `crafting_table` + `cartography_table`（蓝图桌）+ `loom`（图纸卷架）+ `grindstone` + `anvil`；
  - 墙设 `spruce_shelf`、`chiseled_bookshelf`、`copper_chest` 零件箱，桌面点缀 `candle[candles=2,lit=true]` 与 `stonecutter` 齿轮切片机。
- **维多利亚绅士书房 / 飞艇候机厅（Victorian Lounge）**：
  - 地板铺 `dark_oak_planks` + `red_carpet` 镶边地毯，墙裙用 `stripped_dark_oak_log` + `spruce_trapdoor` 做护墙板；
  - 红砖壁炉配 `campfire[lit=true]` + `iron_bars` 炉栅，壁炉架摆 `flower_pot` 与 `bell`；
  - 扶手椅以 `dark_oak_stairs` 两侧贴 `spruce_trapdoor[open=true]`；顶挂 `iron_chain` + `dark_oak_fence` + `candle[candles=3,lit=true]` + `lantern[hanging=true]` 双层黄铜大吊灯。
- **温室植物中庭（Conservatory Hall）**：
  - 步道铺 `polished_tuff` + `tuff_bricks` 十字花径，花池沿用 `deepslate_brick_slab` 围出八角/弧形种植坛；
  - 池内种 `moss_block`、`fern`、`large_fern`、`azalea`、`flowering_azalea`、`big_dripleaf` 与小型弯干 `jungle_log` 热带树，铸铁拱柱旁挂 `potted_fern` 与 `copper_lantern[hanging=true]`。
