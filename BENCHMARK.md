# Ouranix 客观可判定基准报告（Artifact-Verified Benchmark）

> **核心原则：判定权交给导出产物，不交给作者。**  
> 本报告不使用引擎内部的启发式审美加权分作为结论，而是由**零外部依赖的独立校验器 [`bench/verify.py`](bench/verify.py)**（纯 Python 标准库，不导入任何 Ouranix 代码）直接解析导出的 `.litematic`、`.schem` 与 Java `.mca` 存档，对三层**可判定（falsifiable）**指标逐项核验：
> - **L0 硬物理门禁（二值 PASS/FAIL）**：浮空体素、重力无支撑、屋顶直通天空洞口、室外至室内 2 格高（`0.6×1.8`）BFS 可达性，并与 `ouranix audit --json` 对拍（要求 **0 项分歧**）。
> - **L1 冻结任务验收单（`x / 12` 逐条勾选）**：在生成前冻结的 12 条二值架构/命题谓词（[`examples/tasks/canal_station.json`](examples/tasks/canal_station.json)），仅读导出体素判定。
> - **L2 客观工程指标**：3 格式（`.litematic` v7 / `.schem` v3 / `.mca` Anvil）二进制解析与跨格式方块数 1:1 一致性、构建耗时、导出耗时、体素与状态规模、以及 `.recipe.json` 确定性回放一致率。

---

## 1. 测试条件与零编译复验命令

| 项目 | 记录值 |
| --- | --- |
| **引擎版本** | Ouranix `v1.5.6`（`--release` 原生 Rust 二进制） |
| **目标 MC 版本** | Minecraft Java Edition `1.21.11`（`DataVersion 4671`） |
| **贴图模式** | 净室程序化兜底图集（`OURANIX_NO_AUTO_MC_JAR=1`，零 Mojang 版权贴图） |
| **冻结任务命题** | 「临水钟楼驿站」（*Canal-Side Clocktower Station*）— 12 条冻结验收谓词见 [`examples/tasks/canal_station.json`](examples/tasks/canal_station.json) |
| **独立校验器** | [`bench/verify.py`](bench/verify.py)（纯 Python stdlib `gzip`/`zlib`/`struct`/`zipfile`，零 pip 依赖，零 Ouranix 调用） |
| **原始指标文件** | [`examples/comparison_metrics.json`](examples/comparison_metrics.json)（`ouranix.benchmark_metrics.v2`） |
| **确定性构建脚本** | [`scripts/generate_comparison_examples.py`](scripts/generate_comparison_examples.py)（测量引擎确定性工作流，排除 LLM 随机波动） |

**无需编译 Rust、无需相信本引擎，克隆仓库后即可直接验证导出产物：**

```bash
# 1. 运行独立校验器的自测与对抗缺陷用例（验证其能真实抓出浮空/重力/漏顶/封死室内/损坏 NBT）
python bench/test_verify.py -v

# 2. 直接对仓库内 3 份导出的 Litematica v7 投影跑冻结 12 项验收单
python bench/verify.py examples/canal_station_baseline.litematic --task examples/tasks/canal_station.json
python bench/verify.py examples/canal_station_weak.litematic     --task examples/tasks/canal_station.json
python bench/verify.py examples/canal_station_complex.litematic  --task examples/tasks/canal_station.json --strict
```

---

## 2. 同题三向对照结果（L0 / L1 / L2 产物实测）

同一命题「临水钟楼驿站」下的三种构建路径（每组导出 `.ouranix` + `.litematic` v7 + `.schem` v3 + Java `.mca` `.zip`，并由 `bench/verify.py` 独立解码核验）：

| 维度 | 1. 裸拼对照组（Baseline） | 2. 弱模型引导（Weak · 14 工具 / Pure-TCP） | 3. 完整多部件工作流（Complex） |
| --- | --- | --- | --- |
| **外立面实拍** | ![Baseline Exterior](docs/images/compare_baseline_ext.png) | ![Weak Exterior](docs/images/compare_weak_ext.png) | ![Complex Exterior](docs/images/compare_complex_ext.png) |
| **同标高 `Y = 68` 剖切** | ![Baseline Cutaway](docs/images/compare_baseline_cut.png) | ![Weak Cutaway](docs/images/compare_weak_cut.png) | ![Complex Cutaway](docs/images/compare_complex_cut.png) |
| **3 格式二进制校验（`.litematic` / `.schem` / `.mca`）** | ✔ 全部有效 · 16 区块 · 方块数 1:1 一致 | ✔ 全部有效 · 16 区块 · 方块数 1:1 一致 | ✔ 全部有效 · 16 区块 · 方块数 1:1 一致 |
| **L0 硬物理门禁（独立解码）** | ✔ PASS（浮空 `0` / 重力 `0` / 漏顶 `0` / 可达 `221` 格） | ✔ PASS（浮空 `0` / 重力 `0` / 漏顶 `0` / 可达 `165` 格） | ✔ PASS（浮空 `0` / 重力 `0` / 漏顶 `0` / 可达 `93` 格） |
| **独立校验 vs `ouranix audit --json` 对拍** | ✔ 一致（`0` 项分歧） | ✔ 一致（`0` 项分歧） | ✔ 一致（`0` 项分歧） |
| **L1 冻结任务验收单（`canal_station.json`）** | **`3 / 12`** | **`9 / 12`** | **`12 / 12`** |
| **L1 未满足项** | 缺少多层高度、坡屋顶、细节占比、多材质、照明、家具、运河、拱桥、钟楼（9 项） | 缺少运河水体、跨河拱桥、钟楼地标（3 项） | 无（全部 12 项通过） |
| **L2 构建耗时（Release）** | `64.7 ms` | `309.4 ms` | `188.4 ms` |
| **L2 导出耗时（`.litematic` / `.schem` / `.mca`）** | `8.7` / `9.2` / `19.2 ms` | `15.4` / `13.2` / `8.0 ms` | `26.3` / `26.7` / `7.9 ms` |
| **L2 规模（非空气方块 / 状态数 / 非整块建筑细节占比）** | `5,939` / `4` / `0.00%` | `14,793` / `36` / `17.37%` | `32,969` / `133` / `19.61%` |
| **产物直接下载** | [`.litematic`](examples/canal_station_baseline.litematic) (1.0 KB) · [`.ouranix`](examples/canal_station_baseline.ouranix) | [`.litematic`](examples/canal_station_weak.litematic) (3.8 KB) · [`.ouranix`](examples/canal_station_weak.ouranix) | [`.litematic`](examples/canal_station_complex.litematic) (8.2 KB) · [`.ouranix`](examples/canal_station_complex.ouranix) |

### L1 冻结验收单 12 项逐条明细

| 编号 | 验收谓词（仅读导出 `.litematic` 判定） | Baseline | Weak | Complex |
| --- | --- | :---: | :---: | :---: |
| `R01` | 建筑水平跨度 ≥ `16×12` | ✔ | ✔ | ✔ |
| `R02` | 建筑地上总高 ≥ `15` 格（多层体量 + 屋顶） | ✘ | ✔ | ✔ |
| `R03` | 屋顶区（`y ≥ ground + 10`）含 ≥ `24` 个楼梯/台阶且跨 ≥ `3` 个高度层 | ✘ | ✔ | ✔ |
| `R04` | 非整块建筑细节（楼梯/台阶/矮墙/栅栏/门窗/灯笼等）占比 ≥ `8.0%` | ✘ | ✔ | ✔ |
| `R05` | 独立方块状态数 ≥ `20`（避免单材质素模盒） | ✘ | ✔ | ✔ |
| `R06` | 室外露天地面 2 格高 3D BFS 可走入 ≥ `12` 格有顶室内地面 | ✔ | ✔ | ✔ |
| `R07` | 可达室内地面平均净空 ≥ `3.0` 格 | ✔ | ✔ | ✔ |
| `R08` | 发光照明构件（灯笼/火把/篝火等）≥ `4` 个 | ✘ | ✔ | ✔ |
| `R09` | 室内家具/陈设（书架/地毯/讲台/工作台/木桶等）≥ `6` 个 | ✘ | ✔ | ✔ |
| `R10` | 连续运河水体 ≥ `60` 格 `water` | ✘ | ✘ | ✔ |
| `R11` | 水体上方存在 ≥ `8` 列可通行无水桥面（净空 ≥ `2` 格） | ✘ | ✘ | ✔ |
| `R12` | 存在高出地面 ≥ `26` 格且顶部 8 格收束 ≤ `14×14` 的钟楼/尖顶地标 | ✘ | ✘ | ✔ |
| **合计** | **冻结任务完成度** | **`3 / 12`** | **`9 / 12`** | **`12 / 12`** |

---

## 3. 确定性配方回放验证（`.recipe.json`）

对 [`examples/jiangnan_pavilion.recipe.json`](examples/jiangnan_pavilion.recipe.json) 连续执行两次离线回放并导出 `.litematic`，由 `bench/verify.py` 独立核验：

| 检查项 | 实测结果 |
| --- | --- |
| 复现命令 | `ouranix replay examples/jiangnan_pavilion.recipe.json --audit --export litematic --json` |
| 两次回放体素完全一致（`deterministic`） | ✔ `true`（`18,131` 非空气方块 / `93` 独立方块状态） |
| 独立 L0 物理门禁（`bench/verify.py`） | ✔ `PASS` |
| 回放耗时（第 1 次 / 第 2 次） | `735.8 ms` / `721.2 ms` |

---

## 4. 本机完整复跑与可选原版服务端加载验证

```bash
# 1. 编译发布版二进制
cargo build --release --locked --bin ouranix

# 2. 完整重生成 3 组 .ouranix + .litematic、6 张对照图、三格式独立校验与 comparison_metrics.json
OURANIX_NO_AUTO_MC_JAR=1 python scripts/generate_comparison_examples.py --bin target/release/ouranix

# 3. 单独对任意导出工程执行引擎无头审计，并用 bench/verify.py 交叉对拍
./target/release/ouranix audit examples/canal_station_complex.litematic --json > /tmp/eng_audit.json
python bench/verify.py examples/canal_station_complex.litematic \
    --task examples/tasks/canal_station.json \
    --compare-engine /tmp/eng_audit.json --strict
```

**可选：本机原版 / Paper 服务端加载验证（需用户自行持有官方 `server.jar`，不纳入净室 CI）：**

将 `ouranix export examples/canal_station_complex.ouranix --format world` 导出的世界目录解压为 `world/`，在包含 `eula.txt`（`eula=true`）与自备 `server.jar` 的临时目录运行 `java -Xmx2G -jar server.jar --nogui`，确认 60 秒内输出 `Done (...)! For help, type "help"` 且日志无 `Chunk loading error` / `Malformed NBT` 后输入 `stop` 退出即可完成端到端服务端兼容性实测。

---

## 5. 外部 LLM 端到端评测协议（社区提交规范）

上述第 2 节为**确定性引擎对照**（不含 LLM 推理波动）。若要对比不同模型（Claude / GPT / Gemini / DeepSeek / Qwen / GLM）接入 Ouranix 的实际交付能力，请按以下 5 步提交可复核记录（PR 或 QQ 群 `1134551346`）：

1. **固定输入**：使用 [`examples/tasks/canal_station.json`](examples/tasks/canal_station.json) 中的原文 `prompt`，固定接入 profile（`progressive` / `weak` / `full` 或 Pure-TCP `:7861`）。
2. **导出产物**：保存最终 `.litematic` 与 `.recipe.json`（`GET /api/recipe?world=<id>`）。
3. **独立验收**：执行 `python bench/verify.py <out.litematic> --task examples/tasks/canal_station.json --json`，记录 **L0 是否 PASS** 与 **L1 得分 `x/12`**。
4. **记录客观成本（L2）**：模型版本、总 Token（input + output）、工具调用次数、墙钟耗时（秒）、是否一次通过以及 `ouranix_fix` 修复轮数。
5. **不做主观打分排名**：任何审美偏好对比仅以盲评胜率或原图并排展示呈现，不混入 L0/L1 硬结论。

---

## 6. `examples/comparison_metrics.json` 全文

以下为仓库内 [`examples/comparison_metrics.json`](examples/comparison_metrics.json) 未删改原文：

```json
{
  "schema": "ouranix.benchmark_metrics.v2",
  "verifier": "bench/verify.py (python-stdlib-only, zero Ouranix imports)",
  "task_rubric": "examples/tasks/canal_station.json",
  "mc_version": "1.21.11",
  "atlas_mode": "clean-room procedural fallback (OURANIX_NO_AUTO_MC_JAR=1)",
  "deterministic_replay": {
    "recipe": "examples/jiangnan_pavilion.recipe.json",
    "deterministic": true,
    "l0_passed": true,
    "non_air_blocks": 18131,
    "unique_states": 93,
    "run1_ms": 735.8,
    "run2_ms": 721.2
  },
  "tiers": {
    "baseline": {
      "artifacts": {
        "ouranix_file": "examples/canal_station_baseline.ouranix",
        "ouranix_bytes": 2544,
        "litematic_file": "examples/canal_station_baseline.litematic",
        "litematic_bytes": 1002,
        "schem_bytes": 475,
        "mca_zip_bytes": 11937
      },
      "format_validation": {
        "all_valid": true,
        "cross_format_block_parity": true,
        "litematic_v7_valid": true,
        "schem_v3_valid": true,
        "mca_anvil_valid": true,
        "mca_chunks_verified": 16,
        "decoded_non_air_blocks": 5939
      },
      "l0_physical_gates": {
        "all_passed": true,
        "floating_clusters": 0,
        "unsupported_gravity_blocks": 0,
        "roof_open_holes": 0,
        "interior_reachable": true,
        "reachable_interior_cells": 221,
        "mean_interior_headroom": 9.0,
        "engine_audit_agreement": true,
        "engine_audit_mismatches": 0
      },
      "l1_task_rubric": {
        "task_id": "canal_station",
        "passed": 3,
        "total": 12,
        "score_label": "3/12",
        "passed_ids": [
          "R01_structure_footprint_span",
          "R06_walkable_exterior_entry",
          "R07_interior_clear_headroom"
        ],
        "failed_ids": [
          "R02_multi_story_elevation",
          "R03_pitched_or_curved_roof",
          "R04_architectural_detail_ratio",
          "R05_material_state_variety",
          "R08_lighting_fixtures",
          "R09_interior_furnishings",
          "R10_canal_waterway",
          "R11_bridge_spanning_water",
          "R12_clocktower_landmark"
        ]
      },
      "l2_objective_stats": {
        "build_ms": 64.7,
        "export_litematic_ms": 8.7,
        "export_schem_ms": 9.2,
        "export_mca_ms": 19.2,
        "non_air_blocks": 5939,
        "unique_states": 4,
        "non_cube_arch_pct": 0.0,
        "parts_count": 2
      },
      "internal_reward_appendix": {
        "note": "Non-benchmark internal engine reward signal (for fixer/agent feedback only, NOT an external benchmark grade).",
        "engine_craft_verdict": "FAIL",
        "engine_craft_score": 28,
        "engine_craft_grade": "D",
        "engine_blocking_codes": [
          "FLAT_MONOLITHIC_WALL",
          "MONOTONE_WALL_NO_WEATHERING"
        ]
      }
    },
    "weak": {
      "artifacts": {
        "ouranix_file": "examples/canal_station_weak.ouranix",
        "ouranix_bytes": 6356,
        "litematic_file": "examples/canal_station_weak.litematic",
        "litematic_bytes": 3797,
        "schem_bytes": 2062,
        "mca_zip_bytes": 17105
      },
      "format_validation": {
        "all_valid": true,
        "cross_format_block_parity": true,
        "litematic_v7_valid": true,
        "schem_v3_valid": true,
        "mca_anvil_valid": true,
        "mca_chunks_verified": 16,
        "decoded_non_air_blocks": 14793
      },
      "l0_physical_gates": {
        "all_passed": true,
        "floating_clusters": 0,
        "unsupported_gravity_blocks": 0,
        "roof_open_holes": 0,
        "interior_reachable": true,
        "reachable_interior_cells": 165,
        "mean_interior_headroom": 3.96,
        "engine_audit_agreement": true,
        "engine_audit_mismatches": 0
      },
      "l1_task_rubric": {
        "task_id": "canal_station",
        "passed": 9,
        "total": 12,
        "score_label": "9/12",
        "passed_ids": [
          "R01_structure_footprint_span",
          "R02_multi_story_elevation",
          "R03_pitched_or_curved_roof",
          "R04_architectural_detail_ratio",
          "R05_material_state_variety",
          "R06_walkable_exterior_entry",
          "R07_interior_clear_headroom",
          "R08_lighting_fixtures",
          "R09_interior_furnishings"
        ],
        "failed_ids": [
          "R10_canal_waterway",
          "R11_bridge_spanning_water",
          "R12_clocktower_landmark"
        ]
      },
      "l2_objective_stats": {
        "build_ms": 309.4,
        "export_litematic_ms": 15.4,
        "export_schem_ms": 13.2,
        "export_mca_ms": 8.0,
        "non_air_blocks": 14793,
        "unique_states": 36,
        "non_cube_arch_pct": 17.37,
        "parts_count": 5
      },
      "internal_reward_appendix": {
        "note": "Non-benchmark internal engine reward signal (for fixer/agent feedback only, NOT an external benchmark grade).",
        "engine_craft_verdict": "PASS",
        "engine_craft_score": 82,
        "engine_craft_grade": "A",
        "engine_blocking_codes": []
      }
    },
    "complex": {
      "artifacts": {
        "ouranix_file": "examples/canal_station_complex.ouranix",
        "ouranix_bytes": 14896,
        "litematic_file": "examples/canal_station_complex.litematic",
        "litematic_bytes": 8382,
        "schem_bytes": 6822,
        "mca_zip_bytes": 29296
      },
      "format_validation": {
        "all_valid": true,
        "cross_format_block_parity": true,
        "litematic_v7_valid": true,
        "schem_v3_valid": true,
        "mca_anvil_valid": true,
        "mca_chunks_verified": 16,
        "decoded_non_air_blocks": 32969
      },
      "l0_physical_gates": {
        "all_passed": true,
        "floating_clusters": 0,
        "unsupported_gravity_blocks": 0,
        "roof_open_holes": 0,
        "interior_reachable": true,
        "reachable_interior_cells": 93,
        "mean_interior_headroom": 3.45,
        "engine_audit_agreement": true,
        "engine_audit_mismatches": 0
      },
      "l1_task_rubric": {
        "task_id": "canal_station",
        "passed": 12,
        "total": 12,
        "score_label": "12/12",
        "passed_ids": [
          "R01_structure_footprint_span",
          "R02_multi_story_elevation",
          "R03_pitched_or_curved_roof",
          "R04_architectural_detail_ratio",
          "R05_material_state_variety",
          "R06_walkable_exterior_entry",
          "R07_interior_clear_headroom",
          "R08_lighting_fixtures",
          "R09_interior_furnishings",
          "R10_canal_waterway",
          "R11_bridge_spanning_water",
          "R12_clocktower_landmark"
        ],
        "failed_ids": []
      },
      "l2_objective_stats": {
        "build_ms": 188.4,
        "export_litematic_ms": 26.3,
        "export_schem_ms": 26.7,
        "export_mca_ms": 7.9,
        "non_air_blocks": 32969,
        "unique_states": 133,
        "non_cube_arch_pct": 19.61,
        "parts_count": 22
      },
      "internal_reward_appendix": {
        "note": "Non-benchmark internal engine reward signal (for fixer/agent feedback only, NOT an external benchmark grade).",
        "engine_craft_verdict": "PASS",
        "engine_craft_score": 73,
        "engine_craft_grade": "B",
        "engine_blocking_codes": []
      }
    }
  }
}
```

---

## 附录：关于内部 `craft_score` 奖励信号的说明（非对外基准结论）

引擎内部的 `audit_craft` 仍保留启发式标量分（如上文 `internal_reward_appendix` 中的 `28/D`、`82/A`、`73/B`），用于给 AI Agent 与 `ouranix_fix` 提供局部迭代方向（例如防止空心火柴盒在弱模型模式下直接导出）。由于单标量必然编码主观权重——例如全局包围盒镜像对称度对单栋盒子天然有利、对偏置钟楼建筑群天然不利（详见 [`docs/RFC_RHYTHM_SYMMETRY.md`](docs/RFC_RHYTHM_SYMMETRY.md)）——它属于**内部奖励函数**，不作为对外基准结论。对外证据一律以上述独立校验器对导出产物得出的 **L0 门禁、L1 冻结验收单与 L2 客观统计**为准。
