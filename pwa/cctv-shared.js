/**
 * CCTV Manager — Unified Shared UI Adapter (v2.1.5)
 * Works seamlessly in 3 modes:
 *   - 'server'  : LAN Web App served by Tauri desktop (:8088) using session token / cookie
 *   - 'android' : Standalone Android APK via window.AndroidBridge
 *   - 'offline' : Standalone PWA (GitHub Pages / localStorage only)
 */
(function (global) {
  'use strict';

  function detectMode() {
    if (typeof global.AndroidBridge !== 'undefined' && global.AndroidBridge) {
      return 'android';
    }
    if (location.protocol === 'http:' || location.protocol === 'https:') {
      if (location.hostname.endsWith('github.io')) return 'offline';
      return 'server';
    }
    return 'offline';
  }

  function escHtml(s) {
    return String(s == null ? '' : s)
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;')
      .replace(/'/g, '&#39;');
  }

  function getSessionToken() {
    try { return sessionStorage.getItem('cctv_session_token') || localStorage.getItem('cctv_session_token') || ''; }
    catch (_) { return ''; }
  }

  function setSessionToken(tok, role) {
    try {
      if (tok) {
        sessionStorage.setItem('cctv_session_token', tok);
        if (role) sessionStorage.setItem('cctv_session_role', role);
      } else {
        sessionStorage.removeItem('cctv_session_token');
        sessionStorage.removeItem('cctv_session_role');
      }
      // Clean legacy URL-leaked ?pin= if present
      localStorage.removeItem('cctv_web_pin');
    } catch (_) {}
  }

  function getRole() {
    try { return sessionStorage.getItem('cctv_session_role') || 'viewer'; }
    catch (_) { return 'viewer'; }
  }

  function authHeaders(extra) {
    var h = Object.assign({ 'Content-Type': 'application/json' }, extra || {});
    var tok = getSessionToken();
    if (tok) h['Authorization'] = 'Bearer ' + tok;
    return h;
  }

  async function apiFetch(path, opts) {
    opts = opts || {};
    var res = await fetch(path, Object.assign({
      credentials: 'same-origin',
      headers: authHeaders(opts.headers)
    }, opts));
    var data = null;
    try { data = await res.json(); } catch (_) {}
    return { status: res.status, ok: res.ok, data: data };
  }

  async function loginWithPin(pin) {
    var r = await apiFetch('/api/auth/login', {
      method: 'POST',
      body: JSON.stringify({ pin: String(pin || '') })
    });
    if (r.ok && r.data && r.data.ok) {
      setSessionToken(r.data.token || '', r.data.role || 'viewer');
    }
    return r;
  }

  async function logoutSession() {
    await apiFetch('/api/auth/logout', { method: 'POST' }).catch(function () {});
    setSessionToken('', '');
  }

  function formatBytes(bytes) {
    var b = Number(bytes) || 0;
    if (b >= 1e12) return (b / 1e12).toFixed(2) + ' TB';
    if (b >= 1e9) return (b / 1e9).toFixed(2) + ' GB';
    if (b >= 1e6) return (b / 1e6).toFixed(1) + ' MB';
    if (b >= 1e3) return (b / 1e3).toFixed(1) + ' KB';
    return b + ' B';
  }

  function calcStorage(cams, bitrateMbps, days, hoursPerDay) {
    var c = Math.max(1, Number(cams) || 1);
    var br = Math.max(0.1, Number(bitrateMbps) || 4);
    var d = Math.max(1, Number(days) || 30);
    var h = Math.min(24, Math.max(1, Number(hoursPerDay) || 24));
    var gbPerCamDay = (br * 3600 * h) / 8 / 1024;
    var totalGb = gbPerCamDay * c * d;
    return { gbPerCamDay: gbPerCamDay, totalGb: totalGb, totalTb: totalGb / 1024 };
  }

  function calcPoeBudget(ports, wattsPerPort, totalBudgetW) {
    var p = Math.max(0, Number(ports) || 0);
    var w = Math.max(0, Number(wattsPerPort) || 7);
    var used = p * w;
    var budget = Math.max(1, Number(totalBudgetW) || 36);
    var pct = Math.round((used / budget) * 100);
    return { usedW: used, budgetW: budget, percent: pct, safe: pct <= 80 };
  }

  function exportJsonFile(filename, payload) {
    var blob = new Blob([JSON.stringify(payload, null, 2)], { type: 'application/json' });
    var url = URL.createObjectURL(blob);
    var a = document.createElement('a');
    a.href = url;
    a.download = filename || 'cctv-manager-backup.json';
    document.body.appendChild(a);
    a.click();
    setTimeout(function () {
      document.body.removeChild(a);
      URL.revokeObjectURL(url);
    }, 250);
  }

  global.CctvShared = {
    version: '2.1.5',
    mode: detectMode(),
    escHtml: escHtml,
    getSessionToken: getSessionToken,
    setSessionToken: setSessionToken,
    getRole: getRole,
    isAdmin: function () { return getRole() === 'admin'; },
    authHeaders: authHeaders,
    apiFetch: apiFetch,
    loginWithPin: loginWithPin,
    logoutSession: logoutSession,
    formatBytes: formatBytes,
    calcStorage: calcStorage,
    calcPoeBudget: calcPoeBudget,
    exportJsonFile: exportJsonFile
  };
})(window);
