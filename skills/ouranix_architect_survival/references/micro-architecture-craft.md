# 原版微型建筑工艺与方块朝向词典（`5×5`～`28×28`）

本手册整理 **Minecraft Java 原版中小型/微型建筑**（小屋、茶室、商铺、铁匠铺、风车磨坊、凉亭、庭院微宅等）常用的尺度比例、30+ 亚体素微件配方、**带状态方块朝向速查表**以及 `audit_micro` 物理自检用法。

> **使用说明**：第五节的**方块朝向物理规则**与 `audit_micro` 检测项（半截门、残缺床、悬空挂件、堵门）是游戏机制事实；其余比例、屋顶坡度、微件配方与外观建议均属**可选工艺词典**，按题材自由增减即可。

---

## 一、常见微尺度档位参考

| 尺度档位 | 主体占地 | 典型题材 | 常见开间 / 层高参考 |
| :--- | :---: | :--- | :--- |
| **微缩点景** | `5×5`～`8×8` | 水井、凉亭、马车、路边神龛、集市摊位、哨亭 | 奇数 `3`/`5` 格开间，檐高 `3–4` 格 |
| **精致独栋** | `9×9`～`15×15` | 乡村农舍、林间木屋、花店、酒馆、茶室、小灯塔 | `5`/`7`/`9` 格或 L 形双翼，首层净高 `3.5–4.5` 格 |
| **街角商馆** | `16×12`～`24×18` | 铁匠铺、工坊、双层连排镇屋、书店、小教堂 | 不等宽开间（如 `5+3+5`），可选二层挑出 `1` 格（Jetty） |
| **庭院微宅** | `20×20`～`28×28` | 庄园小院、四合小苑、崖边修道院 | 主屋 + 偏翼 + 庭院围墙 + 门楼与院落留白 |

**微尺度实用经验**：
1. **单双开间取舍**：单扇正门或居中屋脊通常用奇数净跨（`3/5/7/9`）更易居中；双扇大门则适合偶数净跨。
2. **室内净高优先**：小建筑外墙不宜做太厚以免挤占室内；每层室内净高留 `3–4` 格、过道 `1–2` 格、门前后净高 `>= 2` 格通常最舒适。
3. **四面协调**：微建筑容易被 360° 近距观看，背面和侧墙酌情补烟囱、窗花箱、藤蔓或柴棚能明显提升完整度。

---

## 二、1.5 格紧凑立面层次参考

微型建筑容不下 4 格厚墙时，可借原版亚体素方块的 1/16 厚度差在 `1.5–2` 格内做出清晰层次（极简素面题材按需简化即可）：

```text
室内 ◄──────────────────────────────────────────────► 室外
d=-1（内壁/窗槽）     d=0（结构墙芯）       d=+1（亚体素外雕）
玻璃板(2/16)          主墙芯(16/16)         转角原木柱/石墙柱(8/16)
铁栏杆/窗帘旗帜       窗下倒梯窗台          活板门百叶窗(3/16) & 花箱
室内书架/挂画/家具    门框过梁半砖          告示牌/按钮榫头(1-2/16) & 挂灯
```

- **转角柱外错**：四角柱向斜外侧错出 `1` 格，既拉出立体阴影又不侵占室内地板。
- **常见外立面组合**：底 1 格石基勒脚 + 层间倒梯/半砖腰线 + 窗洞三件套（内退玻璃板 + 窗下花箱/倒梯窗台 + 窗侧活板门百叶窗）。

---

## 三、原版微型屋顶常见坡度剖面

坡屋顶常见做法为前后与山墙出挑 `1` 格、檐底贴倒置楼梯（`half=top`）封口，可按风格选用以下爬升比：

| 屋顶类型 | 逐层爬升规律（每向内缩 1 格） | 常见题材与收口 |
| :--- | :--- | :--- |
| **1. 1:1 经典斜坡顶** | `楼梯 → 楼梯 → 楼梯 → 屋脊整块+半砖/墙柱` | 农舍、镇屋、酒馆；挑檐底贴 `half=top` 倒梯衔接 |
| **2. 2:1 陡坡 / A 字尖顶** | `楼梯(y) → 整块+外贴楼梯(y+1) → 整块+楼梯(y+2)` | 魔法塔、北欧木屋、哥特小教堂；顶部 `wall + fence/iron_bars` 收尖 |
| **3. 1:2 缓坡地中海 / 东方瓦顶** | `下半砖 → 上半砖 → 下一格下半砖 → 上半砖` | 滨海小屋、回廊、茶室；转角可用倒梯+半砖微翘 |
| **4. 孟莎折坡顶（Mansard）** | 下 2 层陡坡（2:1）→ 上层转平缓（1:2 半砖） | 街角商铺、咖啡馆；陡坡段适合开老虎窗 |
| **5. 攒尖凉亭 / 八角亭顶** | 檐口外挑半砖+翘角楼梯 → 逐圈收拢 → 宝顶（墙柱+避雷针/花盆/灯笼） | 庭院亭台、水井棚、观景阁 |

---

## 四、20 组原版亚体素微件配方词典（100% 合法原版）

### A. 檐廊、雨棚与外立面
1. **木格栅凉棚 / 雨棚**：多排熄灭的 `campfire[lit=false]` 平铺作木椽架，下撑 `spruce_fence` 或 `stone_brick_wall`。
2. **条纹帆布遮阳棚**：交替色 `*_wool` 或 `*_carpet` 铺在 `oak_fence` / `string` 上，前缘挂 `*_banner` 或 `*_trapdoor`。
3. **冒烟石砌烟囱**：`cobblestone` + `stone_bricks` 竖井高出屋脊 `2–3` 格，顶收窄为 `cobblestone_wall` + `hopper`/`anvil`/`trapdoor` 围住内藏 `campfire[lit=true]`。
4. **悬臂路灯 / 招牌挂架**：`spruce_fence` 或横向 `iron_chain[axis=x|z]`（1.20.1/1.21.1 用 `chain`）+ `grindstone` 底座 + 下垂 `lantern[hanging=true]` / `*_hanging_sign`。
5. **窗台花箱**：窗下 `grass_block` / `moss_block`，三面围 `spruce_trapdoor[open=true]`，上放盆栽或花卉。
6. **木桁架榫头**：原木梁交叉点外贴 `spruce_button` 或 `dark_oak_sign`。
7. **晾衣绳 / 彩旗**：横向 `iron_chain[axis=x|z]`（低版本 `chain`）或 `fence`，下挂 `*_wall_banner` / `lantern[hanging=true]`。

### B. 室内家具微件
8. **混搭书墙**：`bookshelf` + `loom`（侧面/背面呈空书格纹理）+ `chiseled_bookshelf` + 1.21.11 `*_shelf`。
9. **微型壁炉**：`2×2` 或 `3×2` 凹槽内放 `campfire[lit=true]`，前挡 `iron_bars` / `iron_trapdoor`，上做倒梯壁炉台配花盆与蜡烛。
10. **餐桌 / 咖啡桌**：单柱 `fence`/`wall`/`end_rod` + `pressure_plate`/`carpet`；长桌用倒梯桌脚 + 上半砖桌面，配 `*_stairs` + 两侧 `*_sign`/`*_trapdoor` 扶手椅。
11. **厨房料理台与水槽**：`barrel` 橱柜 + `smoker`/`furnace` 灶台（上放 `hopper`/`iron_trapdoor` 抽油烟机）+ `cauldron` 水槽（墙贴 `tripwire_hook` 当龙头）。
12. **床铺与华盖**：成对 `*_bed[part=foot/head]` + 床头 `trapdoor[open=true]` 靠背 + `barrel`/`lectern` 床头柜配灯笼/蜡烛。
13. **钢琴 / 书桌**：`lectern` + 两侧 `dark_oak_stairs` + `loom`（背面琴键纹理）+ 两侧 `dark_oak_trapdoor[open=true]`。
14. **窗帘与墙饰**：窗侧顶部贴 `*_wall_banner` 垂落作窗帘。
15. **酒窖 / 货架 / 柜台**：横竖 `barrel`（配 `tripwire_hook`）+ `chest` + `composter` + `scaffolding` 货架 + `bell` 呼叫铃。

### C. 场地微景观小品
16. **自然石板小径**：`dirt_path` + `coarse_dirt` + `gravel` + `cobblestone` + `mossy_cobblestone` + 零星 `cobblestone_slab`/`stone_button`。
17. **门口柴火堆**：横放 `spruce_log[axis=x|z]` + 上叠 `campfire[lit=false]` + 侧靠 `rail`。
18. **手推木车 / 货摊**：`grindstone`/`trapdoor` 车轮 + `composter`/`barrel`/`hay_block` + `fence_gate` 车把。
19. **盆栽矮树**：`composter`/`decorated_pot`/`cauldron` + `oak_fence` 枝干 + 2–5 块 `azalea_leaves[persistent=true]`。
20. **水井**：`3×3` `cobblestone_wall` 井口 + `water` + 双侧 `spruce_fence` 撑 `spruce_stairs` 小顶 + 中央 `iron_chain[axis=y]` 下挂 `cauldron` 或 `lantern`。

---

## 五、原版带状态方块朝向物理速查表

这是 Minecraft 原版方块状态机制（写 `set_blocks` / `eval_sculpt` / `OuranixCanvas` 时核对即可避免穿帮）：

| 方块类型 | `facing=north` 的实际朝向（其余方向同理） | 常见陷阱与记忆口诀 |
| :--- | :--- | :--- |
| **`*_stairs`** | **高背在北侧（`-Z`）**，低台阶朝南（`+Z`），玩家面北上楼 | 斜坡屋顶高背朝屋脊、坡面朝外，因此**朝南的屋坡用 `facing=north`** |
| **`*_trapdoor[open=true]`** | 竖板贴在**南侧（`+Z`）方块表面**，翻开面朝北（`-Z`） | 给 `(x,y,z)` 墙体北侧 `(x,y,z-1)` 贴百叶窗/花箱围板，写 **`facing=north`**（背靠南墙） |
| **`*_door`** | 关门时门板贴在**南侧（`+Z`）**边缘；上下成对（`half=lower` + `half=upper`，同 `facing`/`hinge`/`open`） | 缺少任一半门在游戏中会残缺；双扇门左右分别设 `hinge=left` 与 `hinge=right` |
| **`*_bed`** | 2 格成对：`part=foot` 在 `(x,y,z)`，`part=head` 在 **`facing` 所指相邻格**（`facing=north` 时 `head` 在 `z-1`） | 缺任一格在游戏中不完整，两格需同 `facing` |
| **`wall_torch` / `*_wall_sign` / `*_wall_banner` / `ladder`** | 紧贴在**反方向（南侧 `+Z`）实体墙面上**，正面朝北（`-Z`） | 口诀：**`facing` 指向面向空气/玩家的方向**，支撑墙在反方向 |
| **`lantern` / `soul_lantern`** | `hanging=true` 需上方 `y+1` 有依托；`hanging=false` 需下方 `y-1` 有支撑 | 挂在檐下或锁链下显式写 `hanging=true` |
| **`iron_chain` / `chain`** | `axis=y` 竖直；`axis=x` 东西横向；`axis=z` 南北横向 | 晾衣绳、横杆、斜拉索用 `axis=x` 或 `axis=z` |
| **`campfire`** | 做凉棚/柴堆写 **`lit=false`**；烟囱/壁炉内写 `lit=true` | 忘记写 `lit=false` 会点燃凉棚 |
| **`end_rod` / `lightning_rod`** | `facing=up\|down` 竖直；`north\|south\|east\|west` 水平伸出 | 底座法兰在 `facing` 的反方向 |

---

## 六、微建筑实用施工与 `audit_micro` 物理体检

1. **工具组合**：`5×5`～`25×25` 微建筑既可用 `ouranix_set_blocks(origin, legend, layers, plane="xz"|"xy"|"zy")` 精确对齐字符蓝图（`.` 跳过、`_` 挖空气），也可用 `ouranix_eval_sculpt`（Rhai 镜像/拱券/重复阵列）高效生成，再叠加 `ouranix_replace_blocks(y_gradient=true, only_exposed=true, preserve_properties=true)` 做墙根防潮或檐下阴影渐变。
2. **剖面与物理体检**：
   - 室内剖面俯拍：`ouranix_capture_camera(clip_y=<屋檐下 1 格 Y>, cam=..., look_at=...)` 或 `preset="turnaround"`；
   - 物理硬伤检查：`ouranix_inspect_region(mode="audit_micro", bounds=[...])` 自动排查 `incomplete_doors`、`incomplete_beds`、`unsupported_decor`、`floating_open_trapdoors`、`unjoined_stair_corners`、`blocked_doorways`；
   - 完成后执行 `ouranix_resolve_world` 自动衔接楼梯拐角、墙臂与含水状态。

### 三组构造语法大样示例

**大样 1：`7` 格宽山墙窗 + 1.5 格立面层次（`set_blocks` `legend` + `layers`）**
```text
origin = [0, 65, 0]  (北侧外立面朝 -Z，室内在 +Z)
legend:
  L = spruce_log[axis=y]                      # 外凸角柱
  C = calcite                                 # 主墙芯
  G = white_stained_glass_pane                # 玻璃板
  S = spruce_stairs[facing=south,half=top]    # 倒梯窗台
  T = spruce_trapdoor[facing=north,open=true] # 百叶窗/花箱围板
  F = potted_poppy                            # 窗台盆栽

y=65:  . . T S T . . / L C C C C C L
y=66:  . . T F T . . / L C _ G _ C L
```

**大样 2：`5×5` 紧凑室内壁炉 + 织布机混搭书墙 + 贴墙楼梯（俯视平面）**
```text
legend: W=stone_bricks B=bookshelf M=loom[facing=west] F=campfire[lit=true]
        I=iron_bars S=spruce_stairs[facing=north] C=barrel N=spruce_fence
y=65:
  W W F W W    # 北墙居中壁炉
  B _ I _ C    # 书墙 / 炉前铁栏杆 / 储物桶
  M _ _ _ _    # 织布机空书格混搭 + 中庭过道
  B _ N _ S    # 圆桌柱 + 贴墙楼梯
  W W _ W W    # 南墙门洞（上下门配齐，门口留空）
```

**大样 3：`5×5×6` 小庭院歪干树**
- `y=0..1`：`spruce_log` + `mossy_cobblestone`/`rooted_dirt` 裸根；
- `y=2`：树干斜移 `1` 格 + 侧插 `spruce_fence` 枝丫；
- `y=3..5`：3 团不对称镂空叶云（`oak_leaves[persistent=true]` + 少量 `azalea_leaves[persistent=true]`），树下可挂 `lantern[hanging=true]`。
