# External & Community Benchmark Tasks (`tasks/`)

这里是 **Ouranix 社区 / 地图作者外部盲测题库目录**，与仓库内置的作者冻结基线 [`examples/tasks/suite_v1/`](../examples/tasks/suite_v1/) 严格隔离。

> **为什么需要你来出题？**
> 地图作者、服务器主与建筑师天生知道“一个真实建筑委托必须满足哪些硬条件”。独立外部题库可以避免“作者既写引擎又写考题”的盲区，让不同 AI Agent 在真实需求上接受客观检验。

## 如何贡献一道题（1 份真实委托 + 8–12 条可验证谓词）

1. 复制 [`_template/TASK_TEMPLATE.json`](_template/TASK_TEMPLATE.json) 到 `tasks/` 根目录，按 `C01_<slug>.json`（社区题编号）命名。
2. 填写 **中性委托文本 `prompt`**：
   - 像给真人建筑师下委托一样描述功能、空间、体量、场地要素；
   - **禁止**泄露任何 Ouranix 内部工具名（如 `ouranix_build_structure`、`hall_box` 等）。
3. 编写 **8–12 条二值几何/空间谓词 `requirements[]`**（只验客观物理与功能合同，不把个人审美当硬阈值）。
4. 在本地一键校验语法与谓词名（未新增题目时也可先对模板目录跑 `--suite tasks/_template`）：
   ```bash
   python bench/eval_agents.py --suite tasks --validate-only
   ```
5. （可选）如果你手头有一份满足该委托的 `.litematic` 样本，可以直接实测你的谓词：
   ```bash
   python bench/verify.py /path/to/sample.litematic --task tasks/C01_<slug>.json
   ```

## `bench/verify.py` 内置 18 种通用谓词速查

| 谓词名 (`predicate`) | 验证内容 | 常用参数示例 |
| --- | --- | --- |
| `arch_footprint_span` | 建筑主/次跨度 | `min_major_span`, `min_minor_span` |
| `arch_height_above_ground` | 高出地面的建筑总高度 | `min_height` |
| `pitched_roof_profile` | 坡屋顶/多标高收分屋面 | `min_y_above_ground`, `min_sloped_blocks`, `min_distinct_y_levels`, `min_level_span`, `min_blocks_per_level` |
| `dome_or_vault_profile` | 穹顶/拱顶轮廓 | `min_y_above_ground`, `min_curved_blocks`, `min_distinct_y_levels` |
| `non_cube_arch_ratio` | 高处非整块建筑结构细节占比（楼梯/台阶/墙/栏杆等） | `min_ratio` |
| `unique_block_states` | 独立方块状态数 + 水平材质相干性 | `min_states`, `min_neighbor_coherence` |
| `reachable_interior_cells` | 从室外 2 格高 BFS 可走入的室内格数（且 0 封死房） | `min_reachable_cells` |
| `mean_interior_headroom` | 可达室内平均净高 | `min_headroom` |
| `multi_floor_vertical_reach` | 多层楼可竖向连通到达 | `min_floor_delta`, `min_upper_cells` |
| `emissive_light_blocks` | 发光照明构件数量 | `min_count` |
| `furnishing_blocks` | 室内非地毯功能家具数量 | `min_count`, `exclude_carpets`, `require_interior` |
| `glazing_fenestration_blocks` | 窗洞/玻璃采光构件数量 | `min_count` |
| `contiguous_water_body` | 连续水体（运河/水院/护城河） | `min_water_blocks` |
| `bridge_over_water` | 跨水可通行桥梁 | `min_deck_columns`, `min_headroom` |
| `vertical_tower_landmark` | 高出主檐口的竖向塔楼/钟楼/烟囱地标 | `min_tower_height`, `min_span` |
| `botanical_landscape_blocks` | 园林植被/原木/树叶造景体量 | `min_count` |
| `courtyard_open_enclosure` | 围合式露天庭院/回廊中庭 | `min_courtyard_cells` |
| `bilateral_facade_symmetry` | 立面双侧对称度 | `min_symmetry` |

详细参数定义与实现可直接查阅 [`bench/verify.py`](../bench/verify.py)。
