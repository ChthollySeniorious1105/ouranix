"use strict";
(() => {
    function element(id, type = HTMLElement) {
        const node = document.getElementById(id);
        if (!(node instanceof type))
            throw new Error(`Invalid manual element: #${id} (${type.name})`);
        return node;
    }
    // =========================================================================
    // OPTIONAL 8-BIT ORE UI CLICK SFX
    // =========================================================================
    function uiIcon(id) {
        return `<svg class="ui-ico" aria-hidden="true"><use href="#ico-${id}"/></svg>`;
    }
    let soundEnabled = false;
    let audioCtx = null;
    function playClick(pitch = 520) {
        if (!soundEnabled)
            return;
        try {
            if (!audioCtx) {
                const legacy = window;
                const Audio = typeof AudioContext === "function"
                    ? AudioContext
                    : legacy.webkitAudioContext;
                if (!Audio)
                    return;
                audioCtx = new Audio();
            }
            const osc = audioCtx.createOscillator();
            const gain = audioCtx.createGain();
            osc.type = "square";
            osc.frequency.setValueAtTime(pitch, audioCtx.currentTime);
            osc.frequency.exponentialRampToValueAtTime(pitch * 0.62, audioCtx.currentTime + 0.045);
            gain.gain.setValueAtTime(0.045, audioCtx.currentTime);
            gain.gain.exponentialRampToValueAtTime(0.001, audioCtx.currentTime + 0.05);
            osc.connect(gain);
            gain.connect(audioCtx.destination);
            osc.start();
            osc.stop(audioCtx.currentTime + 0.055);
        }
        catch (_) { }
    }
    function toggleSound() {
        soundEnabled = !soundEnabled;
        const button = element("btnSoundToggle", HTMLButtonElement);
        button.innerHTML = uiIcon(soundEnabled ? "sound-on" : "sound-off");
        button.setAttribute("aria-pressed", String(soundEnabled));
        button.title = soundEnabled ? "关闭音效" : "开启音效";
        if (soundEnabled)
            playClick(660);
    }
    // =========================================================================
    // TOAST & CLIPBOARD
    // =========================================================================
    let toastTimer;
    function showToast(title, msg) {
        const el = element("oreToast");
        element("toastTitle").innerText = title;
        element("toastMsg").innerText = msg;
        el.classList.add("show");
        clearTimeout(toastTimer);
        toastTimer = window.setTimeout(() => el.classList.remove("show"), 2600);
    }
    function copyText(str) {
        playClick(640);
        if (navigator.clipboard && navigator.clipboard.writeText) {
            navigator.clipboard
                .writeText(str)
                .then(() => showToast("已复制", ""))
                .catch(() => fallbackCopy(str));
        }
        else {
            fallbackCopy(str);
        }
    }
    function fallbackCopy(str) {
        const ta = document.createElement("textarea");
        ta.value = str;
        document.body.appendChild(ta);
        ta.select();
        try {
            document.execCommand("copy");
            showToast("已复制", "");
        }
        catch (_) {
            showToast("提示", "请手动全选复制");
        }
        document.body.removeChild(ta);
    }
    // =========================================================================
    // NAVIGATION
    // =========================================================================
    function switchPage(pageId) {
        const page = document.getElementById("page-" + pageId);
        if (!page?.classList.contains("ore-page"))
            return;
        playClick(540);
        document
            .querySelectorAll(".ore-page")
            .forEach((p) => p.classList.remove("active"));
        document.querySelectorAll(".ore-nav-btn").forEach((b) => {
            const active = b.getAttribute("data-page") === pageId;
            b.classList.toggle("active", active);
            if (active)
                b.setAttribute("aria-current", "page");
            else
                b.removeAttribute("aria-current");
        });
        page.classList.add("active");
        window.scrollTo({ top: 0, behavior: "instant" });
    }
    // =========================================================================
    // SETUP, DIRS, MCP CONFIG & SKILLS
    // =========================================================================
    function setOsTab(os) {
        playClick(560);
        for (const [key, suffix] of [
            ["win", "Win"],
            ["mac", "Mac"],
            ["linux", "Linux"],
        ]) {
            element("osGuide" + suffix).style.display = os === key ? "block" : "none";
            element("osBtn" + suffix).className =
                "ore-btn ore-btn-sm " +
                    (os === key ? "ore-btn-active-tab" : "ore-btn-dark");
        }
    }
    const DIR_MAP = [
        [
            "assets/",
            "首次运行只初始化缺失的净室元数据与结构原子库，不覆盖已有文件；原版贴图从本机 client_jars/ 提取，未提供时使用程序化图集。",
        ],
        [
            "configs/",
            "发行包附带的 AI 客户端 MCP 配置模板（Claude Code / Codex / Cursor / Gemini CLI / OpenCode / VS Code / Stdio）。",
        ],
        [
            "ouranix_tcp.py",
            "发行包根目录附带零依赖 Pure-TCP Python SDK；源码中的共享工具位于 scripts/。",
        ],
        [
            "skills/",
            "随发行包附带 ouranix_weak/SKILL.md；完整 13 套 Skill 统一打包在 Ouranix-v<版本>-Skills-All.zip，可用 ouranix connect 一键安装或交由 AI 读手册挑装。",
        ],
        [
            "library/",
            "持久化 3D 资产库（.litematic + 缩略图 + metadata）；可按需调用 seed_starter_library 初始化 6 套模块化种子。",
        ],
        [
            "mods/",
            "放入 NeoForge / Fabric / Quilt / Forge 模组 .jar，重启或调用 ouranix_import_mod 解析模型与贴图。",
        ],
        [
            "projects/",
            "保存与自动备份的 .ouranix 工程存档（内嵌方块、群系、方块实体、展示实体与自定义头颅像素）。",
        ],
        [
            "resourcepacks/",
            "放入或上传 16×/32×/64× HD 资源包 .zip，视口与渲染即时生效。",
        ],
        [
            "exports/",
            "导出的 .litematic / .schem / .mca / 网页蓝图 / 离线 3D .html / .glb / BOM / 截图与视频。",
        ],
        [
            "client_jars/",
            "自行提供的正版 Minecraft 客户端 .jar；Ouranix 不分发 Mojang 贴图或客户端文件。",
        ],
        [
            "内嵌前端",
            "Studio、Three.js 与 /manual 均来自二进制，不生成 web/。可用 --web-dir / OURANIX_WEB_DIR 显式覆盖，缺失资源回退内嵌版。",
        ],
        [
            "ouranix_config.json",
            "本地用户偏好的原子持久化：微扰开关与强度、默认 MC 版本、视口时间、着色模式与最近活跃世界。",
        ],
    ];
    function initDirs() {
        element("dirPills").innerHTML = DIR_MAP.map(([name], i) => `<button class="ore-btn ore-btn-sm ${i === 0 ? "ore-btn-active-tab" : "ore-btn-dark"} ore-mono" data-click="selectDir" data-click-args="[${i},&quot;$this&quot;]">${uiIcon("folder")} ${name}</button>`).join("");
        element("dirDesc").innerHTML = `<strong class="ore-mono" style="color:#8CF570;">${DIR_MAP[0][0]}</strong> — ${DIR_MAP[0][1]}`;
    }
    function selectDir(idx, btn) {
        playClick(560);
        document
            .querySelectorAll("#dirPills button")
            .forEach((b) => (b.className = "ore-btn ore-btn-sm ore-btn-dark ore-mono"));
        btn.className = "ore-btn ore-btn-sm ore-btn-active-tab ore-mono";
        element("dirDesc").innerHTML = `<strong class="ore-mono" style="color:#8CF570;">${DIR_MAP[idx][0]}</strong> — ${DIR_MAP[idx][1]}`;
    }
    function renderMcpConfig() {
        const client = element("mcpClientSel", HTMLSelectElement).value;
        const profileSelect = document.getElementById("mcpProfileSel");
        const profile = ((profileSelect instanceof HTMLSelectElement && profileSelect.value) ||
            "progressive").trim();
        const port = (element("mcpPortInp", HTMLInputElement).value || "7860").trim();
        const world = (element("mcpWorldInp", HTMLInputElement).value || "").trim();
        const params = [];
        if (profile === "full")
            params.push("profile=full");
        if (world)
            params.push(`world=${encodeURIComponent(world)}`);
        const q = params.length ? `?${params.join("&")}` : "";
        const httpUrl = `http://127.0.0.1:${port}/mcp${q}`;
        const sseUrl = `http://127.0.0.1:${port}/sse${q}`;
        let out = "";
        if (client === "tcp") {
            const wArg = world ? `, world="${world}"` : ', world="my_weak_build"';
            out =
                `# Pure-TCP 脚本/评测直连（默认监听 tcp://127.0.0.1:7861，零 MCP 协议开销）\n` +
                    `# 1) Python SDK (scripts/ouranix_tcp.py):\n` +
                    `from ouranix_tcp import OuranixTCP\nwith OuranixTCP("127.0.0.1", 7861${wArg}) as c:\n    print(c.status())\n\n` +
                    `# 2) 原生 CLI 命令行：\n` +
                    `ouranix tcp --port 7861${world ? " --world " + world : ""} '{"op":"status"}'`;
        }
        else if (client === "universal") {
            out = JSON.stringify({ mcpServers: { ouranix: { url: httpUrl } } }, null, 2);
        }
        else if (client === "claude") {
            out =
                `# 方式 1：命令行一键注册\nclaude mcp add --transport http ouranix "${httpUrl}"\n\n# 方式 2：项目根目录 .mcp.json\n` +
                    JSON.stringify({ mcpServers: { ouranix: { type: "http", url: httpUrl } } }, null, 2);
        }
        else if (client === "codex") {
            out = `# ~/.codex/config.toml\n[mcp_servers.ouranix]\nurl = "${httpUrl}"`;
        }
        else if (client === "gemini") {
            out =
                `# ~/.gemini/settings.json\n` +
                    JSON.stringify({ mcpServers: { ouranix: { httpUrl } } }, null, 2);
        }
        else if (client === "opencode") {
            out =
                `# opencode.json\n` +
                    JSON.stringify({ mcp: { ouranix: { type: "remote", url: httpUrl } } }, null, 2);
        }
        else if (client === "vscode") {
            out =
                `# .vscode/mcp.json\n` +
                    JSON.stringify({ servers: { ouranix: { type: "http", url: httpUrl } } }, null, 2);
        }
        else if (client === "cline") {
            out =
                `# Cline / Roo Code / Kilo Code\n` +
                    JSON.stringify({ mcpServers: { ouranix: { type: "streamableHttp", url: httpUrl } } }, null, 2);
        }
        else if (client === "sse") {
            out =
                `# Legacy SSE 端点\n` +
                    JSON.stringify({ mcpServers: { ouranix: { url: sseUrl } } }, null, 2);
        }
        else {
            const args = ["mcp-stdio", "--port", String(port)];
            if (profile === "full")
                args.push("--profile", "full");
            if (world)
                args.push("--world", world);
            out =
                `# Stdio 桥接（请将 command 改为本机 ouranix 绝对路径）\n` +
                    JSON.stringify({
                        mcpServers: {
                            ouranix: { command: "C:\\Path\\To\\Ouranix\\ouranix.exe", args },
                        },
                    }, null, 2);
        }
        element("mcpCodeOut").innerText = out;
    }
    function copyGeneratedMcp() {
        copyText(element("mcpCodeOut").innerText);
    }
    const SKILLS = [
        {
            name: "ouranix_minimal",
            type: "core",
            badge: "主控 · ~6 KB 纯工具与识图",
            desc: "面向前沿强模型的单文件 ~6 KB 纯工具与识图契约：零审美规则与参考书路由，含 4 条系统安全硬红线、3 行坐标系/楼梯半砖朝向速查、Progressive 15 + Rhai 闭环、原生看图复刻/色卡闭环与四版本方块避坑。",
        },
        {
            name: "ouranix_architect_survival",
            type: "core",
            badge: "主控 · 生存写实",
            desc: "完整 51 工具主控：真实重力接地、生存可手撸（BOM + 逐层说明书 + Litematica）、0.6×1.8 真实室内动线与可选工艺词典；四条系统安全红线严守不越权。",
        },
        {
            name: "ouranix_architect_color",
            type: "core",
            badge: "主控 · 色彩艺术",
            desc: "完整 51 工具主控：以 CIELAB 色号梯度、烘培 AO 绘画上色、画意分层植被与克制展示实体微雕为核心，无教条禁色；头颅与自绘材质包同样严格按需。",
        },
        {
            name: "ouranix_architect_complex",
            type: "core",
            badge: "主控 · 建筑群城区",
            desc: "完整 51 工具主控：面向多建筑群、城镇街区与宫殿院落，强化反摊大饼图底比、三级天际线层次（主建筑 / 次级建筑 / L3 配楼）与真实街道断面。",
        },
        {
            name: "ouranix_weak",
            type: "core",
            badge: "主控 · 弱模型纯 TCP",
            desc: "轻量/弱模型专控（DeepSeek / Qwen-Flash / GLM / Flash-Lite）：优先直连 Pure-TCP :7861（ouranix_tcp.py），零硬编码建筑样本，自带 CIELAB palette_harmony、5 项启发式门禁、防地形埋屋与 assert_craft_pass 强验收。",
        },
        {
            name: "ouranix_style_chinese",
            type: "style",
            badge: "专精 · 中式古建",
            desc: "覆盖唐辽/宋金/元/明清/江南/晋陕/徽派 7 大法式、按建筑跨度自适应薄檐、同材质 3D 凹凸瓦垄与规范柱网。",
        },
        {
            name: "ouranix_style_japanese",
            type: "style",
            badge: "专精 · 日式和风",
            desc: "神社鸟居、入母屋/唐破风曲檐、枯山水庭院、障子格栅、町屋街道与石灯笼。",
        },
        {
            name: "ouranix_style_gothic_medieval",
            type: "style",
            badge: "专精 · 哥特中世纪",
            desc: "尖拱肋架穹顶、飞扶壁、玫瑰花窗、半木筋墙城镇、要塞城堡与陡坡石砌街区。",
        },
        {
            name: "ouranix_style_steampunk_victorian",
            type: "style",
            badge: "专精 · 蒸汽维多利亚",
            desc: "红砖铸铁拱廊、铜管齿轮工坊、法式孟莎顶、巴洛克山花雕窗与复古车站。",
        },
        {
            name: "ouranix_style_modern_brutalist",
            type: "style",
            badge: "专精 · 现代粗野",
            desc: "悬挑体块、清水混凝土/大面玻璃幕墙、格栅遮阳、下沉广场与极简空间光影。",
        },
        {
            name: "ouranix_style_cyberpunk_scifi",
            type: "style",
            badge: "专精 · 赛博科幻",
            desc: "垂直多层立体街区、工业管廊、霓虹发光招牌、太空舱桁架与冷暖赛博氛围。",
        },
        {
            name: "ouranix_style_desert_byzantine",
            type: "style",
            badge: "专精 · 沙漠拜占庭",
            desc: "洋葱顶/帆拱大穹顶、马蹄拱、镂空雕花窗格、绿洲水渠与夯土民居。",
        },
        {
            name: "ouranix_style_fantasy_organic",
            type: "style",
            badge: "专精 · 奇幻有机",
            desc: "参天古树树屋、浮空岛瀑布、水晶尖塔、盘龙有机曲线与魔法学院。",
        },
    ];
    function filterSkills(mode) {
        playClick(540);
        ["All", "Core", "Style"].forEach((k) => {
            element("sk" + k).className =
                "ore-btn ore-btn-sm " +
                    (k.toLowerCase() === mode ? "ore-btn-active-tab" : "ore-btn-dark");
        });
        const list = mode === "all" ? SKILLS : SKILLS.filter((s) => s.type === mode);
        element("skillsGrid").innerHTML = list
            .map((s) => `
      <div class="ore-subcard">
        <div style="display:flex;align-items:center;justify-content:space-between;gap:6px;margin-bottom:6px;">
          <strong class="ore-mono" style="font-size:13px;color:#FFFFFF;">${s.name}</strong>
          <span class="ore-tag ${s.type === "core" ? "ore-tag-green" : "ore-tag-stone"}">${s.badge}</span>
        </div>
        <div style="font-size:12.5px;color:var(--ore-ink-2);">${s.desc}</div>
      </div>`)
            .join("");
    }
    // =========================================================================
    // PROMPT RECIPES
    // =========================================================================
    const PROMPT_RECIPES = [
        {
            tag: "前沿强模型直出（Minimal + Rhai）",
            cls: "ore-tag-green",
            title: "零审美束缚：色卡选块 + Rhai 自由几何 + 1.62m 游线",
            text: "MC 1.21.11，建一座 96×96 写实生存可造的江南临水茶楼与山水园林；先用 palette_sheet 实拍色卡选块，曲面与屋檐优先用 ouranix_eval_sculpt 自由建模，细化前先拍 bay_corner_sample 验开间与转角，外墙用 masonry_coursing + weathering_causes 物理做旧，终审跑 audit_craft(physical_only=true) 与 walkthrough_3pt 1.62m 游线图后导出。",
        },
        {
            tag: "参考图精准复刻（防镜像）",
            cls: "ore-tag-purple",
            title: "灰模 ref_compare 同机位叠图 + 锚点防左右翻反",
            text: "关闭提示词微扰（perturb_prompt=false），按我给你的参考图复刻建筑：先用 palette_sheet 挑方块并用 analyze_ref 定尺，搭完主体灰模后先跑 capture_camera(preset='ref_compare', landmarks=[...]) 确认轮廓对齐且 mirror_detected=false 再进细化，最后拍 vanilla 与 walkthrough_3pt 验收。",
        },
        {
            tag: "定向题材（局部变化）",
            cls: "ore-tag-purple",
            title: "锁定水乡二层茶楼，允许桥位与时节变化",
            text: "MC 1.21.11，江南水乡临水二层中式茶楼，粉墙黛瓦，曲水弯溪穿行而过，配青石小拱桥、临水木埠头、挑檐挂灯笼与庭院竹石造景，96×96 写实生存可造。",
        },
        {
            tag: "精确字面（关闭微扰）",
            cls: "ore-tag-gold",
            title: "严格按字面建造，禁止额外扩充",
            text: "请关闭提示词微扰（perturb_prompt=false），严格按原词执行：纯平地、坐北朝南、五开间单檐歇山正殿，正面宽 25 格、进深 15 格，青灰瓦白墙，四周规整青石广场不加山水。",
        },
        {
            tag: "大建筑三阶流",
            cls: "ore-tag-stone",
            title: "先出白模审剪影，确认后再细化",
            text: "建造一座 128×128 山地哥特修道院群落：先跑坡地约束并建白模，出四尺度联图给我审剪影，确认后再编译中观立面、天沟屋顶和宏观风化渐变。",
        },
        {
            tag: "色彩流艺术创作",
            cls: "ore-tag-purple",
            title: "启用 CIELAB 渐变与克制展示实体",
            text: "用色彩流模式建造一座 80×80 暮樱悬崖天文台，外墙做低饱和紫灰到米白的 CIELAB 烘培 AO 渐变，允许克制使用展示实体做细铜栏杆，先用原版着色器验色。",
        },
        {
            tag: "3D 标点定点返修",
            cls: "ore-tag-green",
            title: "读取 Ouranix Studio Alt+点击图钉精准修改",
            text: "读取我在 Ouranix Studio 视口中打下的全部 3D 标点与备注，逐条按位置修改后，拍一张 vanilla 原版图和一张 cinematic 光影图给我验收。",
        },
        {
            tag: "改造老存档无损写回",
            cls: "ore-tag-gold",
            title: "导入老图局部加建并带备份原地补丁",
            text: "导入我的存档 C:\\Users\\Me\\saves\\MyWorld 中 x=-80..80, z=-80..80 区域，先勘测空地建一座临河铁匠铺，我确认后再用 patch_world_dir 原地写回并保留备份。",
        },
        {
            tag: "按需开启头颅与自绘贴图",
            cls: "ore-tag-red",
            title: "显式授权后才启用高级定制功能",
            text: "建一座 48×48 宋风茶室，允许用自定义 3D 分层头颅手绘茶壶、香炉与宫灯摆件，并允许自绘 32× 材质包方块重绘木格花窗贴图。",
        },
        {
            tag: "弱模型 Pure-TCP 直连",
            cls: "ore-tag-purple",
            title: "轻量模型零 MCP 稳定出图",
            text: "使用 ouranix_weak 技能通过 Pure-TCP 127.0.0.1:7861（ouranix_tcp.py）建造一座山丘哥特教堂与周边庭院，先用 palette_harmony 求解配色，确保通过 assert_craft_pass() 并导出可玩存档与 Litematica。",
        },
    ];
    function initPromptRecipes() {
        element("promptRecipesGrid").innerHTML = PROMPT_RECIPES.map((r, i) => `
      <div class="ore-subcard" style="display:flex;flex-direction:column;justify-content:space-between;gap:8px;">
        <div>
          <div style="display:flex;justify-content:space-between;align-items:center;gap:6px;margin-bottom:6px;">
            <span class="ore-tag ${r.cls}">${r.tag}</span>
            <button class="ore-btn ore-btn-stone ore-btn-sm" data-click="copyPromptRecipe" data-click-args="[${i}]">复制</button>
          </div>
          <div style="font-weight:800;color:#FFFFFF;font-size:13.5px;margin-bottom:6px;">${r.title}</div>
          <div class="ore-well" style="font-size:12.5px;color:#E2E8F0;">「${r.text}」</div>
        </div>
      </div>`).join("");
    }
    // =========================================================================
    // OURANIX STUDIO TOOL RAIL EXPLORER
    // =========================================================================
    const RAIL_TOOLS = [
        {
            ico: "rail-fold",
            name: "收起工具栏",
            cat: "界面布局",
            hot: "点击侧栏顶部箭头",
            desc: "收起左侧工具栏，为视口或当前面板腾出空间。",
            tip: "再次点击箭头可恢复工具栏；已打开的工具和视角不变。",
        },
        {
            ico: "brush",
            name: "3D 手修工坊",
            cat: "体素精雕",
            hot: "左键刷涂 · 右键吸色",
            desc: "球/盒/圆柱/涂装/植被笔刷、3D 平滑融化、条件遮罩、CIELAB 渐变刷、对称镜像、3D 调试棒（免敲命令切换方块状态）与曲线放样。",
            tip: "每笔手修都进 Ctrl+Z 撤销栈，且 AI 实时可见。",
        },
        {
            ico: "arch",
            name: "参数化建筑",
            cat: "几何生成",
            hot: "面板实时调节",
            desc: "曲率屋顶、哥特拱顶与玫瑰窗花格、自动室内楼板/楼梯/暴露屋架，以及任意角度（22.5°/30°/45°）无破洞斜向构筑。",
            tip: "斜向旋转建筑自动封闭对角针孔。",
        },
        {
            ico: "display",
            name: "展示实体微雕",
            cat: "严格按需",
            hot: "缩放/旋转/镜像",
            desc: "亚格精度管理 block_display / item_display / text_display，并一键导出隐形展示框/盔甲架 .mcfunction。",
            tip: "生存向建造默认不启用，授权特效后使用。",
        },
        {
            ico: "variants",
            name: "方案分支对比",
            cat: "方案迭代",
            hot: "拉杆左右分屏",
            desc: "对选区保存多个设计方案（A / B / C）无损切换，支持同视角分屏拉杆实时对比并一键采纳。",
            tip: "纠结两套配色或屋顶造型时直接存分支对比。",
        },
        {
            ico: "perturb",
            name: "词块微扰滑块",
            cat: "随机控制",
            hot: "默认开 45% 均衡",
            desc: "控制无词池词块微扰与 4 维物理坐标骰子：提供总开关、0%–100% 连续滑块、4 档预设与「试抽一次」实时预览，即时联动 MCP。",
            tip: "严格字面复刻时直接点「关闭 0%」。",
        },
        {
            ico: "audit",
            name: "3D 缺陷体检",
            cat: "智能质检",
            hot: "红框定位 · 人工申诉审批",
            desc: "一键调用 audit_craft（支持 physical_only 只检物理底线）/ audit_enclosure / audit_floating / audit_interior，在 3D 视口以红/琥珀线框标绘漏洞，支持一键补封与人工签发 appeal_audit 一次性 approval_token。",
            tip: "导出 Litematica 前跑一次可清零漏风针孔与悬空碎块；遇有意悬浮误报可在此人工核准。",
        },
        {
            ico: "ruler",
            name: "3D 激光测距",
            cat: "精准量尺",
            hot: "点选 A / B 两点",
            desc: "显示 ΔX / ΔY / ΔZ 精确格数、奇偶中轴校验与坡度比。",
            tip: "查中式奇数开间与对称中轴很省事。",
        },
        {
            ico: "pin",
            name: "3D 标点抠图",
            cat: "人机协同",
            hot: "Alt + 点击表面",
            desc: "在方块表面插 3D 图钉并留修改备注，AI 调 ouranix_get_annotations 精准定点修改；也可两点框选抠图存库。",
            tip: "局部返修最稳最快的方式，避免文字描述错位。",
        },
        {
            ico: "layers",
            name: "部件与历史",
            cat: "版本管理",
            hot: "点击图层图标",
            desc: "隔离已命名的部件，查看增量历史或从持久化快照恢复。",
            tip: "只想检查一个部件时，先高亮或隔离，无需回滚。",
        },
        {
            ico: "clip",
            name: "实时 3D 剖切",
            cat: "室内透视",
            hot: "X/Y/Z 滑块 · ±1 层",
            desc: "实时沿 X/Y/Z 切开屋顶墙体透视每层室内结构，并一键导出单文件离线逐层建造说明书 .html。",
            tip: "纯视觉剖切，绝不破坏真实方块。",
        },
        {
            ico: "plan",
            name: "2D 草图/高度图",
            cat: "前期规划",
            hot: "画板 / 上传 PNG",
            desc: "手绘 2D 平面分区生成体量，或导入灰度 PNG 高度图一键编译 3D 地形。",
            tip: "复杂大地形先传高度图再细雕效率最高。",
        },
        {
            ico: "rp",
            name: "资源包热切换",
            cat: "材质预览",
            hot: "上传 .zip 秒切换",
            desc: "上传并热切换 16×/32×/64× HD 资源包，Ouranix Studio、GPU 渲染与 CIELAB 求解同步刷新；支持下载自绘资源包。",
            tip: "随时可一键切回纯原版 16×。",
        },
        {
            ico: "mapart",
            name: "3D 地图画工坊",
            cat: "像素艺术",
            hot: "上传任意图片",
            desc: "将图片转为真 3D 阶梯或省料谷底压缩 MC 地图画，支持生存地毯预设。",
            tip: "适合大厅壁画或广场巨幅地画。",
        },
        {
            ico: "library",
            name: "3D 资产库",
            cat: "资产管理",
            hot: "选件 → 左键落地",
            desc: "管理 library/ 三级目录树 .litematic 资产（含 6 套种子），支持旋转、镜像与换肤粘贴。",
            tip: "精品树木与街景小品适合存库复用。",
        },
        {
            ico: "mods",
            name: "模组 .jar 管理",
            cat: "模组混搭",
            hot: "上传 .jar / 搜方块",
            desc: "导入 NeoForge / Fabric / Forge 模组 .jar，自动解析 3D 模型与动态贴图，支持与原版混搭。",
            tip: "让 AI 放模组块前先用 render_block_states 验外观。",
        },
        {
            ico: "import",
            name: "导入投影存档",
            cat: "二次改造",
            hot: "支持 4 种格式",
            desc: "拖入 .litematic / .schem / .schematic（1.12 扁平化）/ .nbt 导入当前世界平移旋转叠加。",
            tip: "可导入老作品让 AI 翻新或扩建。",
        },
        {
            ico: "compass",
            name: "卫星俯视地图",
            cat: "大世界导航",
            hot: "追踪摄像机 · 点击瞬移",
            desc: "实时锚定当前摄像机位置与 XZ 朝向视锥（而非焦点目标）俯瞰整张世界，点击任意位置直接移动摄像机瞬间到位。",
            tip: "大尺寸城池巡航找街区与核对实景方位必备。",
        },
    ];
    function initRailExplorer() {
        element("railGrid").innerHTML = RAIL_TOOLS.map((t, i) => `
      <button class="rail-tile ${i === 6 ? "active" : ""}" data-click="selectRailTool" data-click-args="[${i},&quot;$this&quot;]">
        <span class="ico">${uiIcon(t.ico)}</span><span>${t.name}</span>
      </button>`).join("");
        selectRailTool(6);
    }
    function selectRailTool(idx, btn) {
        if (btn) {
            playClick(560);
            document
                .querySelectorAll(".rail-tile")
                .forEach((b) => b.classList.remove("active"));
            btn.classList.add("active");
        }
        const t = RAIL_TOOLS[idx];
        element("railDetail").innerHTML = `
      <div>
        <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;margin-bottom:10px;padding-bottom:10px;border-bottom:2px solid var(--ore-border);">
          <div style="font-size:18px;font-weight:800;color:#FFFFFF;">${uiIcon(t.ico)} ${t.name}</div>
          <span class="ore-tag ore-tag-purple">${t.cat}</span>
        </div>
        <div style="margin-bottom:10px;"><span class="ore-tag ore-tag-stone">操作：${t.hot}</span></div>
        <p style="margin:0 0 12px;color:var(--ore-ink-2);font-size:13.5px;line-height:1.65;">${t.desc}</p>
      </div>
      <div class="ore-well" style="border-left:4px solid #3C8527;">
        <strong style="color:#8CF570;font-size:12px;">使用注意</strong>
        <div style="font-size:13px;color:#FFFFFF;margin-top:3px;">${t.tip}</div>
      </div>`;
    }
    // =========================================================================
    // PERTURBATION + 4-DIM PHYSICAL COORDS SIMULATOR (1:1 RUST LOGIC)
    // =========================================================================
    const PHYS_AXES = [
        {
            key: "relief_profile",
            icon: "",
            zh: "地势地貌",
            en: "Terrain Relief",
            opts: [
                [
                    "flat_ground",
                    "平坦开阔地面（0~2格微差，无陡崖无瀑布）",
                    "flat open ground (0-2b relief, no cliffs/waterfalls)",
                ],
                [
                    "gentle_terraces",
                    "缓坡微起伏阶地（3~8格温和坡度，无高崖跌瀑）",
                    "gentle rolling terraces (3-8b slope)",
                ],
                [
                    "water_islet",
                    "环水孤洲/湖心半岛（建筑坐落水中岛礁或三面临水端头）",
                    "water-surrounded islet or peninsula",
                ],
                [
                    "flat_water_channel",
                    "平缓水岸/平直微弯水巷（两岸平齐无山崖瀑布）",
                    "level waterfront channel / twin flat banks",
                ],
                [
                    "steep_ridge_cliff",
                    "陡坡山脊/高崖峭壁（15~30+格显著高差）",
                    "steep ridge or cliff face (15-30+b drop)",
                ],
                [
                    "sunken_basin",
                    "外高内低下沉盆地/台地凹谷（围合聚气地势）",
                    "sunken stepped basin / terraced hollow",
                ],
            ],
        },
        {
            key: "orientation_axis",
            icon: "",
            zh: "主轴朝向",
            en: "Orientation",
            opts: [
                [
                    "south",
                    "主立面朝南（+Z，建筑主体偏北）",
                    "primary facade facing South (+Z)",
                ],
                [
                    "east",
                    "主立面朝东（+X，建筑主体偏西）",
                    "primary facade facing East (+X)",
                ],
                [
                    "west",
                    "主立面朝西（-X，建筑主体偏东）",
                    "primary facade facing West (-X)",
                ],
                [
                    "north",
                    "主立面朝北（-Z，建筑主体偏南）",
                    "primary facade facing North (-Z)",
                ],
                [
                    "diagonal_se",
                    "主轴东南 45° 斜向展开（破除正交网格）",
                    "diagonal SE 45-deg primary axis",
                ],
                [
                    "diagonal_sw",
                    "主轴西南 45° 斜向展开（破除正交网格）",
                    "diagonal SW 45-deg primary axis",
                ],
            ],
        },
        {
            key: "massing_silhouette",
            icon: "",
            zh: "体量轮廓",
            en: "Massing Silhouette",
            opts: [
                [
                    "horizontal_courtyard",
                    "低矮宽广围合院落（内向中庭，高宽比 < 0.5）",
                    "low wide enclosed courtyard (H/W < 0.5)",
                ],
                [
                    "vertical_tower",
                    "纵深拔起的多层高耸主焦（垂直天际线，高宽比 > 1.1）",
                    "tall vertical multi-tier tower (H/W > 1.1)",
                ],
                [
                    "linear_street",
                    "沿街/沿巷线性带状连排（紧凑界面与转角巷道）",
                    "compact linear street / alley frontage",
                ],
                [
                    "asymmetric_cluster",
                    "高低错落非对称多体量折角组团（L/U 形主副翼）",
                    "asymmetric stepped multi-wing L/U cluster",
                ],
                [
                    "spanning_bridge_mass",
                    "跨通道/跨水架空串联式构筑（以跨体/连廊为主轴）",
                    "spanning over-channel gallery composition",
                ],
                [
                    "radial_central_pavilion",
                    "中心辐射式多边形/十字开敞独栋焦点（四周通透）",
                    "central radial polygonal / cruciform pavilion",
                ],
            ],
        },
        {
            key: "season_light",
            icon: "",
            zh: "时节光影",
            en: "Season & Light",
            opts: [
                [
                    "spring_morning",
                    "春日清晨（柔和晨光、新绿与浅色早花）",
                    "spring morning (soft dawn light & greenery)",
                ],
                [
                    "summer_noon",
                    "盛夏晴昼（高仰角明影、浓荫深绿高对比）",
                    "summer bright noon (crisp shadows, deep foliage)",
                ],
                [
                    "autumn_dusk",
                    "深秋黄昏（低角度暖金斜阳、红黄霜叶）",
                    "autumn golden dusk (warm sun & amber foliage)",
                ],
                [
                    "winter_snow",
                    "初冬霁雪（冷白轻雪覆顶、室内暖灯冷暖对比）",
                    "crisp winter snow (snow roofs & warm glow)",
                ],
                [
                    "rainy_overcast",
                    "烟雨微阴（湿润深色石面青苔、水雾柔光）",
                    "misty overcast rain (damp stone & moss)",
                ],
                [
                    "twilight_lantern",
                    "暮色蓝调（蓝灰微暮天空、暖黄灯火主控焦点）",
                    "blue-hour twilight (cool sky, warm lanterns)",
                ],
            ],
        },
    ];
    function mulberry32(a) {
        return function () {
            a |= 0;
            a = (a + 0x6d2b79f5) | 0;
            let t = Math.imul(a ^ (a >>> 15), 1 | a);
            t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
            return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
        };
    }
    function splitPromptChunksJs(prompt) {
        const out = [];
        let cur = "";
        const chars = Array.from(prompt);
        let i = 0;
        while (i < chars.length) {
            const ch = chars[i];
            if ("，,、；;+＋。\n".includes(ch)) {
                let sep = ch;
                i++;
                while (i < chars.length && chars[i] === " ") {
                    sep += " ";
                    i++;
                }
                if (cur.trim()) {
                    out.push([cur.trim(), sep]);
                    cur = "";
                }
                else if (out.length) {
                    out[out.length - 1][1] += sep;
                }
                continue;
            }
            if ("与和配带".includes(ch) && cur.length >= 3) {
                out.push([cur.trim(), ch]);
                cur = "";
                i++;
                continue;
            }
            if (ch === " " && cur.length >= 6) {
                const rem = chars
                    .slice(i, i + 7)
                    .join("")
                    .toLowerCase();
                if (rem.startsWith(" and ")) {
                    out.push([cur.trim(), " and "]);
                    cur = "";
                    i += 5;
                    continue;
                }
                if (rem.startsWith(" with ")) {
                    out.push([cur.trim(), " with "]);
                    cur = "";
                    i += 6;
                    continue;
                }
            }
            cur += ch;
            i++;
        }
        if (cur.trim())
            out.push([cur.trim(), ""]);
        if (!out.length && prompt.trim())
            out.push([prompt.trim(), ""]);
        return out;
    }
    function detectLockedAxesJs(lower) {
        const locked = new Set();
        if ([
            "水乡",
            "弯溪",
            "临水",
            "河畔",
            "溪畔",
            "运河",
            "水巷",
            "孤岛",
            "湖心",
            "海滨",
            "海岸",
            "悬崖",
            "峭壁",
            "陡崖",
            "峡谷",
            "平地",
            "平原",
            "沙漠",
            "雪山",
            "梯田",
            "山坡",
            "盆地",
            "waterfront",
            "canal",
            "creek",
            "river",
            "island",
            "islet",
            "cliff",
            "canyon",
            "flat ground",
            "plain",
            "desert",
            "coastal",
            "hillside",
            "basin",
        ].some((k) => lower.includes(k)))
            locked.add("relief_profile");
        if ([
            "坐北朝南",
            "坐南朝北",
            "坐西朝东",
            "坐东朝西",
            "朝东",
            "朝西",
            "朝北",
            "朝南",
            "面东",
            "面西",
            "面北",
            "面南",
            "斜向45",
            "facing south",
            "facing north",
            "facing east",
            "facing west",
            "diagonal axis",
        ].some((k) => lower.includes(k)))
            locked.add("orientation_axis");
        if ([
            "四合院",
            "围屋",
            "土楼",
            "l形",
            "l型",
            "u形",
            "回字",
            "八角",
            "十字形",
            "连排街",
            "高塔",
            "宝塔",
            "钟塔",
            "灯塔",
            "摩天",
            "courtyard house",
            "octagonal",
            "cruciform",
            "pagoda",
            "tower",
            "skyscraper",
            "rowhouse",
        ].some((k) => lower.includes(k)))
            locked.add("massing_silhouette");
        const lowStoryOnly = [
            "一层",
            "单层",
            "二层",
            "两层",
            "平房",
            "single-story",
            "one-story",
            "two-story",
            "2-story",
        ].some((k) => lower.includes(k));
        if ([
            "春日",
            "暮春",
            "初春",
            "盛夏",
            "夏日",
            "深秋",
            "初秋",
            "秋意",
            "冬日",
            "初冬",
            "雪景",
            "残雪",
            "飘雪",
            "雨夜",
            "烟雨",
            "清晨",
            "黄昏",
            "傍晚",
            "夜景",
            "夜晚",
            "月夜",
            "spring",
            "summer",
            "autumn",
            "fall ",
            "winter",
            "snow",
            "rainy",
            "overcast",
            "morning",
            "dusk",
            "sunset",
            "night",
            "twilight",
        ].some((k) => lower.includes(k)))
            locked.add("season_light");
        return { locked, lowStoryOnly };
    }
    function getSimParams() {
        const en = element("simEnable", HTMLInputElement).checked;
        const pct = Number(element("simSlider", HTMLInputElement).value);
        const t = pct / 100;
        const active = en && pct > 0;
        const blankProb = !active
            ? 1.0
            : Math.max(0.15, Math.min(0.9, 0.85 - 0.65 * t));
        const maxSlots = !active
            ? 0
            : t < 0.35
                ? 1
                : t < 0.68
                    ? 2
                    : t < 0.9
                        ? 3
                        : 4;
        const maxCoords = !active ? 0 : t < 0.35 ? 1 : t < 0.68 ? 3 : 4;
        const zhLbl = !active
            ? "关闭"
            : t < 0.35
                ? "克制"
                : t < 0.68
                    ? "均衡"
                    : t < 0.9
                        ? "大胆"
                        : "高探索";
        return { en, pct, t, active, blankProb, maxSlots, maxCoords, zhLbl };
    }
    function updateSimReadout() {
        const p = getSimParams();
        element("simEnableTxt").innerText = p.active
            ? "已开启"
            : "已关闭（字面直通）";
        const rd = element("simReadout");
        rd.innerText = p.active
            ? `${p.zhLbl} ${p.pct}% · 最多 ${p.maxSlots} 槽 · 留白 ${Math.round(p.blankProb * 100)}% · ${p.maxCoords} 维物理坐标`
            : "关闭 0% · 0 槽 · 0 维坐标 · 100% 严格按原提示词执行";
        rd.style.color = !p.active
            ? "#A1A3A7"
            : p.pct >= 68
                ? "#F8D365"
                : "#8CF570";
    }
    function onSimToggle() {
        playClick(600);
        const chk = element("simEnable", HTMLInputElement), sl = element("simSlider", HTMLInputElement);
        if (chk.checked && Number(sl.value) === 0)
            sl.value = "45";
        updateSimReadout();
        runSimRoll();
    }
    function onSimSlider() {
        const pct = Number(element("simSlider", HTMLInputElement).value);
        element("simEnable", HTMLInputElement).checked = pct > 0;
        updateSimReadout();
        runSimRoll();
    }
    function setSimPreset(en, pct) {
        playClick(620);
        element("simEnable", HTMLInputElement).checked = en;
        element("simSlider", HTMLInputElement).value = String(pct);
        updateSimReadout();
        runSimRoll();
    }
    const SAMPLE_PROMPTS = {
        open: "建造一座 96×96 的中式传统建筑及其周边环境，风格、朝代、地形、布局与色彩完全由你决定。",
        jiangnan: "江南水乡临水二层中式茶楼，粉墙黛瓦，曲水弯溪穿行而过，配青石小拱桥、临水木埠头、挑檐挂灯笼与庭院竹石造景，96×96 写实生存可造。",
        winter: "坐西朝东的初冬雪景山地古寺，青石台基配红墙黛瓦与迎客古松。",
        en: "Gothic stone library, arched bell tower and mossy cloister courtyard",
    };
    function useSamplePrompt(key) {
        playClick(560);
        element("simPrompt", HTMLInputElement).value = SAMPLE_PROMPTS[key];
        runSimRoll();
    }
    const escHtml = (s) => s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
    function runSimRoll() {
        playClick(500);
        const p = getSimParams();
        const raw = (element("simPrompt", HTMLInputElement).value || "").trim();
        const seed = Math.floor(Math.random() * 900000000) + 100000000;
        element("simSeedBadge").innerText = `seed: ${seed}`;
        if (!raw || !p.active) {
            element("simTemplateBox").innerHTML = raw
                ? escHtml(raw)
                : '<span style="color:var(--ore-ink-muted);">请输入提示词...</span>';
            element("simChunkChips").innerHTML =
                '<span class="chunk-chip chunk-blank">已关闭 · 原词字面直通</span>';
            element("simCoordCount").innerText = "0 / 0 维";
            element("simCoordsBox").innerHTML =
                '<div class="ore-well" style="font-size:12.5px;color:var(--ore-ink-muted);">未抽样物理坐标，严格按原词执行。</div>';
            element("simLockedNote").innerText = "";
            return;
        }
        const rng = mulberry32(seed), isCjk = /[\u4E00-\u9FFF]/.test(raw), chunks = splitPromptChunksJs(raw), n = chunks.length;
        const sites = [];
        for (let i = 0; i < n; i++) {
            sites.push([i, false]);
            sites.push([i, true]);
        }
        for (let i = sites.length - 1; i > 0; i--) {
            const j = Math.floor(rng() * (i + 1));
            [sites[i], sites[j]] = [sites[j], sites[i]];
        }
        const bOpen = new Array(n).fill(false), aOpen = new Array(n).fill(false);
        let activeCount = 0;
        for (const [ci, isAfter] of sites) {
            if (activeCount >= p.maxSlots)
                break;
            if (n >= 2 && (bOpen[ci] || aOpen[ci]))
                continue;
            if (rng() < p.blankProb)
                continue;
            if (isAfter)
                aOpen[ci] = true;
            else
                bOpen[ci] = true;
            activeCount++;
        }
        if (activeCount === 0 && p.t >= 0.4 && sites.length) {
            const [ci, isAfter] = sites[0];
            if (isAfter)
                aOpen[ci] = true;
            else
                bOpen[ci] = true;
            activeCount = 1;
        }
        const bTok = isCjk
            ? '<span class="tok-before">【+自拟前修饰】</span>'
            : '<span class="tok-before">[+expand before]</span> ';
        const aTok = isCjk
            ? '<span class="tok-after">【+自拟后修饰】</span>'
            : ' <span class="tok-after">[+expand after]</span>';
        let tplHtml = "", chipsHtml = "";
        chunks.forEach(([txt, sep], i) => {
            const b = bOpen[i], a = aOpen[i];
            tplHtml +=
                (b ? bTok : "") + escHtml(txt) + (a ? aTok : "") + escHtml(sep);
            const act = !b && !a
                ? isCjk
                    ? "留白"
                    : "keep"
                : b && !a
                    ? isCjk
                        ? "前开槽"
                        : "expand before"
                    : !b && a
                        ? isCjk
                            ? "后开槽"
                            : "expand after"
                        : isCjk
                            ? "前后开槽"
                            : "expand both";
            chipsHtml += `<span class="chunk-chip ${!b && !a ? "chunk-blank" : "chunk-active"}">${escHtml(txt)} · ${act}</span>`;
        });
        element("simTemplateBox").innerHTML = tplHtml;
        element("simChunkChips").innerHTML = chipsHtml;
        const { locked, lowStoryOnly } = detectLockedAxesJs(raw.toLowerCase());
        const unlocked = PHYS_AXES.filter((ax) => !locked.has(ax.key));
        for (let i = unlocked.length - 1; i > 0; i--) {
            const j = Math.floor(rng() * (i + 1));
            [unlocked[i], unlocked[j]] = [unlocked[j], unlocked[i]];
        }
        const picked = unlocked.slice(0, p.maxCoords).map((ax) => {
            const opts = ax.opts.filter((o) => !(ax.key === "massing_silhouette" &&
                lowStoryOnly &&
                o[0] === "vertical_tower"));
            const ch = opts[Math.floor(rng() * opts.length)];
            return { ax, code: ch[0], val: isCjk ? ch[1] : ch[2] };
        });
        element("simCoordCount").innerText = `${picked.length} / ${p.maxCoords} 维`;
        element("simCoordsBox").innerHTML = picked.length
            ? picked
                .map((item) => `
          <div class="ore-well" style="padding:8px 10px;border-left:4px solid #8356F0;">
            <div style="font-size:12px;font-weight:800;color:#C4B5FD;">${item.ax.icon} ${isCjk ? item.ax.zh : item.ax.en} <span class="ore-mono" style="color:var(--ore-ink-muted);">(${item.code})</span></div>
            <div style="font-size:13px;color:#FFFFFF;margin-top:2px;">${escHtml(item.val)}</div>
          </div>`)
                .join("")
            : '<div class="ore-well" style="font-size:12.5px;color:var(--ore-ink-muted);">原词已显式锁定全部 4 维坐标，零覆盖。</div>';
        const lockList = Array.from(locked), notes = [];
        if (lockList.length)
            notes.push(`已锁定并自动跳过：${lockList.join(", ")}`);
        if (lowStoryOnly && !locked.has("massing_silhouette"))
            notes.push("检测到低层数描述，已排除 vertical_tower");
        element("simLockedNote").innerText = notes.join(" ｜ ");
    }
    function isPerturbationStatus(value) {
        return (typeof value === "object" &&
            value !== null &&
            "ok" in value &&
            value.ok === true &&
            "enabled" in value &&
            typeof value.enabled === "boolean" &&
            "intensity_pct" in value &&
            typeof value.intensity_pct === "number" &&
            "max_slots" in value &&
            typeof value.max_slots === "number" &&
            "max_coords" in value &&
            typeof value.max_coords === "number");
    }
    async function syncToLocalServer() {
        const p = getSimParams();
        playClick(680);
        try {
            const res = await fetch("http://127.0.0.1:7860/api/prompt_perturbation", {
                method: "POST",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify({ enabled: p.en, intensity: p.t }),
            });
            const data = await res.json();
            if (res.ok && isPerturbationStatus(data)) {
                showToast("已同步本地 :7860", data.enabled
                    ? `开启 ${data.intensity_pct}% (${data.max_slots}槽 / ${data.max_coords}维)`
                    : "已关闭（原词直通）");
            }
            else
                throw new Error();
        }
        catch (_) {
            showToast("本地服务未连接", "请先启动 ouranix serve --port 7860，或在 Ouranix Studio 内直接调节");
        }
    }
    // =========================================================================
    // CHINESE EAVE SCALE CALCULATOR
    // =========================================================================
    function updateEaveCalc() {
        const span = Number(element("eaveSlider", HTMLInputElement).value);
        element("eaveSpanVal").innerText = `${span} 格`;
        let tier, label, thick, examples, params, color;
        if (span <= 16) {
            tier = "small_thin_eave";
            label = "小型轻盈薄檐";
            thick = "0.5 ~ 1.5 格（檐尖收锋）";
            examples = "凉亭、水榭、廊桥、二层茶楼/民居、游廊、小型山门";
            params =
                "double_rafter=false, rafter_structure=false, trim_border_width=0..1, rib_relief=0..0.25";
            color = "#8CF570";
        }
        else if (span <= 28) {
            tier = "medium_single_rafter";
            label = "中型单层檐椽";
            thick = "1.5 ~ 2.5 格（清秀利落）";
            examples = "书院讲堂、三~五开间厅堂、祠堂、牌楼、二层阁楼";
            params =
                "double_rafter=false, rafter_structure=true, trim_border_width=0..1, rib_relief=0.35";
            color = "#F8D365";
        }
        else {
            tier = "large_five_layer";
            label = "大型五层重椽";
            thick = "2.5 ~ 4.0 格（雄浑深远）";
            examples = "五~九开间正殿、大雄宝殿、摩尼殿、城楼、大型重檐鼓楼";
            params =
                "double_rafter=true, rafter_structure=true, trim_border_width=1..2, rib_relief=0.45";
            color = "#C4B5FD";
        }
        element("eaveResultCards").innerHTML = `
      <div class="ore-subcard"><div style="font-size:12px;color:var(--ore-ink-muted);font-weight:700;">引擎自动档位</div><div style="font-size:16px;font-weight:800;color:${color};margin:4px 0;">${label}</div><div class="ore-mono" style="font-size:12px;color:var(--ore-ink-2);">${tier}</div></div>
      <div class="ore-subcard"><div style="font-size:12px;color:var(--ore-ink-muted);font-weight:700;">推荐檐厚与典型建筑</div><div style="font-size:15px;font-weight:800;color:#FFFFFF;margin:4px 0;">${thick}</div><div style="font-size:12px;color:var(--ore-ink-2);">${examples}</div></div>
      <div class="ore-subcard"><div style="font-size:12px;color:var(--ore-ink-muted);font-weight:700;">east_asian_roof 默认参数</div><div class="ore-well ore-mono" style="font-size:11.5px;color:#B7F4A2;margin-top:6px;padding:8px;">${params}</div></div>`;
    }
    // =========================================================================
    // EXPORTS MATRIX & MCP TOOLS
    // =========================================================================
    const EXPORTS = [
        {
            fmt: ".litematic (v6 / v7)",
            cats: ["survival", "creative"],
            use: "配合 Litematica 投影模组在生存模式逐层照着盖，兼容 MC 1.20.1 ~ 26.3。",
            how: "Ouranix Studio 导出菜单 / ouranix_export_litematic",
        },
        {
            fmt: "乐高式逐层建造说明书 .html",
            cats: ["survival"],
            use: "单文件离线网页，双击逐层高亮方块坐标、朝向与本层材料表，纯手撸神器。",
            how: "剖切面板 / 导出菜单 / /api/export_blueprint_html",
        },
        {
            fmt: "生存材料总账 BOM (.md / .csv / .json)",
            cats: ["survival"],
            use: "自动统计总方块数并换算为组数（Stacks）与潜影盒数（Shulker Boxes）。",
            how: '导出菜单 / ouranix_export_world(format="bom_md")',
        },
        {
            fmt: ".schem / .schematic",
            cats: ["creative"],
            use: "WorldEdit / FAWE / Axiom / Amulet 导入粘贴（.schematic 兼容 1.12.2）。",
            how: "导出菜单 / ouranix_export_schem / _schematic",
        },
        {
            fmt: "自动建造数据包 .zip",
            cats: ["creative", "world"],
            use: "免装模组，放入存档 datapacks/ 执行原版命令自动搭建（完整支持展示实体）。",
            how: "导出菜单 / /api/export_datapack",
        },
        {
            fmt: ".mca Java 存档 / 原地补丁",
            cats: ["world", "survival"],
            use: "直接放入 .minecraft/saves/ 开玩，或用 patch_world_dir + backup=true 无损补丁老存档。",
            how: "导出菜单 / ouranix_export_world",
        },
        {
            fmt: ".ouranix 原生工程存档",
            cats: ["survival", "creative", "world"],
            use: "无损保存方块、群系、方块实体、展示实体、自定义头颅像素与撤销历史，随时续编。",
            how: "左上角 保存 / ouranix_save_world",
        },
        {
            fmt: "离线 3D 展示 .html & .glb",
            cats: ["showcase"],
            use: "双击离线 3D 旋转赏景，或导入 Blender / Unreal / Unity 二次渲染。",
            how: "导出菜单 / /api/export_html / /api/export_glb",
        },
        {
            fmt: "4K 海报 / 60fps MP4 视频",
            cats: ["showcase"],
            use: "GPU 电影光影海报、原版验色图、透明底立绘、环绕与建造生长延时视频。",
            how: "渲染工坊 / ouranix_capture_camera",
        },
    ];
    function filterExports(cat, btn) {
        if (btn) {
            playClick(540);
            document
                .querySelectorAll("[data-exp]")
                .forEach((b) => (b.className = "ore-btn ore-btn-sm ore-btn-dark"));
            btn.className = "ore-btn ore-btn-sm ore-btn-active-tab";
        }
        const rows = cat === "all" ? EXPORTS : EXPORTS.filter((e) => e.cats.includes(cat));
        element("exportTableBody").innerHTML = rows
            .map((r) => `
      <tr><td><strong style="color:#FFFFFF;">${r.fmt}</strong></td><td>${r.use}</td><td class="ore-mono" style="font-size:12px;color:#8CF570;">${r.how}</td></tr>`)
            .join("");
    }
    const TOOL_CATEGORIES = [
        "全部",
        "世界管理",
        "地形植被",
        "建筑精雕",
        "微扰与资产库",
        "审计勘测",
        "渲染视口",
        "协作撤销",
        "模组与实体",
        "多格式导出",
    ];
    const MCP_TOOLS = [
        [
            "ouranix_list_worlds",
            "世界管理",
            "列出当前所有内存/落盘工作流世界及状态",
        ],
        [
            "ouranix_world_info",
            "世界管理",
            "查看目标世界的方块数、包围盒、区块数与 MC 版本",
        ],
        [
            "ouranix_new_world",
            "世界管理",
            "新建独立并行工作流世界（支持指定 MC 版本与加载器）",
        ],
        [
            "ouranix_save_world",
            "世界管理",
            "无损持久化为 .ouranix 存档（内嵌自定义头颅与状态）",
        ],
        [
            "ouranix_load_world",
            "世界管理",
            "从 projects/ 加载已有 .ouranix 工程继续建造",
        ],
        ["ouranix_delete_world", "世界管理", "删除指定工作流世界"],
        [
            "ouranix_set_mc_version",
            "世界管理",
            "切换 1.20.1 / 1.21.1 / 1.21.11 / 26.3 并按需热转换不兼容方块",
        ],
        [
            "ouranix_import_world",
            "世界管理",
            "导入真实 MC Java 存档区域或 .litematic/.schem/.nbt 投影",
        ],
        [
            "ouranix_sculpt_terrain",
            "地形植被",
            "GPU 加速多八度 FBM/岭脊/峡谷宏观地形雕刻",
        ],
        ["ouranix_erode_terrain", "地形植被", "GPU 水力侵蚀模拟冲沟、河谷与冲积扇"],
        [
            "ouranix_terrain_brush",
            "地形植被",
            "局部地形抬升/压平/平滑/熔融与斜坡过渡刷",
        ],
        [
            "ouranix_sky_island",
            "地形植被",
            "生成锥底垂岩、层次草顶与瀑布悬空浮空岛",
        ],
        [
            "ouranix_scatter_forest",
            "地形植被",
            "合法土壤生态造林（含迎客松/垂柳/樱/枫/银杏/竹林真骨架树及 jiangnan/autumn/alpine 预设）",
        ],
        [
            "ouranix_set_biome",
            "地形植被",
            "按 4×4 精度涂装真实 MC 生物群系（影响草木水色）",
        ],
        [
            "ouranix_build_structure",
            "建筑精雕",
            "33 类参数化建筑与园林编译器：east_asian_roof / chinese_column_grid / site_grounding（18手法）/ macro_massing / cga_facade / multi_wing_roof / urban_parcel_fabric / parametric_roof / parametric_vault / interior_structure / tree / garden_*",
        ],
        ["ouranix_build_blueprint", "建筑精雕", "单事务原子批执行多个 build_structure 蓝图操作"],
        [
            "ouranix_sculpt_curve",
            "建筑精雕",
            "3D 贝塞尔/悬链线/螺旋曲线与自定义截面放样（拱桥/飞拱/巨龙）",
        ],
        [
            "ouranix_build_rotated",
            "建筑精雕",
            "任意欧拉角（22.5°/30°/45°）水密无破洞斜向建筑与选区斜转",
        ],
        [
            "ouranix_eval_sculpt",
            "建筑精雕",
            "沙箱 Rhai 可编程几何内核（48 原生建筑/SDF/对称/曲线/放样函数、确定性预算、单次 400 万块 + 2×/4× 子体素）",
        ],
        [
            "ouranix_fill_box",
            "建筑精雕",
            "高速区域填充/镂空/替换（支持空心壳体与边框）",
        ],
        [
            "ouranix_set_blocks",
            "建筑精雕",
            "精准点绘与水平/立面 ASCII 蓝图（plane=xz/xy/zy，支持 2×/4× 子体素）",
        ],
        [
            "ouranix_replace_blocks",
            "建筑精雕",
            "物理成因做旧（weathering_causes）、水平错缝砌筑（masonry_coursing + max_cluster_run）与 CIELAB / baked_ao 渐变替换",
        ],
        [
            "ouranix_set_block_entity",
            "建筑精雕",
            "写入告示牌/旗帜/雕纹书架/容器 NBT 与按需零预设 3D 分层头颅",
        ],
        [
            "ouranix_build_mapart",
            "建筑精雕",
            "将任意图片编译为 3D 立体阶梯或谷底压缩 MC 地图画",
        ],
        [
            "ouranix_template",
            "微扰与资产库",
            "词块微扰与 4 维物理坐标（perturb_prompt）、L2 共性学习（study_cluster）、L3 资产库学习（study_library_cluster）、6 套种子及 375 套微结构操作",
        ],
        [
            "ouranix_resolve_world",
            "审计勘测",
            "自动修复墙/栅栏/楼梯/水浸连接状态 + auto_seal_roof / auto_seal_seams 气密补封",
        ],
        [
            "ouranix_query_surface",
            "审计勘测",
            "查询指定坐标网格的精确地表高程与表层方块",
        ],
        [
            "ouranix_survey_map",
            "审计勘测",
            "语义雷达勘测、L0.5 五级坡度地形约束集与 Kevin Lynch 五要素认知图",
        ],
        [
            "ouranix_inspect_region",
            "审计勘测",
            "21 模式只读审计：audit_craft（支持 physical_only）/ audit_enclosure / audit_floating / audit_interior / audit_chinese / appeal_audit（Studio 令牌门禁）等",
        ],
        [
            "ouranix_fix",
            "审计勘测",
            "幂等闭环自动修复引擎（按 defect_code 或 ALL 定向修复浮空/漏风/封闭室内并自动复检，PASS 状态零修改）",
        ],
        [
            "ouranix_get_annotations",
            "审计勘测",
            "读取用户在 Ouranix Studio 视口中 Alt+点击留下的 3D 坐标标点与返修备注",
        ],
        [
            "ouranix_resolve_annotation",
            "审计勘测",
            "修改完成后标记对应的用户 3D 标点已解决",
        ],
        [
            "ouranix_apply_voxel_bin",
            "审计勘测",
            "接收 Python OVOX 高吞吐二进制流（百毫秒落数十万方块）",
        ],
        [
            "ouranix_capture_camera",
            "渲染视口",
            "25 预设 GPU/CPU 拍照拍片：palette_sheet 实拍色卡 / ref_compare 参考叠图防镜像 / walkthrough_3pt 1.62m 游线 / bay_corner_sample 单开间打样 / vanilla / cinematic / multiscale / 异步 60fps MP4",
        ],
        [
            "ouranix_focus_viewport",
            "渲染视口",
            "实时联动聚焦 Ouranix Studio 浏览器 3D 视口镜头至指定坐标",
        ],
        [
            "ouranix_design_choice",
            "协作撤销",
            "在 Studio 与聊天端预览和比较设计分支，并采用或取消本轮决策",
        ],
        [
            "ouranix_claim_region",
            "协作撤销",
            "多 Agent 并行分区施工时申请独占区域锁防冲突",
        ],
        ["ouranix_release_region", "协作撤销", "完工后释放当前 Agent 持有的区域锁"],
        [
            "ouranix_list_regions",
            "协作撤销",
            "查看当前世界所有活跃的区域占用锁清单",
        ],
        [
            "ouranix_undo",
            "协作撤销",
            "全状态原子撤销（同步回退方块、方块实体与展示实体）",
        ],
        ["ouranix_redo", "协作撤销", "全状态原子重做"],
        [
            "ouranix_import_mod",
            "模组与实体",
            "导入 NeoForge/Fabric/Forge 模组 .jar，及严格按需的 paint_resource_pack 自绘材质包工作台",
        ],
        ["ouranix_list_mods", "模组与实体", "查看当前已加载模组列表与方块统计"],
        [
            "ouranix_list_mod_blocks",
            "模组与实体",
            "L1 7 维 246 精标视觉词典 + 368 维双语向量检索 + family_cluster_summary 材质家族分布",
        ],
        [
            "ouranix_spawn_display_entities",
            "模组与实体",
            "【严格按需】生成兼容 1.20.1–26.3 的 block/item/text_display 展示实体",
        ],
        [
            "ouranix_list_display_entities",
            "模组与实体",
            "列出当前世界中的展示实体与 tag 分组",
        ],
        [
            "ouranix_clear_display_entities",
            "模组与实体",
            "按 tag 或区域精准清除展示实体",
        ],
        [
            "ouranix_export_litematic",
            "多格式导出",
            "导出兼容 MC 1.20.1–26.3 的 Litematica v6 / v7 投影 (.litematic)",
        ],
        [
            "ouranix_export_schem",
            "多格式导出",
            "导出 WorldEdit / FAWE / Axiom Sponge v2/v3 投影 (.schem)",
        ],
        [
            "ouranix_export_schematic",
            "多格式导出",
            "导出兼容 MC 1.12.2 的经典扁平化 .schematic 投影",
        ],
        [
            "ouranix_export_world",
            "多格式导出",
            "导出完整可玩 Java .mca 存档，或 patch_world_dir 无损原地写回老存档",
        ],
    ];
    let currentToolCat = "全部";
    function initToolsIndex() {
        element("toolCatPills").innerHTML = TOOL_CATEGORIES.map((c) => {
            const cnt = c === "全部"
                ? MCP_TOOLS.length
                : MCP_TOOLS.filter((t) => t[1] === c).length;
            return `<button class="ore-btn ore-btn-sm ${c === "全部" ? "ore-btn-active-tab" : "ore-btn-dark"}" data-click="setToolCat" data-click-args="[&quot;${c}&quot;,&quot;$this&quot;]">${c} (${cnt})</button>`;
        }).join("");
        renderToolsTable();
    }
    function setToolCat(cat, btn) {
        playClick(540);
        currentToolCat = cat;
        document
            .querySelectorAll("#toolCatPills button")
            .forEach((b) => (b.className = "ore-btn ore-btn-sm ore-btn-dark"));
        btn.className = "ore-btn ore-btn-sm ore-btn-active-tab";
        renderToolsTable();
    }
    function renderToolsTable() {
        const q = (element("toolSearchInp", HTMLInputElement).value || "")
            .trim()
            .toLowerCase();
        const list = MCP_TOOLS.filter(([name, cat, desc]) => {
            if (currentToolCat !== "全部" && cat !== currentToolCat)
                return false;
            if (!q)
                return true;
            return (name.toLowerCase().includes(q) ||
                cat.toLowerCase().includes(q) ||
                desc.toLowerCase().includes(q));
        });
        element("toolCountBadge").innerText = `显示 ${list.length} / ${MCP_TOOLS.length}`;
        element("toolsTableBody").innerHTML = list.length
            ? list
                .map(([name, cat, desc]) => `<tr><td class="ore-mono" style="color:#8CF570;font-weight:700;">${name}</td><td><span class="ore-tag">${cat}</span></td><td>${desc}</td></tr>`)
                .join("")
            : '<tr><td colspan="3" style="text-align:center;color:var(--ore-ink-muted);padding:18px;">没有匹配的工具。</td></tr>';
    }
    // =========================================================================
    // FAQ ACCORDION
    // =========================================================================
    const FAQS = [
        [
            "启动提示 7860 或 7861 端口被占用怎么办？",
            "检查后台是否已有一个 Ouranix 窗口在运行；注意 <code>7860</code> 为 HTTP/Ouranix Studio/MCP 端口，<code>7861</code> 默认为 Pure-TCP Weak 端口。如需多开或避开冲突，请同时换掉两个端口：<code>ouranix serve --port 7870 --tcp-port 7871</code>，并将客户端地址相应改为 <code>:7870/mcp</code> 与 <code>:7871</code>。",
        ],
        [
            "无独显笔记本或云服务器上 GPU 初始化报错/花屏怎么处理？",
            "启动时加 <code>--no-gpu</code>（<code>ouranix serve --port 7860 --no-gpu</code>），引擎自动切换多核纯 CPU Rayon 光线追踪，所有功能完整可用。",
        ],
        [
            "AI 在我没提雪景或朝向时自己加了变化，如何完全关闭？",
            "这是默认开启的 45% 词块微扰与正交物理坐标在工作。需要严格按原词执行时，在 Ouranix Studio 点左侧「词块微扰滑块」切「关闭 0%」，或在对话中说明「严格按原词建造，关闭提示词微扰」（AI 会传 <code>perturb_prompt=false</code>）。",
        ],
        [
            "导出的 .litematic 在 MC 1.20.1 提示找不到 iron_chain / pale_oak？",
            "未指定版本默认用 MC <code>1.21.11</code>。开工前在 Ouranix Studio 顶部栏或提示词开头写明「使用 MC 1.20.1」，引擎会自动替换为兼容方块并输出 Litematica v6 投影。",
        ],
        [
            "不小心关掉窗口或断电，刚建好的建筑会丢吗？",
            "不会。引擎每 30 秒对空闲 ≥15 秒的已修改世界自动执行原子落盘备份（保留 <code>.bak</code>），重启后在左上角「并行施工工作流」抽屉直接加载即可恢复。",
        ],
        [
            "导入模组 .jar 后出现紫黑缺失贴图块怎么办？",
            '确认 <code>.jar</code> 已放入 <code>mods/</code> 目录并重启或调 <code>ouranix_import_mod</code> 重扫；让 AI 放模组块前先用 <code>ouranix_capture_camera(preset="render_block_states", states=[...])</code> 预检外观，避开技术方块。',
        ],
        [
            "弱模型在 Pure-TCP 下 assert_craft_pass() 报错，或强模型遇到误报阻断怎么办？",
            "<code>assert_craft_pass()</code> 拦截的是物理阻塞项（<code>TERRAIN_OCCLUDING_BUILD</code> 地形埋屋、<code>FLOATING_BLOCKS</code> 浮空块、<code>UNSUPPORTED_GRAVITY_BLOCKS</code> 悬空重力块、<code>ENCLOSURE_LEAKS</code> 漏风、<code>UNREACHABLE_SEALED_INTERIOR</code> 封闭室内）；天际线层级与灰空间等造型项已降为非阻塞建议（强模型传 <code>physical_only=true</code> 直接屏蔽）。遇物理报错按缺陷码重跑 <code>ouranix_fix</code> / <code>auto_repair()</code>；若为有意悬浮误杀，多视图自审后交 <code>appeal_audit</code>，由人工在 Studio 点击签发一次性 <code>approval_token</code> 放行。",
        ],
        [
            "提示词词块微扰（perturb_prompt）在 Pure-TCP Weak 模式生效吗？",
            '目前词块微扰（<code>ouranix_template(action="perturb_prompt")</code>）主要在满血模式 / HTTP MCP 通道生效；Pure-TCP Weak 模式（<code>:7861</code>）专注于确定性低开销体素与色彩科学构建，未挂载微扰骰子。',
        ],
        [
            "如何允许局域网其他电脑或远程客户端访问 Ouranix？",
            'Ouranix 默认仅允许本机访问（拦截非本机 <code>Host</code> 与跨站 <code>Origin</code>，禁用通配 CORS <code>*</code>）。需要远程访问时加 <code>--allow-remote</code>（自动绑定 <code>0.0.0.0</code>）并建议配合 <code>--auth-token &lt;SECRET&gt;</code>：<code>ouranix serve --allow-remote --auth-token my_secret</code>。浏览器通过 <code>POST /api/auth/session</code> 或带 <code>Authorization: Bearer</code> 调 <code>POST /api/auth/exchange</code> 换取一次性 <code>/?code=&lt;nonce&gt;</code> 兑换 <code>HttpOnly</code> Cookie（已移除不安全的 <code>?token=</code> 登录），MCP 传 <code>Authorization: Bearer my_secret</code>，Pure-TCP 传 <code>OuranixTCP(host, 7861, token="my_secret")</code>。',
        ],
        [
            "怎么一键配 MCP、自动升级程序或导出排错诊断包？",
            "在解压目录终端执行：<code>ouranix connect</code> 一键为 6 大主流客户端写 MCP 配置并安装 Skill；<code>ouranix update</code> 自动检查上游正式版并核对 SHA-256 升级；<code>ouranix doctor</code> 一键体检端口/GPU/ffmpeg；<code>ouranix diag</code> 导出脱敏诊断包 <code>.zip</code> 方便发群或提 Issue。",
        ],
        [
            "为什么不内置离线 Minecraft 室内刷怪光照（BlockLight 0–15）审计？",
            "游戏内实际亮度由服务端按版本与 Mod Java 字节码（<code>BlockBehaviour.Properties.lightLevel</code>）及条件方块态动态决定，离线静态引擎无法可靠覆盖任意第三方模组光源。室内防刷怪亮度请以导入游戏实机客户端为准。",
        ],
    ];
    function initFaq() {
        element("faqList").innerHTML = FAQS.map(([q, a], i) => `
      <div class="ore-faq-item ${i === 0 ? "open" : ""}">
        <button class="ore-faq-q" aria-expanded="${i === 0}" aria-controls="faq-answer-${i}" data-click="toggleFaq" data-click-args="[&quot;$this&quot;]"><span>Q${i + 1}. ${q}</span>${uiIcon("chevron-down")}</button>
        <div class="ore-faq-a" id="faq-answer-${i}">${a}</div>
      </div>`).join("");
    }
    function toggleFaq(btn) {
        playClick(540);
        const open = btn.parentElement?.classList.toggle("open");
        btn.setAttribute("aria-expanded", String(Boolean(open)));
    }
    // =========================================================================
    // BOOTSTRAP
    // =========================================================================
    const header = document.querySelector(".ore-topbar");
    if (header)
        new ResizeObserver(() => {
            document.documentElement.style.setProperty("--guide-header", `${header.offsetHeight}px`);
        }).observe(header);
    function syncSimPromptToLang(lang) {
        const inp = document.getElementById("simPrompt");
        if (!(inp instanceof HTMLInputElement))
            return;
        const val = (inp.value || "").trim();
        if (lang === "en" &&
            (val === SAMPLE_PROMPTS.jiangnan ||
                val === SAMPLE_PROMPTS.open ||
                val === SAMPLE_PROMPTS.winter)) {
            inp.value = SAMPLE_PROMPTS.en;
            runSimRoll();
        }
        else if (lang === "zh" && val === SAMPLE_PROMPTS.en) {
            inp.value = SAMPLE_PROMPTS.jiangnan;
            runSimRoll();
        }
    }
    initDirs();
    renderMcpConfig();
    filterSkills("all");
    initPromptRecipes();
    initRailExplorer();
    updateSimReadout();
    syncSimPromptToLang(window.OuranixI18n ? window.OuranixI18n.getLang() : "zh");
    runSimRoll();
    updateEaveCalc();
    filterExports("all");
    initToolsIndex();
    initFaq();
    window.addEventListener("ouranix:langchange", (ev) => {
        const detail = ev.detail;
        syncSimPromptToLang(detail?.lang || "zh");
    });
    if (window.location.hash === "#errors") {
        switchPage("faq");
        setTimeout(() => document
            .getElementById("errors")
            ?.scrollIntoView({ behavior: "smooth" }), 60);
    }
    function isIndex(index, items) {
        return (typeof index === "number" &&
            Number.isInteger(index) &&
            index >= 0 &&
            index < items.length);
    }
    function isSampleKey(key) {
        return typeof key === "string" && Object.hasOwn(SAMPLE_PROMPTS, key);
    }
    window.OuranixUI?.registerActions({
        copyGeneratedMcp,
        copyPromptRecipe: (i) => {
            if (isIndex(i, PROMPT_RECIPES))
                copyText(PROMPT_RECIPES[i].text);
        },
        copyText: (text) => {
            if (typeof text === "string")
                copyText(text);
        },
        filterExports: (cat, btn) => {
            if ((cat === "all" ||
                cat === "creative" ||
                cat === "survival" ||
                cat === "showcase" ||
                cat === "world") &&
                btn instanceof HTMLButtonElement)
                filterExports(cat, btn);
        },
        filterSkills: (mode) => {
            if (mode === "all" || mode === "core" || mode === "style")
                filterSkills(mode);
        },
        onSimSlider,
        onSimToggle,
        renderMcpConfig,
        renderToolsTable,
        runSimRoll,
        selectDir: (i, btn) => {
            if (isIndex(i, DIR_MAP) && btn instanceof HTMLButtonElement)
                selectDir(i, btn);
        },
        selectRailTool: (i, btn) => {
            if (isIndex(i, RAIL_TOOLS) && btn instanceof HTMLButtonElement)
                selectRailTool(i, btn);
        },
        setOsTab: (os) => {
            if (os === "win" || os === "mac" || os === "linux")
                setOsTab(os);
        },
        setSimPreset: (on, pct) => {
            if (typeof on === "boolean" &&
                typeof pct === "number" &&
                Number.isFinite(pct) &&
                pct >= 0 &&
                pct <= 100)
                setSimPreset(on, pct);
        },
        setToolCat: (name, btn) => {
            const cat = TOOL_CATEGORIES.find((c) => c === name);
            if (cat && btn instanceof HTMLButtonElement)
                setToolCat(cat, btn);
        },
        switchPage: (page) => {
            if (typeof page === "string")
                switchPage(page);
        },
        syncToLocalServer,
        toggleFaq: (btn) => {
            if (btn instanceof HTMLButtonElement)
                toggleFaq(btn);
        },
        toggleSound,
        updateEaveCalc,
        useSamplePrompt: (key) => {
            if (isSampleKey(key))
                useSamplePrompt(key);
        },
    });
})();
