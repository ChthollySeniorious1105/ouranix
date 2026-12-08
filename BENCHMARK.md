# Ouranix 可复现同题三向对照测试报告（Benchmark）

> 本报告将 README 中的质量对照拆解为**完全可复现的技术记录**：公布完整测试条件、同一命题、确定性构建脚本、`comparison_metrics.json` 原文与可下载 `.ouranix` 工程文件。任何人均可在本机一键复跑并交叉核验。

---

## 1. 测试环境与条件

| 项目 | 记录值 |
| --- | --- |
| **引擎版本** | Ouranix `v1.5.4`（单二进制原生 Rust + `wgpu` / Rayon） |
| **目标 MC 版本** | Minecraft Java Edition `1.21.11` |
| **贴图模式** | 净室程序化兜底图集（`OURANIX_NO_AUTO_MC_JAR=1`，零 Mojang 版权贴图，确保任意机器无客户端 `.jar` 也能复现同构像素） |
| **对比命题** | 「临水钟楼驿站」（*Canal-Side Clocktower Station*） |
| **构建方式** | 确定性脚本调用 Ouranix 真实 MCP / Pure-TCP 算子（[`scripts/generate_comparison_examples.py`](scripts/generate_comparison_examples.py)），避免随机 LLM 抽卡带来的不可复现偏差 |
| **复现命令** | `OURANIX_NO_AUTO_MC_JAR=1 python scripts/generate_comparison_examples.py` |
| **原始指标文件** | [`examples/comparison_metrics.json`](examples/comparison_metrics.json) |
| **视觉验收切片** | 统一外立面正斜视角（`compare_*_ext.png`）+ 同标高 `Y = 68` 平面剖切视角（`compare_*_cut.png`） |

> **透明说明（避免“自评分”误解）**：
> 1. 下表中的 `audit_craft` 评分与缺陷码由引擎内置确定性审计模块（`src/craft_eval/`）计算，包含**客观物理门禁**（浮空碎块、重力无支撑、屋顶/墙顶漏风、室内可达性）与**启发式工艺指标**（天际线层数、轮廓盒度、灰空间比例、非整块比例、立面韵律对称度等）。
> 2. 启发式指标不等价于人工主观审美：例如 `complex` 组（32,961 方块、22 部件多建筑群）在默认全局镜像对称权重下为 `73 / B`，原因是非对称偏置钟楼与西配楼降低了全局包围盒镜像分；显式声明建筑群意图（`intent.cluster=true`）后为 `76 / A`。完整分析与权重对比见 [`docs/RFC_RHYTHM_SYMMETRY.md`](docs/RFC_RHYTHM_SYMMETRY.md)。
> 3. 自 `v1.5.4` 起，`audit_craft` 新增的明度层级、点缀占比与 16×16 局部材质密度指标均作为 `blocking: false` 非阻塞建议输出，不改动历史默认评分权重。

---

## 2. 同题三向对照结果

同一建筑命题「临水钟楼驿站」在三种工作流下的实测对比（点击 `.ouranix` 可直接在 Ouranix Studio 打开漫游或导出 `.litematic` / `.schem` / `.mca`）：

| 维度 | 1. 裸拼对照组（Baseline） | 2. 弱模型引导（Weak · 14 工具 / Pure-TCP） | 3. 完整工作流（Full / Complex） |
| --- | --- | --- | --- |
| **外立面实拍** | ![Baseline Exterior](docs/images/compare_baseline_ext.png) | ![Weak Exterior](docs/images/compare_weak_ext.png) | ![Complex Exterior](docs/images/compare_complex_ext.png) |
| **同标高 `Y = 68` 剖切** | ![Baseline Cutaway](docs/images/compare_baseline_cut.png) | ![Weak Cutaway](docs/images/compare_weak_cut.png) | ![Complex Cutaway](docs/images/compare_complex_cut.png) |
| **调用路径** | 直接 `fill_box` 空心石砖箱 + 平铺圆石地台 + 矩形玻璃孔 | `palette_harmony` + `hall_box`（门廊/挑檐）+ `parametric_roof` 曲檐 + 树木柔边 + `assert_craft_pass` | 运河路缘街区 + 主驿站 + 偏置钟楼 + 拱桥 + L3 配楼 + 可步行室内家具 + 22 个命名 `part_id` |
| **非空气方块数** | `5,939` | `14,793` | `32,961` |
| **独立方块状态数** | `4` | `42` | `132` |
| **命名部件数（`part_id`）** | `2` | `5` | `22` |
| **阻塞缺陷数** | `2`（`FLAT_MONOLITHIC_WALL`, `MONOTONE_WALL_NO_WEATHERING`） | `0` | `0` |
| **默认审计结果** | `FAIL` · `28 / D`（`27.88`） | `PASS` · `86 / S`（`85.57`） | `PASS` · `73 / B`（`72.96`） |
| **建筑群意图（`intent.cluster=true`）** | `28 / D`（`27.63`，无虚高加分） | `88 / S`（`87.60`） | **`76 / A`**（`75.96`） |
| **工程下载（`.ouranix`）** | [`canal_station_baseline.ouranix`](examples/canal_station_baseline.ouranix)（2.4 KB） | [`canal_station_weak.ouranix`](examples/canal_station_weak.ouranix)（6.3 KB） | [`canal_station_complex.ouranix`](examples/canal_station_complex.ouranix)（15.2 KB） |

---

## 3. 本机一键复现步骤

```bash
# 1. 编译（或直接使用 Releases 预编译二进制并传 --binary）
cargo build --release --locked --bin ouranix

# 2. 在净室模式下完整重生成 3 份 .ouranix、6 张对比图与 comparison_metrics.json
OURANIX_NO_AUTO_MC_JAR=1 python scripts/generate_comparison_examples.py

# 3. 单独对任意导出工程执行无头审计校验（JSON 输出）
./target/release/ouranix audit examples/canal_station_weak.ouranix --json
./target/release/ouranix audit examples/canal_station_complex.ouranix --json
```

若本机已通过客户端 `.jar` 提取原版贴图，去掉 `OURANIX_NO_AUTO_MC_JAR=1` 即可用原版贴图渲染同一批几何工程，并比对视觉观感差异（几何体素与审计分完全一致）。

---

## 4. `examples/comparison_metrics.json` 全文

以下为仓库内 [`examples/comparison_metrics.json`](examples/comparison_metrics.json) 的未删改原文：

```json
{
  "baseline": {
    "file": "examples/canal_station_baseline.ouranix",
    "bytes": 2446,
    "non_air_blocks": 5939,
    "unique_states": 4,
    "parts_count": 2,
    "audit_verdict": "FAIL",
    "craft_score": 28,
    "quality_score": 27.88,
    "craft_grade": "D",
    "blocking_defects": 2,
    "blocking_codes": [
      "FLAT_MONOLITHIC_WALL",
      "MONOTONE_WALL_NO_WEATHERING"
    ],
    "scoring_rfc_preview": {
      "default_rhythm_symmetry": 0.847,
      "dominant_facade_symmetry": 1.0,
      "intent_cluster_rhythm_symmetry": 0.82,
      "intent_cluster_craft_score": 28,
      "intent_cluster_quality_score": 27.63,
      "intent_cluster_grade": "D"
    }
  },
  "weak": {
    "file": "examples/canal_station_weak.ouranix",
    "bytes": 6305,
    "non_air_blocks": 14793,
    "unique_states": 42,
    "parts_count": 5,
    "audit_verdict": "PASS",
    "craft_score": 86,
    "quality_score": 85.57,
    "craft_grade": "S",
    "blocking_defects": 0,
    "blocking_codes": [],
    "scoring_rfc_preview": {
      "default_rhythm_symmetry": 0.729,
      "dominant_facade_symmetry": 1.0,
      "intent_cluster_rhythm_symmetry": 0.874,
      "intent_cluster_craft_score": 88,
      "intent_cluster_quality_score": 87.6,
      "intent_cluster_grade": "S"
    }
  },
  "complex": {
    "file": "examples/canal_station_complex.ouranix",
    "bytes": 15224,
    "non_air_blocks": 32961,
    "unique_states": 132,
    "parts_count": 22,
    "audit_verdict": "PASS",
    "craft_score": 73,
    "quality_score": 72.96,
    "craft_grade": "B",
    "blocking_defects": 0,
    "blocking_codes": [],
    "scoring_rfc_preview": {
      "default_rhythm_symmetry": 0.435,
      "dominant_facade_symmetry": 0.653,
      "intent_cluster_rhythm_symmetry": 0.649,
      "intent_cluster_craft_score": 76,
      "intent_cluster_quality_score": 75.96,
      "intent_cluster_grade": "A"
    }
  }
}
```

---

## 5. 社区评测提交

欢迎用你常用的模型（Claude / GPT / Gemini / DeepSeek / Qwen / GLM 等）以同一命题「临水钟楼驿站」实跑一次，记录**模型版本、profile（`progressive` / `weak` / `full`）、Token 消耗、首轮是否 PASS、修复轮数与 `.ouranix` 工程**，通过 PR 补充到本报告或发到 **QQ 交流群 `1134551346`** 一起对比讨论。
