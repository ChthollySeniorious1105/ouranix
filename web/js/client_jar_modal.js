/**
 * Client JAR Priority Folder & Fallback Reminder Modal Controller.
 * Extracted from `studio.js` as a standalone ES module.
 */
export function initClientJarModal({ showToast, parseJsonSafe, reloadAtlasTexture }) {
  let clientJarAtlasInfo = null;
  const CLIENT_JAR_DISMISS_KEY = 'ouranix_client_jar_modal_dismissed';

  function setClientJarStatus(msg, tone = 'info') {
    const box = document.getElementById('clientJarStatusBox');
    if (!box) return;
    if (!msg) {
      box.style.display = 'none';
      box.textContent = '';
      return;
    }
    const palette = {
      info: { bg: 'rgba(56,189,248,0.12)', bd: 'rgba(56,189,248,0.35)', fg: '#bae6fd' },
      ok:   { bg: 'rgba(52,211,153,0.12)', bd: 'rgba(52,211,153,0.38)', fg: '#a7f3d0' },
      warn: { bg: 'rgba(245,158,11,0.12)', bd: 'rgba(245,158,11,0.38)', fg: '#fde68a' },
      err:  { bg: 'rgba(248,113,113,0.12)', bd: 'rgba(248,113,113,0.40)', fg: '#fecaca' },
    }[tone] || { bg: 'rgba(56,189,248,0.12)', bd: 'rgba(56,189,248,0.35)', fg: '#bae6fd' };
    box.style.display = 'block';
    box.style.background = palette.bg;
    box.style.border = `1px solid ${palette.bd}`;
    box.style.color = palette.fg;
    box.textContent = msg;
  }

  function applyClientJarAtlasInfo(atlas, allowAutoPopup = false) {
    if (!atlas || typeof atlas !== 'object') return;
    clientJarAtlasInfo = atlas;
    const dirStr = atlas.client_jars_dir || 'client_jars/';
    const dirEl = document.getElementById('clientJarDirPath');
    const cliEl = document.getElementById('clientJarCliCmd');
    if (dirEl) dirEl.textContent = dirStr;
    if (cliEl) {
      const sep = dirStr.includes('\\') ? '\\' : '/';
      const cleanDir = dirStr.replace(/[\\/]+$/, '');
      cliEl.textContent = `ouranix serve --mc-jar "${cleanDir}${sep}1.21.11.jar"`;
    }
    const banner = document.getElementById('clientJarBanner');
    const bannerTxt = document.getElementById('clientJarBannerText');
    if (banner && bannerTxt) {
      if (atlas.is_fallback) {
        banner.style.background = 'rgba(245,158,11,0.12)';
        banner.style.borderColor = 'rgba(245,158,11,0.42)';
        banner.style.color = '#fde68a';
        bannerTxt.textContent = '⚠️ 当前为程序化兜底贴图 · 请向 client_jars/ 放入原版客户端 .jar';
      } else if (atlas.base_is_fallback && atlas.active_resource_pack) {
        banner.style.background = 'rgba(56,189,248,0.10)';
        banner.style.borderColor = 'rgba(56,189,248,0.34)';
        banner.style.color = '#bae6fd';
        bannerTxt.textContent = '🎨 资源包已生效（底座未检测到原版客户端 .jar）';
      } else {
        banner.style.background = 'rgba(52,211,153,0.10)';
        banner.style.borderColor = 'rgba(52,211,153,0.32)';
        banner.style.color = '#a7f3d0';
        bannerTxt.textContent = '✅ 已加载本机原版客户端贴图（优先扫描 client_jars/）';
      }
    }
    if (!atlas.is_fallback) {
      document.getElementById('clientJarBackdrop')?.classList.remove('open');
      return;
    }
    if (allowAutoPopup) {
      let dismissed = false;
      try { dismissed = sessionStorage.getItem(CLIENT_JAR_DISMISS_KEY) === '1'; } catch (_) {}
      if (!dismissed) {
        setClientJarStatus('', 'info');
        document.getElementById('clientJarBackdrop')?.classList.add('open');
      }
    }
  }

  async function checkClientJarFallback(allowAutoPopup = false) {
    try {
      const res = await fetch('/api/info', { cache: 'no-store' });
      if (!res.ok) return;
      const data = await parseJsonSafe(res);
      if (data && data.atlas) {
        applyClientJarAtlasInfo(data.atlas, allowAutoPopup);
      }
    } catch (_) {}
  }

  async function copyClientJarText(text, label) {
    if (!text) return;
    try {
      await navigator.clipboard.writeText(text);
      showToast(`📋 已复制${label}`, 2000);
    } catch (_) {
      try {
        const ta = document.createElement('textarea');
        ta.value = text;
        ta.style.position = 'fixed';
        ta.style.opacity = '0';
        document.body.appendChild(ta);
        ta.select();
        document.execCommand('copy');
        document.body.removeChild(ta);
        showToast(`📋 已复制${label}`, 2000);
      } catch (e) {
        showToast(`复制失败，请手动选中复制：${e.message || e}`, 3000);
      }
    }
  }

  async function uploadClientJarFile(file) {
    if (!file) return;
    if (!file.name.toLowerCase().endsWith('.jar')) {
      setClientJarStatus('请选择扩展名为 .jar 的 Minecraft 客户端文件（例如 1.21.11.jar）。', 'warn');
      return;
    }
    const btnPick = document.getElementById('btnPickClientJar');
    const btnRescan = document.getElementById('btnRescanClientJar');
    if (btnPick) btnPick.disabled = true;
    if (btnRescan) btnRescan.disabled = true;
    setClientJarStatus(`⏳ 正在导入 ${file.name} 到 client_jars/ 并提取官方方块贴图...`, 'info');
    try {
      const buf = await file.arrayBuffer();
      const res = await fetch(`/api/client_jar/upload?name=${encodeURIComponent(file.name)}`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/octet-stream' },
        body: buf,
      });
      const data = await parseJsonSafe(res);
      if (!res.ok || !data.ok) throw new Error(data.error || `HTTP ${res.status}`);
      reloadAtlasTexture(data.atlas_version, data.atlas_grid_cols, true);
      await checkClientJarFallback(false);
      window.closeClientJarModal(false);
      showToast(`✅ 已导入 ${data.filename || file.name} 到 client_jars/，原版贴图已热生效！`, 4200);
    } catch (e) {
      setClientJarStatus(`❌ 导入失败：${e.message || e}`, 'err');
    } finally {
      if (btnPick) btnPick.disabled = false;
      if (btnRescan) btnRescan.disabled = false;
    }
  }

  async function rescanClientJarDir() {
    const btnPick = document.getElementById('btnPickClientJar');
    const btnRescan = document.getElementById('btnRescanClientJar');
    if (btnPick) btnPick.disabled = true;
    if (btnRescan) btnRescan.disabled = true;
    setClientJarStatus('⏳ 正在优先扫描 client_jars/ 与本机客户端目录...', 'info');
    try {
      const res = await fetch('/api/client_jar/rescan', { method: 'POST' });
      const data = await parseJsonSafe(res);
      if (!res.ok || !data.ok) throw new Error(data.error || `HTTP ${res.status}`);
      if (!data.is_fallback) {
        reloadAtlasTexture(data.atlas_version, data.atlas_grid_cols, true);
        await checkClientJarFallback(false);
        window.closeClientJarModal(false);
        showToast('✅ 已从客户端 .jar 重新加载官方原版贴图！', 3800);
      } else {
        const targetDir = data.client_jars_dir || clientJarAtlasInfo?.client_jars_dir || 'client_jars/';
        setClientJarStatus(
          `⚠️ 仍未在 ${targetDir} 中找到有效的 Minecraft 客户端 .jar（需包含 assets/minecraft/textures/block/stone.png）。请确认不是空壳/启动器安装程序 .jar。`,
          'warn'
        );
      }
    } catch (e) {
      setClientJarStatus(`❌ 重新扫描失败：${e.message || e}`, 'err');
    } finally {
      if (btnPick) btnPick.disabled = false;
      if (btnRescan) btnRescan.disabled = false;
    }
  }

  window.openClientJarModal = async () => {
    setClientJarStatus('', 'info');
    await checkClientJarFallback(false);
    document.getElementById('clientJarBackdrop')?.classList.add('open');
  };

  window.closeClientJarModal = (rememberDismiss = false) => {
    document.getElementById('clientJarBackdrop')?.classList.remove('open');
    if (rememberDismiss) {
      try { sessionStorage.setItem(CLIENT_JAR_DISMISS_KEY, '1'); } catch (_) {}
    }
  };

  window.OuranixUI?.registerActions({
    openClientJarModal: window.openClientJarModal,
    closeClientJarModal: window.closeClientJarModal,
  });

  const backdrop = document.getElementById('clientJarBackdrop');
  if (backdrop) {
    backdrop.addEventListener('click', (e) => {
      if (e.target === backdrop) window.closeClientJarModal(true);
    });
  }
  document.getElementById('btnOpenClientJarModal')?.addEventListener('click', () => window.openClientJarModal());
  document.getElementById('btnCloseClientJarModal')?.addEventListener('click', () => window.closeClientJarModal(true));
  document.getElementById('btnDismissClientJar')?.addEventListener('click', () => window.closeClientJarModal(true));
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
    if (fileInput) {
      fileInput.value = '';
      fileInput.click();
    }
  });
  fileInput?.addEventListener('change', (e) => {
    const f = e.target?.files?.[0];
    if (f) uploadClientJarFile(f);
  });
  document.getElementById('btnRescanClientJar')?.addEventListener('click', () => rescanClientJarDir());

  return { checkClientJarFallback };
}
