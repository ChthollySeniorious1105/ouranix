# Ouranix 作品墙（Gallery）

> 纯静态、零维护社区作品墙：每件作品均附实拍渲染图、方块规模、工程文件（`.ouranix`）或一键复现命令，以及所使用的模型/模式。
>
> **投稿你的作品**：提交 PR 在本页追加一行，或直接将「截图 + `.ouranix` + 所用模型」发到 **QQ 交流群 `1134551346`**，由维护者整理上架！

---

## 精选示例作品（仓库内置可下载 / 可复现）

> 说明：仓库内置示例图使用净室程序化贴图生成（不夹带 Mojang 版权资产）。将你的正版 Minecraft 客户端 `.jar` 放入本地 `client_jars/` 后，Ouranix Studio 与离线渲染均会自动切换为原版贴图出图（个人截图分享不违反 Mojang EULA）。

### 1. 临水钟楼驿站 · 完整多建筑群工作流

| 外立面视角 | 同标高 `Y = 68` 室内剖切 |
| --- | --- |
| ![临水钟楼驿站完整工作流外立面](docs/images/compare_complex_ext.png) | ![临水钟楼驿站完整工作流室内剖切](docs/images/compare_complex_cut.png) |

- 临水钟楼驿站（完整群落） · **32,961 方块**（132 种方块状态 / 22 个命名部件） · [下载 `.ouranix`](examples/canal_station_complex.ouranix) · 构建方式：Full / Complex 确定性脚本（[`scripts/generate_comparison_examples.py`](scripts/generate_comparison_examples.py)）

---

### 2. 临水钟楼驿站 · 弱模型 14 工具引导

| 外立面视角 | 同标高 `Y = 68` 室内剖切 |
| --- | --- |
| ![临水钟楼驿站弱模型外立面](docs/images/compare_weak_ext.png) | ![临水钟楼驿站弱模型室内剖切](docs/images/compare_weak_cut.png) |

- 临水钟楼驿站（弱模型引导） · **14,793 方块**（42 种方块状态 / 5 个命名部件） · [下载 `.ouranix`](examples/canal_station_weak.ouranix) · 构建方式：Weak Mode Pure-TCP `:7861`（[`scripts/generate_comparison_examples.py`](scripts/generate_comparison_examples.py)）

---

### 3. 江南水榭园林 & 哥特尖顶大教堂（一键脚本复现）

| 江南水榭园林 | 哥特尖顶大教堂 |
| --- | --- |
| ![江南水榭园林](docs/images/showcase_jiangnan_cleanroom.png) | ![哥特尖顶大教堂](docs/images/showcase_gothic_cleanroom.png) |

- 江南水榭园林 · 一键复现：`ouranix replay examples/jiangnan_pavilion.recipe.json --audit --export ouranix`（[下载 `.recipe.json`](examples/jiangnan_pavilion.recipe.json)）或 `python scripts/generate_showcase.py --scene jiangnan --seed 2026` · 构建方式：确定性配方回放 / Pure-TCP `:7861`（[`scripts/generate_showcase.py`](scripts/generate_showcase.py)）
- 哥特尖顶大教堂 · 一键复现：`python scripts/generate_showcase.py --scene gothic --seed 2026 --exclude-pedestal` · 构建方式：Pure-TCP `:7861` 参数化工作流（[`scripts/generate_showcase.py`](scripts/generate_showcase.py)）

---

### 4. 反面对照组：裸拼方盒子（Baseline）

| 外立面视角 | 同标高 `Y = 68` 室内剖切 |
| --- | --- |
| ![裸拼对照组外立面](docs/images/compare_baseline_ext.png) | ![裸拼对照组室内剖切](docs/images/compare_baseline_cut.png) |

- 裸拼对照组（未用建筑原语与风化） · **5,939 方块**（4 种方块状态 / 2 个命名部件） · [下载 `.ouranix`](examples/canal_station_baseline.ouranix) · 构建方式：原始 `fill_box`（详细数据见 [`BENCHMARK.md`](BENCHMARK.md)）

---

## 原版贴图与光影实录视频

- [B 站实操录屏：完整构建与 Studio 交互流程](https://www.bilibili.com/video/BV19ckyzBEWT/)
- [B 站渲染合集：本地提取原版贴图成片展示](https://www.bilibili.com/video/BV1pnkhzEEj2/)

---

## 社区作品位（欢迎投稿占位）

> 下面留给每一位用 Ouranix 做出成品的创作者。只要提供 **1 张成图 + 1 份 `.ouranix`（或 `.litematic`）+ 使用的模型/模式**，即可永久收录在此处。

| 作品名称 | 方块规模 | 工程下载 | 使用的模型与模式 | 作者 |
| --- | --- | --- | --- | --- |
| *虚位以待 — 欢迎提交你的第一座建筑* | — | — | — | [通过 PR 或 QQ 群 `1134551346` 投稿](#如何投稿到作品墙) |

---

## 如何投稿到作品墙

1. **导出工程与图片**：在 Ouranix Studio 中保存 `.ouranix` 工程，并在左侧「渲染工坊」导出 1 张清晰渲染图（`1280×720` 或 `960×540` PNG/WebP，建议优先使用本机正版客户端 `.jar` 原版贴图渲染）。
2. **方式 A（QQ 群快速投稿）**：加入 **QQ 交流群 `1134551346`**，把图片、`.ouranix` 文件与以下 1 行信息发到群里或私聊管理员：
   ```text
   作品名 · 方块数 · 所用模型与模式（如 Claude / DeepSeek + progressive / weak / 手动） · 署名
   ```
3. **方式 B（GitHub PR）**：将图片放至 `docs/images/community/`、工程放至 `examples/community/`，在本页表格追加一行并提交 PR。提交即视为同意以仓库开源协议展示截图与示例工程，作者署名与原作品版权永久保留。
