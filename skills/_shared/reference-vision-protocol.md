# 单图与多视角无盲区识图、正交锁型与并排误差校核协议（v0.9.1 Master Vision Protocol）

**核心理念**：大模型“扫一眼照片就直接堆方块”必然导致**轮廓歪斜、尺度硬塞糊掉细节、脑内转置立面错位、改正面崩侧面**。无论用户提供的是 **单张参考图** 还是 **2–6 张多视角图（正/背/左/右/顶/斜视）**，一律严格使用 Ouranix 原生零依赖视觉引擎执行**“主动切片/轮廓拆解 → 共享标高与体素尺度锁定 → 垂直立面直绘 → 轮廓叠图与定量色差闭环”**！

---

## 一、单图参考强化闭环（Single-Image High-Fidelity Flow）

当用户只给 **1 张参考图** 时，严禁只看压缩原图就猜尺寸和材质：

### 1. 一键拆解（`analyze_ref` 前景紧框高分切片 + 几何测算 + `refspec.json` 落盘契约）
```json
{
  "tool": "ouranix_capture_camera",
  "arguments": {
    "preset": "analyze_ref",
    "reference_image": "<参考图本地路径>",
    "ref_view": "all",
    "images": "paths",
    "width": 1280,
    "height": 840
  }
}
```
- **零 7MB 截断（默认 `images: "paths"`）**：`analyze_ref` / `analyze_multiview` / `visual_hull` / `multiview_diff`（及所有 Pure-TCP 相机调用）默认 **`images: "paths"`**——切片 PNG 写盘后仅在独立 JSON 中返回 `images` / `saved_paths` 路径，绝不内联数 MB base64 撑爆 Pure-TCP 或上下文；仅当 MCP 视觉客户端需要内联图块时显式传 **`images: "inline"`**，只要结构数据时传 **`images: "none"`**。
- **自动落盘 `refspec.json` + Hash 绑定**：调用 `analyze_ref` / `analyze_multiview` 会自动计算原图 `image_sha256` 与规范 `refspec_sha256`，把测得的 `bays` / `datum` / `pitch` 持久化写入工程 **`projects/<world_id>/refspec.json`**（同步嵌入 `.ouranix` 快照并在每个建筑部件与 `.recipe.json` 构筑步骤上记录 `refspec_sha256`）；如需按目测人工校准开间/标高/坡度，调用 `ouranix_inspect_region(mode="set_refspec", refspec={bays, datum, pitch})` 即可更新并落盘。
- **可执行审计契约（不再只是口头约定）**：只要世界声明了 `refspec`，`audit_craft` 会自动校验：① `bays` / `datum` / `pitch` 三项是否完整记录（缺项报红 `REFSPEC_INCOMPLETE`）；② 实际建出的主立面开间数、檐脊标高比、屋面坡度是否符合 `refspec`（偏离报红 `REFSPEC_BAYS_MISMATCH` / `REFSPEC_DATUM_MISMATCH` / `REFSPEC_PITCH_MISMATCH`）；③ 是否真正执行过参考图视觉 Diff（`compare_image` 或 `multiview_diff`，跳过直接报红 `REFSPEC_DIFF_SKIPPED`）。
引擎会一次性返回（全部内建抗水印/抗云海连通域清洗）：
- **图 1（`grid`）**：`A1–C3` 九宫格 + `10%–90%` 边缘标尺 + 左右 `15%` 黄色边缘提醒线（`ref_view="all"` 时同步标出金色 `S1..S4` 显著细节框）；
- **图 2（`crops_2x2`）**：**前景聚焦 `2×2` 高分重叠切片**（中心 `16%` 重叠不切门窗）；
- **`architectural_structure`（建筑结构解析）**：自动给出 **`symmetry_score_pct` / `mirror_axis_x_pct`**（对称判断）、**`detected_horizontal_bays`**（垂直开间/柱列数）、**`roof_pitch_deg` & `mc_roof_step_ratio`**（屋顶斜率直接映射原版阶梯比 `1:2` / `1:1` / `2:1` / `3:1`）与 **`suggested_y_datum_table`**（层高 Y 基准表）；
- **`lighting_profile` & `albedo_debiased_palette`（光影去偏色双套配材）**：自动识别参考图时段（`day`/`sunset`/`twilight`/`night`）与光影色偏（如冷青雾/暖黄昏），按色度适应去偏后输出 **受光主材 `sunlit_vanilla` + 阴影过渡材 `shadow_companion`**，绝不被 Shader 阴影带偏；
- **`depth_layers`（单图 2.5D 景深分层）**：直接输出 `L1 前景门廊/台阶` → `L2 壁柱凹凸` → `L3 主墙面` → `L4 内凹窗洞` → `L5 后退高塔/屋顶` 建议前后退进格数，防止单图被压成纸片墙；
- **`single_view_geometry`**：抗水印后的真实 `fg_bbox_pct`、`aspect_w_over_h`、`peak_x_pct`、`skyline_profile_16`、`high_detail_tiles` 与 `recommended_scale_blocks`。

> **精准看清所有关键构件**：首发推荐 **`ref_view: "all"`**（或单独调 **`ref_view: "salient_crops"`** / **`"edges"`**）——自动通过 Sobel 边缘熵 + NMS 完整框出 Top-4 高细节英雄构件（大门、玫瑰窗、塔冠等，绝不劈开主体）做 1:1 完整特写！

### 2. 动工前必清点「5 区分带清单」
1. `A1–C3` 逐格清点 + 左右 `15%` 黄线外配景（树、灯、围墙、路牌、柴堆绝不漏）；
2. 直接锁定 `architectural_structure` 给出的 **开间数、对称轴、屋顶阶梯比、Y 标高表** 与 `depth_layers` 景深层次；
3. **合理体素尺度规则**：除非用户明确限定微缩尺寸（如 `≤16³`），否则参考图只要含拱门、弧顶、老虎窗、多窗棂或雕花线脚，优先采用 `recommended_scale_blocks`（通常宽 `24–48` 格，门 `2×3` 或 `3×4`），保证几何有足够体素表达真实曲线与层次；
4. 明确写出**参考图未拍到的背面、侧面与室内**如何延续同一套开间与材质语汇；
5. **垂直立面直绘**：优先用 `ouranix_set_blocks` 的 **`plane: "xy"`（前后立面）** 和 **`plane: "zy"`（左右立面）**，按照片自上而下直接竖画立面字符图（按景深 `dz`/`dx` 从外饰 `d=+2` 贴到墙芯 `d=0`），彻底消灭脑内转置错位！

### 3. 单图并排语义热图 + 自动机位拟合 + 3D 坐标级修复雷达（`compare_image`）
```json
{
  "tool": "ouranix_capture_camera",
  "arguments": {
    "cam": [...], "look_at": [...], "fov": 44,
    "time_of_day": "auto",
    "auto_match_camera": true,
    "compare_image": "<参考图本地路径>",
    "diff_mode": "semantic_edges",
    "overlay_grid": true,
    "overlay_axes": true
  }
}
```
- **`auto_match_camera: true`** 自动微调机位 `(yaw/pitch/dist/fov)` 对齐参考轮廓；**`time_of_day: "auto"`** 自动匹配参考图时段光照；
- **`diff_mode: "semantic_edges"`**（或 `"semantic"` / `"edge_overlay"`）同步叠加 **青=漏建体块 / 洋红=多余体块 / 琥珀=材质偏色** 三通道热图与参考图 Sobel 结构线；
- 同时读取返回的 **`diff_metrics`**：
  - `aligned_silhouette_iou_pct`（消除构图偏移后的真实形体相似度）、`framing_offset_pct`、`aspect_verdict`、`skyline_mae_pct`；
  - **`fix_boxes_world`**（通过光线追踪 Z-Buffer 反投影直接给出的精确 3D 世界坐标修复框 `[x0,y0,z0,x1,y1,z1]` + 当前方块 + 建议替换为哪些原版方块）与 `worst_cells`——**按 3D 坐标外科手术式逐条精修后再复拍确认**！

---

## 二、多视角参考图 & 海量视频帧「三段锁型法」（Multi-View 3-Pass Lock · 2–240+ 张图必走！）

当用户提供了 **2–240+ 张多视角图片或视频抽帧目录** 时，**严禁逐张零散建完一面再拼下一面！** 必须按以下 4 步强锁定 3D 一致性：

### Pass 0 · 百图自动精选 + 多视角配准融合 + 彩色 Visual Hull 3D 包络
1. **多视角自动精选与总控图板（`preset="analyze_multiview"`）**：
   - 若有几十上百张图或视频帧目录，直接传 **`image_dir: "<文件夹路径>"`** + **`auto_curate: true`** + **`max_views: 6..12`**，Pure-Rust 自动过滤模糊过渡帧（Laplacian 清晰度）、64 位 dHash 去重、按视角分类（`front_wide` / `facade_closeup` / `oblique_34` / `top_plan` / `interior`）挑出信息最互补的 6–12 张！
   - 若已精选 2–6 张图，直接传 `views: [{ref, view, label}, ...]`：一次输出带共享水平 `Y` 标高参考线的多视角总控板、**跨视角融合去偏色 `fused_albedo_vanilla_palette`**、每视角对称/开间/坡度 `structure` 与 `recommended_3d_scale_blocks`。
2. **多视角彩色剪影反投 3D 包络笼（`preset="visual_hull"`，严格正交视角门控）**：
   - **视角前提**：`visual_hull` **只接受明确标定、覆盖至少 2 条正交轴的正/侧/背/顶正交视图**（`front` / `back` + `left` / `right` / `side` / `top`）。若输入缺少 `view`、标记为 `unknown`/`auto`/`3/4`/`front_right`/`oblique`/`perspective`/`phone`、或仅有单轴视角（如仅正+背），引擎会**直接拒绝生成包络与 `place_guide`，自动降级为 `structure_only` 结构解析**并明示需要正/侧/背/顶正交图，杜绝 3/4 透视或手机随拍产出畸变包络。
   ```json
   {
     "tool": "ouranix_capture_camera",
     "arguments": {
       "preset": "visual_hull",
       "images": "paths",
       "views": [
         { "ref": "<正面图>", "view": "front" },
         { "ref": "<右面图>", "view": "right" },
         { "ref": "<背面图>", "view": "back"  },
         { "ref": "<左面图>", "view": "left"  }
       ],
       "target_width": 28,
       "colorize_hull": true,
       "place_guide": false
     }
   }
   ```
   纯算法反投多视角剪影，输出精确 3D 尺寸 `derived_dims_whd`、`ascii_front_elevation_xy` / `ascii_side_elevation_zy` / 3 层 `XZ` 平面草图；开启 **`colorize_hull: true`** 后还会把去偏色参考图反投到外壳表面生成 **真实原版配色 3D 参考壳**（`place_guide: true` 可一键放入世界并随时撤销）。
3. **锁死唯一「共享坐标系 + Y 标高基准表」**：
   - 明确 `front_axis`（默认 `"+z"`，正面朝南），用**共有地标（如烟囱/塔楼/挑檐）交叉验真四面左右关系，杜绝镜像写反**；
   - 写死全建筑共用的一组标高：`ground_y`、`plinth_top_y`、`win1_bot_y`、`win1_top_y`、`eave_y`、`floor2_y`、`ridge_y`、`peak_y`。

### Pass 1 · 纯灰模锁四面大轮廓（绝不先贴细节！）
- 先只建干净的结构灰模/主墙体块、屋面斜坡、耳房/附屋、烟囱、老虎窗与门窗开洞；
- 立刻调用 **`preset="multiview_diff"`**（配合 **`auto_match_camera: true`** + **`diff_mode: "semantic_edges"`** + **`time_of_day: "auto"`**）+ **`preset="ortho_elevations"`（真·正交无畸变四立面）**：
  ```json
  {
    "tool": "ouranix_capture_camera",
    "arguments": {
      "preset": "multiview_diff",
      "front_axis": "+z",
      "projection": "ortho",
      "diff_mode": "edge_overlay",
      "overlay_grid": true,
      "overlay_axes": true,
      "views": [
        { "ref": "<正面图>", "view": "front" },
        { "ref": "<右面图>", "view": "right" },
        { "ref": "<背面图>", "view": "back"  },
        { "ref": "<左面图>", "view": "left"  }
      ]
    }
  }
  ```
  *(若参考图是 3/4 透视视角，改 `projection: "perspective"` 且 `view` 设为 `"front_right"` / `"front_left"` / `"back_right"` / `"back_left"` 或单独为每条 `view` 填精确 `cam`/`look_at`/`fov`！)*
- **门控硬标准**：四行 `REF | RENDER+EDGES` 的宽高比、屋脊倾角、檐高线、烟囱/塔楼位置全部贴合轮廓线后，才进入 Pass 2！

### Pass 2 · 垂直立面 ASCII 精雕（`plane="xy"` & `plane="zy"`）+ 室内与微景观
- 对前/后立面直接用 **`ouranix_set_blocks(plane="xy", origin=..., legend=..., layers=[{dz: 0, rows: [...]}, {dz: 1, rows: [...]}])`**，**自上而下**直绘拱门、窗棂、百叶、山墙斜梁与外凸线脚；
- 对左/右立面直接用 **`ouranix_set_blocks(plane="zy", origin=..., legend=..., layers=[{dx: 0, rows: [...]}, {dx: 1, rows: [...]}])`**；
- 水平楼板、屋顶细节与室内家具继续用 **`plane="xz"`**，外墙用 `ouranix_replace_blocks(y_gradient=true)` 做定向肌理渐变。

### Pass 3 · 多视角定量找茬终审闭环
1. 再次运行 **`preset="multiview_diff"`（`diff_mode="edge_overlay"`, `overlay_grid=true`）**；
2. 对照每行的 `worst_cells`、`silhouette_iou_pct`、`aspect_verdict` 与 `actionable_hints` 逐格销项精修（改完一面立刻四面同屏复查，确保不顾此失彼）；
3. 跑 **`ouranix_inspect_region(mode="audit_micro")`** 确保 `issue_count == 0` + **`preset="turnaround"`** 检查室内剖面与黄昏灯光 → `ouranix_resolve_world` → `ouranix_save_world` → 导出交付！
