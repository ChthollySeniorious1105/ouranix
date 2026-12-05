# 赛博朋克与科幻巨构建筑解剖手册（Block-by-Block Masterclass）

本手册提供 **100% 合法 Minecraft Java `1.21.11` 原版方块**构成的赛博都市垂直巨构、高密度工业 Greebling、湿润反光暗巷、高架单轨、星际穹顶与科幻室内逐格构造配方。

---

## 一、垂直三层巨构体量与空间剖面（Megablock 3-Tier Massing）

### 1. 垂直叠层剖面图（拒绝单调矩形火柴盒）
```text
Y+115 ──      [通讯针塔 / 航空红信标]
Y+95  ──     /  L3 巨企斜切退台主塔   \=====[悬臂八角停机坪 H]
Y+65  ──    |  (外骨骼巨柱 + 幕墙光带) |   /  (4 组倾斜深板岩桁架锚固)
Y+42  ──   +---------------------------+--+
Y+32  ──   | L2 上层全封闭跨街霓虹天桥  |<=====[倾斜斜拉钢索]
Y+22  ──   |   [高架单轨箱梁穿楼隧道]   |=====[外挑竖向双语霓虹巨牌]
Y+14  ──   +------+             +------+
Y+0   ──   | 骑楼 |  L1 湿暗巷   | 档口 |  <-- 双层玻璃积水反光路面 + 排水暗渠
```

### 2. 三层体块穿插与尺度细则
- **L1 巨构基座（`Y+0 ~ Y+14`）**：
  - 底层高密度贴合街区轮廓，中间劈出宽 `5–9` 格的深峡谷暗巷（宽高比 `1:3 ~ 1:5`），迫使仰视镜头形成强烈纵深压迫感；
  - 街面首层内退 `2–3` 格做成骑楼走廊、拉面档口与卷帘商铺，转角切 `45°` 斜面嵌巨幅折角光幕；
  - 道路两侧紧贴建筑勒脚挖 `1–2` 格深下沉排水沟（内注 `water` 并覆 `copper_grate` 或 `iron_bars` 格栅盖板）。
- **L2 中层立体动脉（`Y+15 ~ Y+42`）**：
  - 主楼每爬升 `8–12` 格向内退台 `2–4` 格，退台露台堆满冷却机组、电缆桥架与临时棚屋；
  - 相邻 Megablock 在 `Y+18` 与 `Y+30` 错层架设双层封闭天桥（底挂 `polished_basalt` 管束、侧用 `tinted_glass` 全景窗、顶铺 `copper_grate` 检修道）；
  - 高架单轨从建筑预留的 `9×7` 格贯穿隧道斜穿而过，洞口外圈用 `deepslate_tile_stairs` 与 `copper_bulb[lit=true]` 做工业防撞门框。
- **L3 巨企斜塔与停机坪（`Y+43 ~ Y+120+`）**：
  - 采用单侧阶梯退台或 `15°~22.5°` 粗野斜切立面（配 `ouranix_build_rotated`）；
  - 在塔身中上部悬挑直径 `19–31` 格八角停机坪，下方以 `4` 组粗壮倾斜深板岩桁架锚入塔核；
  - 塔冠做斜削切面，架设 `deepslate_brick_wall` + `iron_bars` + `lightning_rod` + `end_rod` 高耸通讯针塔阵。

### 3. 星际科研基地与双层肋拱穹顶（Sci-Fi Outpost & Geodesic Dome）
- **模块化星际舱室群**：
  - 主生态穹顶（半径 `16–28` 格，高跨比 `0.45–0.65`）居中统领构图；
  - 四周以 `5×5` 格管状气闸走廊（外环 `light_gray_concrete` + `deepslate_tiles` 加强筋，顶部 `tinted_glass` 弧窗，出入口设 `iron_door`/`copper_door` 气密门与 `copper_bulb[lit=true]` 气压指示灯）辐射连接能源反应堆舱、水培温室与外悬停机坪。
- **肋拱穹顶 3 层构造**：
  - **外骨骼主肋**：沿 `0° / 45° / 90°` 经线拉出突出壳面 `1` 格的 `polished_deepslate` / `light_gray_concrete` 弧形肋骨，肋骨交汇处镶 `heavy_core` 螺栓节点；
  - **采光透明壳**：内退 `1` 格铺 `tinted_glass` / `light_blue_stained_glass` / `white_stained_glass`；
  - **穹顶泄压环**：正顶留 `R=4` 圆环，铺 `copper_grate` 格栅并垂直竖起 `end_rod` + `sea_lantern` 中继能量桅杆。
- **星际气闸舱断面（`5×5` 格，可直接串联舱体）**：
```text
Y+4 : [air]       [ds_slab_t] [pol_deep ] [ds_slab_t] [air]
Y+3 : [ds_stairs] [tinted_g ] [sea_lant ] [tinted_g ] [ds_stairs]
Y+2 : [pol_deep ] [air      ] [air      ] [air      ] [pol_deep ]  <- 净宽 3 格通航走道
Y+1 : [pol_deep ] [air      ] [air      ] [air      ] [pol_deep ]  <- 两侧嵌 copper_bulb[lit=true]
Y+0 : [ds_stairs] [pol_deep ] [cop_grate] [pol_deep ] [ds_stairs]  <- 镂空地板下藏电缆/光带
```

---

## 二、立面 4 层纵深与高密度工业 Greebling 逐格配方

### 1. 四层立面纵深表（杜绝 1 格贴纸平墙）
| 纵深层 | 相对主墙 | 材质与构造担当 |
| :--- | :--- | :--- |
| **`d=-1` 深凹阴影层** | 内退 `1` 格 | `tinted_glass`、`black_stained_glass` 幕墙、内嵌散热深槽、后置 `sea_lantern`/`magma_block` 缝隙微光 |
| **`d=0` 工业墙芯层** | 基准面 | `deepslate_bricks` + `tuff_bricks` + `gray_concrete` + `cyan_terracotta` 经 `baked_ao` 渐变混拼 |
| **`d=+1` 粗犷机械层** | 外凸 `1` 格 | `polished_basalt` 结构柱肋、空调外机箱、粗排风管、横向散热百叶、检修爬梯 |
| **`d=+2` 悬挑霓虹层** | 外挑 `2–3` 格 | 外挑双语霓虹灯牌支架、镂空检修猫道、悬垂 `iron_chain` 电缆束、斜拉加固杆 |

### 2. 标准 6 格层高立面韵律模板（垂直重复单元）
为了彻底杜绝摩天塔变成光滑大黑柱，每 `6` 格楼层高度须严格拆分为 **4 种功能水平带**：
- `dy = 0`（结构厚楼板带）：外凸 `1` 格 `polished_deepslate` 或 `deepslate_tile_slab` 挑檐，底面压暗形成强烈水平阴影线；
- `dy = 1..3`（深凹幕墙采光带）：内退 `1` 格铺 `tinted_glass` / `black_stained_glass`，每隔 `4` 格插一根 `polished_basalt` 竖肋，室内部份窗位随机点亮 `ochre_froglight` / `sea_lantern`（约 `25%–35%` 亮灯率，避免全亮像灯笼！）；
- `dy = 4`（墙芯铭牌与窗眉带）：`deepslate_bricks` + `tuff_bricks` 混拼，挂接外挑灯箱支架与空调外机托板；
- `dy = 5`（凹陷设备散热层）：全圈内退铺 `copper_grate` + `iron_trapdoor[open=true]` 散热百叶，每隔 `6–8` 格藏一盏 `copper_bulb[lit=true]` 模拟机房暗光。

### 3. 8 大工业 Greebling 微件逐格配方（100% 合法 1.21.11 方块）
1. **壁挂空调外机群（HVAC Unit，`2×1×1`）**：
   - 底托：`iron_trapdoor[half=top]` 或 `polished_blackstone_slab[type=top]`；
   - 机身：正面朝外的 `observer`（风扇孔质感极佳）配 `blast_furnace` / `crafter` / `copper_grate`；
   - 细部：侧贴 `iron_trapdoor[open=true]` 散热护罩，顶盖 `heavy_weighted_pressure_plate`，旁拉 `iron_chain[axis=y]` 冷媒管连入墙体。
2. **大型散热鳍片阵列（Radiator Fins）**：
   - `d=-1` 深槽隔 2 格嵌 `magma_block` / `copper_bulb[lit=true]` / `sea_lantern` 作余热内透；
   - `d=0` 密集横排 `deepslate_tile_slab` 或 `iron_trapdoor[open=true]` 锐利百叶；
   - `d=+1` 用 `deepslate_brick_wall` 围出检修框，四角点缀 `polished_blackstone_button` 铆钉。
3. **粗口径排风管与蒸汽烟道（Exhaust Duct）**：
   - 主管：`polished_basalt[axis=x|y|z]`（条纹似螺纹金属管）或 `oxidized_cut_copper`；
   - 法兰环：每 `3–4` 格套一圈 `deepslate_brick_slab` / `cut_copper_slab`；
   - 蒸汽口：末端接 `hopper` 或 `cauldron`，下方藏 `hay_block` + 点燃 `campfire` 升起真实袅袅白烟！
4. **外挂检修猫道与应急铁梯（Catwalk）**：
   - 步面：`copper_grate` 或 `iron_trapdoor[half=top]`（镂空透出底层霓虹）；
   - 护栏：`iron_bars` / `copper_bars` 或横拉 `iron_chain[axis=x|z]`；
   - 锚固：上方悬吊 `iron_chain[axis=y]`，下方以 `deepslate_tile_stairs[half=top]` 顶撑主墙。
5. **屋顶冷却塔与高压变电笼（Rooftop Cooling Tower）**：
   - `5×5` 底座铺 `polished_deepslate`，塔身围 `tuff_bricks` + `iron_bars` 散热格窗，顶部铺 `copper_grate` 覆隐藏 `campfire` 排雾；
   - 侧旁用 `copper_block` + `lightning_rod` + `iron_bars` 围出高压变电笼与母线排。
6. **液压斜撑与外骨骼关节（Hydraulic Strut）**：
   - 斜梁主杆用 `deepslate_tile_stairs` 阶梯互咬，中段穿插 `polished_basalt` + `iron_block` + `piston` 液压杆；
   - 受力节点嵌 `anvil` 与 `heavy_core` 强化机械重量感。
7. **通讯天线阵与航空障碍灯（Comms Mast）**：
   - 底座 `anvil` + `lodestone`；桅杆自下而上 `deepslate_brick_wall` → `iron_bars` → `lightning_rod` → `end_rod`；
   - 杆顶用 `red_stained_glass` 包 `shroomlight` 或置 `copper_bulb[lit=true]` 作警示红信标。
8. **纯原版生存向霓虹灯箱（无展示实体替代方案）**：
   - 用 `iron_bars` 外挑 `2` 格支架，芯体放 `sea_lantern`/`pearlescent_froglight`/`ochre_froglight`；
   - 外裹 `cyan_stained_glass_pane`/`magenta_stained_glass_pane`/`orange_stained_glass_pane` 调色，上下以 `polished_blackstone_slab` 压黑框，正面贴发光染色 `dark_oak_wall_sign`。

---

## 三、湿润反光街景、高架单轨与停机坪逐层构造

### 1. 雨夜湿润反光路面剖面（双层夹层镜面法）
```text
Y+0 [表层] : black_stained_glass / gray_stained_glass (积水区) + deepslate_tiles (干车道) + copper_grate (井盖)
Y-1 [折射] : air 或 gray_stained_glass (拉开水面倒影垂直景深)
Y-2 [倒影] : black_concrete (暗底) + 上方招牌投影位置的 sea_lantern / cyan_concrete / magenta_concrete (拉长 2-3 格)
```
- 街边每 `10–14` 格立倒 L 型赛博路灯：`deepslate_brick_wall` 底座 + `iron_bars` 悬臂 + 下挂 `end_rod` 或 `sea_lantern` 裹 `cyan_stained_glass_pane`；
- 巷口转角错落点缀 `barrel` 回收桶、`cauldron` 废油桶、`iron_bars` 电缆护栏与贴墙 `tripwire_hook` 接口盒。

### 2. 高架单轨断面蓝图（`5×4` 格，可直接作 `loft_bounds` 截面）
```text
Y+3 : [iron_bars]     [   air   ]  [   air   ]  [   air   ]  [iron_bars]
Y+2 : [ds_brick_slab] [pol_deep ]  [iron_block] [pol_deep ]  [ds_brick_slab]  <- 磁浮轨面
Y+1 : [cyan_pane]     [sea_lant ]  [pol_basalt] [sea_lant ]  [cyan_pane]      <- 侧发光导轨槽
Y+0 : [air]           [ds_stairs*] [pol_deep  ] [ds_stairs*] [air]            <- 倒梯收窄箱梁
```
- 注释：`ds_brick_slab`=`deepslate_brick_slab`，`pol_deep`=`polished_deepslate`，`ds_stairs*`=`deepslate_tile_stairs[half=top]`；
- 桥墩每 `14–18` 格落地，采用 `3×3` `deepslate_bricks` + 四角 `polished_basalt` 扩底，顶部 Y 字分叉斜托箱梁两端。

### 3. 星际八角停机坪（直径 `21–29` 格）
- **甲板与警示边线**：八角切角平台，`deepslate_tiles` 主甲板 + 最外圈 `1` 格交替 `yellow_concrete`/`black_concrete` 警示带 + `iron_bars` 防护矮栏（起降进近侧留开口）；
- **中心 `H` 标志与导引灯**：`white_concrete` 嵌清晰 `H` 字标，四角嵌 `sea_lantern` 盖 `cyan_stained_glass` 着陆导向灯；
- **配套地勤塔**：旁设 `copper_grate` 补给台（`cauldron` + `lightning_rod` 输油臂 + `barrel` 燃料罐）与斜向 `tinted_glass` 航空管制塔台。

---

## 四、赛博朋克 & 科幻室内空间与家具逐格配方

所有可探索室内保证 `>= 3.5` 格净高与 `0.6×1.8` 畅通动线（施工后跑 `ouranix_inspect_region(mode="audit_interior")`）：

1. **暗巷霓虹拉面档口 / 赛博酒吧（Street Ramen Bar）**：
   - 吧台：`polished_deepslate` 底柜 + `smooth_stone_slab[type=top]` 台面，前贴 `warped_trapdoor` / `copper_trapdoor`；
   - 高脚凳：`iron_bars`/`end_rod` 腿 + `heavy_weighted_pressure_plate` 坐垫；
   - 灶台与烟罩：`smoker` + `cauldron`（汤锅）+ 上方倒扣 `hopper` 接 `polished_basalt` 抽烟管；外挑 `cyan_wool`/`gray_wool` 交错斜雨棚，下挂 `soul_lantern[hanging=true]`。
2. **黑客网咖 / 义体诊所（Netrunner Rig & Ripperdoc）**：
   - 多屏终端：三面弧围 `black_banner`/`cyan_banner` 屏幕，`polished_blackstone_slab` 桌面放 `stone_pressure_plate`（键盘）+ `polished_blackstone_button`（鼠标）+ `flower_pot`；
   - 神经接入椅：`polished_deepslate_stairs` 配两侧 `iron_trapdoor[open=true]` 扶手，头顶悬垂 `end_rod` + `lightning_rod` 机械臂与 `sea_lantern` 无影灯；
   - 服务器机柜墙：堆叠 `observer`、`loom`（网孔质感）、`blast_furnace`、`chiseled_bookshelf`（磁带阵列），间隔嵌 `copper_bulb[lit=true]` 运行灯。
3. **巨企高空董事会大厅（Corporate Executive Deck）**：
   - 双层通高（`7–9` 格）`tinted_glass` 落地幕墙配纤细 `black_concrete` 竖框；
   - 中央长桌用 `black_stained_glass` 覆隐藏 `sea_lantern`，桌上摆 `beacon`（或 `cyan_stained_glass_pane` 叠 `amethyst_cluster`）作全息城市沙盘，四周排 `polished_blackstone_stairs` 座椅。
4. **星舰舰桥 / 休眠舱与反应堆核心（Bridge, Cryo-Bay & Reactor）**：
   - 环形控制台：`smooth_quartz_stairs` + `polished_andesite_slab` 弧台，台面嵌 `repeater`、`comparator`、`daylight_detector` 与 `lever`；
   - 休眠舱墙：凹槽竖立 `light_blue_stained_glass` 舱门，内放 `cyan_bed` + 顶部 `sea_lantern`，框边用 `iron_trapdoor` 与 `copper_bulb[lit=true]`；
   - 反应堆核心：通高 `sea_lantern`/`pearlescent_froglight` 芯柱外包 `cyan_stained_glass` 隔离罩，每 `3` 格套一圈 `copper_grate` 磁约束环，地面铺 `copper_grate` 漏出底层冷光冷却池。
5. **空中赛博生态温室露台（Skyline Bio-Terrace）**：
   - 在巨塔退台处用 `polished_deepslate` 围现代种植池，种 `bamboo`、`azalea_leaves[persistent=true]`、`oak_leaves[persistent=true]` 与 `flowering_azalea`，池边嵌 `end_rod` 植物补光灯，形成冷硬金属与翠绿生机的戏剧反差。
