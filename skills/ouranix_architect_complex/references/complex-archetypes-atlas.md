# 七大建筑群原型总体规划参考（Complex Archetypes Atlas）

本图谱整理七类常见建筑群的**空间组织思路、尺度参考与常用工具组合**（包含 `ouranix_eval_sculpt` Rhai 自由建模、Python `OuranixCanvas` 与原生 `build_structure` 预设），按题材特征灵活裁剪即可。

---

## 1. 东亚礼制宫殿与院落宗庙群（Imperial Palace & Courtyard Compound）

- **空间骨架**：主中轴 + 东西次轴，常见“前朝后寝 / 三进院落 / 四合围合”序列（影壁/牌坊 → 山门/午门 → 御道石桥 → 须弥座台基主殿 → 东西配殿与抄手游廊 → 后殿与园林）。
- **图底与尺度**：建筑 + 廊庑 + 水池假山常占 `60%~70%`；宽阔庭院可用丹陛御道、栏杆、铜鼎、古柏列植与游廊界定空间节奏。
- **飞檐比例参考**：大殿（柱高 `>=11`、跨度 `>=28`）适合重檐庑殿/歇山；配殿与游廊（柱高 `4~6`）用 `0.5~1.5` 格轻薄檐（`double_rafter=false`）更显轻盈与等级差。
- **可选工具**：`eval_sculpt`、`chinese_column_grid`、`east_asian_roof`、`site_grounding(technique="plinth")`、`garden_bridge`、`garden_rock`、`tree`、`resolve_world(auto_seal_roof=true)`。

---

## 2. 中世纪欧洲城堡城镇与哥特教堂院落（Medieval Castle-Town & Cathedral Precinct）

- **空间骨架**：同心环或放射状有机街网，高点制高点（石砌城堡主塔 Keep 或哥特双塔教堂），中环教堂广场/市集，外环折线城墙、塔楼、护城河与吊桥城门。
- **图底与尺度**：街巷常偏窄（巷宽 `5~7` 格，楼高 `9~15` 格，`H:W ≈ 1.5:1 ~ 2.2:1`），半木结构民居二层外挑 `1` 格（Jettying）能自然压出街景阴影。
- **朝向变化**：主街顺等高线蜿蜒，城墙每隔 `16~24` 格折转配马面塔，民居可借 `build_rotated`、`urban_parcel_fabric` 或自写脚本做错落退线。
- **可选工具**：`sculpt_terrain`、`eval_sculpt`、`parametric_vault`、`macro_massing(yaw=...)`、`urban_parcel_fabric`、`cga_facade`、`resolve_world`。

---

## 3. 维多利亚 / 蒸汽朋克车站、运河与工业街区（Victorian & Steampunk Station / Canal Quarter）

- **空间骨架**：双核心联动——铁艺玻璃拱顶车站/钟塔大厅 + 下沉砌石运河与铸铁拱桥/高架栈桥，两侧紧接 3~4 层红砖/暖灰石商住楼、工厂烟囱与玻璃拱廊。
- **图底与尺度**：站前广场跨度 `12~16` 格左右配合喷泉/钟柱/雨棚入口，周边衔接带路缘与煤气灯的商业街，人视尺度较紧凑。
- **工业细节思路**：
  - 蒸汽管道（如 `create:fluid_pipe`）沿墙脚、檐下或铁架连续走线并接阀门/锅炉锚点；
  - 桥梁可用石砌桥墩 + 钢梁 + 连续栏杆 + 墩顶提灯；
  - 火车/电车沿正交双轨铺设（道砟 + 枕木 + 钢轨 + 转向架 + 通透玻璃窗 + 车顶弓架）通常最清晰规整。
- **色板参考**：红砖 / 棕褐砖 / 暖砂岩墙 + 深板岩孟莎顶 + 氧化铜绿穹顶 + 深灰铸铁 + 暖黄黄铜与煤气灯。

---

## 4. 江南水乡古镇与山地寺观群（Jiangnan Water-Town & Mountain Temple Complex）

- **空间骨架**：水巷为主轴、街巷沿河展开（前街后河 / 枕水人家），每隔 `18~28` 格架石拱桥连通两岸，节点布置临水戏台、茶楼、牌坊与石埠头。
- **图底与尺度**：河面宽约 `7~13` 格（水面低于石驳岸 `2~3` 格），岸边石板街宽 `4~6` 格，骑楼与美人靠略挑水面，白墙黛瓦马头墙错落起伏。
- **山地寺观变体**：沿山脊阶梯拾级而上（山门 → 钟鼓楼 → 大殿 → 藏经阁/宝塔），依崖借景配松柏、叠瀑与石灯笼。
- **可选工具**：`sculpt_stream` / `eval_sculpt`、`garden_bridge`、`east_asian_roof(double_rafter=false)`、`site_grounding`、`tree`、`waterfall`。

---

## 5. 山地 / 悬崖退台堡垒与层叠山城（Hillside / Cliffside Terraced Citadel）

- **空间骨架**：3~5 层阶梯山体退台（`ΔY = 5~10` 格/级），由盘山石道、拱券坡道与石梯串联；山顶立主堡/天文台/灯塔，中坡层叠民居与露台，山脚设港湾或关隘。
- **坡地接地思路**：优先顺地形做开放拱券底层、悬挑木撑吊脚或阶梯跌落基础（`site_grounding` 或 `eval_sculpt` 配合 `surface_y`），避免削平山头或拉整面高实心石墩。
- **可选工具**：`sculpt_terrain`、`erode_terrain`、`survey_map(include_constraints=true)`、`site_grounding`、`eval_sculpt`、`build_rotated`、`scatter_forest`。

---

## 6. 学院 / 修道院 / 古典市政广场群（Collegiate Campus, Abbey & Civic Forum）

- **空间骨架**：多组“绿地四方院（Quad）+ 连续柱廊/回廊（Cloister）”串联，核心为图书馆穹顶/礼拜堂/山花门廊，四周围合教学楼、钟楼、喷泉庭院与林荫大道。
- **尺度消化**：用下沉草坪绿岛、修剪树篱、水景长池与十字步道切分大院落尺度，让人视距离内始终有前景与中景层次。
- **可选工具**：`eval_sculpt`、`macro_massing`、`cga_facade`、`parametric_roof`、`garden_path`、`tree`、`interior_structure`。

---

## 7. 赛博朋克 / 科幻多层立体巨构街区（Cyberpunk & Sci-Fi Vertical Megablock）

- **空间骨架**：三层垂直断面——底层（`y=0..12`）暗巷、招牌、管井与地铁口；中层（`y=14..32`）高架单轨、悬挑空中连廊、广告幕墙与平台；高层（`y=36+`）斜切摩天塔、穹顶停机坪与天线阵列。
- **空间密度**：借助连桥、高架轨道、设备外机、通风管线与光带填充纵向层次，避免几根孤立玻璃柱矗立平地。
- **可选工具**：`eval_sculpt`、`OuranixCanvas`、`macro_massing`、`sculpt_curve(loft_bounds=...)`、`cga_facade`、`replace_blocks(gradient_mode="baked_ao")`。
