/**
 * Named Part (`part_id`) 3D Highlight / Isolation & Incremental History Rollback Controller.
 * Standalone ES module (zero inline handlers, zero raw OS emojis, strict CSP).
 */
export function initPartsHistoryPanel({
  THREE,
  scene,
  camera,
  controls,
  sharedUniforms,
  matShadowDepth,
  matOpaque,
  getViewingWorldId,
  showToast,
  parseJsonSafe,
  applyClipUniforms,
  closeAllStudioPanels,
  syncOrbitRailActive,
  refreshWorldAfterMutation,
  onSelectWorkflow,
}) {
  let panelOpen = false;
  let cachedParts = [];
  let cachedHistory = [];
  let cachedSnapshots = [];
  let isolatedPartId = null;
  let highlightedPartId = null;
  let highlightGroup = null;

  function formatSnapshotTime(unixSec) {
    const ts = Number(unixSec || 0) * 1000;
    if (!ts) return '未知时间';
    const d = new Date(ts);
    const now = new Date();
    const diffSec = Math.max(0, Math.floor((now.getTime() - ts) / 1000));
    if (diffSec < 60) return '刚刚';
    const hh = String(d.getHours()).padStart(2, '0');
    const mm = String(d.getMinutes()).padStart(2, '0');
    const sameDay = d.toDateString() === now.toDateString();
    if (sameDay) return `今天 ${hh}:${mm}`;
    const yest = new Date(now.getTime() - 86400_000);
    if (d.toDateString() === yest.toDateString()) return `昨天 ${hh}:${mm}`;
    const mo = String(d.getMonth() + 1).padStart(2, '0');
    const da = String(d.getDate()).padStart(2, '0');
    return `${mo}-${da} ${hh}:${mm}`;
  }

  function clearHighlightMesh() {
    if (highlightGroup) {
      scene.remove(highlightGroup);
      highlightGroup.traverse((obj) => {
        if (obj.geometry) obj.geometry.dispose();
        if (obj.material) obj.material.dispose();
      });
      highlightGroup = null;
    }
    highlightedPartId = null;
  }

  function showPartHighlightBox(bounds, colorHex = 0x38bdf8) {
    clearHighlightMesh();
    if (!Array.isArray(bounds) || bounds.length !== 6) return;
    const x0 = Math.min(bounds[0], bounds[3]);
    const y0 = Math.min(bounds[1], bounds[4]);
    const z0 = Math.min(bounds[2], bounds[5]);
    const x1 = Math.max(bounds[0], bounds[3]) + 1;
    const y1 = Math.max(bounds[1], bounds[4]) + 1;
    const z1 = Math.max(bounds[2], bounds[5]) + 1;

    const w = Math.max(1, x1 - x0);
    const h = Math.max(1, y1 - y0);
    const d = Math.max(1, z1 - z0);
    const cx = x0 + w * 0.5;
    const cy = y0 + h * 0.5;
    const cz = z0 + d * 0.5;

    const grp = new THREE.Group();
    const boxGeo = new THREE.BoxGeometry(w + 0.08, h + 0.08, d + 0.08);
    const edges = new THREE.EdgesGeometry(boxGeo);
    const lineMat = new THREE.LineBasicMaterial({ color: colorHex, transparent: true, opacity: 0.95 });
    const wire = new THREE.LineSegments(edges, lineMat);
    wire.position.set(cx, cy, cz);

    const fillMat = new THREE.MeshBasicMaterial({
      color: colorHex,
      transparent: true,
      opacity: 0.07,
      depthWrite: false,
    });
    const fillMesh = new THREE.Mesh(boxGeo, fillMat);
    fillMesh.position.set(cx, cy, cz);

    grp.add(wire);
    grp.add(fillMesh);
    scene.add(grp);
    highlightGroup = grp;

    // Smoothly frame the selected part
    const diag = Math.max(8, Math.hypot(w, h, d));
    controls.target.set(cx, cy, cz);
    const dir = new THREE.Vector3().subVectors(camera.position, controls.target);
    if (dir.lengthSq() < 0.01) dir.set(1, 0.7, 1);
    dir.normalize().multiplyScalar(diag * 1.45);
    camera.position.copy(controls.target).add(dir);
    controls.update();
  }

  function syncIsolatePill() {
    const pill = document.getElementById('partIsolatePill');
    const lbl = document.getElementById('partIsolateLabel');
    if (!pill) return;
    if (isolatedPartId) {
      pill.hidden = false;
      if (lbl) lbl.textContent = isolatedPartId;
    } else {
      pill.hidden = true;
    }
  }

  function applyPartIsolation(part) {
    if (!part || !Array.isArray(part.bounds) || part.bounds.length !== 6) return;
    const [ax0, ay0, az0, ax1, ay1, az1] = part.bounds;
    const x0 = Math.min(ax0, ax1);
    const y0 = Math.min(ay0, ay1);
    const z0 = Math.min(az0, az1);
    const x1 = Math.max(ax0, ax1);
    const y1 = Math.max(ay0, ay1);
    const z1 = Math.max(az0, az1);

    isolatedPartId = part.part_id;
    highlightedPartId = part.part_id;

    sharedUniforms.uClipEnabled.value = 1.0;
    sharedUniforms.uClipMin.value.set(x0 - 0.05, y0 - 0.05, z0 - 0.05);
    sharedUniforms.uClipMax.value.set(x1 + 1.05, y1 + 1.05, z1 + 1.05);
    matShadowDepth.uniforms.uClipEnabled.value = 1.0;
    matShadowDepth.uniforms.uClipMin.value.copy(sharedUniforms.uClipMin.value);
    matShadowDepth.uniforms.uClipMax.value.copy(sharedUniforms.uClipMax.value);
    if (matOpaque.side !== THREE.DoubleSide) {
      matOpaque.side = THREE.DoubleSide;
      matOpaque.needsUpdate = true;
    }

    showPartHighlightBox(part.bounds, 0x34d399);
    syncIsolatePill();
    renderLists();
    showToast(`已 3D 隔离显示部件：${part.part_id}`, 2400);
  }

  function exitPartIsolation(silent = false) {
    const wasIsolated = !!isolatedPartId;
    isolatedPartId = null;
    clearHighlightMesh();
    syncIsolatePill();
    if (wasIsolated) {
      if (typeof applyClipUniforms === 'function') applyClipUniforms();
      renderLists();
      if (!silent) showToast('已退出部件隔离，恢复完整世界视图', 2000);
    }
  }

  function renderLists() {
    const partsEl = document.getElementById('partsListBox');
    const histEl = document.getElementById('historyListBox');
    const badge = document.getElementById('partsBadge');
    const countLbl = document.getElementById('partsCountLbl');
    if (badge) {
      badge.textContent = String(cachedParts.length);
      badge.style.display = cachedParts.length > 0 ? '' : 'none';
    }
    if (countLbl) {
      countLbl.textContent = `${cachedParts.length} 个部件 · ${cachedHistory.length} 条历史 · ${cachedSnapshots.length} 个快照`;
    }

    if (partsEl) {
      partsEl.textContent = '';
      if (!cachedParts.length) {
        const empty = document.createElement('div');
        empty.className = 'parts-empty-hint';
        empty.textContent = '尚无命名部件。在 MCP / Pure-TCP 建造调用传入 part_id（如 "clocktower"、"bridge"）后，可在此一键高亮、3D 隔离或局部重置。';
        partsEl.appendChild(empty);
      } else {
        for (const p of cachedParts) {
          const row = document.createElement('div');
          row.className = 'parts-row';
          if (isolatedPartId === p.part_id) row.classList.add('isolated');
          else if (highlightedPartId === p.part_id) row.classList.add('highlighted');

          const info = document.createElement('div');
          info.className = 'parts-row-info';

          const title = document.createElement('div');
          title.className = 'parts-row-title';
          title.textContent = p.part_id;

          const meta = document.createElement('div');
          meta.className = 'parts-row-meta';
          const b = p.bounds || [0, 0, 0, 0, 0, 0];
          const dx = Math.abs(b[3] - b[0]) + 1;
          const dy = Math.abs(b[4] - b[1]) + 1;
          const dz = Math.abs(b[5] - b[2]) + 1;
          const opTag = p.kind ? `${p.op}/${p.kind}` : (p.op || 'part');
          meta.textContent = `${opTag} · ${dx}x${dy}x${dz} · ${p.voxel_count || 0} blk`;

          info.appendChild(title);
          info.appendChild(meta);

          const actions = document.createElement('div');
          actions.className = 'parts-row-actions';

          const btnFocus = document.createElement('button');
          btnFocus.className = 'mini-btn';
          btnFocus.textContent = '高亮';
          btnFocus.addEventListener('click', () => {
            if (isolatedPartId && isolatedPartId !== p.part_id) exitPartIsolation(true);
            highlightedPartId = p.part_id;
            showPartHighlightBox(p.bounds, 0x38bdf8);
            renderLists();
          });

          const btnIso = document.createElement('button');
          btnIso.className = isolatedPartId === p.part_id ? 'mini-btn warn-primary' : 'mini-btn';
          btnIso.textContent = isolatedPartId === p.part_id ? '取消隔离' : '隔离';
          btnIso.addEventListener('click', () => {
            if (isolatedPartId === p.part_id) exitPartIsolation(false);
            else applyPartIsolation(p);
          });

          const btnReset = document.createElement('button');
          btnReset.className = 'mini-btn';
          btnReset.textContent = '重置';
          btnReset.title = '仅还原此命名部件，不影响其他区域';
          btnReset.addEventListener('click', () => resetPartOnServer(p.part_id));

          actions.appendChild(btnFocus);
          actions.appendChild(btnIso);
          actions.appendChild(btnReset);
          row.appendChild(info);
          row.appendChild(actions);
          partsEl.appendChild(row);
        }
      }
    }

    if (histEl) {
      histEl.textContent = '';
      if (!cachedHistory.length) {
        const empty = document.createElement('div');
        empty.className = 'parts-empty-hint';
        empty.textContent = '暂无历史操作节点。';
        histEl.appendChild(empty);
      } else {
        // Show newest first for fast inspection
        const rev = [...cachedHistory].reverse();
        for (const h of rev) {
          const row = document.createElement('div');
          row.className = 'hist-row';
          if (h.is_current) row.classList.add('current');
          if (h.stack === 'redo') row.classList.add('future');

          const info = document.createElement('div');
          info.className = 'parts-row-info';

          const title = document.createElement('div');
          title.className = 'hist-row-title';
          const idxSpan = document.createElement('span');
          idxSpan.className = 'hist-depth-tag';
          idxSpan.textContent = `#${h.depth}`;
          title.appendChild(idxSpan);
          title.append(` ${h.label}`);

          const meta = document.createElement('div');
          meta.className = 'parts-row-meta';
          const stateTxt = h.is_current ? '当前节点' : (h.stack === 'redo' ? '可重做' : '已提交');
          meta.textContent = `${stateTxt} · 变更 ${h.changed_voxels || 0} 格${h.part_id ? ` · part:${h.part_id}` : ''}`;

          info.appendChild(title);
          info.appendChild(meta);

          const btnJump = document.createElement('button');
          btnJump.className = 'mini-btn';
          btnJump.disabled = !!h.is_current;
          btnJump.textContent = h.is_current ? '当前' : (h.stack === 'redo' ? '恢复至此' : '回滚至此');
          btnJump.addEventListener('click', () => rollbackHistoryOnServer(h.depth));

          row.appendChild(info);
          row.appendChild(btnJump);
          histEl.appendChild(row);
        }
      }
    }

    const snapEl = document.getElementById('snapshotsListBox');
    if (snapEl) {
      snapEl.textContent = '';
      if (!cachedSnapshots.length) {
        const empty = document.createElement('div');
        empty.className = 'parts-empty-hint';
        empty.textContent = '暂无磁盘版本快照。保存工程、空闲自动存档或点击「＋ 记一版」都会留下轻量快照，重启后仍可一键回到任意历史版本。';
        snapEl.appendChild(empty);
      } else {
        for (const s of cachedSnapshots) {
          const row = document.createElement('div');
          row.className = 'parts-row';

          const info = document.createElement('div');
          info.className = 'parts-row-info';

          const title = document.createElement('div');
          title.className = 'parts-row-title';
          const badge = document.createElement('span');
          badge.className = `snap-kind-badge ${s.kind || 'auto'}`;
          badge.textContent = s.kind === 'manual' ? '手动' : (s.kind === 'pre_restore' ? '保护' : '自动');
          title.appendChild(badge);
          title.append(s.label || s.id);

          const meta = document.createElement('div');
          meta.className = 'parts-row-meta';
          const kb = Math.max(1, Math.round((Number(s.bytes) || 0) / 1024));
          meta.textContent = `${formatSnapshotTime(s.created_at)} · ${s.non_air_blocks || 0} 格 · ${kb} KB`;

          info.appendChild(title);
          info.appendChild(meta);

          const btnRestore = document.createElement('button');
          btnRestore.className = 'mini-btn';
          btnRestore.textContent = '恢复此版';
          btnRestore.addEventListener('click', () => restoreSnapshotOnServer(s.id, s.label));

          row.appendChild(info);
          row.appendChild(btnRestore);
          snapEl.appendChild(row);
        }
      }
    }
  }

  async function refreshPartsAndHistory() {
    try {
      const wid = getViewingWorldId();
      const qs = wid ? `?world=${encodeURIComponent(wid)}` : '';
      const [resParts, resSnaps] = await Promise.all([
        fetch(`/api/parts${qs}`, { cache: 'no-store' }),
        fetch(`/api/snapshots${qs}`, { cache: 'no-store' }),
      ]);
      if (resParts.ok) {
        const data = await parseJsonSafe(resParts);
        if (data && data.ok) {
          cachedParts = Array.isArray(data.parts) ? data.parts : [];
          cachedHistory = Array.isArray(data.history) ? data.history : [];
          if (isolatedPartId && !cachedParts.some((p) => p.part_id === isolatedPartId)) {
            exitPartIsolation(true);
          }
        }
      }
      if (resSnaps.ok) {
        const sdata = await parseJsonSafe(resSnaps);
        if (sdata && sdata.ok) {
          cachedSnapshots = Array.isArray(sdata.snapshots) ? sdata.snapshots : [];
        }
      }
      renderLists();
    } catch (_) {}
  }

  async function createManualSnapshot() {
    try {
      const wid = getViewingWorldId();
      const qs = wid ? `?world=${encodeURIComponent(wid)}` : '';
      const res = await fetch(`/api/snapshots${qs}`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          world_id: wid || undefined,
          label: `里程碑 (${new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })})`,
        }),
      });
      const data = await parseJsonSafe(res);
      if (!res.ok || !data?.ok) throw new Error(data?.error || `HTTP ${res.status}`);
      showToast(`已记录持久化版本快照：${data.snapshot?.label || '完成'}`, 2400);
      await refreshPartsAndHistory();
    } catch (e) {
      showToast(`创建快照失败：${e.message || e}`, 3000);
    }
  }

  async function restoreSnapshotOnServer(snapshotId, label) {
    try {
      const wid = getViewingWorldId();
      const qs = wid ? `?world=${encodeURIComponent(wid)}` : '';
      const res = await fetch(`/api/snapshots/restore${qs}`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ world_id: wid || undefined, snapshot_id: snapshotId }),
      });
      const data = await parseJsonSafe(res);
      if (!res.ok || !data?.ok) throw new Error(data?.error || `HTTP ${res.status}`);
      showToast(`已恢复至版本「${label || snapshotId}」（原状态已自动存为保护快照）`, 3200);
      await refreshPartsAndHistory();
      if (typeof refreshWorldAfterMutation === 'function') refreshWorldAfterMutation();
    } catch (e) {
      showToast(`恢复快照失败：${e.message || e}`, 3200);
    }
  }

  async function checkCrashRecoveryBanner() {
    try {
      const res = await fetch('/api/recovery', { cache: 'no-store' });
      if (!res.ok) return;
      const data = await parseJsonSafe(res);
      const pending = data?.pending;
      const bar = document.getElementById('crashRecoveryBanner');
      const txt = document.getElementById('crashRecoveryText');
      if (!bar) return;
      if (!pending) {
        bar.hidden = true;
        return;
      }
      if (txt) {
        txt.textContent = `检测到上次非正常退出：${pending.title || pending.world_id}（${pending.non_air_blocks || 0} 方块 · ${formatSnapshotTime(pending.updated_at)}）`;
      }
      bar.hidden = false;
    } catch (_) {}
  }

  async function applyCrashRecovery() {
    try {
      const res = await fetch('/api/recovery/restore', { method: 'POST' });
      const data = await parseJsonSafe(res);
      if (!res.ok || !data?.ok) throw new Error(data?.error || `HTTP ${res.status}`);
      const bar = document.getElementById('crashRecoveryBanner');
      if (bar) bar.hidden = true;
      showToast(`已恢复上次会话：${data.title || data.world_id}`, 3200);
      if (data.world_id && typeof onSelectWorkflow === 'function') {
        await onSelectWorkflow(data.world_id);
      } else if (typeof refreshWorldAfterMutation === 'function') {
        refreshWorldAfterMutation();
      }
      await refreshPartsAndHistory();
    } catch (e) {
      showToast(`会话恢复失败：${e.message || e}`, 3200);
    }
  }

  async function dismissCrashRecovery() {
    const bar = document.getElementById('crashRecoveryBanner');
    if (bar) bar.hidden = true;
    try { await fetch('/api/recovery/dismiss', { method: 'POST' }); } catch (_) {}
  }

  async function resetPartOnServer(partId) {
    try {
      const wid = getViewingWorldId();
      const res = await fetch(`/api/parts/reset?world=${encodeURIComponent(wid || '')}`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ part_id: partId, world_id: wid || undefined }),
      });
      const data = await parseJsonSafe(res);
      if (!res.ok || !data.ok) throw new Error(data.error || `HTTP ${res.status}`);
      if (isolatedPartId === partId) exitPartIsolation(true);
      else clearHighlightMesh();
      showToast(`已局部重置部件 ${partId}（还原 ${data.reverted_voxels || 0} 格）`, 2600);
      await refreshPartsAndHistory();
      if (typeof refreshWorldAfterMutation === 'function') refreshWorldAfterMutation();
    } catch (e) {
      showToast(`局部重置失败：${e.message || e}`, 3200);
    }
  }

  async function rollbackHistoryOnServer(targetDepth) {
    try {
      const wid = getViewingWorldId();
      const res = await fetch(`/api/history/rollback?world=${encodeURIComponent(wid || '')}`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ target_depth: targetDepth, world_id: wid || undefined }),
      });
      const data = await parseJsonSafe(res);
      if (!res.ok || !data.ok) throw new Error(data.error || `HTTP ${res.status}`);
      showToast(`已切换至历史节点 #${targetDepth}（步数 ${data.steps_applied || 0}）`, 2400);
      await refreshPartsAndHistory();
      if (typeof refreshWorldAfterMutation === 'function') refreshWorldAfterMutation();
    } catch (e) {
      showToast(`历史回滚失败：${e.message || e}`, 3200);
    }
  }

  function togglePartsDock(force) {
    const next = typeof force === 'boolean' ? force : !panelOpen;
    if (next && typeof closeAllStudioPanels === 'function') {
      closeAllStudioPanels('parts');
    }
    panelOpen = next;
    const dock = document.getElementById('partsHistoryDock');
    const btn = document.getElementById('btnPartsHistory');
    if (dock) dock.classList.toggle('open', panelOpen);
    if (btn) btn.classList.toggle('active', panelOpen);
    if (panelOpen) refreshPartsAndHistory();
    if (typeof syncOrbitRailActive === 'function') syncOrbitRailActive();
  }

  window.togglePartsDock = togglePartsDock;
  window.refreshPartsAndHistory = refreshPartsAndHistory;
  window.exitPartIsolation = () => exitPartIsolation(false);
  window.rollbackHistoryToZero = () => rollbackHistoryOnServer(0);
  window.createManualSnapshot = createManualSnapshot;
  window.applyCrashRecovery = applyCrashRecovery;
  window.dismissCrashRecovery = dismissCrashRecovery;

  window.OuranixUI?.registerActions({
    togglePartsDock: window.togglePartsDock,
    refreshPartsAndHistory: window.refreshPartsAndHistory,
    exitPartIsolation: window.exitPartIsolation,
    rollbackHistoryToZero: window.rollbackHistoryToZero,
    createManualSnapshot: window.createManualSnapshot,
    applyCrashRecovery: window.applyCrashRecovery,
    dismissCrashRecovery: window.dismissCrashRecovery,
  });

  // Check for ungraceful previous exit on boot
  checkCrashRecoveryBanner();

  return {
    togglePartsDock,
    refreshPartsAndHistory,
    refresh: refreshPartsAndHistory,
    exitPartIsolation,
    isOpen: () => panelOpen,
  };
}
