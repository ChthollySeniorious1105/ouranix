# L3 Blind Evaluation Platform Integrity & Post-Edit Checklist

为避免 L3 人类盲评平台在公开投票期间发生“脚本悄悄改逻辑、左右臂映射/去偏策略漂移、或换图不可追溯”的质疑，本文件固定记录 [`scripts/blind_eval_web.py`](../../scripts/blind_eval_web.py) 及其盲评渲染清单的 **LF 规范化 SHA-256**（与 `.gitattributes` `eol=lf` 一致，Windows / Linux / macOS 计算结果逐字节一致），并由 [`scripts/check_docs_sync.py`](../../scripts/check_docs_sync.py) 在 CI 中强制校验。

> **硬性规则**：任何对 `scripts/blind_eval_web.py` 或盲评素材清单 `renders_blind/manifest.json` 的改动，**必须重新执行下方完整 Checklist**，并同步更新本文件中的 SHA-256 与验收记录；否则 `python scripts/check_docs_sync.py` 与 GitHub CI 将直接拦截。

## Pinned SHA-256 Manifest (LF-normalized)

| File | LF Bytes | SHA-256 (LF) | Role |
| --- | ---: | --- | --- |
| `scripts/blind_eval_web.py` | `63821` | `145be2000ec0f84497ee91d9e23f853b9ea38e69b2b9f92a3407723b9bc100e6` | L3 20-task blind voting web server |
| `bench/test_blind_eval_web.py` | `12002` | `40b4911cb7f8e178ebcae0b04b4990de523e51ea00ab2bcc08dc837dd00c8321` | Automated blind-eval security, blinding & export tests |
| `examples/eval_runs/deepseek_flash/renders_blind/manifest.json` | `9141` | `9c6a12b6405817149a0c060cce6afe07851e3ded177347985df79898d1e8f3b2` | Arm 1 (`deepseek_flash`) 20 WebP render manifest |
| `examples/eval_runs/gemini_4_neon_xhigh/renders_blind/manifest.json` | `9151` | `6a593ff0b3db0ac7aae513f6a849496c1ac8ba5553043c69e00d44fa68fa16c4` | Arm 2 (`gemini_4_neon_xhigh`) 20 WebP render manifest |

### 快速核对命令

```bash
python -c "import hashlib, pathlib
for p in [
    'scripts/blind_eval_web.py',
    'bench/test_blind_eval_web.py',
    'examples/eval_runs/deepseek_flash/renders_blind/manifest.json',
    'examples/eval_runs/gemini_4_neon_xhigh/renders_blind/manifest.json',
]:
    b = pathlib.Path(p).read_bytes().replace(b'\r\n', b'\n')
    print(hashlib.sha256(b).hexdigest(), len(b), p)"
```

## Mandatory Post-Edit Re-Run Checklist

每次修改 `scripts/blind_eval_web.py` 后，按顺序重跑以下全部条目并确认全绿：

- [x] **1. 语法与单元测试门禁**：
  ```bash
  python -m py_compile scripts/blind_eval_web.py bench/test_blind_eval_web.py
  python -m unittest bench/test_blind_eval_web.py bench/test_eval_agents.py -v
  ```
- [x] **2. 双盲隔离与图片资产一致性**：
  - 确认 `GET /api/ballot` 响应中不包含任何模型名、arm 名（`deepseek` / `neon` / `gemini`）或原始文件路径，仅暴露随机一次性 `token`；
  - 确认 `/api/img/<token>` 优先从 `renders_blind/*.webp` 提供统一白天零水印渲染，且 40 张图片与两个 `renders_blind/manifest.json` 内记录的 SHA-256 一致。
- [x] **3. 防刷票与隐私保护**：
  - 同浏览器重复对同一任务投票返回 `409`（HttpOnly Cookie 绑定）；
  - 同 IP（加盐 SHA-256，不落明文）超过单题票数上限或触发滑动窗口限流返回 `429`；
  - `GET /api/results` 与 `GET /api/export/votes.jsonl` 不泄露明文 IP、Cookie 或 User-Agent。
- [x] **4. 评测边界声明与下游统计闭环**：
  - 投票页与结果页均展示口径声明：`This is a product-configuration comparison (recommended stack per model tier), not a bare-model benchmark. For model capability, refer to external leaderboards.`；
  - 导出的 JSONL 可直接经 `bench/eval_agents.py --pairwise` 计算 Wilson 95% 置信区间与 Bradley-Terry 得分且对账无误。
- [x] **5. 刷新 SHA-256 锚点并通过文档同步门禁**：
  - 更新上表中的 `LF Bytes` 与 `SHA-256 (LF)`；
  - 执行 `python scripts/check_docs_sync.py` 返回 `0`（验证 `scripts/blind_eval_web.py` 与本清单 SHA-256 逐字节一致）；
  - 若线上盲评服务正在运行，向公开结果页/公告同步新 SHA-256 与变更说明（或另起新 ballot 批次，不混用旧票）。

## Latest Verification Run Log

- **Date**: `2026-12-11`
- **Engine / Baseline**: `Ouranix v1.7.0`
- **Pinned `scripts/blind_eval_web.py` SHA-256**: `145be2000ec0f84497ee91d9e23f853b9ea38e69b2b9f92a3407723b9bc100e6`
- **Executed Commands & Results**:
  - `python -m py_compile scripts/blind_eval_web.py bench/test_blind_eval_web.py` → **PASS**
  - `python -m unittest bench/test_blind_eval_web.py bench/test_eval_agents.py -v` (incl. standalone isolated folder test with no `bench/eval_agents.py`) → **PASS**
  - 40/40 `renders_blind/*.webp` SHA-256 cross-check against both `renders_blind/manifest.json` → **PASS**
  - `python scripts/check_docs_sync.py` → **PASS**
