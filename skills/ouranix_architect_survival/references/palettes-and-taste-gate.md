# 反土味审美纪律、角色化配色与审片门控

本手册融合 `taste-skill` 的反模板化/反 AI 土味审美纪律与 `mcbuild` / `wonder-architect` 的 Minecraft 材质光影实践。

---

## 一、反 AI 土味（Anti-Slop）五大建筑审美铁律

1. **清晰的明度层级与有机混色过渡**：
   - 真正耐看的大尺度建筑靠的是**明度层级（暗基座 → 主墙体 → 清晰骨架 → 屋顶过渡）与体块进深**，绝不靠无规律乱撒高反差杂点（麻子脸）。
   - 主墙既可用干净的低对比石木，也可按高度/受光自然做 3–5 阶同色相或冷暖微过渡的有机风化混色（配合 `noise_scale` 斑块晕染）；若追求全色系绘画式跨材质渐变与反重力艺术装饰，可切换到姐妹技能 `ouranix_architect_color`。
2. **配色贴合题材与光源统一（无色相偏见）**：
   - 任何色系（石板灰、铜绿、陶红、奶油白、靛蓝、暮紫、粉樱、暖金等）只要服务于当前题材并保持主次明度对比与灯光色温协调，皆可自由选用；避免无逻辑地把高饱和乱色生硬堆叠在一起。
3. **拒绝“同一配方重复贴”**：
   - 绝不在同一片街区只做 1 种房子复制粘贴！每个片区至少配置 **2–3 个子配色家族** 与 **3 种以上体量/屋脊形态**（如窄高尖顶、宽矮折坡顶、转角 L 型、带小塔楼商馆），让群落像历经数百年自然演化。
4. **每张镜头必须有“单一主戏”与四层景深**：
   - 构图遵循：**前景引导/框景 → 中景错落街区与桥廊 → 视觉重心主地标（不切顶，留天 8–12%）→ 远景山脉/海域背景**。
   - 杜绝前景树叶/屋檐半截挡脸（Photobomb），杜绝镜头中心空洞无物。
5. **以真实材质角色（`PAL` 角色表）统领全工程**：
   - 开工前统一锁定 `PAL` 材质角色表（无论是调用 Ouranix 原生绘画工具、`eval_sculpt` 还是 Python `OuranixCanvas` 协同流程），按视觉重量分层：`base`（最重最暗，扎根岩土） → `wall`（最净最宽） → `frame`（中等/深色清晰结构线） → `roof_lo/mi/hi`（深暗檐口渐变至亮色屋脊） → `accent`（全画面 <5% 的高贵点缀，如旗帜、门楣、金顶） → `light`（全城统一主色温）。

---

## 二、精选多版本风格色板参考（`1.20.1` / `1.21.1` / `1.21.11` 合法原版方块）

> **跨版本提示**：下表中 `tuff_bricks` 在 **`1.21.1` / `1.21.11`** 原生可用，在 **`1.20.1`** 建图时请改用 `stone_bricks` / `andesite` / `deepslate_bricks`（Ouranix v0.9.1 底层也会自动做语义替代）；`1.21.11` 专属的 `pale_oak_*`/`resin_bricks`/`*_shelf`/`iron_chain` 在低版本时请对应改用 `birch_*`/`bricks`/`chiseled_bookshelf`/`chain`。

| 建筑风格 | 基座 `base` | 净雅主墙 `wall` | 骨架饰边 `frame/trim` | 屋顶渐变 `roof_lo → mi → hi` | 照明与点缀 `light / accent` |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **写实西幻 / 欧陆山城** | `deepslate_bricks`, `tuff_bricks`, `cobblestone` | `stone_bricks` / `calcite` / `smooth_sandstone` | `dark_oak_log`, `spruce_log`, `smooth_stone` | 民居：`dark_oak_planks → bricks → terracotta`<br>王城/教堂：`deepslate_tiles → blue_terracotta → oxidized_copper` | `ochre_froglight`, `lantern`, `yellow_stained_glass`, `gold_block` |
| **暗黑哥特 / 魂系古堡** | `blackstone`, `polished_deepslate`, `deepslate` | `deepslate_bricks` (90%) + `tuff_bricks` (10%) | `polished_blackstone_bricks`, `iron_bars`, `tuff` | `blackstone → deepslate_tiles → cyan_terracotta` | `soul_lantern` / 少量 `ochre_froglight`, `red_stained_glass` |
| **东方仙侠 / 唐宋巨构** | `stone_bricks`, `polished_andesite`, `tuff` | `calcite` / `white_terracotta` / `smooth_quartz` | `stripped_mangrove_log` / `crimson_planks`, `dark_oak_planks` | `deepslate_tiles → dark_prismarine → oxidized_copper`（或深青黑瓦配金脊） | `lantern`, `ochre_froglight`, `cherry_leaves[persistent=true]` |
| **蒸汽朋克 / 工业巨港** | `deepslate_bricks`, `blackstone`, `bricks` | `mud_bricks` / `packed_mud` / `brown_terracotta` | `copper_block`, `exposed_copper`, `iron_block`, `dark_oak_log` | `deepslate_tiles → oxidized_copper → weathered_copper` | `shroomlight`, `orange_stained_glass`, `iron_bars` |
| **地中海 / 滨海阳光城** | `sandstone`, `stone_bricks`, `cobblestone` | `calcite` (92%) + `white_concrete` (8%) | `smooth_sandstone`, `stripped_oak_log` | `bricks → orange_terracotta → terracotta` 或 `light_blue_concrete` 圆顶 | `lantern`, `blue_stained_glass`, `azalea_leaves[persistent=true]` |
| **现代 / 生态科幻巨构** | `polished_deepslate`, `smooth_stone` | `white_concrete` / `smooth_quartz` / `light_gray_concrete` | `gray_concrete`, `black_concrete`, `tinted_glass` | 绿植屋面 `moss_block` / 阶梯玻璃幕墙 | `sea_lantern`, `end_rod`, `pearlescent_froglight`, `cyan_stained_glass` |
| **赛博九龙 / 霓虹巢都** | `polished_deepslate`, `blackstone`, `deepslate_bricks` | `gray_concrete`, `cyan_terracotta`, `light_gray_terracotta`, `bricks`（85% 粗粝做旧基底） | `deepslate_brick_wall`, `iron_bars`, `exposed_copper`, `oxidized_copper`, `iron_trapdoor` | 违建铁皮棚 `exposed_copper_slab` / `deepslate_tile_slab` + 水箱/天线/停机坪 | 高反差霓虹招牌：`cyan/magenta/red/orange_stained_glass` + `sea_lantern`/`pearlescent_froglight`/`ochre_froglight`/`shroomlight`/`end_rod` + 真实发光悬挂告示牌 |
| **圣洁高魔 / 精灵白城** | `quartz_bricks`, `polished_diorite` | `smooth_quartz` (90%) + `calcite` (10%) | `quartz_pillar`, `gold_block`, `prismarine_bricks` | `blue_concrete → light_blue_concrete` 或 `purple_concrete` 雕花蕾丝 | `sea_lantern`, `ochre_froglight`, `cyan_stained_glass` |

> **表层风化秘诀**：建筑主墙建完后，对石质城墙、悬崖挡墙或老街区外墙执行一次 `ouranix_replace_blocks(from="stone_bricks", to_palette=[{"block":"stone_bricks","weight":72},{"block":"cracked_stone_bricks","weight":14},{"block":"andesite","weight":9},{"block":"mossy_stone_bricks","weight":5}], only_exposed=true, noise_scale=0.14, preserve_properties=true)`，立现自然岁月肌理而不显杂乱！
>
> **模组混搭与展示实体克制提醒（v0.9.1）**：若项目导入了 NeoForge / Fabric / Forge 模组 `.jar`（如 Decocraft），请务必保持 **80%–90% 建筑骨架与墙体色调统一**，用模组家具/灯具/饰品点亮室内与沿街橱窗，切勿把五颜六色的模组道具堆满广场。展示实体（`ouranix_spawn_display_entities`）默认禁用，仅在用户明确许可（如“必要情况下可以使用展示实体”）时用于局部微缩雕花、斜角光环或悬浮铭牌点睛，同样遵守“暗底托亮笔、不挡主视廊”的审片门控！

---

## 三、「建一点看一眼」即时快检 + 终盘视觉审校门控

不要把看图全部攒到最后一刻！把相机检测拆成两类节奏：

### A. 施工过程「建一点看一眼」快检（每个小阶段 1–2 张，边建边改）
每次提交一个小段落（地形基底 / 地标粗胚或一层骨架 / 屋顶破形 / 街区扩展 / 每个分阶段 Python 脚本注入后），立刻用 `ouranix_capture_camera`（快检 `960×540` 即可）拍 1–2 张关键机位看一眼（图像直接在工具结果里返回；客户端不显示图像时 `read_file` 打开 `exports/captures/` 下对应 PNG）。**快检务必显式传 `cam` + `look_at` 对准刚建的部分**——不传时相机会自动框住整个世界，局部建筑会小到看不清：
- **查位置与咬合**：地基有没有浮空或糊出实心大石墩？是不是压在了水底或邻楼屋顶上？
- **查体量与比例**：门洞、窗格、塔高、屋檐出挑是不是看着舒服，有没有“光板火柴盒”迹象？
- **当场改**：趁这一层还简单，立刻 `ouranix_undo` 或局部修整再进入下一步，避免错误滚雪球。

### B. 终盘多时段视觉审校（`1280×720`，补拍重点检查）
使用 `ouranix_capture_camera`（`1280×720`）拍出以下高信息量视角，并逐张 `read_file` 自检：

| 视角 | 必检核心问题 |
| :--- | :--- |
| **1. 高空 3/4 鸟瞰（`day`）** | 布局是否打破死板同心圆/方格？水体是否真实低洼（无干海床 Bug）？四边边界是否自然无硬切悬崖？ |
| **2. 主全景海报（`day`）** | **层次感是否震撼？** 天际线是否有 4–5 档锯齿高低起伏？塔尖/山峰是否完整留天 8–12%？ |
| **3. 主地标 3/4 特写（`sunset`）** | 是否有任何空白平面盒墙或光滑圆柱筒？`d=0..5` 退台凹凸、窗洞进深、屋顶老虎窗与坡地衔接是否自然（无水泥大石墩）？ |
| **4. 低视角街道/港湾（`day`）** | 人视尺度下建筑是否密集错落？门路、桥墩、码头与船只吃水是否扎实落地？有无前景挡脸？ |
| **5. 核心室内 / `clip_y` 剖面图（若有室内或微型建筑）** | 用 `clip_y` 剖切屋顶拍俯视平面图 + 室内实景：空间是否打通无残留顶盖/堵门？家具间距与人视过道是否通畅？并配合 `audit_micro` 归零缺半门/悬空小件/反向活板门！ |
| **6. 暮色/夜景全景（`twilight`）** | 窗光、街灯、城墙火盆、水面反光与剪影层次是否通透不死黑？ |

### 迭代与交付原则
- **渐进修正**：过程中“建一点看一眼”已经消化掉大部分结构偏差，终审一般只需 **1–2 轮**精修；发现局部缺陷时用 `ouranix_undo` 或 `terrain_brush`/`replace_blocks`/`fill_box` 就地修正，不要推翻重来。
- **尊重用户指令**：若用户明确说“停止检查 / 不要再审 / 直接发布”，**立刻终止审校循环**，直接执行 `ouranix_resolve_world` → `ouranix_save_world` → `ouranix_export_world`（及所需投影格式）并交付。
- **零隐瞒交付**：诚实汇报实测方块数、区块数、高度制式、导出路径与 `/tp` 坐标书签；若有未做深查或已知取舍，一句话直说。
