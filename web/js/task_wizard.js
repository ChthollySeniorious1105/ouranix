const TEMPLATES = [
    {
        id: "tutorial_5min",
        name: "5 分钟新手教程工程",
        badge: "5-MIN TUTORIAL",
        skill: "零配置内置 · 点开就能跑",
        summary: "一键载入可步入的茶坊小屋工程，直接动手完成 3 个核心任务：改屋顶 → 开窗 → 导出 .litematic。",
        prompt: '请帮我在 Ouranix 中用 hall_box(preset="livable") 建一栋带屋顶、门窗、暖灯和 0 阻断缺陷的新手茶坊，并导出 .litematic 投影。',
        steps: [
            {
                id: "t1",
                title: "1. 改屋顶（平直木顶 → 青黛铜边曲檐顶）",
                desc: "体验命名部件局部重建：只替换 tutorial_roof，完整保留墙体与茶室室内。",
                actionLabel: "执行：改屋顶",
                tutorialStep: "change_roof",
            },
            {
                id: "t2",
                title: "2. 开窗（东/西/北三面全景观景窗）",
                desc: "体验立面细雕：为茶室切出带窗台与挑檐的采光玻璃窗，自动连通玻璃片并保持 0 阻断。",
                actionLabel: "执行：开窗",
                tutorialStep: "open_window",
            },
            {
                id: "t3",
                title: "3. 导出 .litematic 投影进游戏",
                desc: "一键输出 Litematica v7 投影文件，放入 .minecraft/schematics/ 即可在生存或创造模式加载。",
                actionLabel: "执行：导出 .litematic",
                tutorialStep: "export_litematic",
            },
        ],
    },
    {
        id: "single_building",
        name: "整栋单体精建",
        skill: "ouranix_architect_survival / ouranix_architect_color",
        summary: "面向住宅、茶室、教堂、塔楼或地标单体，兼顾重力落地、立体进深与生存可造交付。",
        prompt: '请使用 Ouranix 在独立 world_id 中建造一栋具有清晰勒脚、深凹窗框、挑檐屋顶与可步行室内软装的建筑单体；按 part_id 分段施工（site -> shell -> roof -> interior），每步后调用 ouranix_capture_camera(quality="vanilla") 审图，终审通过 audit_enclosure / audit_interior 后导出 Litematica。',
        steps: [
            {
                id: "s1",
                title: "1. 场地与基座定调",
                desc: "先定 MC 版本与地基地形，铺实石勒脚避免悬空。",
                actionLabel: "打开建筑工坊",
                action: "toggleArchDock",
            },
            {
                id: "s2",
                title: "2. 主体骨架与参数化屋顶",
                desc: "使用 part_id 分件建造主体与曲率屋顶，拒绝光板平墙。",
                actionLabel: "查看部件面板",
                action: "togglePartsDock",
            },
            {
                id: "s3",
                title: "3. 室内剖切与原版验色",
                desc: "用 Y 剖切检查室内动线，切原版着色器验真实色差。",
                actionLabel: "打开 3D 剖切",
                action: "toggleClipDock",
            },
            {
                id: "s4",
                title: "4. 气密/浮空体检与导出",
                desc: "执行体检清零漏风/浮空，导出 Litematica / 蓝图 / BOM。",
                actionLabel: "打开 3D 体检",
                action: "toggleAuditDock",
            },
        ],
    },
    {
        id: "building_complex",
        name: "建筑群总体规划",
        skill: "ouranix_architect_complex",
        summary: "面向城邦、古镇、宫殿院落、维多利亚蒸汽街区与悬崖堡垒，严格反“摊大饼”与反火柴盒配楼。",
        prompt: "请加载 ouranix_architect_complex 技能规划建筑群：保持 55%-75% 建筑/绿水图底占比（单跨空地 <=14x14）、真实街道/运河断面、Hero/Secondary/L3 模块化配楼三阶体量（零火柴盒、统一 60/30/10 色谱）、全部分段带 part_id 便于隔离返修，并强制拍 1.62m 街景原版近拍验收。",
        steps: [
            {
                id: "c1",
                title: "1. 图底密度与 2D 规划",
                desc: "划分道路/运河断面、台地高差与主次地块，防空旷灰广场。",
                actionLabel: "打开 2D 规划画板",
                action: "openPlanModal",
            },
            {
                id: "c2",
                title: "2. 主地标与次级锚点分件",
                desc: "每栋核心建筑与桥梁绑定独立 part_id，支持定向局部返修。",
                actionLabel: "打开部件隔离",
                action: "togglePartsDock",
            },
            {
                id: "c3",
                title: "3. L3 模块化配楼与街景小品",
                desc: "背景配楼必须带勒脚/腰线/凹窗/挑檐，小品成组贴靠路缘。",
                actionLabel: "打开资产库",
                action: "toggleLibCard",
            },
            {
                id: "c4",
                title: "4. 原版 1.62m 街景走查验收",
                desc: "切原版着色器并按 F 第一人称走查桥栏、管道与远景配楼。",
                actionLabel: "切换原版着色器",
                action: "toggleVanillaMode",
            },
            {
                id: "c5",
                title: "5. 全局解算与打包交付",
                desc: "自动对齐全部栏杆/管道/楼梯后保存快照并导出存档或投影。",
                actionLabel: "打开 3D 体检",
                action: "toggleAuditDock",
            },
        ],
    },
    {
        id: "renovate_existing",
        name: "现有存档导入精装",
        skill: "ouranix_architect_survival",
        summary: "导入已有 .litematic / .schem / .mca / .ouranix 工程，进行问题体检、3D 标点批注、局部修补与无损回写。",
        prompt: '请先对当前导入建筑运行 ouranix_inspect_region(mode="audit_enclosure" / "audit_interior" / "audit_floating") 并读取 ouranix_get_annotations 获取用户 3D 标点需求，按 part_id 对局部区域精细返修，保留未改动结构，最后保存并导出。',
        steps: [
            {
                id: "r1",
                title: "1. 导入现有投影或存档",
                desc: "上传 .litematic / .schem / .schematic / .nbt 到当前工作流。",
                actionLabel: "打开导入面板",
                action: "toggleImportCard",
            },
            {
                id: "r2",
                title: "2. 运行结构与室内体检",
                desc: "在 3D 视口用红黄线框标出漏风、浮空与堵塞动线。",
                actionLabel: "运行 3D 体检",
                action: "toggleAuditDock",
            },
            {
                id: "r3",
                title: "3. 3D 标点与笔刷/部件手修",
                desc: "用 Alt+点击 给 AI 留空间批注，或直接用 3D 笔刷与历史回滚微调。",
                actionLabel: "打开 3D 标点",
                action: "togglePinMode",
            },
            {
                id: "r4",
                title: "4. 方案分支对比与导出",
                desc: "可保存方案 A/B 分屏对比效果，满意后一键保存与导出。",
                actionLabel: "打开方案对比",
                action: "toggleVariantDock",
            },
        ],
    },
    {
        id: "reference_recreate",
        name: "参考图复刻",
        skill: "ouranix_architect_survival / ouranix_architect_color",
        summary: "对照照片、概念图或三视图精确复刻比例、体量与色相，采用灰模校准 + 多视角并排比对。",
        prompt: '请按参考图复刻协议执行：先调用 analyze_ref / analyze_multiview 拆解建筑比例与主色板，用 greybox 灰模对齐轮廓并设 part_id，再分段精修立面与屋顶；每阶段用 ouranix_capture_camera(quality="vanilla") 多角度与参考图并排校核。',
        steps: [
            {
                id: "v1",
                title: "1. 锁定版本与色板基调",
                desc: "在顶栏确认目标 MC 版本；若用模组/材质包先加载并预览贴图。",
                actionLabel: "打开模组面板",
                action: "toggleModCard",
            },
            {
                id: "v2",
                title: "2. 灰模比例与多视角校准",
                desc: "先用大块灰模确认长宽高与屋顶倾角，避免过早陷入细节。",
                actionLabel: "打开激光测距",
                action: "toggleMeasureMode",
            },
            {
                id: "v3",
                title: "3. 材质渐变与细节精雕",
                desc: "用 CIELAB 渐变笔刷与部件分块完成立面浮雕与做旧层次。",
                actionLabel: "打开手修笔刷",
                action: "toggleBrushMode",
            },
            {
                id: "v4",
                title: "4. 离线高清渲染与交付",
                desc: "切原版与光影双检，进渲染工坊出 4K 静帧或轨道视频。",
                actionLabel: "打开渲染工坊",
                action: "openStudioModal",
            },
        ],
    },
];
function isRecord(value) {
    return typeof value === "object" && value !== null && !Array.isArray(value);
}
function readGeneration(value, response) {
    if (!response.ok || !isRecord(value) || value.ok !== true) {
        throw new Error((isRecord(value) && typeof value.error === "string" && value.error) ||
            `HTTP ${response.status}`);
    }
    if (typeof value.world_id !== "string" || !value.world_id)
        throw new Error("生成结果缺少工程 ID");
    const r = isRecord(value.report) ? value.report : {};
    return {
        world_id: value.world_id,
        title: typeof value.title === "string" && value.title
            ? value.title
            : value.world_id,
        report: {
            non_air_blocks: typeof r.non_air_blocks === "number" ? r.non_air_blocks : 0,
            parts_count: typeof r.parts_count === "number" ? r.parts_count : 0,
            verdict: typeof r.verdict === "string" && r.verdict ? r.verdict : "PASS",
            craft_score: typeof r.craft_score === "number" ? r.craft_score : 0,
            craft_grade: typeof r.craft_grade === "string" && r.craft_grade
                ? r.craft_grade
                : "A",
            summary: typeof r.summary === "string" ? r.summary : "",
            defect_budget_summary: typeof r.defect_budget_summary === "string"
                ? r.defect_budget_summary
                : "",
            blocking_defects: typeof r.blocking_defects === "number" ? r.blocking_defects : 0,
            advisory_defects: typeof r.advisory_defects === "number" ? r.advisory_defects : 0,
        },
    };
}
export function initTaskWizard({ showToast, openStudioAction, getViewingWorldId, onWizardGenerated, }) {
    const STORAGE_KEY = "ouranix_task_wizard_state_v1";
    let localGenBusy = false;
    let tutorialBusy = false;
    let tutorialWorldId = "";
    let tutorialStatusMsg = "";
    const localGenCfg = {
        style: "canal_station",
        size: "medium",
        floors: 2,
        include_interior: true,
        include_garden: true,
        create_new_world: true,
    };
    let lastGenSummary = "";
    const state = loadState();
    function loadState() {
        const restored = { activeTemplateId: null, completed: {} };
        try {
            const raw = localStorage.getItem(STORAGE_KEY);
            if (!raw)
                return restored;
            const value = JSON.parse(raw);
            if (!isRecord(value))
                return restored;
            restored.activeTemplateId =
                TEMPLATES.find((t) => t.id === value.activeTemplateId)?.id ?? null;
            if (isRecord(value.completed)) {
                for (const tpl of TEMPLATES) {
                    for (const step of tpl.steps) {
                        const key = `${tpl.id}:${step.id}`;
                        const done = value.completed[key];
                        if (typeof done === "boolean")
                            restored.completed[key] = done;
                    }
                }
            }
        }
        catch {
            /* Storage can be unavailable or contain an older, invalid entry. */
        }
        return restored;
    }
    function saveState() {
        try {
            localStorage.setItem(STORAGE_KEY, JSON.stringify(state));
        }
        catch (_) { }
    }
    function getTemplate(id) {
        return TEMPLATES.find((t) => t.id === id) || TEMPLATES[0];
    }
    function countDone(tpl) {
        return tpl.steps.filter((s) => !!state.completed[`${tpl.id}:${s.id}`])
            .length;
    }
    function syncTopPill() {
        const pill = document.getElementById("taskWizardProgressPill");
        const lbl = document.getElementById("taskWizardProgressText");
        if (!pill)
            return;
        if (!state.activeTemplateId) {
            pill.hidden = true;
            return;
        }
        const tpl = getTemplate(state.activeTemplateId);
        const done = countDone(tpl);
        pill.hidden = false;
        if (lbl)
            lbl.textContent = `${tpl.name} · ${done}/${tpl.steps.length}`;
    }
    async function copyPromptText(text) {
        try {
            await navigator.clipboard.writeText(text);
            showToast("已复制起始提示词", 2600);
        }
        catch (_) {
            showToast("复制失败，请手动选中复制。", 2400);
        }
    }
    function renderWizard() {
        const cardsBox = document.getElementById("taskWizardCards");
        const detailBox = document.getElementById("taskWizardDetail");
        const selectedId = state.activeTemplateId || TEMPLATES[0].id;
        const activeTpl = getTemplate(selectedId);
        if (cardsBox) {
            cardsBox.textContent = "";
            for (const tpl of TEMPLATES) {
                const card = document.createElement("button");
                card.type = "button";
                card.className = "tw-card";
                card.dataset.template = tpl.id;
                card.setAttribute("aria-pressed", String(tpl.id === selectedId));
                if (tpl.id === selectedId)
                    card.classList.add("active");
                const top = document.createElement("div");
                top.className = "tw-card-top";
                const name = document.createElement("strong");
                name.textContent = tpl.name;
                const tag = document.createElement("span");
                tag.className = "tw-card-badge";
                const done = countDone(tpl);
                tag.textContent = `${done}/${tpl.steps.length}`;
                top.appendChild(name);
                top.appendChild(tag);
                const desc = document.createElement("div");
                desc.className = "tw-card-desc";
                desc.textContent = tpl.summary;
                card.appendChild(top);
                card.appendChild(desc);
                card.addEventListener("click", () => {
                    state.activeTemplateId = tpl.id;
                    saveState();
                    renderWizard();
                    cardsBox
                        .querySelector(".tw-card.active")
                        ?.focus({ preventScroll: true });
                    syncTopPill();
                });
                cardsBox.appendChild(card);
            }
        }
        if (detailBox) {
            detailBox.textContent = "";
            const header = document.createElement("div");
            header.className = "tw-detail-head";
            const titleWrap = document.createElement("div");
            const hTitle = document.createElement("div");
            hTitle.className = "tw-detail-title";
            hTitle.textContent = `${activeTpl.name}（推荐技能：${activeTpl.skill}）`;
            const done = countDone(activeTpl);
            const hSub = document.createElement("div");
            hSub.className = "tw-detail-sub";
            hSub.textContent = `阶段进度：${done} / ${activeTpl.steps.length} 已完成`;
            titleWrap.appendChild(hTitle);
            titleWrap.appendChild(hSub);
            const copyBtn = document.createElement("button");
            copyBtn.type = "button";
            copyBtn.className = "mini-btn warn-primary";
            copyBtn.textContent = "复制 AI 开局提示词";
            copyBtn.addEventListener("click", () => copyPromptText(activeTpl.prompt));
            header.appendChild(titleWrap);
            header.appendChild(copyBtn);
            detailBox.appendChild(header);
            // 5-Minute Interactive Tutorial Project Card (zero AI Agent, 1-click load + 3 live steps!)
            if (activeTpl.id === "tutorial_5min") {
                const tutCard = document.createElement("div");
                tutCard.className = "tw-local-gen";
                const tutHead = document.createElement("div");
                tutHead.className = "tw-local-gen-head";
                const tutTitle = document.createElement("strong");
                tutTitle.textContent = "5 分钟茶坊教程 · 点开就能跑（零配置）";
                const tutSub = document.createElement("span");
                tutSub.textContent =
                    "先载入内置茶坊工程，再依次点下方 3 步体验：改屋顶 → 开窗 → 导出 .litematic";
                tutHead.appendChild(tutTitle);
                tutHead.appendChild(tutSub);
                tutCard.appendChild(tutHead);
                const tutRow = document.createElement("div");
                tutRow.className = "tw-local-gen-opts";
                const loadBtn = document.createElement("button");
                loadBtn.type = "button";
                loadBtn.className = "mini-btn primary";
                loadBtn.disabled = tutorialBusy;
                loadBtn.textContent = tutorialBusy
                    ? "正在载入茶坊工程..."
                    : tutorialWorldId
                        ? "重新载入教程茶坊工程"
                        : "第一步：一键载入教程茶坊工程";
                loadBtn.addEventListener("click", async () => {
                    if (tutorialBusy)
                        return;
                    tutorialBusy = true;
                    renderWizard();
                    try {
                        const res = await fetch("/api/wizard/tutorial", {
                            method: "POST",
                            headers: { "Content-Type": "application/json" },
                            body: JSON.stringify({ create_new_world: true }),
                        });
                        const data = readGeneration(await res.json(), res);
                        tutorialWorldId = data.world_id;
                        state.activeTemplateId = "tutorial_5min";
                        state.completed["tutorial_5min:t1"] = false;
                        state.completed["tutorial_5min:t2"] = false;
                        state.completed["tutorial_5min:t3"] = false;
                        saveState();
                        syncTopPill();
                        const r = data.report;
                        tutorialStatusMsg = `${r.summary || "已载入教程茶坊"}（${r.non_air_blocks} 方块 · ${r.parts_count} 个命名部件 · ${r.defect_budget_summary || "0 项阻断"}）`;
                        showToast(tutorialStatusMsg, 4000);
                        await onWizardGenerated?.(data.world_id);
                    }
                    catch (err) {
                        showToast(`载入教程工程失败：${err instanceof Error ? err.message : String(err)}`, 3600);
                    }
                    finally {
                        tutorialBusy = false;
                        renderWizard();
                    }
                });
                tutRow.appendChild(loadBtn);
                tutCard.appendChild(tutRow);
                if (tutorialStatusMsg) {
                    const stat = document.createElement("div");
                    stat.className = "tw-local-gen-stat";
                    stat.textContent = tutorialStatusMsg;
                    tutCard.appendChild(stat);
                }
                detailBox.appendChild(tutCard);
            }
            // Local Parameterized Execution Card (works offline with ZERO AI Agent required!)
            if (activeTpl.id === "single_building" ||
                activeTpl.id === "building_complex") {
                const genCard = document.createElement("div");
                genCard.className = "tw-local-gen";
                const genHead = document.createElement("div");
                genHead.className = "tw-local-gen-head";
                const genTitle = document.createElement("strong");
                genTitle.textContent = "在本地生成";
                const genSub = document.createElement("span");
                genSub.textContent = "无需连接 AI，生成后可按部件检查。";
                genHead.appendChild(genTitle);
                genHead.appendChild(genSub);
                genCard.appendChild(genHead);
                const row = document.createElement("div");
                row.className = "tw-local-gen-grid";
                const mkSelect = (labelText, opts, value, onChange) => {
                    const lbl = document.createElement("label");
                    lbl.className = "tw-gen-lbl";
                    const sp = document.createElement("span");
                    sp.textContent = labelText;
                    const sel = document.createElement("select");
                    for (const [val, txt] of opts) {
                        const o = document.createElement("option");
                        o.value = String(val);
                        o.textContent = txt;
                        if (String(val) === String(value))
                            o.selected = true;
                        sel.appendChild(o);
                    }
                    sel.addEventListener("change", () => {
                        const selected = opts.find(([val]) => String(val) === sel.value);
                        if (selected)
                            onChange(selected[0]);
                    });
                    lbl.appendChild(sp);
                    lbl.appendChild(sel);
                    return lbl;
                };
                row.appendChild(mkSelect("建筑风格", [
                    ["canal_station", "临水钟楼驿站（砖石+铜顶+运河桥）"],
                    ["chinese_pavilion", "东方园林雅阁（青瓦挑檐+红柱）"],
                    ["gothic_tower", "哥特尖顶塔楼（深板岩+螺旋梯）"],
                    ["timber_manor", "欧式半木庄园（悬挑二层+凹坡顶）"],
                ], localGenCfg.style, (v) => {
                    localGenCfg.style = v;
                }));
                row.appendChild(mkSelect("建筑规模", [
                    ["small", "精致小尺幅 (13x11)"],
                    ["medium", "标准中尺幅 (17x13)"],
                    ["large", "宏大尺幅 (23x17)"],
                ], localGenCfg.size, (v) => {
                    localGenCfg.size = v;
                }));
                row.appendChild(mkSelect("主体层数", [
                    [1, "1 层"],
                    [2, "2 层"],
                    [3, "3 层"],
                ], localGenCfg.floors, (v) => {
                    localGenCfg.floors = v;
                }));
                genCard.appendChild(row);
                const optRow = document.createElement("div");
                optRow.className = "tw-local-gen-opts";
                const mkChk = (labelText, checked, onChange) => {
                    const lbl = document.createElement("label");
                    lbl.className = "tw-gen-chk";
                    const cb = document.createElement("input");
                    cb.type = "checkbox";
                    cb.checked = !!checked;
                    cb.addEventListener("change", () => onChange(cb.checked));
                    const sp = document.createElement("span");
                    sp.textContent = labelText;
                    lbl.appendChild(cb);
                    lbl.appendChild(sp);
                    return lbl;
                };
                optRow.appendChild(mkChk("含可步行室内软装", localGenCfg.include_interior, (v) => {
                    localGenCfg.include_interior = v;
                }));
                optRow.appendChild(mkChk("含庭院/运河造景", localGenCfg.include_garden, (v) => {
                    localGenCfg.include_garden = v;
                }));
                optRow.appendChild(mkChk("新建独立工程", localGenCfg.create_new_world, (v) => {
                    localGenCfg.create_new_world = v;
                }));
                const runBtn = document.createElement("button");
                runBtn.type = "button";
                runBtn.className = "mini-btn primary";
                runBtn.disabled = localGenBusy;
                runBtn.textContent = localGenBusy ? "正在本地生成..." : "立即本地生成";
                runBtn.addEventListener("click", async () => {
                    if (localGenBusy)
                        return;
                    localGenBusy = true;
                    renderWizard();
                    try {
                        const payload = {
                            ...localGenCfg,
                            world_id: getViewingWorldId?.(),
                        };
                        const res = await fetch("/api/wizard/generate", {
                            method: "POST",
                            headers: { "Content-Type": "application/json" },
                            body: JSON.stringify(payload),
                        });
                        const data = readGeneration(await res.json(), res);
                        const r = data.report;
                        const budgetTxt = r.defect_budget_summary ||
                            `结构：${r.blocking_defects} 项阻断 / ${r.advisory_defects} 项建议`;
                        lastGenSummary = `已生成 ${data.title}：${r.non_air_blocks} 方块 · ${r.parts_count} 个命名部件 · ${r.verdict} · ${budgetTxt}`;
                        showToast(lastGenSummary, 4200);
                        closeTaskWizardModal();
                        await onWizardGenerated?.(data.world_id);
                    }
                    catch (err) {
                        showToast(`本地生成失败：${err instanceof Error ? err.message : String(err)}`, 3600);
                    }
                    finally {
                        localGenBusy = false;
                        renderWizard();
                    }
                });
                optRow.appendChild(runBtn);
                genCard.appendChild(optRow);
                if (lastGenSummary) {
                    const stat = document.createElement("div");
                    stat.className = "tw-local-gen-stat";
                    stat.textContent = lastGenSummary;
                    genCard.appendChild(stat);
                }
                detailBox.appendChild(genCard);
            }
            const list = document.createElement("div");
            list.className = "tw-step-list";
            for (const st of activeTpl.steps) {
                const key = `${activeTpl.id}:${st.id}`;
                const isDone = !!state.completed[key];
                const row = document.createElement("div");
                row.className = "tw-step-row";
                if (isDone)
                    row.classList.add("done");
                const chk = document.createElement("input");
                chk.type = "checkbox";
                chk.checked = isDone;
                chk.setAttribute("aria-label", st.title);
                chk.addEventListener("change", () => {
                    state.activeTemplateId = activeTpl.id;
                    state.completed[key] = chk.checked;
                    row.classList.toggle("done", chk.checked);
                    const progress = `${countDone(activeTpl)} / ${activeTpl.steps.length}`;
                    hSub.textContent = `阶段进度：${progress} 已完成`;
                    const badge = cardsBox?.querySelector(`[data-template="${activeTpl.id}"] .tw-card-badge`);
                    if (badge)
                        badge.textContent = progress;
                    saveState();
                    syncTopPill();
                });
                const textCol = document.createElement("div");
                textCol.className = "tw-step-text";
                const stTitle = document.createElement("div");
                stTitle.className = "tw-step-title";
                stTitle.textContent = st.title;
                const stDesc = document.createElement("div");
                stDesc.className = "tw-step-desc";
                stDesc.textContent = st.desc;
                textCol.appendChild(stTitle);
                textCol.appendChild(stDesc);
                const actBtn = document.createElement("button");
                actBtn.type = "button";
                actBtn.className = "mini-btn";
                const tutorialStep = "tutorialStep" in st ? st.tutorialStep : undefined;
                actBtn.disabled = !!tutorialStep && tutorialBusy;
                actBtn.textContent = st.actionLabel;
                actBtn.addEventListener("click", async () => {
                    state.activeTemplateId = activeTpl.id;
                    saveState();
                    syncTopPill();
                    if (tutorialStep) {
                        if (tutorialBusy)
                            return;
                        tutorialBusy = true;
                        renderWizard();
                        try {
                            let targetWorld = tutorialWorldId || getViewingWorldId?.() || "";
                            if (!tutorialWorldId) {
                                const initRes = await fetch("/api/wizard/tutorial", {
                                    method: "POST",
                                    headers: { "Content-Type": "application/json" },
                                    body: JSON.stringify({ create_new_world: true }),
                                });
                                const initData = readGeneration(await initRes.json(), initRes);
                                tutorialWorldId = initData.world_id || targetWorld;
                                targetWorld = tutorialWorldId;
                                await onWizardGenerated?.(targetWorld);
                            }
                            if (tutorialStep === "export_litematic") {
                                const expRes = await fetch("/api/export_litematic", {
                                    method: "POST",
                                    headers: { "Content-Type": "application/json" },
                                    body: JSON.stringify({
                                        world_id: targetWorld,
                                        name: "tutorial_teahouse",
                                    }),
                                });
                                const expRaw = await expRes.json();
                                const expData = isRecord(expRaw) ? expRaw : {};
                                if (!expRes.ok ||
                                    (typeof expData.error === "string" && expData.error)) {
                                    throw new Error((typeof expData.error === "string" && expData.error) ||
                                        `HTTP ${expRes.status}`);
                                }
                                const meta = isRecord(expData.litematic)
                                    ? expData.litematic
                                    : {};
                                const filename = typeof meta.filename === "string" && meta.filename
                                    ? meta.filename
                                    : "tutorial_teahouse.litematic";
                                const dims = Array.isArray(meta.dimensions)
                                    ? meta.dimensions.join("x")
                                    : "";
                                const sizeKb = typeof meta.size_kb === "number" ? meta.size_kb : 0;
                                state.completed[key] = true;
                                saveState();
                                syncTopPill();
                                tutorialStatusMsg = `任务 3 完成：已导出 ${filename}（${dims} · ${sizeKb} KB）`;
                                showToast(tutorialStatusMsg, 4200);
                                if (typeof expData.download_url === "string" &&
                                    expData.download_url) {
                                    const a = document.createElement("a");
                                    a.href = expData.download_url;
                                    a.download = filename;
                                    a.click();
                                }
                            }
                            else {
                                const stepRes = await fetch("/api/wizard/tutorial_step", {
                                    method: "POST",
                                    headers: { "Content-Type": "application/json" },
                                    body: JSON.stringify({
                                        world_id: targetWorld,
                                        step: tutorialStep,
                                    }),
                                });
                                const stepRaw = await stepRes.json();
                                const stepData = isRecord(stepRaw) ? stepRaw : {};
                                if (!stepRes.ok || stepData.ok !== true) {
                                    throw new Error((typeof stepData.error === "string" && stepData.error) ||
                                        `HTTP ${stepRes.status}`);
                                }
                                const r = isRecord(stepData.report) ? stepData.report : {};
                                const summary = typeof r.summary === "string" && r.summary
                                    ? r.summary
                                    : "已完成";
                                const budget = typeof r.defect_budget_summary === "string" &&
                                    r.defect_budget_summary
                                    ? r.defect_budget_summary
                                    : "0 项阻断";
                                state.completed[key] = true;
                                saveState();
                                syncTopPill();
                                tutorialStatusMsg = `${summary}（${budget}）`;
                                showToast(tutorialStatusMsg, 4000);
                                await onWizardGenerated?.(targetWorld);
                            }
                        }
                        catch (err) {
                            showToast(`教程步骤执行失败：${err instanceof Error ? err.message : String(err)}`, 3600);
                        }
                        finally {
                            tutorialBusy = false;
                            renderWizard();
                        }
                        return;
                    }
                    closeTaskWizardModal();
                    if ("action" in st)
                        openStudioAction?.(st.action);
                });
                row.appendChild(chk);
                row.appendChild(textCol);
                row.appendChild(actBtn);
                list.appendChild(row);
            }
            detailBox.appendChild(list);
        }
    }
    function openTaskWizardModal() {
        renderWizard();
        document
            .querySelector("#taskWizardBackdrop")
            ?.showModal();
    }
    function closeTaskWizardModal() {
        document.querySelector("#taskWizardBackdrop")?.close();
    }
    function clearActiveTaskWizard() {
        state.activeTemplateId = null;
        state.completed = {};
        saveState();
        syncTopPill();
        renderWizard();
        showToast("已重置任务向导进度", 1800);
    }
    window.OuranixUI?.registerActions({
        openTaskWizardModal,
        closeTaskWizardModal,
        clearActiveTaskWizard,
    });
    syncTopPill();
    return { openTaskWizardModal, closeTaskWizardModal };
}
