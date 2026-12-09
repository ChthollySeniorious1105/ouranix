# 中式古建与东方园林 · 参考图比例工作流与 Ouranix 工具能力指南

> **去硬编码声明**：本手册故意不提供写死坐标、写死跨度、写死举高数值或写死色带的 JSON 模板。请始终先根据建筑题材**检索真实参考照片/立面测绘图**，按地块尺度与实图视觉比例自主推演全部参数与配色！

---

## 一、推荐施工闭环（先找参考图定比例，再选工具落稿）

1. **Step 1 · 检索参考图并提炼视觉比例**：
   - 按目标题材（朝代/地域/建筑类型，如「宋代单檐歇山亭」「苏州水榭」「徽派马头墙书院」「唐辽大佛殿」）检索真实古建照片或立面图；若用户给了图，先跑 `ouranix_capture_camera(preset="analyze_ref")`。
   - 从参考图中直接读出并记下你的比例判断：
     - **竖向三段比**：台基高 : 柱身净高 : 屋顶举高（含檐厚占柱高比例）；
     - **平面节奏**：开间数、明间/次间/梢间相对宽窄、廊深与院落留白；
     - **屋顶神韵**：屋型（庑殿/歇山/悬山/硬山/攒尖/卷棚）、坡度缓陡、凹曲强弱、翼角冲出与起翘风格；
     - **材质明度与色温**：瓦面、正脊/剪边、墙体、木构、台基的明度层次（用 `ouranix_replace_blocks(solve_palette_only=true, ...)` 按实时图集求解和谐色带，不硬抄色板）。
   - 可选：调 `ouranix_template(action="study_cluster", prompt=..., tree_path="east_asian_arch", count=5, preview=true)` 观摩同族多样本提炼变化轴（绝不 1:1 复制）。

2. **Step 2 · 依体量与形态选择建构工具（必传 `part_id`）**：
   - **大中型规整殿堂**：
     - 柱网：`ouranix_build_structure(kind="chinese_column_grid", ...)` — 按你确定的开间数、柱高、明次梢间宽度与材质传入，支持 `jianzhu_omit`（减柱造）、`baosha_wings`（抱厦）与 `clear_stale_columns=true`（改稿清残桩）；
     - 屋顶：`ouranix_build_structure(kind="east_asian_roof"|"cruciform_xieshan", ...)` — 可自由调节的核心杠杆：
       - `era_profile`（`tang_liao` / `song_jin` / `yuan` / `ming_qing_official` / `jiangnan_southern` / `vernacular_shanxi` / `huizhou_minju`）与 `roof_style`（`wudian` / `xieshan` / `cuanjian` / `xuanshan` / `yingshan`）；
       - 檐厚与构架开关：`rafter_structure`、`double_rafter`、`trapdoor_wadang`、`coffered_ceiling`、`wind_bells`、`watertight`；
       - 几何形态精细覆写：`purlin_ratios`、`rib_relief`、`rib_pitch`、`trim_border_width`、`wing_flare`、`wing_lift`、`shengqi`、`corner_zone`、`eave_depth` 及自定义瓦/木/脊方块。
   - **小型建筑 / 精品薄檐 / 异形屋顶（卷棚、八角亭、水榭、廊桥、马头墙民居）**：
     - 路线 A：调用轻薄配置的 `east_asian_roof`（关双层重椽、按比例收薄檐口与剪边）出主体，再用 `ouranix_set_blocks` / Rhai 精修翼角尖端；
     - 路线 B（小体量精品最灵活）：直接用 `parametric_roof`、Rhai（`ouranix_eval_sculpt`）或 Python `OuranixCanvas` **显式指定合法原版方块状态**拼装单层薄顶与半格收坡（`slab[type=bottom]` / `slab[type=top]` + `stairs` + `trapdoor` 锋刃），翼角按需外挑并分层写明下层深色角梁倒楼梯 + 上层同窑瓦材正楼梯/半砖翻翘 + 尖端薄收锋。
     - **关键避坑**：**严禁用 `subvoxel_scale: 2|4` 雕薄飞檐翼角！** 子体素编译器每 `1×1×1` 格仅输出**单个**单材质原版方块状态（不是多材质微块），无法在同格内叠合瓦片与深色角梁，用于薄悬挑尖端易产生错向碎片；仅将其留给同材质连续拱券、石栏雕花与倒角线脚。
   - **斜向构筑与曲线游廊**：
     - 非正交角亭/拱桥：`ouranix_build_rotated(kind="rotate_bounds"|"bridge_span", yaw=..., watertight=true, anti_alias=true)`；
     - 蜿蜒游廊/盘山阶梯：先雕一截标准单元 → `ouranix_sculpt_curve(curve_type="catmull_rom", points=[...], loft_bounds=[...], auto_resolve=true)`。
   - **园林山石、理水与墙石风化**：
     - 组合 `build_structure` 的 `tree` / `garden_rock` / `waterfall` / `garden_bridge` / `garden_path` 与 `scatter_forest`；需要手工定制太湖石立峰时，用 `eval_sculpt` 遵循「上丰下敛、中上部掏穿石眼、石脚配苔藓碎石」自由造型；
     - 粉墙/青石台基/山石风化用 `ouranix_replace_blocks` 配合 `mask`（保护大瓦面与木构骨架，生存模式传 `exclude_gravity=true`）。

3. **Step 3 · 原子审图与务实构造体检（视觉比例优先于分数）**：
   - 每完成骨架、屋顶、立面或园林节点，优先用 `capture_camera(quality="vanilla"|"cinematic", include_audit=true)` 或 `inspect_region(mode="audit_craft", include_preview=true)` 同快照核验轮廓、檐厚比例与配色；
   - 中式专项体检可调 `ouranix_inspect_region(mode="audit_chinese", bounds=...)` 与 `audit_enclosure`：
     - **必清项**：`ROOF_COLOR_NOISE_ZEBRA`（平瓦斑马杂色）、`MESSY_COLUMN_GRID`（残柱/无意义挤柱）、明显室内漏风与硬折弯；
     - **按尺度理性取舍**：小亭/民居/水榭有意做成轻盈薄檐时，若 `audit_chinese` 提示缺少重椽或望板偏薄，属于正常材份权衡——**以 `vanilla` 实图比例轻盈协调且室内不穿帮为准，绝不为刷分给薄飞檐塞厚木层**；
     - 室内封闭厅堂确有针孔漏风时，在室内投影范围内局部调用 `ouranix_resolve_world(auto_seal_roof=true, auto_seal_seams=true)` 补封，避免外溢增厚飞檐。
