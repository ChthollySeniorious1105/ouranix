# 现代极简与野兽派建筑解剖手册（Block-by-Block Masterclass）

本手册提供 **100% 合法 Minecraft Java `1.21.11` 原版方块**构成的现代大跨度悬挑豪宅、野兽派清水混凝土几何体量、深凹落地幕墙、暖木吊顶、刀锋无边泳池、下沉水景庭院与极简开放室内逐格构造配方。

---

## 一、悬挑体量、力学锚固与野兽派几何切削（Cantilever & Brutalist Massing）

### 1. 经典悬崖悬挑别墅纵剖面图（`1:3.5` 板窗比 + 刀锋泳池）
```text
Y+14 ──         +========================================+   <-- 薄挑檐女儿墙 (1-2 格厚)
Y+13 ──         |  暖木格栅吊顶 + 隐形反光灯槽 (内缩 1 格) |
Y+8..12         |  深凹通高落地玻璃幕墙 (d=-1/-2, 高 5 格) |   <-- 极窄暗框, 大跨度悬挑 8 格
Y+7  ──  +======+========================================+
Y+6  ──  | 实心清水混凝土核心筒 & 承重剪力墙 | 底层退进玻璃客厅 |=====[刀锋无边泳池]
Y+1..5   | (稳固咬入山崖, 平衡上层悬挑力矩)  |  (阴影开放露台)  |     |  水深 2 格  |
Y+0  ──  +----------------------------------+-----------------+-----+-------------+
         [山体岩崖切面]                       [下沉庭院镜面水池]      [1 格厚刀锋溢水堰]
```

### 2. 三大核心体量构成原则
- **非对称错位叠盒（Offset Stacked Boxes）**：
  - 底层体块沿主轴退进或旋转 `90°` 承托，上层长条盒体横向悬挑 `6–12` 格（长宽比 `2.5:1 ~ 3.5:1`）；
  - 用深浅材质拉开体块穿插关系：例如底层暗灰 `polished_deepslate` / `gray_concrete` 压沉贴地，上层明净 `white_concrete` / `smooth_quartz` 水平飘浮，局部再竖插一座清水混凝土楼梯核心筒。
- **显性承重剪力墙与雕塑核心筒（Structural Honesty）**：
  - 绝不凭空悬浮！在悬挑的反方向或 `1/3` 黄金分割位落下一堵厚 `2–3` 格的实心清水混凝土剪力墙（`tuff_bricks` / `polished_andesite` / `light_gray_concrete`）；
  - 或设置一对带斜切倒角（`polished_andesite_stairs`）的野兽派巨柱，让视觉重量稳如磐石；遇到陡峭山崖，严禁糊出光板水泥大墩，改用**深嵌岩体的退台挡土墙 + 斜撑混凝土巨梁**自然咬地。
- **野兽派体量减法切削（Brutalist Boolean Carving）**：
  - 先立出厚重纯几何混凝土巨块，再在立面大刀阔斧**挖出深 `3–5` 格的几何阴影腔室**（双层通高入口凹廊、斜切采光天井、阶梯倒悬看台与窄缝条形天窗）；
  - 用大片粗犷实墙与锐利黑影的极端对比取代繁琐装饰线脚，形成强烈纪念碑式静谧感。

### 3. 野兽派锯齿采光天窗剖面（Brutalist Sawtooth Light Well）
```text
             [北向漫射天光 ↘]              [北向漫射天光 ↘]
Y+14 :      [tinted_g] [lt_gray_c]        [tinted_g] [lt_gray_c]
Y+13 :      [tinted_g] [and_stair] [lt_g] [tinted_g] [and_stair] [lt_g]
Y+12 : [===] [air    ] [air      ] [air ] [air     ] [air      ] [air ]  <- 无柱高耸展厅净空
```
> 注释：`lt_gray_c`=`light_gray_concrete`，`and_stair`=`polished_andesite_stairs`；利用锯齿斜板把直射阳光柔和折洗在室内清水混凝土墙面上。

---

## 二、立面 4 层纵深、落地幕墙、暖木吊顶与光影百叶

### 1. 四层现代立面纵深表（零平面贴纸感）
| 纵深层 | 相对挑檐外缘 | 材质与构造担当 |
| :--- | :--- | :--- |
| **`d=-2` 室内洗墙光槽** | 最内侧 | 顶棚隐藏 `ochre_froglight` / `sea_lantern`（外遮半砖），柔和暖光顺玻璃内侧向下漫射 |
| **`d=-1` 落地玻璃幕墙** | 内退 `1–2` 格 | `tinted_glass` / `light_gray_stained_glass` / `black_stained_glass_pane` 组成无阻挡全景视窗 |
| **`d=0` 暖木格栅与细梃** | 退进框体层 | 顶棚 `stripped_oak_log`/`stripped_spruce_log` + `oak_slab` 暖木格栅；隔 `5–7` 格立 `black_concrete` 细竖梃 |
| **`d=+1/+2` 挑檐与百叶** | 最外侧雕塑层 | `white_concrete` / `smooth_quartz_slab` 薄挑檐、`spruce_trapdoor` / `pale_oak_trapdoor` / `polished_tuff_wall` 遮阳百叶 |

### 2. 标准 6 格层高立面垂直模数（`1:3.5` 板窗比落实细则）
为了让每一层都具备大师级现代建筑的锋利水平线与阴影呼吸感，每 `6` 格层高拆解如下：
- `dy = 0`（悬挑结构底板与收边）：内层 `smooth_quartz` / `white_concrete` 楼板，外缘收 `smooth_quartz_slab[type=top]` 或倒置 `smooth_quartz_stairs[half=top]` 削出轻盈锐边；
- `dy = 1..4`（通高深凹幕墙带）：内退 `1–2` 格整幅铺设 `tinted_glass` / `light_gray_stained_glass`，每 `5–7` 格立一根 `1` 格宽 `black_concrete` 或 `iron_bars` 极细竖梃，室内开敞无杂乱隔断；
- `dy = 5`（暖木格栅吊顶与隐形灯槽）：悬挑底棚沿进深铺 `stripped_oak_log` / `oak_slab[type=top]`，紧贴玻璃内侧留 `1` 格深凹光槽藏 `ochre_froglight`；
- `dy = 6`（屋顶隐蔽女儿墙）：外圈仅高 `0.5` 格的 `smooth_quartz_slab[type=bottom]` 利落压顶，内部隐藏排水坡与空调设备。

### 3. 6 大标志性现代立面构造逐格配方（100% 合法 1.21.11 方块）
1. **极薄悬挑挑檐与隐蔽女儿墙（Knife-Edge Roof Fascia）**：
   - 主体悬挑面外缘用 `smooth_quartz_slab[type=top]`（仅 `0.5` 格厚）或 `white_concrete` 夹 `smooth_quartz_stairs[half=top]` 削出锐利斜切檐口；
   - 顶面内退 `1` 格铺 `gray_concrete` / `gravel` 平屋面，外圈以 `smooth_quartz_slab` 收出 `0.5` 格低矮女儿墙，从地面仰望完全平直利落。
2. **清水混凝土模板接缝与对拉螺栓孔（Board-Formed Concrete）**：
   - 大面墙体用 `light_gray_concrete` + `polished_andesite` + `clay` 组成低对比微渐变基底；
   - 每隔 `3` 格高度横向拉一条 `smooth_stone_slab` 或 `polished_tuff` 水平接缝线；
   - 接缝网格交点克制点缀 `stone_button`（每 `5–6` 格 1 枚）模拟安藤忠雄标志性的混凝土对拉螺栓孔。
3. **暖色木格栅吊顶（Warm Timber Slat Soffit）**：
   - 在悬挑露台与落地窗顶棚底部，沿进深方向平行排布 `stripped_oak_log[axis=z]` 与倒置 `oak_stairs[half=top]`（或间隔交替 `spruce_slab[type=top]` 与深槽 `dark_oak_planks`）；
   - 靠幕墙最内侧留 `1` 格深凹灯槽，藏 `ochre_froglight` 并以 `oak_trapdoor[half=bottom]` 遮住光源本体，只留洗墙柔光。
4. **建筑级光影百叶屏（Architectural Sun Louvers）**：
   - **垂直木/石百叶**：隔 `1` 格竖排 `spruce_trapdoor[open=true]`、`pale_oak_trapdoor[open=true]` 或独立 `polished_tuff_wall` / `deepslate_brick_wall` 立柱，在斜阳下于室内地面切出整齐光影琴键；
   - **穿孔清水花格墙（Brise-Soleil）**：正倒交错叠放 `smooth_quartz_stairs` 或 `tuff_brick_stairs` 拼出菱形/方形镂空洞，兼顾遮阳与野兽派几何韵律。
5. **极简无框玻璃栏杆（Survival Minimalist Balustrade）**：
   - 悬挑露台边缘铺 `smooth_stone_slab[type=bottom]` 压顶，上方立单层 `light_gray_stained_glass_pane` 或 `white_stained_glass_pane`（不加笨重木柱）；艺术模式可升级为 `0.05` 格厚 `block_display`。
6. **屋顶极简遮阳花架（Modern Rooftop Pergola）**：
   - 四角立纤细 `black_concrete` / `polished_deepslate` 方柱，顶棚横架等距 `spruce_slab[type=top]` 或熄灭 `campfire[lit=false]` 平行格栅梁，下方配 `white_concrete` 户外躺椅与低矮 `potted_bamboo`。

---

## 三、无边泳池、下沉庭院、镜面水景与极简景观

### 1. 刀锋悬挑无边泳池纵剖面（Infinity Pool Knife-Edge）
```text
             [泳池水面 water (level=0)]       [刀锋溢水堰]
Y+2 : ... [water]  [water]  [water]  [water]  [qtz_slab_b]  [air]
Y+1 : ... [water]  [water]  [water]  [water]  [white_conc]  [water_fall]  <- 贴壁垂落薄水幕
Y+0 : [light_blue_conc / prismarine_bricks]   [white_conc]  [pol_deep  ]  <- 退进集水槽接水
Y-1 : [white_concrete / polished_andesite 悬挑底板 (外缘削成 smooth_quartz_stairs[half=top])]
```
- **池底调色秘诀**：池底铺 `light_blue_concrete` + `prismarine_bricks` 呈现蒂芙尼碧蓝泳池色；每 `4–5` 格嵌一块 `sea_lantern` 覆 `light_blue_stained_glass` 作水下柔和池灯；
- **溢水边缘**：外侧堰顶用 `smooth_quartz_slab[type=bottom]` 或 `polished_andesite_slab[type=bottom]` 仅留 `0.5` 格挡水唇，视觉上水面与远景海天一线衔接。

### 2. 下沉火塘庭院、镜面水池与轴线平面构图
```text
[主宅落地玻璃幕墙] ========================================== [实心清水剪力墙]
   |   [暖木挑檐过渡露台: stripped_oak_log]                        |
   +---+-----------------------+------------------------------+----+
       |  [镜面水池: 水深 1 格] |  [下沉火塘卡座 (-3 格标高)]   |
       |  [黑底 + 悬浮汀步石]   |  [U型石英沙发 + 线性火炉槽]   |
       +-----------------------+------------------------------+
       [枯山水砾石带 gravel]    [孤植雕塑盆景树]    [隐形洗墙地灯]
```
- **镜面水景（Reflecting Mirror）**：
  - 水深严格控制 `1` 格，池底通铺 `black_concrete` 或 `deepslate_tiles`（深暗池底在原版与光影下均具最强建筑倒影）；
  - 水中按 `2×3` 格间隔漂放 `smooth_stone_slab[type=top]` 悬浮汀步石，石底藏 `sea_lantern` 营造柔和浮光。
- **下沉卡座火塘（Sunken Firepit Lounge）**：
  - 比主露台下沉 `3` 格，四周以 `white_concrete` / `smooth_sandstone` 围出 L 型或 U 型下沉沙发座（`smooth_quartz_stairs` + `white_carpet` 软垫）；
  - 中央切出 `3×1` 格长条线性火炉槽（内放 `campfire` 覆 `iron_bars` 或 `tinted_glass` 防风玻璃挡板）。
- **滨海/山崖阶梯挡土墙与室外隐光台阶（Cliffside Terracing）**：
  - 缓坡（高差 `<= 4` 格）将底层基座直接微嵌山体；中陡坡（`5–10` 格）采用错层退台式清水挡土墙（`polished_andesite` + `tuff_bricks` 水平分层），沿墙脚切出外挑踏步；
  - 绝壁悬崖（`> 10` 格）严禁向下糊光板大墩，须用**退进深暗混凝土核心筒 + 斜向承重混凝土剪力翼墙**抓紧崖壁，令上层玻璃盒体与无边泳池如刀锋般探出虚空；
  - 室外大阶梯用宽 `3–5` 格的 `smooth_stone_slab` 慢坡踏步，每 2 级踏步踢面暗藏 1 格 `ochre_froglight` 覆 `light_gray_stained_glass` 做极简防滑引导光。
- **雕塑感极简造景**：
  - 拒绝乱栽杂乱丛林！庭院留大片 `gravel` / `sand` 砾石带或齐整 `moss_block` 草坪，仅在视觉焦点孤植 **1–2 棵盆景式雕塑树**（`stripped_oak_log`/`stripped_pale_oak_log` 弯曲枝干 + 蓬松分层 `azalea_leaves[persistent=true]` + `oak_leaves[persistent=true]`）；
  - 沿挡土墙脚间隔嵌 `end_rod` 或隐藏 `ochre_froglight` 洗墙地灯，勾勒建筑底缘悬浮感。

---

## 四、极简室内开放动线、悬浮楼梯与隐形灯带家具配方

现代豪宅室内严忌堆砌杂物！坚持 **“大留白 + 轴线通透 + 隐形间接光 + 冷石暖木温差”**（验收必跑 `ouranos_inspect_region(mode="audit_interior")`）：

### 1. 无立柱悬浮折板楼梯剖面（Floating Cantilevered Stairs）
```text
墙面(剪力墙) |  悬空踏步 (每级宽 2-3 格, 下方完全镂空无实心三角墩!)
[pol_andes ] | [oak_slab_t] [oak_slab_t] [lt_gray_pane]   <- Y+2 踏步 + 玻璃扶手
[end_rod   ] |    [oak_slab_b] [oak_slab_b] [lt_gray_pane] <- Y+1 踏步 + 贴墙隐形线灯
[pol_andes ] |       [oak_slab_t] [oak_slab_t]             <- Y+0 起步踏板
```

### 2. 五大极简室内空间逐格家具清单
1. **双层通高下沉客厅与极简壁炉岛（Double-Height Living Room）**：
   - 地面通铺 `polished_andesite` / `light_gray_concrete` 或 `stripped_birch_log` 拼木地板，沙发区铺大片 `light_gray_carpet` + `white_carpet`；
   - 低矮模块化转角沙发：`smooth_quartz_stairs` / `pale_oak_stairs` 拼 L 型围合，两侧收 `white_concrete` 边几，茶几用 `gray_stained_glass` 覆 `dark_oak_trapdoor`；
   - 极简壁炉背景墙：通高整面 `polished_deepslate` / `polished_basalt` 护墙板，底部横开 `4×1` 格壁炉槽嵌 `campfire` + `tinted_glass` 挡板，左右留 `1` 格深槽藏竖向 `ochre_froglight` 洗墙光带。
2. **现代极简中岛厨房（Minimalist Island Kitchen）**：
   - 中岛台：整条 `5×2` 格 `white_concrete` + 顶面 `smooth_quartz_slab`（悬挑 `1` 格作早餐吧台），配 `end_rod` + `spruce_trapdoor` 极简吧椅；
   - 一体化隐形橱柜墙：整排齐平 `stripped_oak_log` / `smooth_quartz` 柜门，嵌 `iron_trapdoor` 抽油烟机、`cauldron`（水槽）+ `tripwire_hook`（极简龙头）、`blast_furnace`（嵌入式烤箱）与 `heavy_weighted_pressure_plate`（电磁灶面）。
3. **全景悬崖主卧与下沉观景浴缸（Panoramic Master Suite）**：
   - 地台床：抬高 `0.5` 格的 `stripped_oak_log` 宽大床台中央嵌两张 `white_bed`，床头整面 `spruce_trapdoor` 暖木饰面配左右垂吊 `end_rod` 极简线灯；
   - 观景主卫：面向落地幕墙用 `smooth_quartz_stairs` 围出下沉大浴缸（内注 `water`，底嵌隐藏 `sea_lantern`），旁置 `potted_bamboo` 与 `white_banner` 浴巾。
4. **野兽派光影美术馆展厅（Brutalist Gallery Hall）**：
   - 层高 `8–12` 格无柱净空，顶棚开锯齿形/条形天窗引入柔和天光；
   - 展厅中央立 `smooth_quartz` 极简展台，顶置 `heavy_core` / `amethyst_cluster` / `dragon_egg` 或抽象石雕，上方垂吊极简 `end_rod` 点照。
5. **极简家庭书房与玻璃酒窖（Minimalist Study & Wine Wall）**：
   - 书桌用悬挑 `spruce_slab[type=top]` 贴墙拉通，配 `chiseled_bookshelf` 整面嵌入式暗藏灯槽书墙；酒窖墙以 `tinted_glass` 封隔，内部用 `dark_oak_trapdoor` 与 `barrel` 整齐列阵并藏暖黄 `ochre_froglight` 背光。

### 3. 现代极简隐形照明三原则（Concealed Lighting Patterns）
拒绝在纯白天花正中乱糊荧光块！现代建筑室内的光感全部来自**见光不见灯（Indirect Lighting）**：
- **洗墙窗帘盒（Wall-Wash Cove）**：紧贴落地玻璃或清水护墙板顶缘内凹 `1` 格，顶部嵌 `ochre_froglight` / `sea_lantern`，外侧用 `oak_slab[type=top]` 或 `smooth_quartz_slab[type=top]` 遮挡灯体，让光线如水般洗亮整面墙。
- **地脚与踏步悬浮光（Floating Toe-Kick Glow）**：在中岛台底、地台床底、悬浮楼梯内侧或镜面水池汀步石下暗藏 `sea_lantern` / `ochre_froglight`（覆 `white_carpet` / `light_gray_carpet` 或半砖透光），令沉重石材呈现出不可思议的轻盈悬浮感。
- **克制线性点缀（Minimalist Pendant Accent）**：仅在餐桌、中岛或高耸展厅上方用 `iron_chain[axis=y]` 垂吊单排水平或竖直 `end_rod`（配合 `iron_trapdoor` 极简灯罩），作为空间唯一的精致视觉焦点。
