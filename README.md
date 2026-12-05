# Ouranix v1.2.4 Pro

纯原生 Rust + **自动硬件显卡加速（`wgpu` Vulkan/DX12/Metal · Windows & macOS 双端适配）** + **静态 CRT 零运行库依赖** + **DRM-Free 开箱即用完整版**的无限尺寸 Minecraft Java Edition（**`1.20.1` / `1.21.1` / `1.21.11` / `26.3` 多版本适配 + Litematica v7，默认 `1.21.11`**）实时地图编辑器、49 工具满血 MCP 服务端、弱模型 Pure-TCP 直连引擎（`:7861`）、电影级/原版 GPU 离线渲染工坊与 Ouranix Studio 实时 3D 协同视口。

> 📖 **完整使用手册与工程文档**：[Markdown 使用手册 (`docs/Ouranix_v1.2.4_使用手册.md`)](docs/Ouranix_v1.2.4_使用手册.md) ｜ [离线交互 Ore UI 手册 (`docs/Ouranix_v1.2.4_使用手册_OreUI.html`)](docs/Ouranix_v1.2.4_使用手册_OreUI.html) ｜ [安全策略 (`SECURITY.md`)](SECURITY.md) ｜ [架构说明 (`ARCHITECTURE.md`)](ARCHITECTURE.md) ｜ [贡献指南 (`CONTRIBUTING.md`)](CONTRIBUTING.md) ｜ [更新日志 (`CHANGELOG.md`)](CHANGELOG.md)
>
> 📜 **许可协议（Source-Available No-Sale）**：本项目采用 [`Ouranix Source-Available No-Sale License`](LICENSE) —— **自由使用（含商业接单、MC 服主与工作室工作流，输出建筑/存档版权归创作者所有）且允许严格免费分发源码与二进制；禁止收费分发/付费门禁/倒卖及用本软件运营竞品服务**。第三方贴图/游戏资产受原权利方与 Minecraft EULA 约束（非 Mojang/Microsoft 官方产品）。

## v1.2.4 Pro 安全与可靠性全面加固 + 弱模型纯 TCP 灵动轮廓引擎（`src/tcp_weak.rs` · `src/weak_mode.rs`）
- **🛡️ 默认仅限本机访问（防跨站 / DNS Rebinding）+ 显式远程访问开关（`--allow-remote` / `--auth-token`）**：
  - 默认严格校验 HTTP `Host`（仅允许 `127.0.0.1` / `localhost` / `::1`）与浏览器 `Origin`，移除 `Access-Control-Allow-Origin: *` 通配头，彻底阻断恶意网页跨站驱动本地 MCP；
  - 需要局域网或远程访问时，启动显式开启 **`ouranix serve --allow-remote`**（默认 `--host 127.0.0.1` 自动升级绑定 `0.0.0.0`），并强烈建议搭配 **`--auth-token <SECRET>`**（或环境变量 `OURANIX_AUTH_TOKEN`），同步保护 `/mcp`、`/sse`、`/api/*`、`/ws` 与 Pure-TCP `:7861`（浏览器访问 `/?token=<SECRET>` 自动种植 `HttpOnly` Cookie 无缝鉴权）。
- **🔒 内核稳定性与防错加固**：
  - `fill_box` / `voxel_box` / `replace_blocks` 增加溢出安全体积上限（防异常坐标锁死写锁与 OOM）；
  - 彻底消除资产库 `save` 与 `paste/scatter` 之间的 `world <-> library` ABBA 锁序反转死锁（磁盘与缩略图 I/O 移出世界锁）；
  - 切换为 `panic = "unwind"` 并在 HTTP/MCP 与 Pure-TCP 最外层接入全局 Panic 隔离恢复，单次异常绝不导致整服退出；
  - 未知 `build_structure` `kind` 由静默忽略改为显式报错并附拼写纠偏建议（`Did you mean ...?`）；
  - 弱模式彻底移除给 AI 暴露的 `bypass_craft_gate` 绕过参数（人工随时可在 Ouranix Studio 网页导出）。
- **🚀 弱模型零 MCP 纯 TCP 灵动轮廓引擎（`tcp://127.0.0.1:7861` + 13 工具 `?profile=weak`）**：
  - 零硬编码任何建筑风格与样本！提供标准库零依赖 Python SDK（`scripts/ouranix_tcp.py` · `OuranixTCP`）与 `ouranix tcp` CLI，共享实时 Ouranix Studio 视口；
  - 内置纯 CIELAB 色彩和谐求解 `palette_harmony`、`hall_box` 门廊/挑层/阳台灰空间、`sculpt_stream` 贝塞尔水系、`soften_edges` 边缘柔化、修复 `hill` 山顶平台防火山坑、新增 `TERRAIN_OCCLUDING_BUILD` 防埋屋硬门禁与 5 大灵动度指标、3 面板 ASCII 天际线及强抛错 `assert_craft_pass()` + `export(check=True)`。
- **🧱 Ouranix Studio WebGL2 原生 Mojang 3D 烘焙方块模型（v1.2.2+）**：精确渲染砂轮（`grindstone`）、梯子（`ladder`）、甘蔗（`sugar_cane`）、竹子（`bamboo`）等复杂非整块 3D 模型并消除贴面阴影伪影。

## v1.1.4 Pro 定制树木与自然生态造景引擎（`src/botanical.rs` · 严格保持 49 工具）
彻底告别传统体素“直棍+球形棒棒糖树”和“矩形直墙瀑布”，全面升级自然配景成片质感：
- **🌳 真骨架多树种定制树（`ouranix_build_structure(kind="tree"|"custom_tree", species=...)`）**：
  - 完整模拟真实树木解剖结构：**斜坡自适应盘根**（零悬空、虚空防蛛腿）→ **全树皮 `*_wood` 6-连通弯曲收分主干**（杜绝裸露浅色树心切面）→ **分层主枝与栅栏细枝** → **3D 噪声稀疏透光云团叶冠**（全部 `*_leaves` 原生写入 `persistent=true` 永不凋落）→ **树冠滴水线地面落花/落叶/青苔散落**；
  - 内置 16 种中英双语树种：`bonsai_pine`（迎客松/古松，水平风吹云片）、`willow`（垂柳，临水斜干与垂帘）、`cherry`（古樱 + 樱花瓣地毯）、`maple`（红枫，通透绯红琥珀渐层）、`ginkgo`（银杏，金秋通透暖黄冠）、`alpine_spruce`（冷杉/云杉，辐射下垂枝轮 + 可选积雪 `snow_cap`）、`bamboo_grove`（竹林群落）、`palm`（拱形肋叶棕榈 + 椰果）、`cypress`（地中海笔柏）、`dead_tree`（枯树鹿角枝）、`oak` / `birch` / `dark_oak` / `acacia` / `jungle` / `mangrove` / `pale_oak` / `fantasy`；
- **🪨 自然园林水石与桥径套件（同属 `ouranix_build_structure`）**：
  - **`garden_rock`**（`style="taihu"|"layered_cliff"|"mossy_boulder"|"zen_rock"`）：真孔洞雕刻“瘦皱漏透”太湖石假山（支持 `mini_pine=true` 崖顶生小松）、层岩叠石、苔藓巨石与枯山水耙纹砂环；
  - **`waterfall`**：双峰自然起伏青苔岩脊 + 多级跌水台阶 + 白色水雾泡影 + 天然卵石深潭 + 岸线芦苇睡莲灌木生态；
  - **`garden_path`**（`style="flagstone"|"cobble"|"stepping_stones"|"gravel"|"wooden_boardwalk"`）：自动穿透树冠贴合真实地面/水面，自然羽化残边 + 汀步过水 + 沿路石灯笼；
  - **`garden_bridge`**（`style="stone_arch"|"timber_arch"|"zigzag_bridge"`）：江南抛物线石拱桥、朱栏木拱桥与水池九曲桥；
- **🌲 `ouranix_scatter_forest` 全面接入真骨架与混合生态预设**：支持单一树种及 `jiangnan` / `autumn` / `alpine` / `tropical` / `mediterranean` 混合生物群系预设，默认搭配 `undergrowth=true` 林下苔岩与蕨类。

## v1.1.3 Pro 语义室内软装组团 + Ouranix Studio 3D 体检红框闭环 + 本地配置持久化 + 内嵌 Ore UI 手册
严格保持 **49 个原生 MCP 工具**，全面补强室内第一人称漫步生活烟火气、Ouranix Studio 交互体检闭环与本地配置重启持久化：
- **🛋️ 按房间语义自动软装组团（`ouranix_build_structure(kind="interior_structure", furnish=true, room_type|story_rooms)`）**：
  - 扩展既有 `interior_structure`，新增 **6 大生活语义房型组团**：`main_hall`（正堂供案香炉屏风与主座对椅）、`teahouse`（茶楼吧台茶灶酒坛与窗边品茗雅座）、`library`（藏书阁顶天书架回廊与案头台灯）、`bedroom`（完整双格拼接床榻、床头柜、衣柜帷幔与书桌）、`tavern`（酒肆柜台木桶火炉长桌卡座）与 `workshop`（工坊熔炉锻造台工作台箱架）；支持 `story_rooms: ["teahouse", "bedroom"]` 逐层指定或 `auto` 多层自动分配，内置 **`wood` / `accent_color` 材质适配**；
  - **门洞玄关与楼梯井自动净空保护**：陈设前自动扫描每层所有门洞（2 格玄关）与楼梯开口区域，严格保障 `0.6×1.8` 玩家第一人称无阻通行，并附带地毯织纹、绿植盆栽、暖光吊灯与壁挂挂旗，返回结构化软装清单报告；
- **🩺 Ouranix Studio 3D 缺陷红框高亮与一键补封闭环（`POST /api/audit/run` + 左侧 `🩺` 体检面板）**：
  - 视口直接一键调用 `text_audit` / `audit_enclosure` / `audit_floating` / `audit_interior` / `audit_chinese`，将漏风针孔、悬空碎块簇与门洞/采光缺陷以 **3D 红色/琥珀色发光线框** 精确标绘在对应 `[x,y,z]` 坐标，点击列表条目瞬间飞抵定位，并内置 **`🔧 一键补封`** 直连 `auto_seal_roof` + `auto_seal_seams` 实时刷新视口；
- **💾 本地用户偏好原子持久化（`<root>/ouranix_config.json` + `GET/POST /api/config`）**：
  - `🎲` 词块微扰开关与强度滑块、默认 MC 版本、视口时间滑块、原版/光影着色模式与最近活跃工作流自动原子落盘，重启服务或刷新浏览器均完整还原；
- **📖 内嵌离线 Ore UI 使用手册（`GET /manual` + 顶栏 `📖 手册` 直达按钮）**：
  - 零外链交互式 Minecraft Ore UI 手册直接内置于安装包与 Ouranix Studio 顶栏，随时检索全套 49 工具、提示词微扰避坑要点与快捷键速查，并彻底清理启动脚本与配置文档中的旧版本号残留。

## v1.1.2 Pro 无硬词池「词块微扰 / 概率留白 + 正交物理坐标骰子」破趋同引擎 + Ouranix Studio 强度滑块 + 随机种子聚类
严格保持 **49 个原生 MCP 工具**，解决同提示词多轮生成时 LLM 落入默认最大似然峰值（语义与“北崖瀑布”构图舒适区坍缩）的痛点，且**绝不引入新的固定风格词池**：
- **🎲 零预设风格词池·提示词词块微扰与概率开槽（`ouranix_template(action="perturb_prompt", prompt=...)` & `study_cluster` 默认开启）**：
  - 将用户原始提示词无损切分为语义词块（保留全部原始字句与标点），依据熵种子与当前强度滑块（默认开启 `45% 均衡` · 最多 `2` 槽 · `3` 维物理坐标），仅在部分词块前/后概率开启开放式扩充槽位（`【+自拟前修饰】` / `【+自拟后修饰】`），其余词块刻意留白；
  - **零硬编码风格/朝代/母题词池**：由 AI 模型结合上下文自主在开槽处扩充合理、可建造、不冲突的细节，留白词块原样保留，跨中式/欧式/现代/赛博/奇幻全题材通用；
- **🧭 纯物理/几何正交坐标骰子（`orthogonal_coords` · 自动避开用户已锁定维度）**：
  - 仅在纯物理几何维度随机抽取未锁定坐标：**地势地貌（`relief_profile`：平地 / 缓坡阶地 / 环水孤洲 / 平缓水巷 / 陡崖山脊 / 下沉盆地）**、**主轴朝向（`orientation_axis`：南/东/西/北/东南 45°/西南 45°）**、**体量轮廓（`massing_silhouette`：低矮围合院落 / 垂直高阁 / 沿街连排 / 非对称多翼 / 跨体串联 / 中心辐射独栋）**与**时节光影（`season_light`：春日清晨 / 盛夏晴昼 / 深秋黄昏 / 初冬霁雪 / 烟雨微阴 / 暮色蓝调）**；
  - 内置冲突屏蔽（如原词含“水乡/弯溪”自动锁定 `relief_profile` 绝不误抽悬崖；原词含“二层”自动排除 `vertical_tower`），彻底打破宽泛词“8/8 北陡崖+瀑布+溪桥”的构图舒适区；
  - **默认开启、提示时一键关闭**：用户要求严格按原提示词字面执行时，传 **`perturb_prompt=false`** 或在 Ouranix Studio 面板关闭即可零干预直通（开槽数与物理坐标同步归零）；
- **🎛️ Ouranix Studio 3D 视口「🎲 词块微扰」实时强度滑块面板（`GET/POST /api/prompt_perturbation` + `POST /api/prompt_perturbation/preview`）**：
  - 左侧工具栏新增 **`🎲`** 开关与 `0%–100%` 连续强度滑块（附 `关闭 0%` / `克制 25%` / `均衡 45%` / `大胆 75%` 快捷档位），实时联动 MCP 服务端状态并支持面板内 **`🎲 试抽一次`** 即时预览词块开槽/留白与正交物理坐标胶囊；
- **🌱 随机种子 MMR 锚点轮换（`study_detail_cluster_with_seed`）**：`study_cluster` 现自动注入熵种子（亦支持显式 `seed` 100% 复现），在最相关 Top-12 候选内轮换最大多样性聚类起点，彻底消除同提示词每次都锁死同一组参考范例的召回塌缩。

## v1.1.1 Pro 三级树「一对多共性归纳」反僵化引擎 + 中式飞檐尺度自适应
严格保持 **49 个原生 MCP 工具**，直击树状分类体系“一对一查表映射”导致生成僵化千篇一律的根本问题，同步将中式飞檐按比例缩放下沉至引擎默认行为：
- **🧬 三级树「一对多召回 → 禁直接照搬 → 学多的共性再生成」（`study_cluster` / `study_library_cluster` / `family_cluster_summary`）**：
  - **二级微结构共性归纳（`ouranix_template(action="study_cluster", tree_path|style|semantic_query, count=5, preview=true)`）**：用最大最小结构多样性（MMR）从 357 套原子库中抽选 `2..8` 个差异显著的同族参照范例，**刻意不返回原始体素坐标 `voxels`（`raw_voxels_omitted: true`）以杜绝机械照搬**，自动提炼 **`shared_invariants`（家族共性基因：比例包络、材质角色语法、高 `rc` 识别锚点、接口拓扑）** 与 **`variation_axes`（自由变化轴：次分支形制、体量跨度、可互换点缀材与弹性组合自由度）**，驱动 AI 学习共性后结合当前地块从头综合第 `N+1` 个原创设计！`search_details` 亦支持 `induce_invariants=true` 顺带附挂共性摘要；
  - **三级资产库只读对比学习（`ouranix_template(action="study_library_cluster", ...)`）**：对 `<root>/library/` 持久化 `.litematic` 资产抽取一对多对比簇并归纳共享色板/接口/尺寸共性与变化轴（支持 `preview=true` 标号拼图），只学共性、绝不整栋照抄；
  - **一级方块材质家族分布（`ouranix_list_mod_blocks`）**：多方块命中自动附带 **`family_cluster_summary`**（共享视觉明度/形态族/文化共性 + 色调/颗粒变化轴），把选材从“写死 1 个方块”升级为“材质家族分布”；
- **🏯 中式飞檐厚度引擎级尺度自适应（`src/enclosure.rs`）**：
  - `east_asian_roof` 按建筑短跨 `min_span` 自动分层设定默认参数（显式传参仍优先覆盖）：**小体量（`≤16` 格）默认 `small_thin_eave` 轻薄飞檐**（`double_rafter=false, rafter_structure=false, trim_border_width≤1.0, rib_relief=0.25`）、**中体量（`17..28` 格）默认 `medium_single_rafter` 单层檐椽**、**大体量（`≥29` 格）展开 `large_five_layer` 五层重椽**；
  - `audit_chinese` 同步升级为尺度感知体检：对 `small_thin_eave` 小亭/茶阁/民居不再因省去厚重双层重椽而误扣分；
- **👁️ 非教条化感知审计 + 十秒视觉五问**：移除 `morphogen_spec` B2 的刚性 `"non-random"` 约束标签（明确允许可控随机与有机组合），并在 `audit_perception` 内置 5 句直观人工/多模态审图自检（`ten_second_human_check`，尊重礼制对称，不设伪数学死门禁）。

## v1.1.0 Pro Morphogen 跨学科认知建筑引擎 + 三级树状分类体系全面完备（P0–P2 全实装）
严格保持 **49 个原生 MCP 工具**，全面实装 Morphogen v1.0 跨学科设计规格并彻底补齐三级树状分类体系：
- **🌳 三级树状分类体系全面完备（L1 七维正交词典 + L2 357 套结构原子/零空节点 + L3 出厂种子资产树）**：
  - **一级方块视觉词典（`src/affordance.rs` + `assets/block_affordances.json`）**：精选隐喻/单面露出词条由 118 扩充至 **246 条**，新增 **`by_terrain/`（平地台基/坡地挡土/陡坡架空/临水防潮）** 与 **`by_culture/`（7 大地域色彩文化所指）** 两大正交维度（共 **7 维正交树**），全量 863+ 图集方块自动生成跨材质 `morph_family`（形态族）；
  - **二级微结构/结构原子库（`src/micro_details.rs` + `assets/builtin_details_pack.json`）**：由 306 扩充至 **357 套配方 / 18 大主分支**（彻底清零空枝叶），垂直深耕 **江南木构（`east_asian_arch/jiangnan/*`）**、**地中海石构拱廊（`mediterranean_arch/*`）**、**北欧/高山木石陡坡（`nordic_alpine/*`）**、**古典巴洛克（`classical_baroque/*`）**，并落地符号学第三库 **语用学暗示技法库（`pragmatic_cues/*`：前景半遮蔽框景、瞭望-庇护亭廊、罗西式片段纪念与受控风化缺口）**；全量原子补齐 `rc`（识别贡献度）、`joints`（互补连接口拓扑）、`support_need`、`semantic_tags` 与 `gestalt_strategy`；
  - **三级持久化 3D 资产库（`src/library.rs`）**：新增 `ouranix_template(action="seed_starter_library")` 一键安装 **6 大风格 3 级目录种子 `.litematic` 资产包**（含真实互补 `sockets` 与缩略图），终结冷启动空库！
- **📐 Morphogen `BuildingSpec` 契约编译器 & 16 原型纯几何能指字典（`src/morphogen.rs` · `ouranix_build_structure(kind="morphogen_spec")`）**：
  - 内置 16 套建筑原型六元组与 **5 项纯几何能指常量字典**（`mass_ratio {h_w, w_d}`、`eave_depth_ratio`、`roof_pitch_deg`、`opening_density`、`silhouette_turns`），从根源杜绝“只剩形容词、能指丢失”；
  - 完整实装 **JSON Schema（draft 2020-12）严格校验器**（缺省/越界直接返回精确 JSON Pointer 路径与 `E_SPEC_INVALID` 等错误码），支持 `mode="catalog" | "dry_run" | "preview" | "build"`，并实装 **第 8 章 A–E 自动校验 + `on_fail` 自动回退闭环** 与 **同 `seed` 区域哈希 100% 复现**！
- **⛰️ L0.5 完整 18 种山地接地手法 + 硬门禁（`src/macro_arch.rs`）**：
  - `site_grounding` 完整实装 **全部 18 种山地接地几何求解器**（`台 tai / 挑 tiao / 吊 diao / 坡 po / 拖 tuo / 梭 suo / 靠 kao / 跨 kua / 架 jia / 错 cuo / 分 fen / 联 lian / 转 zhuan / 钻 zuan / 退 tui / 让 rang / 掉 diao_layer / 爬 pa`）；
  - 新增 **挖填方体积比 ≤ 30% 硬门禁（`enforce_hard_gate=true` 自动切轻触式架空）**、**底面→最近水体/边界 BFS 动态排水校验 + `carve_perimeter_drain` 自动开沟**，以及 `analyze_site_constraints` **山地微气候选址评分**（半山结穴 vs 谷底冷空气湖 vs 山巅强风剪切）。
- **👁️ 第 6 章「闭合—补全」感知审计 & Lynch 五要素聚落可读性（`audit_perception` + `ouranix_survey_map`）**：
  - `ouranix_inspect_region(mode="audit_perception")` 严格分离 **留白度 `closure_ratio`（15%–25%）** 与 **前景/顶棚半遮蔽 `occlusion_ratio`（20%–50%，且校验人眼主视线通透率 ≥ 50%）**，同步校验 **尺度锚点完整性（门/台阶/栏杆/床）**、**16×16 归一化原型剪影 IoU**、**图底 CIELAB `ΔE`** 与 **G0/G1/G2/G3 仲裁规则**，支持 `auto_fix=true` 一键补救；
  - `ouranix_survey_map` 自动输出 **Kevin Lynch 认知地图五要素**（路径 `paths` / 边界 `edges` / 区域 `districts` / 节点 `nodes` / 标志物 `landmarks`）与可读性得分；`urban_parcel_fabric(settlement_layout=true)` 自动在曲线街区末端营造「窄巷过渡 → 节点广场 → 标志物方尖碑」序列；
  - 严格遵循风险 3：`optional_modules.optical_refinement` 默认 `false`，仅作为可选实验项供 MC 实测长檐微起拱。

## v1.0.10 Pro 气密防漏风审计 + 水密东亚曲檐编译器 + 自定义头颅网页自包含修复 + 严格按需 AI 自绘材质包方块
严格保持 **49 个原生 MCP 工具**，全面攻克复杂屋顶漏风、巨构误判、自定义头颅跨机/浏览器缓存失效，并新增严格按需的 AI 自绘材质包方块工作台：
- **🛡️ 统一气密与防漏风审计引擎（`ouranix_inspect_region(mode="audit_enclosure" | "audit_leaks")` · `src/enclosure.rs`）**：
  - 精准定位四类常见建筑漏风缺陷并输出精确 `[x, y, z]` 坐标与修复指令：`ROOF_PINHOLE_LEAK`（陡峭屋面对角针孔）、`EAVE_OVERHANG_GAP`（水平斗拱与向上起翘飞檐脱节缝）、`WALL_CEILING_SEAM`（收分楼层墙顶缝）与 `PARTIAL_BLOCK_SHELL_GAP`（单层楼梯/半砖无背衬漏光）；
  - 自动并入 `audit_macro` 与 `text_audit` 综合评分（去重不重复扣分），彻底杜绝严重漏风建筑拿到虚高 `S (100)`；
  - `ouranix_resolve_world` 新增确定性气密修补参数 **`auto_seal_roof=true`** 与 **`auto_seal_seams=true`**（搭配 `seal_block`），不改动室外可见瓦面即可自动补齐连续垂直望板裙边与收分缝隙。
- **🏯 中式古建跨朝代专精引擎（`east_asian_roof` + `chinese_column_grid` + `audit_chinese`）**：
  - **跨朝代/跨地域参数化法式（`era_profile`，绝不绑定单一朝代！）**：内置 **7 大历史与地域法式**——`tang_liao`（唐辽低平舒展极深出檐）、`song_jin`（宋金《营造法式》正统自上而下 `1/10→1/20→1/40` 举折）、`yuan`（元代）、`ming_qing_official`（明清《工程做法则例》正统自下而上 `五举→六五举→七五举→九举` 举架）、`jiangnan_southern`（江南/苏式/闽粤长弧水戗嫩戗发戗）、`vernacular_shanxi`（晋陕鼓楼重楼）与 `huizhou_minju`（徽派小青瓦单椽民居），并支持自定义 `purlin_ratios` 与单调三次 Hermite 步架样条 + **C² 连续顺滑 `生起/冲出/翼角起翘`**，彻底告别折角与翘纸片；
  - **真 3D 几何凹凸瓦垄（`tile_mode="geometric_rib"`，根除平瓦深浅混贴伪造光影！）**：同一屋面大瓦面保持窑口材质统一，让**筒瓦物理高出板瓦 `+0.45` 格**，由真实方向光与 AO 自然雕刻瓦垄阴影；色彩对比严格限定在檐口/屋脊结构 `剪边`（`trim_border_width`）；
  - **严谨五层大木作屋面叠压（`rafter_structure=true`, `double_rafter=true`）**：自下而上依次构筑 **`① 槫/檩与撩檐枋（平行檐口）→ ② 檐椽（下层圆椽，1有1空带椽碗阴影）→ ③ 飞椽/飞子（上层方椽退台双层重椽 + 斜向老角梁/仔角梁）→ ④ 100% 连续不透明望板（杜绝屋面针孔漏风与室内仰视穿帮）→ ⑤ 3D 真瓦垄与 0.18 格活板门瓦当`**，并支持 `coffered_ceiling=false`（彻上露明造）或 `true`（井口天花）；
  - **规范奇数开间去重柱网（`ouranix_build_structure(kind="chinese_column_grid")`）**：内置 `clear_stale_columns=true` 迭代自动清场、抱厦共享轴线 `min_spacing` 防重柱碰撞、减柱造 `jianzhu_omit`、覆盆石柱础、角柱生起及贯通内外大梁/额枋；
  - **中式专项构造体检（`ouranix_inspect_region(mode="audit_chinese")`）**：一次只读扫描自动抓出 `ROOF_COLOR_NOISE_ZEBRA`（平瓦深浅斑马混贴）、`MISSING_WANGBAN_SHEATHING`（望板缺失）、`MISSING_EAVE_RAFTERS`（檐椽飞椽缺失）、`UNNATURAL_FEIYAN_CURVE`（曲率/折角异常与朝代举高比匹配）与 `MESSY_COLUMN_GRID`（挤柱重柱/偏轴杂柱/未删残柱），并同步附带气密漏风摘要！
- **🏛️ 墩台型大建筑宏观防误判 & 500 万方块巨构悬空审计扩容**：
  - `audit_macro` 升级 **Podium-Aware 上部立面探测**（同步采样全高与 `y >= 34%` 上部楼身），彻底消除鼓楼/城楼/台基宫殿因平滑砖石墩台被误报 `SHALLOW_MACRO_RELIEF` 的缺陷；
  - `audit_floating` 单次扫描上限由 150 万大幅扩容至 **5,000,000 方块**，原生支持 200 万+ 方块级人工巨作全量质检。
- **🗿 自定义 3D 头颅网页端显示与 `.ouranix` 存档自包含全链路修复**：
  - **OUR3 第 5 可选尾部内嵌头颅像素**：保存 `.ouranix` 时自动将世界引用的全部 `CustomHeadDef`（8×8 底壳 + 3D 凸起浮雕帽子层）内嵌进存档；即使清空 `library/custom_heads/` 或跨机拷贝，打开即自动回溯恢复（亦支持真实 Mojang `textures.minecraft.net/texture/<hash>` 皮肤解码）；
  - **Ouranix Studio WebGL2 无缓存原子图集热重载**：服务端全部图集接口强制 `Cache-Control: no-store, no-cache, must-revalidate`、`DirtyChunks` 随帧同步 `mods.atlas_version`、前端拆分 `loadedAtlasVersion` + 单调序号 `atlasLoadSeq` + Blob 无缓存原子切换 `uAtlas`/`uGridCols`，彻底根治刷新后头颅变白块或 `alpha=0` 隐身问题，并修复启动时仅加载持久化头颅漏刷 GPU 图集的隐患。
- **🎨 [严格按需启用 · Strictly Opt-In] AI 自绘材质包方块工作台（`ouranix_import_mod(action="paint_resource_pack")` · `src/resource_pack.rs`）**：
  - **严格按需红线**：默认严禁自动重绘原版贴图；**仅在用户明确指出/授权可以自绘材质包方块时**启用！
  - 支持批量或同名包**增量合并**绘制 `16×16 / 32×32 HD / 64×64` 像素矩阵、`faces: { top, side, bottom, front, all }` 多面贴图、`png_base64`/`png_path` 及多帧动画 `frames` + `.png.mcmeta`，自动映射衍生楼梯/半砖/墙至正宗 MC Java 贴图路径并附加无缝平铺（Tileable）材质微质感着色；
  - 自动打包为标准可导出 Minecraft Java 资源包 `.zip`（含跨版本 `pack.mcmeta` + 64×64 四宫格 `pack.png`），秒级热生效至 Ouranix Studio WebGL2 + GPU 渲染 + GLB/HTML，支持 `preview=true` 3D 预览与 Ouranix Studio 资源包面板 **`⬇` 一键下载 `.zip`**（传 `action="activate_resource_pack", filename=""` 随时一键恢复纯原版 16×）。

## v1.0.9 Pro 宏观/中观大建筑引擎（L0.5 地形约束与 18 手法山地接地 + 白模→中观 CGA 多翼建筑编译 + 天沟屋顶 + 曲线街区共享山墙 + 宏观审计与四尺度联动相机）
严格保持 **49 个原生 MCP 工具**，全面攻克“小建筑精细、大建筑扁平/排排站/缺层次”痛点（`src/macro_arch.rs`）：
- **🏔️ L0.5 地形约束集分析与山地 18 手法接地求解（`ouranix_survey_map` + `ouranix_build_structure(kind="site_grounding")`）**：
  - 建筑生成前先跑地形约束：`ouranix_survey_map` 默认附带 `site_constraints`（规划五级坡度 `<3% / 3–10% / 10–25% / 25–50% / 50–100%`、凹凸坡形、等高线朝向、汇水排水方向、可用台地清单与推荐山地接地策略）；
  - `site_grounding` 自动按真实坡度落差生成**收分台基（`plinth`/`tai`）、多级扶壁筑台（`terrace`/`cuo`）、通透拱券底商掉层（`drop_floor`/`diao_layer`）、斜撑吊脚架空（`stilts`/`jia`）或崖壁斜撑挑台（`cantilever`/`tiao`）**，彻底消灭坡地光板水泥墩！
- **🏛️ 中宏观 CGA 立面切分 + 多翼交汇天沟屋顶 + 白模→中观→精雕多体量组合（`ouranix_build_structure(kind="cga_facade" | "multi_wing_roof" | "macro_massing")`）**：
  - `macro_massing` 支持 **`phase="greybox" | "meso" | "detailed"`**：先出素色白模审剪影、第五立面与庭院负空间，确认神韵后一键编译自动接地 + 可通行室内楼板/旋梯 + 多翼互通大厅 + 统一屋顶；
  - `cga_facade` 原生强制 **Base-Shaft-Crown 垂直三段式**、随面阔等比放大的 **4~8 格大进深立面阴影**、**巨柱式复合束柱**、**`aba`/`abcba`/`focal_center` 节奏开间**与 6 大建筑拱券语汇，告别扁平蜂窝墙；
  - `multi_wing_roof` 对 L/T/U/十字/合院多翼建筑执行解析上包络 `max_i(roof_y_i(x,z))` 精确求解 **3D 天沟交线（零屋顶穿插）**，支持反宇起翘 `concave_eave` / `mansard` / `gambrel` / `ogee` / `convex_dome` / `straight` 与屋顶老虎窗。
- **🏘️ 曲线街区地块切分与共享山墙城市肌理（`ouranix_build_structure(kind="urban_parcel_fabric")`）**：
  - 沿真实曲线街道切分连续不规则地块，以 2×2 无破洞超采样生成**共享山墙（Party Wall）紧密咬合的连排街屋**、骑楼挑出、底层商铺遮雨棚、自然跨街窄巷/口袋庭院与单户独立坡地接地，彻底消除“玩具盒子排排站”。
- **🎨 大尺幅宏观绘画（`ouranix_replace_blocks(macro_painting=true)`）+ 大建筑专项审计（`audit_macro` / `text_audit`）+ 四尺度联动相机（`preset="multiscale"`）**：
  - 放宽 CIELAB 3D `fbm3` 噪点频率下限至 `0.03`，新增 `gradient_mode="macro_tripartite"`（`macro_painting=true` 默认 18 格级大笔触 + 垂直/烘培 AO/法线受光融合）；
  - `ouranix_inspect_region(mode="audit_macro")`（`>=32` 格建筑自动并入 `text_audit`）量化检测 **进深面阔比（`SHALLOW_MACRO_RELIEF`）、垂直三段式（`MISSING_TRIPARTITE_HIERARCHY`）、蜂窝重复周期（`MONOTONOUS_WALL_GRID`）、第五立面丰富度（`FLAT_FIFTH_FACADE`）、虚空间占比与 CIELAB 图底对比 ΔE**；
  - `ouranix_capture_camera(preset="multiscale")` 一次直出 2×2 **四尺度联动验收板（宏观远景剪影 + 俯视第五立面 + 中观立面进深 + 1.62m 人视贴脸）**，彻底消除远看像画、近看糊墙盲区！

## v1.0.8 Pro 立体分层 AI 自绘装饰头颅（严格按需·零预设）+ 全文明 306 套微结构树 + 一二三级树全链路强化 + 368 维双语向量引擎
- **🎨 AI 自绘 3D 立体分层自定义装饰头颅（严格按需启用 · 零硬编码预设 · `src/custom_heads.rs`）**：
  - 彻底摒弃平面塑料预设，全面采用 **双层 8×8 像素画（底壳 `faces` + 真实贪心合并凸起 3D 实体浮雕 `hat_faces` 微棱柱，带 1/32 格厚实侧壁倒角）** + **色相偏移顶光立体明暗 / 外层接触投影（Contact Drop-Shadow）/ 材质微颗粒**（`fur`/`wood`/`metal`/`ceramic`/`stone`/`glass`/`fabric`/`emissive`/`auto`）；
  - 支持直接导入外部 **64×64 标准 MC 皮肤 PNG** 及 **HeadDB / Mojang `texture_hash` / `texture_url` / `texture_value`**；导出 `.mca` / `.litematic` / `.schem` / `.mcfunction` 时自动剥离内部属性，输出 100% 纯原版方块与精确 `1.20.1 SkullOwner` / `1.21+ profile` NBT；
  - 严格遵守按需红线：常规建筑默认不调用头颅，仅在用户明确允许或要求时启用。
- **🏛️ 全文明二级微结构与构件树大扩充至 306 套（15 大主干 · 71 叶节点 · 零薄叶 · 100% 生存物理安全 · `assets/builtin_details_pack.json`）**：
  - 覆盖 5 基础大类 + **东亚古建（3 级目录：`east_asian_arch/chinese/{dougong,paifang_gates,garden_pavilions}` & `japanese/{torii_shrine,zen_garden,machiya_shop}`）**、**屋顶收口与飞檐转角（`roof_spires/`）**、**荒漠丝路与拜占庭（`desert_byzantine/`）**、**现代极简与城市市政（`modern_civic/`）**、**赛博朋克与科幻设施（`cyber_scifi/`）**、**奇幻精灵与秘术法阵（`fantasy_magic/`）**、**农林工坊/港口重工与攻城器械（`agriculture_craft/`）**、**地形衔接与崖壁过渡（`terrain_transitions/`）**、**马车/列车/帆船/飞艇载具（`transport_vehicles/`）**、**古典废墟与维京遗迹（`monuments_ruins/`）** 及细分室内套件（`royal_sacred`/`shop_display`/`lab_workshop`/`bedroom_living`/`stairs_circulation`）；
  - 内置 `include_str!` 二进制兜底 + 磁盘热覆盖、1..4 级目录树、`offset` 分页、旧叶兼容别名重定向、`copper:` 氧化铜换材家族、以及 **挂载面感知标本拼图相机**（贴墙自动配背墙正拍、吊装自动配天花板顶挂）。
- **🌳 一级方块视觉树（118 条精选 `block_affordances.json`）+ 三级持久化资产库目录树 + 368 维（96 语义概念轴）双语向量引擎**：
  - 一级树新增 `by_role/{wall_cladding,roof_tile,floor_paving,window_glazing}` 四大建筑主材分支、`accent_vivid` 四色子桶、`exclude_gravity`/`emissive_only`/`transparent_only` 过滤器，剔除 56 种不可建造技术/虫蚀方块并原生覆盖 MC 1.21.11 铜灯笼/置物架/铜傀儡雕像与 MC 26.3 新方块；
  - 三级持久化 `<root>/library/` 资产库支持多级 `tree_path` 目录树、双语标签 TOC、模糊路径纠偏与子树打包导出；
  - 向量引擎由 64 轴（336 维）扩至 **96 双语概念轴（368 维）** + 配方向量缓存 + Level-1/2/3 全链路外部 `custom_embeddings.json` 融合重排，保持精炼 **49 MCP 工具**不膨胀！

## v1.0.4 Pro 原版高还原 3D 精灵模型与 GPU 邻接连墙/栏杆/玻璃板渲染修复
- **🧪 原版打包精灵图方块全链路 3D 烘焙修复（`src/palette.rs` · Ouranix Studio WebGL2 + GPU/CPU + 标本拼图 + GLB/HTML 统一生效）**：
  - **酿造台（`brewing_stand`）**：彻底告别整块立方体精灵图贴图，现以真实 Mojang 3D 模型渲染（3 块圆石底座足 + 居中烈焰棒 + `0°/120°/-120°` 三向药水架臂，精确响应 `has_bottle_0/1/2` 显示空架或药水瓶）；
  - **全系列氧化/涂蜡避雷针 & 铜栏杆**：修复 MC 1.21.9+ `exposed_lightning_rod` / `weathered_lightning_rod` / `oxidized_lightning_rod`、`exposed_copper_bars` 及全部 `waxed_*` 涂蜡铜变体回退为立方体或石砖的问题；
  - **海晶灯/南瓜灯防误判 + 更多精致原版 3D 模型**：修复 `sea_lantern` / `jack_o_lantern` 误判为小灯笼的隐患，并补全 1~4 根聚簇蜡烛（`candle` / `*_candle`）、花盆（`flower_pot`）、潮涌核心（`conduit`）、重锤核心（`heavy_core`）、拉杆（`lever`）与铜火把/蜘蛛网/藤蔓/珊瑚等原版造型。
- **🧱 GPU WGSL 光追 4 向邻接连墙/栅栏/铁栏杆/玻璃板 + 多层石墙竖向无缝堆叠（`src/gpu.rs` + `src/mesher.rs` + `src/raycast.rs`）**：
  - 修复 GPU 离线截图（Standard / Vanilla / Cinematic / 60fps MP4）中石墙、木栅栏、铁/铜栏杆与玻璃板仅画孤立竖柱而不连接邻居的问题，现自动拉通连续铁窗格、玻璃窗片、上下双横栏木栅栏与 4 向连墙；
  - WebGL2、GPU 与 CPU 三端同步实现多层堆叠石墙原版 `tall` 满高无缝连接，消除水平 2px 缝隙。

## v1.0.3 Pro 纯文本与多模态双赢架构升级（建筑体检编译器 + ASCII 立体视图 + 模组视觉摘要）
- **🧪 统一建筑体检编译器（`ouranix_inspect_region(mode="text_audit")` · `src/text_vision.rs`）**：
  - 一次只读调用综合聚合浮空碎块、地基悬空缝（`FOUNDATION_GAP`）、断门/断床/悬空灯笼与挂饰/反装活板门/未衔接楼梯拐角、可通行楼梯碰头（`STAIR_HEADBUMP`）、4 向立面凹凸深度方差/开窗率/左右对称度（`FLAT_FACADE` / `BLIND_WALL` / `GLASS_BOX`）、`0.6×1.8` 室内可达性与暗区、以及 60/30/10 材质占比；
  - 输出 `0..100` 评分（`S/A/B/C/D`）与按优先级排序的精确 `[x, y, z]` 修复工单，既为纯文本模型提供代码编译器式自修闭环，也为多模态模型补齐肉眼易漏的微观结构质检。
- **📐 严格按需触发的纯文本 3D 视图（`ouranix_capture_camera(preset="ascii_views")`）**：
  - 零图片 Token 纯文本输出：14 项语义单字符图例 + 北/南/西/东 4 向正交 ASCII 立面图与并排 `0..9` 凹凸深度图 + 俯视高度图 + 关键楼层 XZ 平面切片；常规 PNG 截图零污染、保持 49 工具总数不膨胀。
- **🧩 模组方块紧凑视觉元数据（`ouranix_list_mod_blocks` · `src/mods.rs`）**：
  - 每条模组方块结果直接附带由实时贴图与 3D JSON 模型自动计算的 `hex`、CIELAB 明度 `luma`（`0..100`）、粗糙度 `roughness`、3D 尺寸 `bbox`、镂空率 `hollow_pct` 与单行 `visual` 摘要卡，多模态选材先筛再看图更省 Token，纯文本模型选模组块不再盲猜。

## v1.0.2 Pro 流体液面高度差、动态纹理动画帧、模组选材视觉预检与 MCP 异步出片升级
- **🌊 流体液面高度差网格与闭式解析光追（`src/palette.rs` + `src/mesher.rs` + `src/gpu.rs` + `src/raycast.rs`）**：
  - 流动水与岩浆按 `level=0..15` 自动执行正宗 Minecraft 四角加权平均液面高度计算（源方块 `8/9`、流向 `level=1..7` 平滑滑落至 `1/9`、瀑布或正上方同流体无缝锁定 `1.0`）；
  - Ouranix Studio WebGL2 实时网格输出精确 4 角倾斜顶面与梯形侧壁，GPU WGSL 与 CPU 光追采用闭式二次方程精确求解双线性斜坡液面与解析法线（电影模式下水面波纹与反射顺坡度自然倾斜，相邻不同 `level` 零内部接缝）。
- **🎞️ 动态纹理动画帧（`.png.mcmeta` `animation` · `src/anim_tex.rs`）**：
  - 完整解析自定义资源包 `.zip` 与模组 `.jar` 中的 `.png.mcmeta` 动画配置（`frametime`、`interpolate`、`width`/`height`、`frames` 帧序与单帧时长），并内置水/岩浆/海晶灯/海晶石/岩浆块等原版像素级动态帧；
  - **Ouranix Studio WebGL2 零卡顿局部刷新**：按 MC 20 TPS（50ms）节流节奏，仅对脏格子通过零拷贝 `gl.texSubImage2D` 局部更新（耗时 < 0.05 ms，帧率纹丝不动）；
  - **GPU 光追 60fps MP4 实时动态贴图**：通过 `wgpu::Queue::write_buffer` 仅更新脏格子扫描行（耗时 < 0.02 ms/帧），且单张截图支持 `anim_time` 采样任意时刻动画帧。
- **🔎 AI 模组/原版方块状态视觉预检（`preset="render_block_states"`）+ 透明底抠图（`transparent=true`）**：
  - 一次传入 1~32 个原版或模组方块状态（支持自定义 3D JSON 模型与越界家具自动扩框防裁切），以 2×2 RGSS 抗锯齿渲染为纯透明底 256×256 PNG 与标号标本拼图板（Contact Sheet），未加载/拼错 ID 自动标为紫黑 `MISSING` 方块；
  - GPU 与 CPU 渲染管线同步支持 `transparent=true` 直出 Alpha=0 透明背景建筑立绘 PNG。
- **🎬 MCP 异步电影级视频渲染（`async_job=true` + `preset="studio_status"`）**：
  - 复用服务端共享 `studio_jobs` 队列，MCP 调用 `studio_orbit` / `studio_timelapse` / `studio_keyframe` 秒返 `job_id` 并可实时轮询进度与最终 `.mp4` 路径，彻底消除 1080p/4K 60fps 长视频 MCP 超时。

## v1.0.1 Pro 渲染精度修复与八大风格专精 Skill 生态升级
- **🎭 离线 GPU/CPU 渲染器展示实体（Display Entities）全链路修复**（`src/palette.rs` + `src/raycast.rs`）：
  - **真实方块 RGB 与半透明查表**：修复 `block_display` 在未预置体素时回退亮黄的渲染偏差，现直接查询全量原版 + 模组图集真实色值与透明度；
  - **清晰 5×7 像素字体光栅化**：修复 `text_display` 在离线截图中显示为黑色虚点占位框的问题，支持清晰可读字符渲染与背景透明度控制；
  - **3D 体素视线遮挡检测**：新增相机至展示实体的快速体素遮挡判定，建筑背面的展示实体不再穿透前景墙体。
- **🎨 `ouranix_architect_color` 高级油画审美重塑 + 8 套独立可装配建筑风格专精 Skill**：
  - 全面确立「60/30/10 低饱和高级灰/莫兰迪明度梯度 + 遮罩保结构线 + 高羽化羽染 + 受光分层画意树冠 + 克制雕塑展示实体」色彩美学；
  - 独立发布 8 套与通用版彻底解耦、可按需单独安装的风格专精 Skill（中式古建与东方园林、日式和风、中世纪欧式与哥特、奇幻精灵与童话有机、赛博朋克与科幻巨构、现代极简与野兽派、蒸汽朋克与维多利亚工业、荒漠丝路与拜占庭）。

## v1.0.0 Pro 里程碑正式版重磅升级：CIELAB 感知色号渐变与烘培 AO 涂装 + Axiom 级笔刷遮罩与 3D 平滑/融化 + 3D 展示实体微雕工坊 + 选区设计方案分支与视口分屏对比 + 2 列紧凑工具台
- **🎨 感知色空间「CIELAB Hex 色号渐变引擎 & 自动调色盘求解器」（`src/color_gradient.rs` · Ouranix Studio + MCP 双端同步）**：
  - 直接从当前实时贴图图集（自动适配热切换的 32×/64× 自定义 HD 资源包与已导入模组 `.jar` 方块！）逐像素计算真实 **CIELAB (`L*, a*, b*`) 感知色值** 与纹理亮度粗糙度；
  - 输入 2~6 个 Hex 色号（如 `#2E294E → #B44C32 → #F4D6A0`）或用吸管直接点选 3D 场景中的起止方块，自动求解最丝滑的 N 阶方块渐变色带（支持过滤完整方块、排除落沙/混凝土粉、限制纹理粗糙度、切换侧面/顶面贴图、零色彩偏见与零禁色）；
  - **一键绘画式立面渐变 & 烘培光影涂装**：支持 `vertical`（垂直高度）、`radial`（径向扩散）、`directional_light`（3×3×3 真实法线受光）与 **`baked_ao`（角落/檐底烘培 AO 阴影 + 屋脊提亮）** 四大模式，叠加 3D `fbm3` 油画笔触羽化，让建筑在纯原版 MC 着色器下自带油画明暗；同时无缝融入 MCP 工具 `ouranix_replace_blocks`（保持精炼 49 工具！）。
- **🧱 Axiom 级「多条件高级笔刷遮罩（Masking）+ 3D 体素平滑/融化雕刻笔刷」（`src/sculpt_tools.rs`）**：
  - 全笔刷与区域渐变均支持多条件遮罩组合：**仅空气暴露表皮**、**表面朝向过滤（全部 / 仅朝上 / 仅侧面墙崖 / 仅朝下底面）**、**白名单（仅刷指定方块/通配符）**、**黑名单（排除指定方块防误伤）**、**Y 高度区间** 与 **本地 3×3×3 坡度角（`0°~180°`）过滤**；
  - 新增 **`🫧 平滑（Smooth / Relax）`** 与 **`🫠 融化（Melt / Slump）`** 3D 雕刻笔刷：多轮 3×3×3 高斯松弛把锯齿悬崖、穹顶或雕塑曲面一刷磨顺滑，并内置 **90° 建筑直角硬边与立角保护算法**（自动保护规整墙体/棱角不被误削），全程纳入 `Ctrl+Z` 原子撤销。
- **🎭 Ouranix Studio 3D「展示实体（Display Entity）实时微雕工坊」（`src/variants.rs` + `#displayDock`）**：
  - 在 3D 视口直接点击放置、点击选中任意 `block_display` / `item_display` / `text_display`（带高亮选中线框），实时可视化调节 **亚格坐标（`0.05` 格步进）**、**非均匀 3D 缩放**、**欧拉角旋转（含 `0°/15°/22.5°/30°/45°/90°` 快捷吸附）**、满亮度发光、Billboard 朝向与分组 Tag；
  - 一键 **复制 / X 镜像 / Z 镜像 / 4 向旋转阵列**，支持打包导出/导入可复用微雕饰件 `.json`（无损随 `.mca` 与 `.litematic` 导出），并内置 **一键生成版本精确 `.mcfunction` 命令生成器**（支持全部展示实体、**隐形固定展示框 `{Invisible:1b,Fixed:1b}`** 与 **隐形定姿微缩盔甲架 `{Invisible:1b,Small:1b,Pose:{...}}`**）。
- **🔀 选区「设计方案分支（Variants）+ 视口交互分屏对比」（`src/variants.rs` + `#variantDock` + `#variantCompareOverlay`）**：
  - 对同一建筑或局部选区保存多个轻量增量快照（如 `方案 A · 蓝灰渐变顶` vs `方案 B · 赤陶金脊顶`，同步保存方块、方块实体与展示实体），一键无损切换（切换操作本身也可 `Ctrl+Z` 撤销！）与敲定落盘；
  - 内置 **全视口交互式分屏拉杆对比**：自动同机位对齐方案 A 与方案 B，左右拖动中央发光拉杆 60fps 像素级比对配色与造型（支持自由旋转新机位后一键「🔄 同步视角」及一键采用左 A / 右 B）。
- **✨ 左侧 2 列紧凑工坊工具台（8×2 对称宫格）**：
  - 左侧工具栏升级为经典 Photoshop / Blender 风格 2 列 8×2 紧凑布局，高度减半、顶部与底部留白充裕，全部 16 项专业功能零拥挤、零遮挡。

## v0.13.1 Pro 建筑内核与渲染重磅升级：原版 MC 着色器 + 1.62 第一人称漫步与室内结构 + 调试棒/截面放样/激光测距 + 通用参数化建筑几何 + 锁链吊灯完整 3D 模型 + 双版官方 Skill
- **🧊 原版 Minecraft 着色器渲染（无光影模式 · Ouranix Studio WebGL2 & GPU/CPU 渲染工坊同步支持）**：
  - 顶部时间胶囊一键切换 **`🧊 原版`**，渲染工坊与 `ouranix_capture_camera` 新增 **`quality="vanilla"`**：严格遵循原版六向漫反射明暗表（`+Y=1.00 / ±Z=0.80 / ±X=0.60 / -Y=0.50`）+ 平滑顶点 AO + 经典 `#78A7FF` 原版蓝天与高空方块云，无光影偏色与阴影遮挡，精准审视真实方块色阶与混色渐变。
- **🚶 真实 1.62 格第一人称玩家漫步验收（快捷键 `F`）+ 通用室内结构求解器（`src/arch_geom.rs`）**：
  - 真实史蒂夫碰撞箱（`0.6×1.8`、眼高 `+1.62`、`0.56` 格台阶自动攀爬、重力/跳跃/疾跑/下蹲、120fps 局部网格零延迟碰撞），实时显示脚底坐标与 **层高 / `⚠️ 碰头预警`**；
  - `interior_structure` / `interior_staircase` / `roof_truss` 自动沿既有封闭墙体识别室内轮廓，生成不穿墙楼板、承重柱网、经 `0.6×1.8` 步行可达性校验的旋转/双跑折返/直跑楼梯，以及贴合任意坡屋顶内壁的暴露桁架与檩条。
- **🔧 精雕三件套：3D 调试棒 + 自定义截面沿 3D 曲线放样 + 3D 激光测距尺**：
  - **🔧 3D 调试棒**：左键点任意楼梯/半砖/活板门/栅栏/石墙/原木/铁铜锁链/灯笼/篝火实时循环切换方块状态（支持 `Ctrl+Z` 原子撤销与「🔒 锁定此朝向连续刷」）；
  - **〰️ 自定义截面沿曲线放样（`loft_bounds`）**：框选任意手雕城墙/拱廊/桥面截面，在 3D 视口点 2~12 个控制点沿切线无破洞密采放样并自动对齐朝向；
  - **📏 3D 激光测距尺**：点击两点实时绘制激光束与 X/Y/Z 分轴投影，显示 `ΔX/ΔY/ΔZ`、含端点跨度、欧氏/水平距离、**中点与奇偶对称中轴校验**及坡度比。
- **🏛️ 通用参数化建筑几何 & 斜向无破洞体素化升级（风格无关、全自定义材质）**：
  - `parametric_roof`：矩形/多边形(3~16边)/椭圆/十字平面 + 双坡/四坡/歇山半庑殿/攒尖/拱筒/孟莎 + 内凹举折/直线/外凸/Ogee/洋葱剖面 + 角部起翘 + 自动按局部坡度求解楼梯/半砖与转角衔接；
  - `parametric_vault`：半圆/尖券/椭圆/抛物线/马蹄/反曲拱券 × 筒形/十字/肋架/扇形拱顶、平滑或多边形穹顶（含天窗）与径向玫瑰窗花格；
  - `ouranix_build_rotated` 升级为 **2×2×2 子体素超采样 + 6 邻域对角针孔封闭 + 坡面半砖抗锯齿**，新增完整带窗斜向殿堂 `pitched_hall` 及任意选区无破洞斜转 `rotate_bounds`。
- **⛓️ 锁链、悬吊灯笼、铜灯、末地烛与避雷针完整 Mojang 3D 渲染修复**：
  - 为铁链/铜链（X/Y/Z 三轴）、立式与悬吊灯笼/灵魂灯笼/铜灯笼、末地烛与避雷针内置 Mojang 精灵图精确 UV 3D 烘焙模型与不透明 Alpha Cutout 渲染通道，浏览器视口、GPU 光追、HTML 展厅与 GLB 360° 无残缺、无透明穿帮。
- **🎨 双版本官方建筑 Skill 分流发布**：
  - **`ouranix_architect_color`**：色彩流/艺术创意版（纯按色号/明度/色相选材混色渐变、零色彩禁令、反重力浮空彩色树叶草花与神秘按钮微雕、主动启用展示实体与隐形展示框/盔甲架微雕）；
  - **`ouranix_architect_survival`**：生存写实版（专注落地结构、生存 BOM 潜影盒与乐高逐层建造说明书、严格按需启用展示实体）。

## v0.13.0 Pro 视觉与建造体验重磅升级：MC 资源包 `.zip` 热换材质 + WebGL2 实时 3D 剖切面 + 乐高式离线逐层建造说明书 `.html`
- **🧶 拖入任意 MC 资源包（`.zip`）全链路热换材质（`src/resource_pack.rs`）**：
  - 支持直接拖入 Faithful 32× / Mizuno's 16 Craft / Conquest / Patrix / 国风古建等任意标准 Minecraft Java 资源包 `.zip`（自动识别单层套壳目录、旧版 1.12 `blocks/` 别名、动态条带首帧裁切与 `colormap/grass.png` / `foliage.png` 草叶染色）；
  - 自适应高清分辨率（`16× / 32× / 64× HD`），免重启同时热更新至 **Ouranix Studio WebGL2 3D 视口**、**RTX/Metal GPU 电影级渲染工坊**、**`.glb` 3D 模型** 与 **单文件离线 3D 展厅 / 逐层说明书 `.html`**；持久化保存至 `<root>/resourcepacks/`，支持多包切换与一键恢复原版 16×。
- **✂️ Ouranix Studio WebGL2 实时 3D 剖切面（`X / Y / Z` 室内透视）**：
  - 左侧工具导轨新增「✂️ 实时 3D 剖切面」控制坞：支持 `Y` 高度主滑块 + `−1层 / +1层` 步进微调及 `X / Z` 纵切滑块，120fps 零重网格实时切开屋顶和楼层（自带 CAD 切口高光描边、双面内墙实感与 `2048×2048` 太阳阴影同步裁剪）。
- **🧱 单文件离线「乐高式逐层建造说明书（`.html`）」（`src/export_blueprint_html.rs`）**：
  - 顶栏 `⬇ 导出 ▾ → 🧱 导出乐高式逐层建造说明书 (.html)` 或 `ouranix_export_world(format="blueprint_html")` 一键导出；
  - 零外链双击 `file:///` 离线直开（PC / 手机 / iPad 均适配）：逐层滑块与 `←/→` 键盘翻层、`👻 叠显下层` 半透明对齐投影、`📐 5 格坐标标尺`、`🧭 楼梯/门/原木朝向箭头`、悬停精确坐标与朝向检测、右侧「本层材料清单」（点击画布金色高亮落点 + 本地持久化复选框打卡）与「全建筑总 BOM」；同步优化全部深色下拉列表对比度。

## v0.12.0 Pro 创作工坊重磅升级：极简左侧工具轨 UI + 2D 草图画板与真实高度图 + 高频手修四件套 + 单文件离线 3D 展厅 HTML + 动态天气反射 + 竖屏字幕与 BGM 混音
- **✨ Ouranix Studio 极简工作区重排（Figma / Blender 风格）**：
  - 顶栏精简为三段式（品牌与版本 / 光影昼夜胶囊 / `🎬 渲染工坊 · 💾 保存 · ⬇ 导出 ▾`），高频工具统一收纳至左侧 48px 悬浮竖排图标导轨（`漫游 / 手修 / 标点 / 2D画板与高度图 / 地图画 / 资产库 / 模组 / 导入 / 地图`），全工作区面板互斥联动，零按钮堆叠。
- **🗺️ 2D 平面色块草图画板 + 真实灰度高度图 PNG → 3D 地形（`src/plan_terrain.rs`）**：
  - 内置 `64×64` 六区规划画板（红=主殿、灰=城墙、蓝=河道、绿=林地、黄=广场道路、橙=民居街区），可按 `1×~4×`（最高 `256×256` 格）一键落成 3D 建筑体块白模并自动为每个分区插入 AI `SpatialAnnotation` 坐标标点，彻底杜绝 AI 布局跑偏；
  - 支持直接导入 WorldPainter / 真实地理 DEM 灰度高度图（PNG/JPG/WebP），16-bit 双线性重采样并一键叠加 **GPU 水力侵蚀**、坡度岩层映射、4×4 群系与森林植被撒点。
- **🖌️ Axiom-Lite 高频手修四件套（`src/sculpt_tools.rs`）**：
  - **对称轴镜像与旋转雕刻**：`X / Z / XZ` 镜像与 `4× / 8×` 旋转对称（支持点选任意 3D 中心点并显示三维轴线参考线，自动镜像/旋转楼梯半砖朝向）；
  - **多材质混色做旧笔刷（`paint`）**：石砖/深板岩/暖木/砂岩 3D 噪声按权重刷旧，完整保留楼梯/半砖/墙体朝向状态；
  - **自然有机植被笔刷（`overgrowth`）**：一键刷出苔藓花草、自然积雪或悬垂藤蔓与发光浆果；
  - **3D 选区变换与阵列堆叠（`/api/selection/transform`）**：在 3D 视口框选 A/B 两点，一键移动、复制、沿轴阵列堆叠 `×N`、顺转 90°、X/Z 镜像或清空，全程纳入 `Ctrl+Z` 原子撤销。
- **🌐 单文件离线交互 3D 展厅导出（`.html` · `src/export_html.rs`）**：
  - 一键导出零外链单个 `.html` 文件（内置 gzip 压缩 `.glb` + 纯 WebGL2 交互引擎 + 昼夜 4 时段切换 + `Built with Ouranix Pro` 铭牌），发给甲方或粉丝无需装游戏或 Blender，本地 `file:///` 双击即可 360° 丝滑观赏。
- **🎬 渲染工坊 Pro Ultimate（动态天气反射 + 阶段字幕 + 本地 BGM 混音 + 9:16 竖屏）**：
  - **动态天气与物理材质反射**：`rain`（露天朝上方块湿润压暗与光线追踪镜面水洼倒影 + 视差斜落细雨丝，室内自动保持干燥）、`snow`（屋顶地表冷白积霜 + 柔焦飘雪）、`fireflies`（ACES 前真 HDR 暖金夏夜萤火虫）；
  - **一键出短视频**：延时成片自动按 `TxRecord` 步骤名烧录电影描边中文阶段字幕（`.ass`），支持上传本地 `.mp3/.wav/.m4a/.ogg` 由 `ffmpeg` 自动循环并淡入淡出混音，新增 `1080×1920` / `720×1280` 9:16 竖屏机位预设，导出直发抖音/小红书/B站。

## v0.11.0 Pro 旗舰升级：电影级 GPU 渲染工坊 Pro Max + MC 26.3 / Litematica v7 + GLB 3D 导出 + 生存 BOM + 3D 手修笔刷 + 游戏内自动生长数据包
- **🎬 电影级 GPU 渲染工坊 Pro Max（`src/gpu.rs` + `src/studio_render.rs` + Ouranix Studio「🎬 渲染工坊」）**：
  - **全套物理电影级光追管线**：体积雾与丁达尔太阳光束（Henyey-Greenstein 散射 + 虚空边界平滑淡出）、4-Sample Vogel 圆盘软阴影、动态水面波纹与光线追踪倒影 + Beer-Lambert 透光水色、4 射线室内暖光全局漫反射（GI）+ 点光源遮挡、2×2 RGSS 超采样抗锯齿（SSAA）、**16× 物理薄透镜景深（Bokeh DOF / 移轴微缩）**、**ACES 前真线性 HDR 多级辉光（True HDR Bloom，Ward RGBE 零额外显存）** 与 ACES Filmic 色调映射；
  - **一键出片四大模式（硬件 `h264_nvenc` / `h264_videotoolbox` / `libx264`）**：**4K (`3840×2160`) 海报 PNG**、**60fps 360° 环绕运镜 MP4**（支持全昼夜太阳光影循环 `sweep`）、**60fps 建筑生长延时 MP4**（直接回放 `TxRecord` 事务栈从无到有生长成片！）以及 **Catmull-Rom 关键帧自由曲线穿梭运镜 MP4**（在 3D 视口飞到机位一键录制关键帧），支持可定制暗色磨砂玻璃 **电影角标水印**。
- **🧩 完整适配 Minecraft Java `26.3`（`DataVersion 5023`）与 Litematica `v7`**：
  - 完整支持 MC 26.3 新存档目录规范（`dimensions/minecraft/overworld/{region,entities}`、`data/minecraft/{game_rules,world_gen_settings}.dat`、`pack_format=121`）与 26.3 原版新方块（杨木全套、16 色羊毛/混凝土楼梯半砖等）跨版本自动替代；
  - 原生支持 **Litematica `v7`** 双向无损读写（MC 26.3 / 1.21+ 默认导出 v7，1.20.1 自动 v6，支持按需覆盖）。
- **🧊 单文件 `.glb`（glTF 2.0）3D 网格导出 + 📋 生存材料总账（BOM & 潜影盒计算器）**：
  - 零依赖导出单文件 `.glb`（自动居中落底、内嵌原版+模组像素贴图、`NEAREST` 锐利采样、拆分为不透明/半透明水玻璃/自发光灯笼三套 PBR 材质），拖入 **Blender / UE5 / Cinema 4D / Sketchfab** 即刻出图；
  - **生存材料总账 BOM**：合并朝向与墙挂变体，精确折算双层半砖（`2×`）、门/床/高草（`1×`）与盆栽，一键统计**总数 / 组数（64）/ 潜影盒数（1,728）**并导出 Markdown (`.md`) / Excel (`.csv`)。
- **✏ Ouranix Studio 3D 视口交互式手修笔刷**：
  - 不花 AI Token 即可直接在网页 3D 视口精修最后 5% 细节：单块放置/拆除、球形/立方雕刻（`R=1..8`）、**连通面一键换材**（同类楼梯/半砖/原木自动保留原有朝向与半砖状态！）、`Alt+左键` 吸管取块与全量原版/模组方块实时检索，全部写入 `TxRecord` 原子 Undo 栈并同步进入生长延时视频！
- **⚡ 一键导出游戏内自动生长动画数据包（`.mcfunction` `.zip`）**：
  - 纯原版兼容 `1.20.1`（`functions/`）与 `1.21.1 / 1.21.11 / 26.3`（`function/`），内置 X 轴 RLE `/fill` 压缩与 `O(log N)` 二叉树调度器；丢进 `datapacks/` 输入 `/function ouranix:build_start` 即可在游戏内配光影 + ReplayMod 实拍逐帧生长动画（含 `build_pause` / `build_stop` / `build_instant` 与进度条/音效）。

## v0.10.1 模组方块高还原 3D 模型渲染引擎 + 全生态 MCP 多客户端通用兼容（Ouranix Studio WebGL2 + GPU/CPU 光追全一致）
- **全生态 MCP 通用接入（三大传输协议全支持，不绑定单一客户端）**：
  - 原生并行提供 **Streamable HTTP (`http://127.0.0.1:7860/mcp`)**、**Legacy SSE (`http://127.0.0.1:7860/sse` + `/messages`)** 与 **Stdio Bridge (`ouranix mcp-stdio --port 7860`)** 三套标准传输；
  - 自动协商 MCP 协议版本（`2024-11-05` / `2025-03-26` / `2025-06-18` / `2025-11-25`），支持 JSON-RPC 批处理数组、`Mcp-Session-Id` / `MCP-Protocol-Version` 响应头、完整 CORS 暴露头、`GET /mcp` SSE 保活与发现、`resources/list` / `prompts/list` / `ping` 标准探测，并修复 `mcp-stdio` 大包分块传输解码与 `Content-Length` 帧兼容；
  - 全面平等适配 **Claude Code、OpenAI Codex CLI、Cursor、Windsurf、Gemini CLI、OpenCode、VS Code Copilot、Cline / Roo Code / Kilo Code、Cherry Studio、Claude Desktop、Zed、Trae、Continue、Antigravity** 等主流 CLI / IDE / Agent Harness，内置 `ouranix setup <client>`、`configs/` 模板库与 Ouranix Studio 左下角一键复制器。
- **完整 Minecraft JSON 模型解析与按需烘焙（`src/mod_models.rs`）**：
  - 完整解析模组 `.jar` 中的 `blockstates/*.json`（`variants` 精准属性打分匹配 + `multipart` `AND`/`OR`/管道多值条件拼装 + `x`/`y` 顺时针旋转与 `uvlock`）与 `models/*.json`（最长 12 层 `parent` 继承、Forge/NeoForge `composite` 子模型与 30+ 常见原版父模板自动合成）；
  - 支持多盒体家具/饰件、`elements[].rotation` 任意角度斜坡（`22.5°`/`45°` 屋檐、斜靠背与 `rescale: true`）、6 面独立贴图、局部 `[u0,v0,u1,v1]` 裁剪/翻转/纹理旋转、`cullface` 与 `tintindex` 群系染色；纯均匀满格模组砖继续走 Pass 1 贪婪合并，大世界零性能回退。
- **高分 UV 拼图自动裁切 & 镂空材质纠偏**：
  - 扩展解析 `assets/<ns>/textures/` 下 `models/`、`furniture/`、`decor/`、`entity/` 等自定义子目录贴图与 `.png.mcmeta` 动画标记；对 `>=32px` 高分 UV 拼图的局部子面自动去重裁切为独立高清 `16×16` tile；精准区分镂空不透明（栏杆/灯笼框/雕花窗）与真半透明（玻璃/冰/水），且导入/卸载模组时 Ouranix Studio 免刷新自动增量重网格热更新。
- **Ouranix Studio 高精度 `OCH2` + GPU/CPU 双端光追 OBB 同步渲染**：
  - `OCH2` 网格升级为 **`1/32` 格（0.5 MC 像素）几何精度 + `-2` 格负悬挑余量 + `1/1024` 高精度 UV**，挑檐/斜屋顶/细家具无裁切无锯齿；
  - `wgpu` GPU (`RAYCAST_WGSL`) 与 CPU 光追同步接入旋转 OBB 求交、镂空穿透双面检测（透过镂空框架直见内部实体）、斜坡连续法线光照与自定义阴影投射，人眼在网页看到与 AI 拍照完全一致。
- **3D 室内拓扑体检 & 自动硬件光追室内摄影闭环（`src/interior.rs`，保持 49 MCP 工具零膨胀）**：
  - **`ouranix_inspect_region(mode="audit_interior")`**：纯 Rust 确定性 3D 室内房间自动发现（支持多楼层、无门拱洞与原版/模组家具）+ 真实 MC `0.6×1.8` 玩家行走 BFS（自动跨门、走楼梯/半砖、爬梯子/脚手架、识别栅栏/玻璃板阻挡），一键抓齐封死不可达房间、断梯上层、堵门/门外悬崖、高空筒塔身、缺光源暗室、空壳无家具、屋顶漏天缝与单色盒；
  - **`ouranix_capture_camera(preset="interior_rooms")` & `preset="underside"`**：免手算机位，自动从每个房间最开阔的无遮挡对角广角机位实拍全屋室内联系板（默认暖暮色照亮室内灯笼）或单房 `room_index` 360° N/E/S/W 四向全景；`preset="underside"` 自动剥离地面层正交向上仰拍，直验飞檐、斗拱、悬挑板底与顶棚漏缝。

## v0.10.0 持久化 3D 结构资产库工坊 + 原存档原地写回 + 全状态撤销与自动防崩备份（Windows & macOS）
- **持久化 3D 结构资产库工坊（`<root>/library/` · 完整工坊版，保持 49 MCP 工具零膨胀）**：
  - **开放无损三件套存储**：每个资产保存为标准 `.litematic`（完整保留方块、方块实体与 Display Entities）+ `.meta.json`（分类、标签、尺寸、锚点 `anchor`、正面朝向、依赖模组、主材摘要与模块化对接端口 `sockets`）+ 内置光追自动渲染的 `256×256` 等距缩略图 `.png`。
  - **AI 复用全流程升级（`ouranix_template`）**：支持 `save`（选区一键入库）、`import_file`（单文件/整文件夹/压缩包批量入库）、`search`（按标签/尺寸/纯原版/接口过滤）、`preview`（返回带 `#1~#9` 编号的 2×2/3×3 **视觉选型图鉴 Contact Sheet PNG**）、`paste`（**一键材质换肤 `palette_remap`**：支持单方块或 `wood:oak -> spruce` / `stone:*` / `color:*` 家族整套换肤 + 镜像朝向翻转 + 坡地自动地基 `foundation_block` + 跨版本自动替代）、`snap`（**模块化 Socket 接口自动对齐旋转拼接**，无缝串联城墙/道路/拱廊）、`scatter`（**多变体泊松盘自然散布**，按最小间距/随机旋转镜像/坡度/群系过滤种林摆街景）以及 `export_pack` / `import_pack`（便携 `.zip` 主题资产包分享）。
  - **Ouranix Studio 3D 视口「📦 资产库」工坊面板**：缩略图卡片网格浏览、标点框选一键「📦 存为资产」、拖入投影或 `.zip` 资产包直接入库，点击「🎯 摆放」进入 **实时 3D 虚影悬停点击放置模式**（`R` 键 90° 旋转、`M` 键镜像、左键落地、`Esc` 退出，全程 `Ctrl+Z` 一键撤销）。
- **真实存档「原地非破坏性增量写回」（In-Place Anvil Patching）**：
  - `ouranix_export_world` 与 `/api/export` 新增 `patch_world_dir`（默认开启 `backup=true` 自动备份受影响 `r.*.mca` 至 `.ouranix_backup_<ts>/`）：自动识别目标存档 `level.dat` 的 MC 版本，仅覆写有改动的区块与对应实体区块，**100% 比特级保留原存档 `level.dat`、周边自然地形、下界/末地维度、玩家数据与数据包**。
- **全状态原子 Undo/Redo（补齐 Display Entities & Biomes）**：
  - 展示实体的放置/清理/资产粘贴与生物群系绘制全面纳入原子事务栈，撤销/重做即时同步 Ouranix Studio 3D 视口与群系染色。
- **原子落盘 + `.bak` 回滚备份 + 后台空闲自动保存**：
  - `projects/` 与 `library/` 全部采用 `.tmp` + `sync_all` + 原子替换写入，`save_workflow` 自动留存上一版 `.bak`（主文件损坏时自动无感回滚恢复）；服务端后台每 30 秒巡检空闲 ≥15 秒的未保存改动，自动写入防崩恢复快照 `.autosave.ouranix`（手动保存后自动清理）。

## v0.9.2 核心稳定性与无损读写修复（Windows & macOS）
- **大事务无损回滚与方块实体 Undo/Redo**：修复 `BlockDeltas` 超过 160,000 格自动升级为 `CompressedSnapshots` 时丢失早期块前序快照的隐患；`ouranix_set_block_entity` 及挖空带 NBT 方块全面纳入原子事务，撤销/重做完整还原告示牌、旗帜与容器数据。
- **多版本项目加载与方块标准化纠偏**：修复 `.ouranix` (`OUR3`) 加载时先按 `1.21.11` 规范化再读取 `mc_version` 导致 `1.20.1` / `1.21.1` 方块状态漂移的问题；修复带命名空间 `minecraft:grass`（误转为 `grass_block`）与 `minecraft:snow`（误转为 `snow_block`）的别名遮蔽问题，同时增加调色板 `u16` 上限保护与卸载模组后贴图索引安全复位。
- **GPU 光追亚体素编码扩容（8-bit `shape_id`）**：将 `GpuBlockVis.tile_b_shape` 形状位宽从 5-bit（`0..=31` 已满）无损扩展至 8-bit（`0..=255`），保留全部楼梯/活板门/门/告示牌属性位，WGSL 与 Rust 端完全对齐，彻底消除后续新亚体素碰撞风险。
- **三格式无损实体与群系导入 + NBT 安全加固**：`.mca` / `.litematic` / `.schem` 导入现完整保留**生物群系（`.mca` 4×4 sections）**、**方块实体（告示牌/旗帜/书架/木桶箱子）** 与 **Display Entities（`entities/r.*.mca`、`.litematic`、`Sponge .schem`）**，同步推送 Ouranix Studio 实时视图更新，并在 NBT 解析器加入递归深度上限与溢出边界校验。
- **工程与版本单一真源**：Rust 二进制（`ouranix`）版本号统一由 `Cargo.toml` (`env!("CARGO_PKG_VERSION")`) 注入，移除死代码与图集提取脚本硬编码路径。

## v0.9.1 通用模组方块连接自动更新 + 多版本适配 + 三系列模组 + 按需展示实体（Windows & macOS）
- **原版微型建筑精雕引擎升级（ASCII 分层蓝图 + 2×2 四视图拼图 + 真实光影相机 + Y 轴渐变做旧 + `audit_micro`）**：
  - **2D 水平 + 垂直立面 ASCII 蓝图矩阵**（`ouranix_set_blocks` 支持 `origin` + `legend` + `layers` + **`plane="xz" | "xy" | "zy"`**）：既可水平分层画室内平面，也可**自上而下竖画前/后/左/右立面与多层凹凸景深**，空格对齐自动忽略、`.` 跳过、`_` 挖空气，零脑内转置错位；
  - **13 类高频原版亚体素微件真实几何渲染**：横向/纵向锁链（`iron_chain[axis=x|y|z]`）、6 向末地烛/避雷针、熄灭营火木架（`campfire[lit=false]` 不发光）、花盆/盆栽（`flower_pot`/`potted_*`）、铁砧、砂轮、漏斗、14/16 箱子、讲台、炼药锅、钟、墙火把与悬挂告示牌；
  - **写实级体素相机渲染（透视 + 真·正交 `projection="ortho"`，GPU WGSL & CPU 全一致）**：新增原版群系草地/树叶真绿染色、平滑体素角落环境光遮蔽（Voxel Corner AO）与最多 64 盏局部暖/冷光源照亮（灯笼/火把/营火/蜡烛/蛙明灯暖琥珀光，灵魂灯/海晶灯冷青光，带墙体遮挡判断与黄昏/夜晚增强）；
  - **单图 + 多视角无盲区识图 v2（抗水印分割、建筑结构解析、光影去偏配材、自动机位拟合、3D 坐标级修复雷达、百图自动精选与彩色 3D 外壳，保持 `49` 工具零膨胀）**：
    - `preset="turnaround"` / `"closeups"` / **`"ortho_elevations"`**：一键输出 2×2 四联手办+自动剖面、38° 近景细部四联特写与 **零透视畸变四向真正交立面图**；
    - `preset="analyze_ref"`（单图深度解构）：抗水印/抗云海前景分割 + `A1–C3` 标尺 + 前景聚焦 `2×2` 切片 + **`ref_view="edges"` Sobel 线稿** + **`ref_view="salient_crops"` Top-4 显著细节自动特写** + **`architectural_structure`（对称轴/开间数/层高 Y 基准表/屋顶坡度→MC 阶梯比）** + **`lighting_profile` & `albedo_debiased_palette`（光影去偏受光/阴影双套原版配材）** + **`depth_layers` 单图 2.5D 景深退进规划**；
    - `preset="analyze_multiview"` + **`preset="visual_hull"`**（支持 2–240+ 图目录 `image_dir` & `auto_curate=true`）：自动拉普拉斯清晰度过滤模糊帧 + 64 位 dHash 去重 + 视角分类精选至最多 12 联总控板与融合去偏配表；`visual_hull` 支持 **`colorize_hull=true`** 反投真实原版配色 3D 外壳参考笼；
    - `compare_image` + **`preset="multiview_diff"`** + **`auto_match_camera=true`** + **`diff_mode="edge_overlay" | "semantic" | "semantic_edges"`**：自动拟合机位 `(yaw/pitch/dist/fov)` 与参考图时段光照（`time_of_day="auto"`），叠加 **青=漏建 / 洋红=多余 / 琥珀=色差** 三通道语义热图与 Sobel 线稿，并通过光线追踪 Z-Buffer 反投影直接输出 **3D 世界坐标修复框 `fix_boxes_world`**、对齐轮廓 IoU 与 `worst_cells` 原版纠偏建议；
  - **垂直高度渐变做旧**（`ouranix_replace_blocks` 新增 `y_gradient` / `gradient_invert` / `gradient_jitter` / `y_range`）：支持勒脚返潮苔藓或自上而下阴影做旧并保留朝向属性；
  - **`audit_micro` 硬伤自动审计**（`ouranix_inspect_region`）：一键检测残缺门/床、悬空灯笼/花盆/墙饰、写反的活板门、未衔接楼梯转角、被堵门洞与亚体素丰富度占比。
- **通用模组方块连接自动解算引擎（`ouranix_resolve_world` 及 `.mca` / `.litematic` / `.schem` 导出自动触发）**：
  - 直接读取已导入模组 `.jar` 的 `blockstates/*.json` 合法属性声明，自动完成全生态模组连接状态更新：**屋顶/檐槽/花环/地毯转角**（Macaw's Roofs / Ultramarine）、**石墙高矮连接 `low`/`tall` 与 `up`**（BOP / Ultramarine / Quark）、**4向/6向布尔栅栏/树篱/阳台/雕花栏杆/管道**（Macaw's Fences & Stairs / Ultramarine 栏杆 `up` / Quark `extend` & 管道 / Cluttered 护栏）、**Macaw's 桥梁与桥梯**、**屋脊顶棚**、**2D 自适应窗格与百叶窗**、**横向/纵向组合家具与长桌**、**Quark 立柱**与**双格高门**，并同步修复 `.litematic` / `.schem` 导出前自动连接校正！
- **Minecraft Java 多版本原生适配与自动原版方块替代（`ouranix_new_world` / `ouranix_set_mc_version` / 顶栏 `MC 版本选择器`）**：
  - **默认规则**：玩家未指定版本时默认 **`1.21.11`**（`DataVersion=4671`, `pack_format=94`）；玩家明确指定时可自由选择 **`1.20.1`**（`DataVersion=3465`, `pack_format=15`）、**`1.21.1`**（`DataVersion=3955`, `pack_format=48`）或 **`1.21.11`**；
  - **原版更新方块智能替代（杜绝低版本缺块变空气）**：
    - 面向 **`1.21.1`** 时自动将 `1.21.4–1.21.11` 新方块无损映射为最相近原版方块（`pale_oak_*` → `birch_*`、`resin_bricks` → `bricks`、`*_shelf` → `chiseled_bookshelf`、`iron_chain` → `chain`、`*copper_bars` → `iron_bars`、`*copper_lantern` → `lantern`/`soul_lantern`、`pale_garden` 群系 → `dark_forest` 等）；
    - 面向 **`1.20.1`** 时额外自动将 `1.20.3` 与 `1.21` 新增方块无损替代（`short_grass` → `grass`、`tuff_bricks`/`tuff_stairs`/`polished_tuff*` → `stone_bricks`/`andesite_*`/`polished_andesite*`、`*copper_bulb` → `ochre_froglight`/`sea_lantern`、`*copper_door`/`*copper_trapdoor` → `acacia_*`/`warped_*`、`*copper_grate`/`*chiseled_copper` → `*cut_copper`、`crafter` → `dropper`、`trial_spawner` → `spawner` 等）；
  - **多版本 NBT 精确导出**：针对 `1.20.1` / `1.21.1` / `1.21.11` 自动切换 `level.dat` 格式、限高数据包 `overworld.json` 规范、告示牌/展示实体文本组件（1.20.1/1.21.1 JSON 文本 vs 1.21.11 原生 NBT 复合文本）、容器物品 `Count`（Byte）vs `count`（Int）以及旗帜 `Patterns` vs `patterns`！
- **NeoForge / Fabric / Forge 三系列模组 `.jar` 导入与原版混搭造景（`🧩 模组` / `ouranix_import_mod` / `ouranix_list_mods` / `ouranix_list_mod_blocks`）**：
  - 完整解析 **NeoForge**（`META-INF/neoforge.mods.toml` 及 `1.20.1` `mods.toml`）、**Fabric / Quilt**（`fabric.mod.json` / `quilt.mod.json`）与 **Forge**（`META-INF/mods.toml`）三系列模组 `.jar`（含 `forge:composite` / `neoforge:composite` 复合模型、Jar-in-Jar 包装包、`data/*/tags/blocks/` & `tags/block/` 以及 Decocraft `bbmodel` 3D 家具模组，已实测 `decocraft-3.0.9-1.21.11-fabric.jar` 3,529 种方块秒级解析）；
  - 自动识别模组加载器与兼容 MC 版本（`1.20.1` / `1.21.1` / `1.21.11`），热重载动态合图（`32×32 → 64×64 → 128×128 → 256×256`），AI 先查真实 ID 与合法 `properties` 再与原版方块自由混搭。
- **MC 1.20.1 / 1.21.1 / 1.21.11 展示实体（Display Entities · 严格按需启用：`ouranix_spawn_display_entities` / `ouranix_list_display_entities` / `ouranix_clear_display_entities`）**：
  - 支持 `block_display`（含原版与模组方块）、`text_display`、`item_display`，支持浮点坐标、非均匀 3D 缩放、欧拉角 `yaw/pitch/roll`、`billboard`、常亮发光与 `tag` 分组管理，无损写入 `entities/r.*.mca`、`.litematic` 与 `.schem`；
  - **严格按需启用**：AI 默认禁止使用，仅当用户明确指出“必要情况下可以使用展示实体”或主动要求展示实体效果时方可启用。
- **架构精简**：已移除外部 Blender 等 `.glb`/`.gltf`/`.obj` 3D 模型体素化导入模块，聚焦纯粹的体素建筑、模组混搭与按需展示实体创作体验。

## 已有核心亮点（官方方块校验 · 空间雷达 · 紧包围盒抠图 · 3D 地图画）
- **MC 官方方块注册表全局强校验（彻底根治“渲染可见、游戏内变空气”）**：
  - 图集生成器直接校验官方客户端 `blockstates`，剔除 284 个原版不存在的伪 ID（如 `polished_andesite_wall`、`stone_wall`、`smooth_stone_stairs`、`oak_wall`），并补全 18 种真实 `*_wood` 树皮贴图与 `resin_brick_wall`、`iron_chain` 等原版贴图；
  - `Palette::normalize_spec_for` 按当前目标版本（`1.20.1` / `1.21.1` / `1.21.11`）自动将常见伪 ID 与跨版本原版方块无损映射至最贴近的真实原版方块并清洗不兼容属性，全工具与 `.mca`/`.litematic`/`.schem` 导出零失效方块。
- **全局语义地貌雷达工具（`ouranix_survey_map` / `GET /api/survey`）**：
  - 毫秒级扫描任意超大世界，输出俯视语义雷达图（水体/沙滩/草地/裸土荒原/树林/石崖/白宫/红堡/暗色建筑）、海拔热力图、最高地标峰与按面积排序的可建空地推荐坐标，让 AI 接手陌生大地图改建也能瞬间看懂全局、零误伤原建筑。
- **像素级默认紧包围盒导出 + 3D 选区抠图 + 投影虚影落点预览**：
  - `.litematic` / `.schem` / `.schematic` 默认自动扫描真实非空气紧包围盒（并自动包裹范围内的展示实体），彻底消除区块对齐带来的多余空气边；
  - 在 Ouranix Studio 拖拽导入投影文件时，实时显示半透明 3D 线框虚影（随坐标与旋转角度联动）；在 `📍 标点` 模式框选 A/B 两点后可直接一键 **「✂ 仅导出选区」** 单独抠取局部建筑为 `.litematic` / `.schem` / `.schematic`。

## v0.5.1 已有核心能力
- **MC 1.21.11 原生 3D 立体地图画工坊（`🎨 地图画` / `ouranix_build_mapart`）**：
  - 内置官方 60 组 MapColor × 北向阶梯 3 档明暗（**180 种原版地图真实色阶**）与 Oklab 感知色差匹配，支持 **Floyd-Steinberg / Atkinson / Bayer 4×4 / 无抖动** 四种抖动算法与四种材质预设（全色阶 180 色 / 生存地毯+陶瓦 144 色 / 混凝土+陶瓦防烧 96 色 / 纯羊毛 48 色）。
  - 内置 **Valley 峡谷最小高度压缩求解器**（100% 保持原图三档明暗的前提下将百格阶梯压缩至十余至数十格）、Classic 连续阶梯与 2D 平面模式；自动铺设北侧 **Noobline 基准行**、地毯自动垫支撑方块、自动对齐原版 `128×128` 地图网格，支持 `1×1` 至 `8×8` 多联拼接与网页端实时游戏内成品预览 + 生存材料组数统计。
- **全格式投影双向互通（导入 & 导出 `.litematic` / `.schem` / `.schematic` / `.nbt` / `.mca`）**：
  - **一键导出四合一**（顶部 `⬇ 导出 ▾` 下拉菜单 + MCP `ouranix_export_litematic` / `ouranix_export_schem` / `ouranix_export_schematic` / `ouranix_export_world`）：支持导出 **Litematica 原生 `.litematic`**（v6 / DataVersion 4671 含方块实体，直接放入 `.minecraft/schematics/` 即可生存铺图）、**Sponge v3 `.schem`**、**经典 MCEdit/WorldEdit `.schematic`** 与 **MC 1.21.11 纯虚空自适应高度存档 `.zip`**。
  - **拖拽导入二次创作**（顶部 `📥 导入` 或直接拖拽投影/图片文件至 Ouranix Studio 视口）：原生解析 `.litematic`（多区域 + 负数尺寸 + 跨 64 位位包）、`.schem`、1.12 经典 `.schematic` 与 `.nbt`，支持 0°/90°/180°/270° 旋转、X/Z 镜像（自动翻转楼梯/门/原木/告示牌朝向）、填入 3D 图钉坐标、叠加粘贴与 `Ctrl+Z` 一键撤销。
- **GPU 物理粒子水力侵蚀地貌引擎（`ouranix_erode_terrain` & `eroded_mountains`）**：
  - 新增 `EROSION_WGSL` 显卡计算管线，数万至数十万滴雨水粒子毫秒级并行冲刷真实山谷沟壑、陡峭岩脊与冲积碎石扇，自动按冲刷/堆积强度重绘岩石层理与砂砾碎石（无显卡时自动回退 CPU 物理模拟）。
- **Ouranix Studio 3D 视口全面画质与协同跃升**：
  - **2048×2048 实时太阳软阴影（PCF Shadow Map）**：不透明建筑投射随 24 小时昼夜滑块实时旋转的柔和阴影，透明彩绘玻璃与水面透光不挡影，顶部支持一键开关。
  - **4×4 生物群系草地与树叶真实染色**：零额外显存开销，在 16 字节紧凑顶点标志位中直接解码群系色板（草甸/樱花/雪松/荒漠/沼泽）。
  - **3D 空间图钉与框选批注直通 MCP（`ouranix_get_annotations` / `ouranix_resolve_annotation`）**：在视口点击 `📍 标点`（或随时 `Alt+点击` 任意方块）拾取精确 `(x, y, z)` 或框选区域并给 AI 留言，AI 可直接读取坐标修改；新增 `Ctrl+Z` / `Ctrl+Y` 撤销重做快捷键。
- **高频建筑细部方块全真渲染 + Rhai 3D 脚本升维**：
  - 视口与光追完整渲染**转角楼梯（inner/outer）、活板门、门、栅栏门、告示牌、旗帜、床、梯子、藤蔓与压力板**；
  - `ouranix_eval_sculpt` 新增 `atan2`、`hypot`、`hypot3`、`noise3`、`fbm3`、`cylinder`、`hollow_cylinder`、`cone`、`hollow_cone`、`arch` 并同步 `fill()` 脚本内 `get()` 状态，单次预算提升至 400 万方块。
- **全格式投影导入二次创作（`.litematic` / `.schem` / `.schematic` / `.nbt` / `.mca`）**：
  - 原生支持 **Litematica `.litematic`**（多区域 + 负数尺寸 + 跨 64 位紧凑位包）、**Sponge v2/v3 `.schem`**、**MCEdit/WorldEdit 1.12 经典 `.schematic`**（自动无损扁平化升级至 MC 1.21.11 方块状态）以及 **原版结构 `.nbt`**；
  - 支持在 Ouranix Studio 网页点击 `📥 导入` 或**直接拖拽投影文件到 3D 视口**，可自定义原点偏移（支持一键填入 3D 图钉坐标）、0°/90°/180°/270° 旋转、X/Z 镜像（自动翻转楼梯/门/原木/告示牌/围墙朝向）、叠加粘贴（忽略空气不挖洞）与 `Ctrl+Z` 一键撤销；MCP 侧亦可通过 `ouranix_import_world` 直接导入修改。
- **导出存档高度自适应 + 零运行库静态发布（DRM-Free）**：
  - 建筑最高点 `<= 319` 时自动导出 **100% 纯原版 384 高度存档（零数据包）**，超限时按 `512 / 768 / 1024 / 1536 / 2048` 自动匹配最小够用高度数据包；
  - 采用 `+crt-static` 零 `VCRUNTIME140.dll` 依赖，纯 DRM-Free 开箱即用，无需激活码或机器码！

## 快速启动
1. 双击 `start_ouranix.bat`（macOS 双击 `start_ouranix.command`）或运行 `ouranix.exe serve --port 7860`，打开 `http://127.0.0.1:7860/` 即可直接使用全套 49 个 MCP 工具与 Ouranix Studio 实时 3D 视口。
2. 运行 `ouranix.exe setup all`（或直接从 `configs/` 复制模板 / Ouranix Studio 左下角一键复制），接入任意兼容 MCP 的 CLI、IDE 或 Agent Harness（Claude Code、OpenAI Codex CLI、Cursor、Windsurf、Gemini CLI、OpenCode、VS Code Copilot、Cline / Roo Code、Cherry Studio、Claude Desktop、Zed、Trae、Antigravity 等，支持 Streamable HTTP `/mcp`、Legacy SSE `/sse` 与 Stdio `mcp-stdio`）。
