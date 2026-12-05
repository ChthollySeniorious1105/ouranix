# 原版微型建筑精雕手册（`5×5`～`28×28` · 亚体素层次 · 室内动线 · 微景观底座）

本手册专为 **Minecraft Java 原版中小型/微型建筑**（街边小品、精致小屋、茶室、铁匠铺、风车磨坊、瞭望塔、街角商馆、微缩生态景观盒）打造。**100% 立足原版合法方块**（不依赖特定模组）。

> **核心心法**：大城靠“宏观山势与百格天际线”取胜；微型建筑靠**“每一格的亚体素雕刻精度、零写反的状态朝向、真实可步入的室内与微景观手办底座”**取胜！

---

## 一、微型建筑四大尺度与黄金比例（先定格网再落块）

| 尺度档位 | 主体占地 | 典型题材 | 推荐开间 / 层高 | 亚体素方块占比参考 |
| :--- | :---: | :--- | :--- | :---: |
| **微缩点景** | `5×5`～`8×8` | 水井、凉亭、马车、路边神龛、集市摊位、哨亭 | 奇数 `3`/`5` 格开间，檐高 `3–4` 格 | `55%–80%` |
| **精致独栋** | `9×9`～`15×15` | 乡村农舍、林间木屋、花店、酒馆、茶室、小灯塔 | 奇数 `5`/`7`/`9` 格或 **L 形双翼**，首层净高 `3.5–4.5` 格 | `40%–65%` |
| **街角商馆** | `16×12`～`24×18` | 铁匠铺、工坊、双层连排镇屋、书店、小教堂 | 2–3 组不等宽开间（如 `5+3+5`），二层挑出 `1` 格（Jetty 骑楼） | `35%–55%` |
| **庭院微宅** | `20×20`～`28×28` | 欧式庄园小院、中式四合小苑、崖边修道院 | 主屋 + 偏翼 + 庭院围墙 + 门楼，严格留出 `30%+` 院落负空间 | `30%–50%` |

### 必须遵守的 4 条微尺度铁律
1. **奇数开间优先**：门窗所在立面的净跨优先选 `3 / 5 / 7 / 9` 格，让正门、山墙窗与屋脊中轴自然对齐，杜绝偏半格的别扭感（除非刻意做双扇大门配偶数开间）。
2. **打破单矩形火柴盒**：即使是 `11×9` 的小屋，也务必做成 **L 形主副翼穿插**、或 **主体 + 突出门廊/突肚窗（Bay Window）+ 侧贴柴棚/烟囱**，使四面剪影都不单调。
3. **室内净高与人视动线**：微建筑绝对不能做成“外墙厚到里面站不下人”！每层室内净高 `>= 3` 格（推荐 `3.5–4` 格，顶棚用上半砖/倒梯露出木梁），主要过道净宽 `>= 1–2` 格，门口前后 `1` 格净高 `>= 2` 格不被顶梁碰头。
4. **四面皆主角**：微型建筑会被 360° 绕圈特写检视，**背面与两侧山墙必须和正面同等精雕**（补足烟囱、后窗花箱、爬墙藤蔓、堆柴棚或小楼梯），严禁背面留白墙！

---

## 二、「1.5 格极薄高密层次」法则（替代大城 4–6 格厚墙）

微型建筑塞不下 4 格厚墙，但照样禁止把木柱、白墙、玻璃平贴在同一个平面！正确做法是利用 **原版亚体素方块的 1/16 厚度差**，在 **1.5～2 格总厚度内挤出 3 个清晰阴影层**：

```text
室内 ◄──────────────────────────────────────────────► 室外
d=-1（内壁/窗槽）     d=0（结构墙芯）       d=+1（亚体素外雕）
玻璃板(2/16)          净雅主墙(16/16)       独立转角原木柱/石墙柱(8/16)
铁栏杆/窗帘旗帜       窗下倒梯窗台          活板门百叶窗(3/16) & 花箱
室内书架/挂画/家具    门框过梁半砖          告示牌/按钮榫头(1-2/16) & 挂灯
```

- **转角骨架外凸法**：四个屋角用完整原木（`spruce_log` / `dark_oak_log`）或石砖柱向斜外侧独立错出 `1` 格，墙面退后 `1` 格，立刻产生类似真建筑的深阴影框，同时完全不吞噬室内地板面积！
- **窄墙微雕三连**：
  - **勒脚（底座 1 格）**：`cobblestone` / `stone_bricks` / `deepslate_bricks` + 外贴 `*_stairs` / `*_wall` 做收分；
  - **腰线（层间分界）**：外贴一圈倒置楼梯、半砖或关闭活板门，二层可选**整体外挑 `1` 格（Jetty）**，底下用倒梯做木托架（Corbel）；
  - **窗洞三件套**：缩进 `1` 格玻璃板（`white/light_gray/clear_stained_glass_pane`）+ 窗下倒梯/活板门花箱（配 `potted_*` 或树叶/花）+ 窗侧一对开启的 `spruce_trapdoor[open=true]` 百叶窗扇（注意朝向见第五节！）。

---

## 三、原版微型屋顶精确坡度词典（拒绝生硬锯齿）

所有微型建筑屋顶**必须**满足 3 条底线：**① 山墙两侧与前后檐口均外挑 `1` 格；② 檐口底部用倒置楼梯（`half=top`）封实消除锯齿；③ 檐边框色（如深色木/石砖）与瓦面主色分离，并配老虎窗或石砌烟囱破形！**

| 屋顶类型 | 逐层爬升剖面规律（每向内缩 1 格抬高多少） | 适用题材与关键收口 |
| :--- | :--- | :--- |
| **1. 经典 1:1 欧陆斜坡顶** | 每缩 `1` 格抬 `1` 格：`楼梯 → 楼梯 → 楼梯 → 屋脊整块+半砖/墙柱` | 农舍、镇屋、酒馆；每一层挑檐底面紧贴 `half=top` 倒梯顺滑衔接 |
| **2. 陡坡哥特 / A 字尖顶（2:1）** | 交替爬升：`楼梯(y) → 整块(y+1)+外贴楼梯(y+1) → 整块(y+2)+楼梯(y+2)` | 魔法塔、林间尖顶屋、北欧木屋；顶部用 `wall + fence/iron_bars` 拉尖 |
| **3. 缓坡地中海 / 东方瓦顶（1:2）** | 每缩 `1` 格抬 `0.5` 格：`下半砖 → 上半砖 → 下一格下半砖 → 上半砖` | 滨海小屋、庭院回廊、东方茶室；转角翘起可用倒梯+整块+半砖微抬 1 格 |
| **4. 孟莎折坡顶（Mansard）** | 下 2 层陡坡（2:1 整块+楼梯）→ 上层突然转平缓（1:2 半砖） | 欧式街角商铺、法式咖啡馆；最适合在陡坡段开凸出**老虎窗（Dormer）** |
| **5. 攒尖凉亭 / 八角亭顶** | 檐口外挑半砖+翘角楼梯 → 逐圈向中心以半砖/楼梯收拢 → 宝顶（墙柱+避雷针/花盆/灯笼） | 庭院亭台、水井棚、观景阁；檐下配倒梯+栅栏/活板门做镂空雀替 |

---

## 四、30+ 原版“巧借”亚体素微件配方词典（100% 合法原版）

在微型建筑里，“用错位功能的原版方块模拟精密构件”是大师与普通作品的分水岭（全版本可用；标注 `1.21.11` 的条目在低版本自动替代）：

### A. 檐廊、雨棚与外立面微件
1. **木格栅凉棚 / 门廊雨棚**：多排熄灭的 **`campfire[lit=false]`** 平铺作镂空木椽架，两端下撑 `spruce_fence` 或 `stone_brick_wall`（Ouranix v0.9.1+ 已原生渲染真实木架子体素！）。
2. **条纹帆布遮阳棚**：交替色 `*_wool` 或 `*_carpet` 铺在 `oak_fence` / `string` 上，前缘挂同色 `*_banner` 或 `*_trapdoor`。
3. **逼真石砌冒烟烟囱**：贴山墙砌 `cobblestone` + `stone_bricks` 竖井（宽 `1–2` 格），高出屋脊 `2–3` 格，顶部收窄为 `cobblestone_wall` + 最顶放 **`hopper`** / **`anvil`** / `trapdoor` 围住内藏的 `campfire[lit=true]` 飘出真实炊烟！
4. **铁艺悬臂路灯 / 招牌挂架**：墙面伸出 `spruce_fence` 或横向 **`iron_chain[axis=x|z]`**（1.20.1/1.21.1 用 `chain[axis=x|z]`）+ `grindstone` 做滑轮底座 + 下垂 `lantern[hanging=true]` 或 `*_hanging_sign`。
5. **窗台花箱**：窗下贴 `grass_block` / `dirt` / `moss_block`，三面紧贴 `spruce_trapdoor[open=true]` 围边，上方放 `potted_*` 或 `azalea` / `fern` / 花卉。
6. **木桁架与榫头细节**：深色原木梁交叉点外贴 `spruce_button` 或 `dark_oak_sign` 模拟木销钉与榫卯铁件。
7. **晾衣绳 / 庆典彩旗**：两屋之间拉一串横向 **`iron_chain[axis=x|z]`**（低版本 `chain`）或 `fence`，下方错落挂彩色 `*_wall_banner` / `lantern[hanging=true]`。

### B. 室内精装微件（小空间高烟火气）
8. **有呼吸感的书墙**：`bookshelf` + **`loom`（织布机侧面/背面像空书格！）** + `chiseled_bookshelf`（配 `set_block_entity` 放真实书本）+ 1.21.11 `*_shelf` 陈列架混搭，绝不糊成一面死板重复书架墙。
9. **微型壁炉**：`2×2` 或 `3×2` 凹槽，底放 `campfire[lit=true]`（或 `soul_campfire`），前挡 `iron_bars` 或 `iron_trapdoor`，上方用倒梯做壁炉台，台面放 `flower_pot` + `candle` + `lantern`。
10. **精致餐桌 / 咖啡圆桌**：单柱 `spruce_fence` / `stone_brick_wall` / `end_rod` + 顶压 `oak_pressure_plate` 或 `*_carpet`；长桌用倒梯做桌脚 + 上半砖做桌面，桌边摆 `*_stairs`（两侧贴 `*_sign` 或 `*_trapdoor` 做扶手椅）。
11. **厨房料理台与水槽**：`barrel`（橱柜）+ `smoker` / `furnace`（灶台，上方放 `hopper` 或 `iron_trapdoor` 做抽油烟机）+ `cauldron`（装水作水槽，上方墙贴 `tripwire_hook` 当水龙头！）+ 桌面放 `cake` / `flower_pot`（杯子）/ `heavy_weighted_pressure_plate`（切菜板）。
12. **舒适床铺与华盖**：成对 `*_bed[part=foot/head]` + 床头 `spruce_trapdoor[open=true]` 做靠背 + 床侧 `barrel` / `lectern` 床头柜配 `lantern` / `candle`；四柱床用 `fence` 撑顶配 `*_carpet` 顶幔。
13. **钢琴 / 书桌**：`lectern`（谱架/书桌）+ 两侧 `dark_oak_stairs` + `loom`（背面条纹模拟琴键！）+ 两侧贴 `dark_oak_trapdoor[open=true]`。
14. **落地窗帘与挂画**：窗两侧顶部贴 `*_wall_banner` 垂落模拟软布窗帘；室内墙面预留 `2×2` 净空配 `chiseled_bookshelf`、花盆与暖色 `lantern`。
15. **酒窖 / 货架 / 商店柜台**：`barrel` 横竖交错堆叠（配 `tripwire_hook` 当龙头）+ `chest`（14/16 精细尺寸）+ `composter`（装土/菜篮）+ `scaffolding`（木货架）+ `bell`（柜台呼叫铃）。

### C. 微景观手办底座小品（Diorama Props）
16. **自然石板小径**：`dirt_path` + `coarse_dirt` + `gravel` + `cobblestone` + `mossy_cobblestone` + 零星 `cobblestone_slab` / `stone_button`（小碎石子）。
17. **门口柴火堆**：底层 2–3 根横放 `spruce_log[axis=x|z]` + 上叠熄灭 `campfire[lit=false]` + 侧靠 `rail` 捆绳。
18. **手推木车 / 货摊**：`grindstone` 或 `dark_oak_trapdoor` 做车轮 + `composter`/`barrel`/`hay_block` 装货 + `fence_gate` 做车把。
19. **盆栽与手工矮树**：`composter` / `decorated_pot` / `cauldron` + 1–2 格 `oak_fence` 枝干 + 2–5 块不对称 `azalea_leaves[persistent=true]` / `flowering_azalea_leaves[persistent=true]`。
20. **水井 / 小池塘**：`3×3` `cobblestone_wall` 井口 + 井内 `water` + 双侧 `spruce_fence` 撑起 `spruce_stairs` 小屋顶 + 中央 `iron_chain[axis=y]`（低版本 `chain`）下挂 `cauldron` 或 `lantern`。

---

## 五、零写反！原版高频带状态方块精确朝向速查表

在写 `ouranix_set_blocks` / `eval_sculpt` / `OuranixCanvas` 前务必核对此表，**这是消除 80% 微建筑穿帮的关键**：

| 方块类型 | `facing=north` 的真实含义（其余方向同理） | 最常见写反陷阱与自查口诀 |
| :--- | :--- | :--- |
| **`*_stairs`** | **高背在北侧（`-Z`）**，低台阶朝南（`+Z`），玩家面朝北走上楼梯 | 做斜坡屋顶时，坡面朝外、高背朝屋脊中心，所以**面向南的屋坡用 `facing=north`！** |
| **`*_trapdoor[open=true]`** | 竖板紧贴在**南侧（`+Z`）方块表面**，翻开面朝北（`-Z`） | **极易写反！** 给位于 `(x,y,z)` 的墙体北面 `(x,y,z-1)` 贴百叶窗/花箱围板，必须写 **`facing=north`**（背靠南侧墙体）！ |
| **`*_door`** | 关门时门板紧贴在**南侧（`+Z`）**边缘；**必须上下成对放置**：下格 `half=lower`、上格 `half=upper`，且 `facing`/`hinge`/`open` 一致 | 绝不能只放 1 格门！双扇门左右分别设 `hinge=left` 与 `hinge=right` |
| **`*_bed`** | 2 格成对：`part=foot` 在 `(x,y,z)`，则 `part=head` 必在 **`facing` 所指的相邻格**（`facing=north` 时 `head` 在 `z-1`） | 只放 1 格床在游戏里会残缺，必须两格配齐且同 `facing` |
| **`wall_torch` / `*_wall_sign` / `*_wall_banner` / `ladder`** | 紧贴在**反方向（南侧 `+Z`）实体墙面上**，正面朝北（`-Z`） | 口诀：**`facing` 永远指向“玩家正眼看它的方向 / 伸向空气的方向”**，实体支撑墙在它身后！ |
| **`lantern` / `soul_lantern`** | `hanging=true` 必须上方 `y+1` 有依托；`hanging=false` 必须下方 `y-1` 有支撑 | 挂在屋檐或锁链下务必显式写 `hanging=true` |
| **`iron_chain` / `chain`** | `axis=y` 垂直悬挂；`axis=x` 东西横向；`axis=z` 南北横向 | 做晾衣绳、斜拉索、招牌横杆时用 `axis=x` 或 `axis=z` |
| **`campfire`** | 做凉棚/雨棚/柴堆务必显式写 **`lit=false`**；藏在烟囱/壁炉里写 `lit=true` | 忘记写 `lit=false` 会把凉棚烧成一片火海！ |
| **`end_rod` / `lightning_rod`** | `facing=up|down` 竖直；`facing=north|south|east|west` 水平伸出 | 底座法兰在 `facing` 的反方向 |

---

## 六、微型建筑专属 4 步施工 + 剖面与硬伤审图闭环

当接到 `<= 28×28` 的中小型/微型建筑需求时，按以下更精细的短闭环推进：

1. **Step A · 微景观底座 + 地基放线（看第一眼）**：
   - 先铺出比建筑占地外扩 **`+4～8` 格** 的有机微地形底座（小高差台地、自然石径、排水沟/小溪边缘）与建筑勒脚地基轮廓，确认奇数开间与 L 形/凹凸平面比例。
2. **Step B · 骨架立面 + 精确屋顶破形（近距 4 面快检）**：
   - 搭起独立外凸转角骨架、1.5 格层次墙面、窗洞三件套、挑檐倒梯收口屋顶与烟囱/老虎窗；
   - 调用 `ouranix_resolve_world` 自动衔接楼梯拐角、石墙高矮臂、栅栏与含水；
   - **近距拍照检查**：用 `ouranix_capture_camera` 拍 **正面 3/4 + 背面 3/4**（`cam` 放在距中心约 `1.4–2.0` 倍建筑宽度的近景机位！），确认四面零光板墙、屋檐无断层锯齿。
3. **Step C · 室内精装 + `clip_y` 水平剖面审图 + `audit_micro` 自动抓硬伤**：
   - 布置地板纹理、室内隔断、楼梯、壁炉、厨台、书墙、床铺与暖光源；
   - **【室内剖面审查】** 调用 **`ouranix_capture_camera(clip_y=<屋檐下 1 格 Y>, cam=[cx+8, clip_y+14, cz+8], look_at=[cx, floor_y+1, cz])`** 切掉屋顶拍俯视剖面图！直观审查室内动线、门窗对位、家具间距是否拥挤或挡路；
   - **【微错机器审计】** 调用 **`ouranix_inspect_region(mode="audit_micro", bounds=[...])`** 自动排查：
     - `incomplete_doors`（缺上半截/下半截门）
     - `incomplete_beds`（单格残缺床）
     - `unsupported_decor`（悬空花盆、灯笼、火把、地毯、墙饰）
     - `floating_open_trapdoors`（写反或悬空的百叶窗/花箱围板）
     - `unjoined_stair_corners`（未衔接的楼梯拐角）
     - `blocked_doorways`（门口前后被实心块堵死）
     - 并核查 `sub_voxel_ratio_pct`（微型建筑通常应在 `30%–65%` 之间，过低说明太像实心方盒！）。
   - 若发现任何一条硬伤，立刻就地精准修复！
4. **Step D · 微景观收口、四联手办特写与并排找茬定妆**：
   - 补全门口小径、1 棵手工歪干小树/灌木、柴火堆/水井/花箱/路灯、**定向高度肌理渐变**与 `set_block_entity` 招牌旗帜；
   - 调用 **`ouranix_capture_camera(preset="turnaround", bounds=[x0,y0,z0,x1,y1,z1], width=1280, height=720)`** 审四面全景与自动 `clip_y` 剖面，并用 **`preset="closeups", overlay_axes=true`** 拉近检查门廊、挑檐、墙角凹凸与背面微件；
   - 若基于参考图创作，务必追加一次 **`compare_image="<参考图>", overlay_grid=true`** 左右并排找茬图（至少查清并修复 5 处差距），再对照下方评分卡完成精修，随后 `ouranix_resolve_world` → `ouranix_save_world` → 导出交付！

---

## 七、杀手锏工具组合：分层 ASCII 蓝图 + 定向肌理渐变

### 1. 用 `ouranix_set_blocks` 的 `legend` + `layers` 写微型建筑（杜绝数错格！）
建 `5×5`～`25×25` 微型建筑时，**强烈优先使用 `ouranix_set_blocks(origin=[ox,oy,oz], legend={...}, layers=[...])`**！字符间可自由加空格对齐（空格会被自动忽略），`.` 跳过原方块，`_` 显式挖空气——开间对称、门窗对齐、室内过道宽度肉眼直视零误差！

### 2. 用 `ouranix_replace_blocks(y_gradient=true)` 做定向肌理渐变（可与可控随机风化斑块自然结合）
在近景微建筑里，相比单调纯色墙或纯高反差花斑，按**物理湿度/阴影高度**做定向渐变（并适度叠加可控随机风化斑块与材质微差）更显真实生动：
- **石基潮湿长苔渐变（由下往上）**：`from="stone_bricks"`, `to_palette=["mossy_cobblestone","cobblestone","andesite","stone_bricks"]`, `y_gradient=true`, `y_range=[floor_y, floor_y+4]`, `gradient_jitter=0.22`, `only_exposed=true`, `preserve_properties=true`；
- **灰泥墙檐下阴影渐变（由上往下略暗）**：`from="calcite"`, `to_palette=["diorite","calcite","white_concrete"]`, `y_gradient=true`, `gradient_invert=true`, `y_range=[wall_lo, wall_hi]`, `gradient_jitter=0.18`, `only_exposed=true`。

---

## 八、三组原版细部构造大样解剖图（不是整屋模板，是构造语法示范）

### 大样 1：`7` 格宽标准山墙窗 + 1.5 格立面层次 + 挑檐花箱（`legend` + `layers` 示范）
```text
origin = [0, 65, 0]  (北侧外立面朝 -Z，室内在 +Z)
legend:
  L = spruce_log[axis=y]                  # 独立外凸角柱
  C = calcite                             # 退后1格净雅墙芯
  G = white_stained_glass_pane            # 窗洞玻璃板
  S = spruce_stairs[facing=south,half=top]# 倒梯窗台/托架
  T = spruce_trapdoor[facing=north,open=true] # 背靠南侧墙、朝北翻开的百叶窗与花箱板
  F = potted_poppy                        # 窗台盆栽
  . = skip, _ = air

y=65 (窗台层):
  . . T S T . .    # z=0 室外 d=+1: 花箱围板+倒梯窗台
  L C C C C C L    # z=1 墙芯   d=0

y=66 (窗扇层):
  . . T F T . .    # z=0 室外 d=+1: 窗侧百叶窗 + 窗台盆栽
  L C _ G _ C L    # z=1 墙芯   d=0 : 居中开窗 (若3格窗则为 T G G G T)
```

### 大样 2：`5×5` 紧凑室内壁炉 + 织布机混搭书墙 + 贴墙窄梯动线（俯视平面）
```text
legend:
  W = stone_bricks        B = bookshelf        M = loom[facing=west] (空书格!)
  F = campfire[lit=true]  I = iron_bars        L = lectern[facing=south]
  S = spruce_stairs[facing=north]  C = barrel  P = oak_pressure_plate  N = spruce_fence

y=65 (室内首层地板上1格，确保中央留出 >=2 格宽走道!):
  W W F W W    # 北墙居中壁炉灶膛
  B _ I _ C    # 西墙书墙、炉前铁栏杆、东侧储物木桶
  M _ _ _ _    # 织布机空书格混搭，中庭通畅无阻
  B _ N _ S    # 迷你小圆桌(柱+压板在上层) + 贴东墙上二楼木梯
  W W _ W W    # 南墙居中门洞 (上方y=66放half=upper门，门口留空!)
```

### 大样 3：`5×5×6` 手工歪干微缩庭院树（拒绝火柴棍+平圆盘！）
- `y=0..1`：树根 `spruce_log` + 1 格 `mossy_cobblestone` / `rooted_dirt` 裸根；
- `y=2`：树干向一侧斜移 `1` 格（`spruce_log` + 侧插 `spruce_fence` 细枝）；
- `y=3..5`：**3 团非对称镂空叶云**（`oak_leaves[persistent=true]` + 少量 `azalea_leaves[persistent=true]` / `flowering_azalea_leaves[persistent=true]`），边缘随机缺角露天空，树下挂 `1` 盏 `lantern[hanging=true]` 或散落 `2–3` 株矮草与苔藓地毯。

---

## 九、原版微型建筑 5 维终审评分卡（总分 25，`<21` 分或任意硬伤必精修）

使用 **`ouranix_capture_camera(preset="turnaround")`** + **`ouranix_inspect_region(mode="audit_micro")`** 对照打分：

| 维度（各 5 分） | 满分 5 分硬标准 | 常见扣分项（发现即修） |
| :--- | :--- | :--- |
| **1. 四面立体完整度** | 正/背/左/右四面均有 `1.5` 格凹凸、挑檐倒梯封口与破形件（烟囱/老虎窗/侧棚），剪影灵动 | 背面平墙偷懒、屋檐直切无挑出、单矩形火柴盒 |
| **2. 亚体素精度与零硬伤** | `audit_micro` **`issue_count == 0`**，且 `sub_voxel_ratio_pct` 达 `30%–65%` | 缺半门/单格床、百叶窗活板门写反、花盆灯笼悬空、满屏实心块 |
| **3. 室内可读与动线** | `turnaround` 右下角 `clip_y` 剖面清晰可见：门口净空、过道通畅、壁炉/书桌/床/厨台有生活叙事 | 墙太厚挤死室内、门前后被堵、纯空壳无家具 |
| **4. 定向肌理与冷暖光影** | 墙根/檐下呈自然定向肌理渐变；黄昏/暮色视图中灯笼与窗光温柔照亮周围木石 | 全墙随机胡椒面杂色、裸发光块贴平墙、画面死黑或死白 |
| **5. 微景观手办底座** | 外扩 `4–8` 格自然小径、手工歪干小树、矮墙/花箱/柴堆等底座完整托起主体 | 房子孤零零漂在纯绿平草皮上，缺乏地面过渡 |
