# 七大建筑群原型总体规划图谱（Complex Archetypes Masterplan Atlas）

建造任何建筑群前，先对照本图谱锁定**空间组织逻辑、图底比例、高差策略、核心地标配方与 Ouranix 原生工具组合**，严禁所有风格都套用同一套“方盒子围大空地”模板。

---

## 1. 东亚礼制宫殿与院落宗庙群（Imperial Palace & Courtyard Compound）

- **空间骨架**：严整主中轴 + 东西次轴，采用“前朝后寝 / 三进院落 / 四合围合”递进序列（影壁/牌坊 → 山门/午门 → 仪门与御道石桥 → 主大殿坐须弥座台基 → 东西配殿与抄手游廊 → 后殿与园林假山）。
- **图底与尺度**：建筑 + 廊庑 + 水池假山占 `60%~70%`；中庭广场必须用**中轴丹陛御道 + 汉白玉栏杆 + 铜鼎/古柏列植 + 对称配殿游廊**切分，避免空旷灰广场。
- **比例铁律**：飞檐厚度严格按体量缩放——大殿（柱高 `≥11`、跨度 `≥28`）展开重檐庑殿/歇山；配殿与游廊（柱高 `4~6`）保持 `0.5~1.5` 格轻薄檐（`double_rafter=false`），高下分明。
- **推荐工具链**：`chinese_column_grid` + `east_asian_roof` + `site_grounding(technique="plinth")` + `garden_bridge` + `garden_rock` + `tree` + `audit_chinese` + `resolve_world(auto_seal_roof=true)`。

---

## 2. 中世纪欧洲城堡城镇与哥特教堂院落（Medieval Castle-Town & Cathedral Precinct）

- **空间骨架**：同心环/放射状有机街网，高点制高点（石砌城堡主塔 Keep 或哥特大教堂双塔与玫瑰窗），中环教堂广场/市集，外环蜿蜒城墙、塔楼、护城河与吊桥城门。
- **图底与尺度**：街巷窄而有压迫与惊喜感（巷宽 `5~7` 格，楼高 `9~15` 格，`H:W ≈ 1.5:1 ~ 2.2:1`），木筋半木结构民居（Half-Timbered）二层向外**悬挑 1 格（Jettying）**，形成丰富街景阴影。
- **朝向熵**：主街沿等高线弧形蜿蜒，城墙每隔 16~24 格折转并设圆形/八角马面塔，民居用 `build_rotated` 或 `urban_parcel_fabric` 做 `±15°/22.5°` 错落退线。
- **推荐工具链**：`sculpt_terrain` + `parametric_vault` + `macro_massing(yaw=...)` + `urban_parcel_fabric` + `cga_facade` + `resolve_world`。

---

## 3. 维多利亚 / 蒸汽朋克车站、运河与工业街区（Victorian & Steampunk Station / Canal Quarter）

- **空间骨架**：双核心联动——**铁艺玻璃拱顶火车站/钟塔大厅**（Hero）+ **下沉砌石运河与铸铁拱桥/高架栈桥**（Secondary），两侧紧贴 3~4 层红砖/暖灰石连排商住楼、蒸汽工厂烟囱与有顶集市拱廊。
- **图底与尺度**：绝对禁止在车站前铺超大空白灰广场！站前广场跨度控制在 `12~16` 格宽，中置维多利亚喷泉/钟柱/玻璃雨棚入口，周边紧接带路缘与煤气灯的商业街。
- **工业细节纪律**：
  - 蒸汽管道（`create:fluid_pipe`）沿墙脚、屋檐下或铁架成束连续走线并配阀门/锅炉锚点，严禁空中悬断；
  - 桥梁采用“石砌桥墩 + `create:metal_girder` 水平钢梁 + `create:brass_bars` 连续黄铜栏杆 + 墩顶提灯”；
  - 火车/电车**严格沿正交双轨铺设**（碎石道砟 + 枕木 + 钢轨 + 转向架 + 玻璃车窗 + 车顶弓架），**严禁 45° 手砌锯齿电车**！
- **色谱纪律**：深红砖 / 棕褐砖 / 暖砂岩墙 + 深板岩曼萨德（Mansard）屋顶 + 氧化铜绿穹顶 + 铸铁深灰 + 暖黄黄铜与煤气灯；**严禁背景出现高饱和粉红/紫色火柴盒民居**。

---

## 4. 江南水乡古镇与山地寺观群（Jiangnan Water-Town & Mountain Temple Complex）

- **空间骨架**：**水巷为主轴，街巷沿河平行展开**（前街后河 / 两岸枕水人家），每隔 18~28 格架设石拱桥（单孔或三孔）连通两岸，节点处设临水戏台、茶楼、牌坊与码头石埠头。
- **图底与尺度**：河面宽 `7~13` 格（水面低于两岸石驳岸 `2~3` 格），岸边青石板街仅宽 `4~6` 格，骑楼与美人靠挑出水面 `1~2` 格，建筑连绵错落、**白墙黛瓦马头墙高低起伏**。
- **山地寺观变体**：沿山脊阶梯式拾级而上（山门 → 钟鼓楼 → 大雄宝殿 → 藏经阁/宝塔），用 `site_grounding(technique="terrace"|"stilts")` 依崖借景，配苍松古柏、山泉叠瀑与石灯笼。
- **推荐工具链**：`sculpt_stream` / 运河开挖 + `garden_bridge` + `east_asian_roof(double_rafter=false)` + `site_grounding` + `tree` + `waterfall`。

---

## 5. 山地 / 悬崖退台堡垒与层叠山城（Hillside / Cliffside Terraced Citadel）

- **空间骨架**：3~5 层阶梯状山体退台（`ΔY = 5~10` 格/级），由盘山石道、拱券高架坡道与垂直电梯/石梯串联，山顶立主堡/天文台/灯塔，中坡层叠住宅与葡萄架露台，山脚设港口或桥头关隘。
- **接地红线**：严禁切平山头或拉大光板水泥基座！每栋建筑底脚必须使用**开放拱券地下室、悬挑木撑吊脚、或随坡阶梯跌落基础**（`site_grounding(technique="terrace"|"drop_floor"|"stilts")`）。
- **推荐工具链**：`sculpt_terrain` + `erode_terrain` + `survey_map(include_constraints=true)` + `site_grounding` + `build_rotated` + `scatter_forest`。

---

## 6. 学院 / 修道院 / 古典市政广场群（Collegiate Campus, Abbey & Civic Forum）

- **空间骨架**：多组“绿地四方院（Quad）+ 连续柱廊/回廊（Cloister）”串联，核心为图书馆穹顶/礼拜堂/议会山花门廊，四周围合教学楼、钟楼、喷泉庭院与雕像中轴大道。
- **图底与尺度**：用**下沉草坪绿岛、修剪树篱、水景长池与十字石板步道**消化大院落尺度，让人视距离始终在 12~18 格内有前景与中景遮挡，杜绝荒芜硬地。
- **推荐工具链**：`macro_massing` + `cga_facade` + `parametric_roof` + `garden_path` + `tree` + `interior_structure`。

---

## 7. 赛博朋克 / 科幻多层立体巨构街区（Cyberpunk & Sci-Fi Vertical Megablock）

- **空间骨架**：三层垂直城市断面——**底层（`y=0..12`）**：潮湿暗巷、霓虹招牌、管道井与地下地铁口；**中层（`y=14..32`）**：高架单轨轨道、悬挑空中连廊、全息广告幕墙与露天平台；**高层（`y=36+`）**：巨企粗野主义斜切摩天塔、穹顶停机坪与天线阵列。
- **图底与尺度**：纵向密度极高，利用连桥、高架轨道、空调外机群、通风管道与光带灯箱填满中空层次，避免几根孤零零的玻璃方柱戳在平地上。
- **推荐工具链**：`macro_massing` + `sculpt_curve(loft_bounds=...)` + `cga_facade` + `replace_blocks(gradient_mode="baked_ao")`。
