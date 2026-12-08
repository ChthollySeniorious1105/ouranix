function isRecord(value) {
    return typeof value === 'object' && value !== null && !Array.isArray(value);
}
function text(value) {
    return typeof value === 'string' ? value : undefined;
}
function count(value) {
    return typeof value === 'number' && Number.isFinite(value) ? value : 0;
}
function samples(value) {
    return Array.isArray(value) ? value.filter((item) => typeof item === 'string') : [];
}
function readDiagnostics(value) {
    if (!isRecord(value))
        return undefined;
    return {
        base_cache_hit: value.base_cache_hit === true,
        mod_cache_hit: value.mod_cache_hit === true,
        jar_sha256: text(value.jar_sha256),
        extracted_vanilla_tiles: count(value.extracted_vanilla_tiles),
        missing_texture_count: count(value.missing_texture_count),
        unsupported_model_count: count(value.unsupported_model_count),
        fallback_block_count: count(value.fallback_block_count),
        unsupported_model_syntax: samples(value.unsupported_model_syntax),
        missing_textures: samples(value.missing_textures),
        fallback_blocks: samples(value.fallback_blocks),
    };
}
function readAtlas(data) {
    const mode = data.atlas_mode;
    return {
        atlas_mode: mode === 'procedural_fallback' || mode === 'vanilla_jar' ? mode :
            (data.is_fallback === true ? 'procedural_fallback' : 'vanilla_jar'),
        base_is_fallback: (data.base_is_fallback ?? data.is_fallback) === true,
        active_resource_pack: text(data.active_resource_pack),
        client_jars_dir: text(data.client_jars_dir),
        loading: data.loading === true,
        loading_message: text(data.loading_message),
        diagnostics: readDiagnostics(data.diagnostics ?? data.atlas_diagnostics),
    };
}
function errorMessage(error) {
    return error instanceof Error ? error.message : String(error);
}
function eulaAccepted() {
    const checkbox = document.getElementById('chkAgreeEula');
    return checkbox instanceof HTMLInputElement && checkbox.type === 'checkbox' && checkbox.checked;
}
/**
 * Optional EULA-Gated Resource Onboarding & Client JAR Controller.
 * Extracted from `studio.js` as a standalone ES module.
 *
 * Behavior invariants:
 * - When no MC game resources are detected (`atlas_mode === 'procedural_fallback'`), opens an
 *   optional 3-step onboarding popup (Resource Check -> EULA Consent -> Auto-Download & Process).
 * - Automatic client `.jar` download ONLY starts after the user explicitly checks EULA agreement
 *   (`https://www.minecraft.net/zh-hans/eula`), enforced both in UI and backend `eula_accepted: true`.
 * - Directly closing/dismissing the modal persists permanent dismissal in `localStorage` so the
 *   popup never interrupts again, while keeping the bottom fallback reminder bar visible.
 */
export function initClientJarModal({ showToast, parseJsonSafe, reloadAtlasTexture, }) {
    let clientJarAtlasInfo = null;
    let fallbackActive = false;
    let autoDownloadBusy = false;
    const ONBOARDING_DISMISS_KEY = 'ouranix_onboarding_dismissed_v1';
    const FALLBACK_BAR_COLLAPSED_KEY = 'ouranix_fallback_bar_collapsed';
    function isOnboardingDismissed() {
        try {
            return localStorage.getItem(ONBOARDING_DISMISS_KEY) === '1';
        }
        catch (_) {
            return false;
        }
    }
    function markOnboardingDismissed() {
        try {
            localStorage.setItem(ONBOARDING_DISMISS_KEY, '1');
        }
        catch (_) { }
    }
    function isFallbackBarCollapsed() {
        try {
            return localStorage.getItem(FALLBACK_BAR_COLLAPSED_KEY) === '1';
        }
        catch (_) {
            return false;
        }
    }
    function syncFallbackBarLayout() {
        const footerBar = document.getElementById('fallbackAtlasFooterBar');
        const pill = document.getElementById('fallbackAtlasCollapsedPill');
        const collapsed = isFallbackBarCollapsed();
        const showExpanded = fallbackActive && !collapsed;
        const showPill = fallbackActive && collapsed;
        if (footerBar)
            footerBar.hidden = !showExpanded;
        if (pill)
            pill.hidden = !showPill;
        document.body.classList.toggle('has-fallback-atlas-bar', showExpanded);
        document.body.classList.toggle('fallback-atlas-collapsed', showPill);
        const barH = showExpanded && footerBar ? Math.ceil(footerBar.getBoundingClientRect().height || footerBar.offsetHeight || 52) : 0;
        document.documentElement.style.setProperty('--fallback-bar-h', `${barH}px`);
    }
    function setFallbackBarCollapsed(collapsed) {
        try {
            if (collapsed)
                localStorage.setItem(FALLBACK_BAR_COLLAPSED_KEY, '1');
            else
                localStorage.removeItem(FALLBACK_BAR_COLLAPSED_KEY);
        }
        catch (_) { }
        syncFallbackBarLayout();
    }
    function setClientJarStatus(msg, tone = 'info') {
        const box = document.getElementById('clientJarStatusBox');
        if (!box)
            return;
        if (!msg) {
            box.style.display = 'none';
            box.textContent = '';
            return;
        }
        const palette = {
            info: { bg: 'rgba(56,189,248,0.12)', bd: 'rgba(56,189,248,0.35)', fg: '#bae6fd' },
            ok: { bg: 'rgba(52,211,153,0.12)', bd: 'rgba(52,211,153,0.38)', fg: '#a7f3d0' },
            warn: { bg: 'rgba(245,158,11,0.12)', bd: 'rgba(245,158,11,0.38)', fg: '#fde68a' },
            err: { bg: 'rgba(248,113,113,0.12)', bd: 'rgba(248,113,113,0.40)', fg: '#fecaca' },
        }[tone];
        box.style.display = 'block';
        box.style.background = palette.bg;
        box.style.border = `1px solid ${palette.bd}`;
        box.style.color = palette.fg;
        box.textContent = msg;
    }
    function setManualBoxVisible(visible) {
        const box = document.getElementById('onboardManualBox');
        const btn = document.getElementById('btnToggleManualJarPanel');
        if (box)
            box.hidden = !visible;
        if (btn) {
            btn.dataset.expanded = visible ? '1' : '0';
            const label = visible ? '收起手动导入路径与图集诊断' : '展开手动导入路径与图集诊断';
            const ico = btn.querySelector('svg');
            btn.textContent = '';
            if (ico)
                btn.appendChild(ico);
            btn.append(` ${label}`);
        }
    }
    function setOnboardingStep(step) {
        for (const s of [1, 2, 3]) {
            const panel = document.getElementById(`onboardStep${s}`);
            const pill = document.getElementById(`onboardPill${s}`);
            if (panel)
                panel.hidden = s !== step;
            if (pill) {
                pill.classList.toggle('active', s === step);
                pill.classList.toggle('done', s < step);
            }
        }
        if (step === 2) {
            syncEulaButtonState();
        }
    }
    function setProgressState(idx, state) {
        const el = document.getElementById(`onboardProg${idx}`);
        if (!el)
            return;
        el.classList.remove('running', 'done', 'error');
        if (state)
            el.classList.add(state);
    }
    function syncEulaButtonState() {
        const btn = document.getElementById('btnStartAutoDownload');
        if (btn instanceof HTMLButtonElement) {
            btn.disabled = autoDownloadBusy || !eulaAccepted();
        }
    }
    function renderAtlasDiagnostics(atlas, atlasMode) {
        const diag = atlas.diagnostics;
        const diagBox = document.getElementById('clientJarDiagBox');
        const modeEl = document.getElementById('clientJarDiagMode');
        const sumEl = document.getElementById('clientJarDiagSummary');
        const smpEl = document.getElementById('clientJarDiagSamples');
        const footerHint = document.getElementById('fallbackAtlasDiagHint');
        if (footerHint) {
            if (diag) {
                const fbCnt = diag.fallback_block_count;
                const unsupCnt = diag.unsupported_model_count;
                const parts = [`兜底方块 ${fbCnt}`];
                if (unsupCnt > 0)
                    parts.push(`未支持模型语法 ${unsupCnt}`);
                footerHint.textContent = `${parts.join(' · ')} · 点击「导入 .jar」或「详情」可手动导入或同意 EULA 后自动获取`;
            }
            else {
                footerHint.textContent = '当前使用程序化兜底贴图，导入原版客户端 .jar 或打开引导即可热切换并自动隐藏';
            }
        }
        if (!diagBox || !diag)
            return;
        diagBox.hidden = false;
        if (modeEl) {
            modeEl.textContent = atlasMode;
            modeEl.classList.toggle('vanilla', atlasMode === 'vanilla_jar');
        }
        if (sumEl) {
            const shaShort = diag.jar_sha256 ? String(diag.jar_sha256).slice(0, 12) : 'none';
            sumEl.textContent =
                `base_cache=${diag.base_cache_hit ? 'HIT' : 'MISS'} · mod_cache=${diag.mod_cache_hit ? 'HIT' : 'MISS'} · sha256=${shaShort} · ` +
                    `extracted=${diag.extracted_vanilla_tiles || 0} · missing_tex=${diag.missing_texture_count || 0} · ` +
                    `unsupported_models=${diag.unsupported_model_count || 0} · fallback_blocks=${diag.fallback_block_count || 0}`;
        }
        if (smpEl) {
            const lines = [];
            if (diag.unsupported_model_syntax.length) {
                lines.push(`未支持模型语法: ${diag.unsupported_model_syntax.slice(0, 6).join(', ')}`);
            }
            if (diag.missing_textures.length) {
                lines.push(`缺失贴图样本: ${diag.missing_textures.slice(0, 8).join(', ')}`);
            }
            if (diag.fallback_blocks.length) {
                lines.push(`Fallback 方块样本: ${diag.fallback_blocks.slice(0, 8).join(', ')}`);
            }
            smpEl.textContent = lines.join('\n');
        }
    }
    let atlasLoadingPollTimer = null;
    function syncAtlasLoadingBanner(loading, message) {
        const el = document.getElementById('atlasLoadingBanner');
        const txt = document.getElementById('atlasLoadingText');
        if (el)
            el.hidden = !loading;
        if (txt && message)
            txt.textContent = message;
        if (loading && atlasLoadingPollTimer === null) {
            atlasLoadingPollTimer = window.setInterval(() => {
                checkClientJarFallback(true);
            }, 1400);
        }
        else if (!loading && atlasLoadingPollTimer !== null) {
            clearInterval(atlasLoadingPollTimer);
            atlasLoadingPollTimer = null;
        }
    }
    function applyClientJarAtlasInfo(atlas, allowAutoPopup = false) {
        clientJarAtlasInfo = atlas;
        const isLoading = !!atlas.loading;
        syncAtlasLoadingBanner(isLoading, atlas.loading_message || '');
        if (isLoading) {
            // Do not flash a premature "no JAR found" banner or onboarding popup while background extraction is still running
            fallbackActive = false;
            syncFallbackBarLayout();
            return;
        }
        const atlasMode = atlas.atlas_mode;
        const isFallback = atlasMode === 'procedural_fallback';
        // Sync persistent (collapsible) bottom viewport warning bar & offline Render Studio panel notice
        fallbackActive = isFallback;
        syncFallbackBarLayout();
        const studioNotice = document.getElementById('studioFallbackNotice');
        if (studioNotice)
            studioNotice.hidden = !isFallback;
        renderAtlasDiagnostics(atlas, atlasMode);
        if (isFallback)
            requestAnimationFrame(syncFallbackBarLayout);
        const dirStr = atlas.client_jars_dir || 'client_jars/';
        const dirEl = document.getElementById('clientJarDirPath');
        const cliEl = document.getElementById('clientJarCliCmd');
        if (dirEl)
            dirEl.textContent = dirStr;
        if (cliEl) {
            const sep = dirStr.includes('\\') ? '\\' : '/';
            const cleanDir = dirStr.replace(/[\\/]+$/, '');
            cliEl.textContent = `ouranix serve --mc-jar "${cleanDir}${sep}1.21.11.jar"`;
        }
        const banner = document.getElementById('clientJarBanner');
        const bannerTxt = document.getElementById('clientJarBannerText');
        if (banner && bannerTxt) {
            if (isFallback) {
                banner.style.background = 'rgba(245,158,11,0.12)';
                banner.style.borderColor = 'rgba(245,158,11,0.42)';
                banner.style.color = '#fde68a';
                bannerTxt.textContent = '未安装版本 jar，贴图存在问题 · 点击打开资源初始化引导或放入 client_jars/';
            }
            else if (atlas.base_is_fallback && atlas.active_resource_pack) {
                banner.style.background = 'rgba(56,189,248,0.10)';
                banner.style.borderColor = 'rgba(56,189,248,0.34)';
                banner.style.color = '#bae6fd';
                bannerTxt.textContent = '资源包已生效（底座未检测到原版客户端 .jar）';
            }
            else {
                banner.style.background = 'rgba(52,211,153,0.10)';
                banner.style.borderColor = 'rgba(52,211,153,0.32)';
                banner.style.color = '#a7f3d0';
                bannerTxt.textContent = '已加载本机原版客户端贴图（优先扫描 client_jars/）';
            }
        }
        if (!isFallback) {
            document.getElementById('clientJarBackdrop')?.classList.remove('open');
            return;
        }
        if (allowAutoPopup && !isOnboardingDismissed()) {
            setClientJarStatus('', 'info');
            setManualBoxVisible(false);
            setOnboardingStep(1);
            document.getElementById('clientJarBackdrop')?.classList.add('open');
        }
    }
    async function checkClientJarFallback(allowAutoPopup = false) {
        try {
            const res = await fetch('/api/info', { cache: 'no-store' });
            if (!res.ok)
                return;
            const data = await parseJsonSafe(res);
            if (isRecord(data) && isRecord(data.atlas)) {
                applyClientJarAtlasInfo(readAtlas(data.atlas), allowAutoPopup);
            }
        }
        catch (_) { }
    }
    async function copyClientJarText(text, label) {
        if (!text)
            return;
        try {
            await navigator.clipboard.writeText(text);
            showToast(`已复制${label}`, 2000);
        }
        catch (_) {
            try {
                const ta = document.createElement('textarea');
                ta.value = text;
                ta.style.position = 'fixed';
                ta.style.opacity = '0';
                document.body.appendChild(ta);
                ta.select();
                document.execCommand('copy');
                document.body.removeChild(ta);
                showToast(`已复制${label}`, 2000);
            }
            catch (e) {
                showToast(`复制失败，请手动选中复制：${errorMessage(e)}`, 3000);
            }
        }
    }
    function setClientJarBusy(busy) {
        for (const id of [
            'btnPickClientJar',
            'btnRescanClientJar',
            'btnFooterImportJar',
            'btnFooterRescanJar',
            'btnOnboardNextEula',
            'btnOnboardBackStep1',
            'btnStartAutoDownload',
            'btnOnboardRetryDl',
            'btnOnboardRetryBack',
        ]) {
            const btn = document.getElementById(id);
            if (btn instanceof HTMLButtonElement)
                btn.disabled = busy;
        }
        if (!busy)
            syncEulaButtonState();
    }
    async function readAtlasUpdate(response) {
        const data = await parseJsonSafe(response);
        if (!response.ok || !isRecord(data) || data.ok !== true) {
            throw new Error((isRecord(data) && text(data.error)) || `HTTP ${response.status}`);
        }
        if (typeof data.atlas_version !== 'number' || typeof data.atlas_grid_cols !== 'number') {
            throw new Error('资源服务未返回有效的图集版本或列数');
        }
        return {
            atlas: readAtlas(data), atlas_version: data.atlas_version, atlas_grid_cols: data.atlas_grid_cols,
            filename: text(data.filename), mc_version: text(data.mc_version),
        };
    }
    async function uploadClientJarFile(file) {
        if (!file.name.toLowerCase().endsWith('.jar')) {
            const msg = '请选择扩展名为 .jar 的 Minecraft 客户端文件（例如 1.21.11.jar）。';
            setClientJarStatus(msg, 'warn');
            showToast(`${msg}`, 3400);
            return;
        }
        setClientJarBusy(true);
        setClientJarStatus(`正在导入 ${file.name} 到 client_jars/ 并提取官方方块贴图...`, 'info');
        try {
            const buf = await file.arrayBuffer();
            const res = await fetch(`/api/client_jar/upload?name=${encodeURIComponent(file.name)}`, {
                method: 'POST',
                headers: { 'Content-Type': 'application/octet-stream' },
                body: buf,
            });
            const data = await readAtlasUpdate(res);
            reloadAtlasTexture(data.atlas_version, data.atlas_grid_cols, true);
            applyClientJarAtlasInfo(data.atlas);
            await checkClientJarFallback(false);
            closeClientJarModal(false);
            showToast(`已导入 ${data.filename || file.name} 到 client_jars/，原版贴图已热生效！`, 4200);
        }
        catch (e) {
            setClientJarStatus(`导入失败：${errorMessage(e)}`, 'err');
            showToast(`客户端 .jar 导入失败：${errorMessage(e)}`, 4200);
        }
        finally {
            setClientJarBusy(false);
        }
    }
    async function startAutoDownloadClientJar() {
        if (!eulaAccepted()) {
            setClientJarStatus('请先阅读并勾选同意 Minecraft EULA 后再开始自动下载。', 'warn');
            return;
        }
        if (autoDownloadBusy)
            return;
        const verSel = document.getElementById('onboardMcVersion');
        const mcVersion = (verSel instanceof HTMLSelectElement && verSel.value) || 'latest';
        autoDownloadBusy = true;
        setClientJarBusy(true);
        setOnboardingStep(3);
        const retryBack = document.getElementById('btnOnboardRetryBack');
        const retryDl = document.getElementById('btnOnboardRetryDl');
        if (retryBack)
            retryBack.hidden = true;
        if (retryDl)
            retryDl.hidden = true;
        setProgressState(1, 'running');
        setProgressState(2, '');
        setProgressState(3, '');
        setClientJarStatus(`正在从 Mojang 官方服务器获取客户端资源（版本：${mcVersion}），请稍候...`, 'info');
        // Visual milestone pacing while single-roundtrip backend fetches manifest -> verifies SHA-1 -> extracts atlas
        const t1 = setTimeout(() => {
            if (!autoDownloadBusy)
                return;
            setProgressState(1, 'done');
            setProgressState(2, 'running');
        }, 1200);
        const t2 = setTimeout(() => {
            if (!autoDownloadBusy)
                return;
            setProgressState(2, 'done');
            setProgressState(3, 'running');
        }, 5500);
        try {
            const res = await fetch('/api/client_jar/auto-download', {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({
                    eula_accepted: true,
                    mc_version: mcVersion,
                }),
            });
            const data = await readAtlasUpdate(res);
            clearTimeout(t1);
            clearTimeout(t2);
            setProgressState(1, 'done');
            setProgressState(2, 'done');
            setProgressState(3, 'done');
            const resolvedVer = data.mc_version || mcVersion;
            setClientJarStatus(`已完成 Minecraft ${resolvedVer} 官方客户端下载、SHA-1 校验与本地贴图提取，正在关闭引导...`, 'ok');
            reloadAtlasTexture(data.atlas_version, data.atlas_grid_cols, true);
            applyClientJarAtlasInfo(data.atlas);
            await checkClientJarFallback(false);
            showToast(`已自动获取 Minecraft ${resolvedVer} 原版贴图并热加载完成！`, 4400);
            setTimeout(() => {
                document.getElementById('clientJarBackdrop')?.classList.remove('open');
            }, 650);
        }
        catch (e) {
            clearTimeout(t1);
            clearTimeout(t2);
            setProgressState(2, 'error');
            setProgressState(3, '');
            setClientJarStatus(`自动下载失败：${errorMessage(e)}。您可以检查网络后重试，或返回选择手动导入本机已有的 .jar 文件。`, 'err');
            if (retryBack)
                retryBack.hidden = false;
            if (retryDl)
                retryDl.hidden = false;
            showToast(`自动获取客户端 .jar 失败：${errorMessage(e)}`, 4500);
        }
        finally {
            autoDownloadBusy = false;
            setClientJarBusy(false);
        }
    }
    async function rescanClientJarDir() {
        setClientJarBusy(true);
        setClientJarStatus('正在优先扫描 client_jars/ 与本机客户端目录...', 'info');
        try {
            const res = await fetch('/api/client_jar/rescan', { method: 'POST' });
            const data = await readAtlasUpdate(res);
            const nextMode = data.atlas.atlas_mode;
            applyClientJarAtlasInfo(data.atlas);
            if (nextMode === 'vanilla_jar') {
                reloadAtlasTexture(data.atlas_version, data.atlas_grid_cols, true);
                await checkClientJarFallback(false);
                closeClientJarModal(false);
                showToast('已从客户端 .jar 重新加载官方原版贴图！', 3800);
            }
            else {
                const targetDir = data.atlas.client_jars_dir || clientJarAtlasInfo?.client_jars_dir || 'client_jars/';
                const msg = `仍未在 ${targetDir} 中找到有效的 Minecraft 客户端 .jar（需包含 assets/minecraft/textures/block/stone.png）。`;
                setClientJarStatus(msg, 'warn');
                showToast(msg, 4200);
            }
        }
        catch (e) {
            setClientJarStatus(`重新扫描失败：${errorMessage(e)}`, 'err');
            showToast(`重新扫描失败：${errorMessage(e)}`, 3800);
        }
        finally {
            setClientJarBusy(false);
        }
    }
    function triggerImportClientJarPicker() {
        const inp = document.getElementById('clientJarFileInput');
        if (inp instanceof HTMLInputElement) {
            inp.value = '';
            inp.click();
        }
        else {
            openClientJarModal();
        }
    }
    async function openClientJarModal() {
        setClientJarStatus('', 'info');
        if (!autoDownloadBusy) {
            setOnboardingStep(1);
            // When opened manually from footer bar or Mods panel, expose manual path/diagnostics cleanly if already loaded
            setManualBoxVisible(!fallbackActive);
        }
        await checkClientJarFallback(false);
        document.getElementById('clientJarBackdrop')?.classList.add('open');
    }
    function closeClientJarModal(rememberDismiss = false) {
        if (autoDownloadBusy) {
            showToast('正在下载并提取官方客户端资源，请等待当前任务完成...', 2600);
            return;
        }
        document.getElementById('clientJarBackdrop')?.classList.remove('open');
        if (rememberDismiss) {
            markOnboardingDismissed();
        }
    }
    window.OuranixUI?.registerActions({
        openClientJarModal,
        closeClientJarModal: (remember) => closeClientJarModal(remember === true),
        importClientJar: triggerImportClientJarPicker,
        rescanClientJar: rescanClientJarDir,
        collapseFallbackAtlasBar: () => setFallbackBarCollapsed(true),
        expandFallbackAtlasBar: () => setFallbackBarCollapsed(false),
    });
    const footerBarEl = document.getElementById('fallbackAtlasFooterBar');
    if (footerBarEl && typeof ResizeObserver === 'function') {
        const ro = new ResizeObserver(() => syncFallbackBarLayout());
        ro.observe(footerBarEl);
    }
    window.addEventListener('resize', () => syncFallbackBarLayout(), { passive: true });
    const backdrop = document.getElementById('clientJarBackdrop');
    if (backdrop) {
        backdrop.addEventListener('click', (e) => {
            if (e.target === backdrop)
                closeClientJarModal(true);
        });
    }
    document.getElementById('btnOpenClientJarModal')?.addEventListener('click', () => openClientJarModal());
    document.getElementById('btnCloseClientJarModal')?.addEventListener('click', () => closeClientJarModal(true));
    document.getElementById('btnDismissClientJar')?.addEventListener('click', () => closeClientJarModal(true));
    document.getElementById('btnToggleManualJarPanel')?.addEventListener('click', () => {
        const box = document.getElementById('onboardManualBox');
        setManualBoxVisible(!!box?.hidden);
    });
    document.getElementById('btnOnboardNextEula')?.addEventListener('click', () => {
        setClientJarStatus('', 'info');
        setOnboardingStep(2);
    });
    document.getElementById('btnOnboardBackStep1')?.addEventListener('click', () => {
        setClientJarStatus('', 'info');
        setOnboardingStep(1);
    });
    document.getElementById('chkAgreeEula')?.addEventListener('change', () => syncEulaButtonState());
    document.getElementById('btnStartAutoDownload')?.addEventListener('click', () => startAutoDownloadClientJar());
    document.getElementById('btnOnboardRetryDl')?.addEventListener('click', () => startAutoDownloadClientJar());
    document.getElementById('btnOnboardRetryBack')?.addEventListener('click', () => {
        setClientJarStatus('', 'info');
        setManualBoxVisible(true);
        setOnboardingStep(1);
    });
    document.getElementById('btnCopyClientJarDir')?.addEventListener('click', () => {
        const dir = document.getElementById('clientJarDirPath')?.textContent || '';
        copyClientJarText(dir, ' client_jars 目录路径');
    });
    document.getElementById('btnCopyClientJarCli')?.addEventListener('click', () => {
        const cmd = document.getElementById('clientJarCliCmd')?.textContent || '';
        copyClientJarText(cmd, ' CLI 启动命令');
    });
    const fileInput = document.getElementById('clientJarFileInput');
    document.getElementById('btnPickClientJar')?.addEventListener('click', () => {
        if (fileInput instanceof HTMLInputElement) {
            fileInput.value = '';
            fileInput.click();
        }
    });
    if (fileInput instanceof HTMLInputElement) {
        fileInput.addEventListener('change', () => {
            const file = fileInput.files?.[0];
            if (file)
                void uploadClientJarFile(file);
        });
    }
    document.getElementById('btnRescanClientJar')?.addEventListener('click', () => rescanClientJarDir());
    return { checkClientJarFallback, openClientJarModal, closeClientJarModal };
}
