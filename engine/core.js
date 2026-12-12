(() => {
  'use strict';

  const THEMES = /*__THEMES_PLACEHOLDER__*/{};
  const THEME_KEYS = Object.keys(THEMES);
  const DEFAULT_THEME_KEY = THEME_KEYS[0] || 'Tahoe Midnight';

  const STORAGE = {
    theme: 'ag_theme_name_v1',
    bubble: 'ag_theme_bubble_v1',
    input: 'ag_theme_input_v1',
    dimming: 'ag_theme_dimming_v1',
    wpEnabled: 'ag_theme_wp_enabled_v1',
    wpMode: 'ag_theme_wp_mode_v1',
    customMedia: 'ag_theme_custom_media_v1',
    customVideo: 'ag_theme_custom_video_v1',
    bgAnimation: 'ag_theme_bg_anim_v1',
    animSpeed: 'ag_theme_anim_speed_v1',
    animIntensity: 'ag_theme_anim_int_v1',
    uiAnimations: 'ag_theme_ui_anim_v1',
    responseCard: 'ag_theme_resp_card_v1',
    turboMode: 'ag_theme_turbo_v1',
    videoSpeed: 'ag_theme_vid_speed_v1',
    videoPaused: 'ag_theme_vid_paused_v1',
    glassBlur: 'ag_theme_blur_v1',
    glassSaturation: 'ag_theme_sat_v1',
    specularStrength: 'ag_theme_spec_v1',
    cursorGlint: 'ag_theme_glint_v1',
    prismRim: 'ag_theme_prism_v1',
    customWp: 'ag_theme_custom_wp_v1',
    userAvatar: 'ag_theme_user_av_v1',
    agentAvatar: 'ag_theme_agent_av_v1',
    avatarSize: 'ag_theme_av_size_v1',
    avatarRadius: 'ag_theme_av_rad_v1',
  };

  const VALID_INPUT_STYLES = new Set(['liquid', 'prism', 'crystal', 'minimal']);
  const VALID_WP_MODES = new Set(['image', 'video']);
  const VALID_BG_ANIMATIONS = new Set(['none', 'aurora', 'breathe', 'particles', 'ripples']);
  const MAX_WALLPAPER_B64_CHARS = 5_600_000;
  const MAX_AVATAR_B64_CHARS = 360_000;
  const MAX_BLOB_CACHE = 12;
  const MAX_BLUR_CACHE = 4;

  const INPUT_STYLES = {
    liquid: {
      label: 'Liquid Glass Capsule',
      desc: 'Asymmetric optical specular rim with soft frosted bevel depth',
    },
    prism: {
      label: 'Iridescent Prism Rim',
      desc: 'Dual-wavelength chromatic rim dispersion around the glass shell',
    },
    crystal: {
      label: 'Ultra-Clear Crystal',
      desc: 'Higher optical transparency to let your backdrop breathe',
    },
    minimal: {
      label: 'Minimal Hairline',
      desc: 'Restrained 1px frosted border with subtle shadow elevation',
    },
  };

  const BG_ANIMATIONS = {
    none: { label: 'Off', desc: 'Static wallpaper or video only' },
    aurora: { label: 'Aurora Drift', desc: 'GPU-composited shifting liquid light orbs' },
    breathe: { label: 'Ken Burns Breathe', desc: 'Slow cinematic zoom & float motion' },
    particles: { label: 'Starlight Bokeh', desc: '30 FPS soft floating bokeh particles' },
    ripples: { label: 'Liquid Ripples', desc: '30 FPS expanding refractive light rings' },
  };

  // ==================== SAFE ZERO-innerHTML DOM HELPERS ====================
  function h(tag, props, ...children) {
    const node = document.createElement(tag);
    if (props && typeof props === 'object') {
      for (const [key, val] of Object.entries(props)) {
        if (val === undefined || val === null) continue;
        if (key === 'style' && typeof val === 'object') {
          for (const [sk, sv] of Object.entries(val)) {
            if (sv !== undefined && sv !== null) {
              if (sk.startsWith('--')) node.style.setProperty(sk, String(sv));
              else node.style[sk] = String(sv);
            }
          }
        } else if (key === 'dataset' && typeof val === 'object') {
          for (const [dk, dv] of Object.entries(val)) {
            if (dv !== undefined && dv !== null) node.dataset[dk] = String(dv);
          }
        } else if (key === 'attrs' && typeof val === 'object') {
          for (const [ak, av] of Object.entries(val)) {
            if (av !== undefined && av !== null) node.setAttribute(ak, String(av));
          }
        } else if (key === 'on' && typeof val === 'object') {
          for (const [ev, fn] of Object.entries(val)) {
            if (typeof fn === 'function') node.addEventListener(ev, fn);
          }
        } else if (key === 'className') {
          node.className = String(val);
        } else if (key === 'textContent') {
          node.textContent = String(val);
        } else if (
          key === 'checked' ||
          key === 'disabled' ||
          key === 'value' ||
          key === 'type' ||
          key === 'id' ||
          key === 'title' ||
          key === 'placeholder' ||
          key === 'accept' ||
          key === 'min' ||
          key === 'max' ||
          key === 'maxLength' ||
          key === 'rows' ||
          key === 'src' ||
          key === 'muted' ||
          key === 'loop' ||
          key === 'autoplay' ||
          key === 'playsInline' ||
          key === 'preload'
        ) {
          node[key] = val;
        }
      }
    }
    for (const child of children) {
      if (child === undefined || child === null || child === false) continue;
      if (Array.isArray(child)) {
        for (const sub of child) {
          if (sub !== undefined && sub !== null && sub !== false) {
            node.appendChild(typeof sub === 'string' || typeof sub === 'number' ? document.createTextNode(String(sub)) : sub);
          }
        }
      } else if (typeof child === 'string' || typeof child === 'number') {
        node.appendChild(document.createTextNode(String(child)));
      } else {
        node.appendChild(child);
      }
    }
    return node;
  }

  function svgIcon(elements, size = 16, strokeWidth = 2) {
    const NS = 'http://www.w3.org/2000/svg';
    const svg = document.createElementNS(NS, 'svg');
    svg.setAttribute('width', String(size));
    svg.setAttribute('height', String(size));
    svg.setAttribute('viewBox', '0 0 24 24');
    svg.setAttribute('fill', 'none');
    svg.setAttribute('stroke', 'currentColor');
    svg.setAttribute('stroke-width', String(strokeWidth));
    svg.setAttribute('stroke-linecap', 'round');
    svg.setAttribute('stroke-linejoin', 'round');
    svg.style.flexShrink = '0';
    for (const spec of elements) {
      const child = document.createElementNS(NS, spec.tag);
      for (const [k, v] of Object.entries(spec.attrs)) {
        child.setAttribute(k, String(v));
      }
      svg.appendChild(child);
    }
    return svg;
  }

  function createDropletIcon(size = 16) {
    return svgIcon([
      { tag: 'path', attrs: { d: 'M12 2.69l5.66 5.66a8 8 0 1 1-11.31 0z' } },
      { tag: 'path', attrs: { d: 'M9.5 13.5a3 3 0 0 0 3 3' } },
    ], size, 1.9);
  }

  function createCheckIcon(size = 16) {
    return svgIcon([
      { tag: 'polyline', attrs: { points: '20 6 9 17 4 12' } },
    ], size, 2.3);
  }

  // ==================== STRICT SECURITY VALIDATORS ====================
  function clampInt(val, min, max, fallback) {
    if (val === undefined || val === null || val === '') return fallback;
    const n = parseInt(String(val), 10);
    if (!Number.isFinite(n)) return fallback;
    return Math.min(max, Math.max(min, n));
  }

  function sanitizeCssToken(val, fallback) {
    if (typeof val !== 'string') return fallback;
    const t = val.trim();
    if (!t || t.length > 1024) return fallback;
    if (/[;{}<>'"\\`\r\n\t]/.test(t)) return fallback;
    const lower = t.toLowerCase();
    if (
      lower.includes('url(') ||
      lower.includes('expression(') ||
      lower.includes('@import') ||
      lower.includes('javascript:') ||
      lower.includes('/*') ||
      lower.includes('*/')
    ) {
      return fallback;
    }
    return t;
  }

  function isSafeMediaFileName(name) {
    if (typeof name !== 'string') return false;
    const t = name.trim();
    if (!t || t.length > 140) return false;
    if (t.includes('..') || t.includes('/') || t.includes('\\')) return false;
    return /^[A-Za-z0-9][A-Za-z0-9._-]{0,139}$/.test(t);
  }

  function resolveVirtualMediaUrl(fileName) {
    if (!isSafeMediaFileName(fileName)) return '';
    const origin = (typeof location !== 'undefined' && location.origin && location.origin !== 'null')
      ? location.origin
      : '';
    if (!origin) return '';
    return `${origin}/__ag_theme_media__/${encodeURIComponent(fileName.trim())}`;
  }

  function sanitizeImageDataUrl(val, maxChars = MAX_WALLPAPER_B64_CHARS) {
    if (typeof val !== 'string') return '';
    const t = val.trim();
    if (!t || t.length > maxChars) return '';
    const match = t.match(/^data:image\/(webp|png|jpeg);base64,([A-Za-z0-9+/=]+)$/);
    if (!match) return '';
    return `data:image/${match[1]};base64,${match[2]}`;
  }

  function sanitizeCssUrl(u) {
    if (typeof u !== 'string') return '';
    const t = u.trim();
    if (!t) return '';
    const origin = (typeof location !== 'undefined' && location.origin && location.origin !== 'null')
      ? location.origin
      : '';
    const isSameOriginMedia = Boolean(origin && t.startsWith(`${origin}/__ag_theme_media__/`));
    if (
      !isSameOriginMedia &&
      !t.startsWith('blob:') &&
      !/^data:image\/(webp|png|jpeg);base64,[A-Za-z0-9+/=]+$/.test(t)
    ) {
      return '';
    }
    return t.replace(/["'\\()\r\n\s]/g, (ch) => encodeURIComponent(ch));
  }

  function sanitizeConfigPatch(raw) {
    const out = {};
    if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return out;
    if (typeof raw.themeName === 'string' && THEMES[raw.themeName]) {
      out.themeName = raw.themeName;
    }
    if (typeof raw.bubbleName === 'string' && THEMES[raw.bubbleName]) {
      out.bubbleName = raw.bubbleName;
    }
    if (typeof raw.inputStyle === 'string' && VALID_INPUT_STYLES.has(raw.inputStyle)) {
      out.inputStyle = raw.inputStyle;
    }
    if (typeof raw.wpMode === 'string' && VALID_WP_MODES.has(raw.wpMode)) {
      out.wpMode = raw.wpMode;
    }
    if (typeof raw.bgAnimation === 'string' && VALID_BG_ANIMATIONS.has(raw.bgAnimation)) {
      out.bgAnimation = raw.bgAnimation;
    }
    if (raw.dimming !== undefined) out.dimming = clampInt(raw.dimming, 10, 92, 56);
    if (typeof raw.wpEnabled === 'boolean') out.wpEnabled = raw.wpEnabled;
    if (raw.glassBlur !== undefined) out.glassBlur = clampInt(raw.glassBlur, 0, 18, 6);
    if (raw.glassSaturation !== undefined) out.glassSaturation = clampInt(raw.glassSaturation, 100, 220, 165);
    if (raw.specularStrength !== undefined) out.specularStrength = clampInt(raw.specularStrength, 0, 100, 75);
    if (raw.animSpeed !== undefined) out.animSpeed = clampInt(raw.animSpeed, 25, 200, 100);
    if (raw.animIntensity !== undefined) out.animIntensity = clampInt(raw.animIntensity, 10, 100, 60);
    if (raw.videoSpeed !== undefined) out.videoSpeed = clampInt(raw.videoSpeed, 25, 200, 100);
    if (typeof raw.cursorGlint === 'boolean') out.cursorGlint = raw.cursorGlint;
    if (typeof raw.prismRim === 'boolean') out.prismRim = raw.prismRim;
    if (typeof raw.uiAnimations === 'boolean') out.uiAnimations = raw.uiAnimations;
    if (typeof raw.responseCard === 'boolean') out.responseCard = raw.responseCard;
    if (typeof raw.turboMode === 'boolean') out.turboMode = raw.turboMode;
    if (typeof raw.videoPaused === 'boolean') out.videoPaused = raw.videoPaused;
    if (raw.avatarSize !== undefined) out.avatarSize = clampInt(raw.avatarSize, 22, 52, 32);
    if (raw.avatarRadius !== undefined) out.avatarRadius = clampInt(raw.avatarRadius, 0, 50, 50);
    if (typeof raw.customMedia === 'string') {
      const t = raw.customMedia.trim();
      if (t === '' || isSafeMediaFileName(t)) out.customMedia = t;
    }
    if (typeof raw.customVideo === 'string') {
      const t = raw.customVideo.trim();
      if (t === '' || isSafeMediaFileName(t)) out.customVideo = t;
    }
    if (typeof raw.customWp === 'string') {
      const t = raw.customWp.trim();
      if (t === '') out.customWp = '';
      else {
        const clean = sanitizeImageDataUrl(t, MAX_WALLPAPER_B64_CHARS);
        if (clean) out.customWp = clean;
      }
    }
    if (typeof raw.userAvatar === 'string') {
      const t = raw.userAvatar.trim();
      if (t === '' || t === 'none') out.userAvatar = t;
      else {
        const clean = sanitizeImageDataUrl(t, MAX_AVATAR_B64_CHARS);
        if (clean) out.userAvatar = clean;
      }
    }
    if (typeof raw.agentAvatar === 'string') {
      const t = raw.agentAvatar.trim();
      if (t === '' || t === 'none') out.agentAvatar = t;
      else {
        const clean = sanitizeImageDataUrl(t, MAX_AVATAR_B64_CHARS);
        if (clean) out.agentAvatar = clean;
      }
    }
    return out;
  }

  // ==================== CATALOGS & DAEMON ACTION BRIDGE ====================
  function getMediaCatalog() {
    const raw = window.__AG_THEME_MEDIA__;
    return {
      images: (raw && Array.isArray(raw.images)) ? raw.images : [],
      videos: (raw && Array.isArray(raw.videos)) ? raw.videos : [],
    };
  }

  function getShortcutsList() {
    return Array.isArray(window.__AG_THEME_SHORTCUTS__) ? window.__AG_THEME_SHORTCUTS__ : [];
  }

  function isMediaFileAnimated(fileName) {
    if (!fileName) return false;
    const lower = fileName.toLowerCase();
    if (lower.endsWith('.gif')) return true;
    const catalog = getMediaCatalog();
    const match = catalog.images.find((it) => it && it.fileName === fileName);
    return Boolean(match && match.animated);
  }

  function clearPendingActions() {
    const pending = window.__AG_THEME_PENDING_ACTIONS__;
    if (pending instanceof Map) {
      for (const entry of pending.values()) {
        if (entry.timer) clearTimeout(entry.timer);
        try { entry.resolve({ ok: false, canceled: true, error: 'Reloaded' }); } catch (e) {}
      }
      pending.clear();
    }
  }

  function invokeDaemonAction(payload, timeoutMs) {
    if (typeof window.agThemeAction !== 'function') {
      return Promise.resolve({
        ok: false,
        error: 'Daemon bridge not connected. Launch Antigravity via your Liquid Glass shortcut.',
      });
    }
    const pending = window.__AG_THEME_PENDING_ACTIONS__ instanceof Map
      ? window.__AG_THEME_PENDING_ACTIONS__
      : (window.__AG_THEME_PENDING_ACTIONS__ = new Map());
    const seq = (window.__AG_THEME_ACTION_SEQ__ = (window.__AG_THEME_ACTION_SEQ__ || 0) + 1);
    const reqId = `ag_act_${seq}`;
    const effectiveTimeout = timeoutMs || (payload && payload.action === 'pickMedia' ? 600_000 : 30_000);

    return new Promise((resolve) => {
      const timer = setTimeout(() => {
        pending.delete(reqId);
        resolve({ ok: false, error: 'Daemon action timed out.' });
      }, effectiveTimeout);
      pending.set(reqId, { resolve, timer });
      try {
        window.agThemeAction(JSON.stringify({ reqId, ...(payload || {}) }));
      } catch (err) {
        clearTimeout(timer);
        pending.delete(reqId);
        resolve({ ok: false, error: err && err.message ? err.message : 'Failed invoking daemon action.' });
      }
    });
  }

  window.__AG_THEME_ACTION_RESULT__ = (res) => {
    if (!res || typeof res !== 'object') return;
    if (res.media && typeof res.media === 'object') {
      window.__AG_THEME_MEDIA__ = res.media;
    }
    if (Array.isArray(res.shortcuts)) {
      window.__AG_THEME_SHORTCUTS__ = res.shortcuts;
    }
    const pending = window.__AG_THEME_PENDING_ACTIONS__;
    if (pending instanceof Map && res.reqId && pending.has(res.reqId)) {
      const entry = pending.get(res.reqId);
      pending.delete(res.reqId);
      if (entry.timer) clearTimeout(entry.timer);
      entry.resolve(res);
    }
    if (typeof window.__AG_THEME_ON_CATALOG_UPDATE__ === 'function') {
      try { window.__AG_THEME_ON_CATALOG_UPDATE__(); } catch (e) {}
    }
  };

  // ==================== STATE CACHE & BLOB URL LRU ====================
  function invalidateStateCache() {
    window.__AG_THEME_STATE_CACHE__ = null;
  }

  function readBoolStorage(key, initVal, fallback) {
    const raw = localStorage.getItem(key);
    if (raw !== null) return raw !== 'false';
    if (typeof initVal === 'boolean') return initVal;
    return fallback;
  }

  function getState() {
    if (window.__AG_THEME_STATE_CACHE__) {
      return window.__AG_THEME_STATE_CACHE__;
    }
    const init = sanitizeConfigPatch(window.__AG_THEME_INITIAL_CONFIG__ || {});
    const rawTheme = localStorage.getItem(STORAGE.theme) || init.themeName || DEFAULT_THEME_KEY;
    const themeName = THEMES[rawTheme] ? rawTheme : DEFAULT_THEME_KEY;
    const rawBubble = localStorage.getItem(STORAGE.bubble) || init.bubbleName || themeName;
    const bubbleName = THEMES[rawBubble] ? rawBubble : themeName;
    const rawInput = localStorage.getItem(STORAGE.input) || init.inputStyle || 'liquid';
    const inputStyle = VALID_INPUT_STYLES.has(rawInput) ? rawInput : 'liquid';

    const rawWpMode = localStorage.getItem(STORAGE.wpMode) || init.wpMode || 'image';
    const wpMode = VALID_WP_MODES.has(rawWpMode) ? rawWpMode : 'image';

    const rawBgAnim = localStorage.getItem(STORAGE.bgAnimation) || init.bgAnimation || 'none';
    const bgAnimation = VALID_BG_ANIMATIONS.has(rawBgAnim) ? rawBgAnim : 'none';

    const rawCustomMedia = localStorage.getItem(STORAGE.customMedia);
    const candCustomMedia = rawCustomMedia !== null ? rawCustomMedia : (init.customMedia || '');
    const customMedia = isSafeMediaFileName(candCustomMedia) ? candCustomMedia.trim() : '';

    const rawCustomVideo = localStorage.getItem(STORAGE.customVideo);
    const candCustomVideo = rawCustomVideo !== null ? rawCustomVideo : (init.customVideo || '');
    const customVideo = isSafeMediaFileName(candCustomVideo) ? candCustomVideo.trim() : '';

    const dimming = clampInt(localStorage.getItem(STORAGE.dimming) ?? init.dimming, 10, 92, 56);
    const wpEnabled = readBoolStorage(STORAGE.wpEnabled, init.wpEnabled, true);
    const glassBlur = clampInt(localStorage.getItem(STORAGE.glassBlur) ?? init.glassBlur, 0, 18, 6);
    const glassSaturation = clampInt(localStorage.getItem(STORAGE.glassSaturation) ?? init.glassSaturation, 100, 220, 165);
    const specularStrength = clampInt(localStorage.getItem(STORAGE.specularStrength) ?? init.specularStrength, 0, 100, 75);
    const animSpeed = clampInt(localStorage.getItem(STORAGE.animSpeed) ?? init.animSpeed, 25, 200, 100);
    const animIntensity = clampInt(localStorage.getItem(STORAGE.animIntensity) ?? init.animIntensity, 10, 100, 60);
    const videoSpeed = clampInt(localStorage.getItem(STORAGE.videoSpeed) ?? init.videoSpeed, 25, 200, 100);
    const cursorGlint = readBoolStorage(STORAGE.cursorGlint, init.cursorGlint, true);
    const prismRim = readBoolStorage(STORAGE.prismRim, init.prismRim, false);
    const uiAnimations = readBoolStorage(STORAGE.uiAnimations, init.uiAnimations, true);
    const responseCard = readBoolStorage(STORAGE.responseCard, init.responseCard, false);
    const turboMode = readBoolStorage(STORAGE.turboMode, init.turboMode, true);
    const videoPaused = readBoolStorage(STORAGE.videoPaused, init.videoPaused, false);

    const rawCustomWp = localStorage.getItem(STORAGE.customWp);
    const customWp = sanitizeImageDataUrl(rawCustomWp !== null ? rawCustomWp : (init.customWp || ''), MAX_WALLPAPER_B64_CHARS);

    const rawUserAv = localStorage.getItem(STORAGE.userAvatar) ?? init.userAvatar ?? '';
    const userAvatar = (rawUserAv === '' || rawUserAv === 'none')
      ? rawUserAv
      : sanitizeImageDataUrl(rawUserAv, MAX_AVATAR_B64_CHARS);

    const rawAgentAv = localStorage.getItem(STORAGE.agentAvatar) ?? init.agentAvatar ?? '';
    const agentAvatar = (rawAgentAv === '' || rawAgentAv === 'none')
      ? rawAgentAv
      : sanitizeImageDataUrl(rawAgentAv, MAX_AVATAR_B64_CHARS);

    const avatarSize = clampInt(localStorage.getItem(STORAGE.avatarSize) ?? init.avatarSize, 22, 52, 32);
    const avatarRadius = clampInt(localStorage.getItem(STORAGE.avatarRadius) ?? init.avatarRadius, 0, 50, 50);

    const st = {
      themeName,
      bubbleName,
      inputStyle,
      dimming,
      wpEnabled,
      wpMode,
      customMedia,
      customVideo,
      bgAnimation,
      animSpeed,
      animIntensity,
      uiAnimations,
      responseCard,
      turboMode,
      videoSpeed,
      videoPaused,
      glassBlur,
      glassSaturation,
      specularStrength,
      cursorGlint,
      prismRim,
      customWp,
      userAvatar,
      agentAvatar,
      avatarSize,
      avatarRadius,
    };
    window.__AG_THEME_STATE_CACHE__ = st;
    return st;
  }

  function hashString64(str) {
    let h1 = 0x811c9dc5;
    let h2 = 0x9e3779b1;
    for (let i = 0; i < str.length; i++) {
      const c = str.charCodeAt(i);
      h1 ^= c;
      h1 = Math.imul(h1, 0x01000193);
      h2 ^= c ^ (i & 0xff);
      h2 = Math.imul(h2, 0x85ebca6b);
    }
    return `${str.length}:${(h1 >>> 0).toString(16)}:${(h2 >>> 0).toString(16)}`;
  }

  function toShortBlobUrl(uri) {
    const clean = sanitizeImageDataUrl(uri, MAX_WALLPAPER_B64_CHARS);
    if (!clean || typeof URL === 'undefined' || typeof URL.createObjectURL !== 'function') {
      return clean;
    }
    const cache = window.__AG_THEME_BLOB_CACHE__ instanceof Map
      ? window.__AG_THEME_BLOB_CACHE__
      : (window.__AG_THEME_BLOB_CACHE__ = new Map());
    const key = hashString64(clean);
    const existing = cache.get(key);
    if (existing) {
      cache.delete(key);
      cache.set(key, existing);
      return existing;
    }
    try {
      const comma = clean.indexOf(',');
      const mime = clean.slice(5, clean.indexOf(';'));
      const bin = atob(clean.slice(comma + 1));
      const bytes = new Uint8Array(bin.length);
      for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
      const objUrl = URL.createObjectURL(new Blob([bytes], { type: mime }));
      cache.set(key, objUrl);
      while (cache.size > MAX_BLOB_CACHE) {
        const oldestKey = cache.keys().next().value;
        const oldUrl = cache.get(oldestKey);
        cache.delete(oldestKey);
        if (typeof oldUrl === 'string' && oldUrl.startsWith('blob:')) {
          try { URL.revokeObjectURL(oldUrl); } catch (e) {}
        }
      }
      return objUrl;
    } catch (e) {
      return clean;
    }
  }

  function putBlurCache(key, val) {
    if (!(window.__AG_THEME_BLUR_CACHE__ instanceof Map)) {
      window.__AG_THEME_BLUR_CACHE__ = new Map();
    }
    const cache = window.__AG_THEME_BLUR_CACHE__;
    if (cache.has(key)) cache.delete(key);
    cache.set(key, val);
    while (cache.size > MAX_BLUR_CACHE) {
      const oldestKey = cache.keys().next().value;
      const oldVal = cache.get(oldestKey);
      cache.delete(oldestKey);
      if (typeof oldVal === 'string' && oldVal.startsWith('blob:')) {
        try { URL.revokeObjectURL(oldVal); } catch (e) {}
      }
    }
  }

  function revokeAllBlobs() {
    for (const cacheName of ['__AG_THEME_BLOB_CACHE__', '__AG_THEME_BLUR_CACHE__']) {
      const cache = window[cacheName];
      if (cache instanceof Map) {
        for (const u of cache.values()) {
          if (typeof u === 'string' && u.startsWith('blob:')) {
            try { URL.revokeObjectURL(u); } catch (e) {}
          }
        }
        cache.clear();
      }
    }
  }

  function persistThemePatch(patch, debounce = false) {
    if (!patch || typeof patch !== 'object' || Object.keys(patch).length === 0) return;
    window.__AG_THEME_PENDING_PATCH__ = Object.assign(
      window.__AG_THEME_PENDING_PATCH__ || {},
      patch
    );
    if (window.__AG_THEME_SAVE_TIMER__) {
      clearTimeout(window.__AG_THEME_SAVE_TIMER__);
      window.__AG_THEME_SAVE_TIMER__ = 0;
    }
    const flush = () => {
      const pending = window.__AG_THEME_PENDING_PATCH__;
      window.__AG_THEME_PENDING_PATCH__ = null;
      if (!pending || Object.keys(pending).length === 0) return;
      if (typeof window.agThemeSaveConfig === 'function') {
        try {
          const baseRev = typeof window.__AG_THEME_LAST_REV__ === 'number'
            ? window.__AG_THEME_LAST_REV__
            : 0;
          window.agThemeSaveConfig(JSON.stringify({ baseRev, patch: pending }));
        } catch (e) {}
      }
    };
    if (debounce) {
      window.__AG_THEME_SAVE_TIMER__ = setTimeout(() => {
        window.__AG_THEME_SAVE_TIMER__ = 0;
        flush();
      }, 200);
    } else {
      flush();
    }
  }

  // ==================== METRICS STYLESHEET & LIQUID GLASS PRE-BAKER ====================
  function findActiveShell() {
    const all = Array.from(document.querySelectorAll('.agy-shell'));
    if (all.length <= 1) return all[0] || null;
    let best = all[0];
    let bestArea = 0;
    for (const el of all) {
      const r = el.getBoundingClientRect();
      const area = r.width * r.height;
      if (area > bestArea) {
        bestArea = area;
        best = el;
      }
    }
    return best;
  }

  function flushMetricsStyle() {
    const ms = window.__AG_THEME_METRICS__ || (window.__AG_THEME_METRICS__ = {
      glassBg: '',
      beforeClip: '',
      holeClip: '',
    });
    let css = '';
    if (ms.glassBg || ms.beforeClip) {
      css += '.agy-shell::before{';
      if (ms.glassBg) css += `background-image:${ms.glassBg}!important;`;
      if (ms.beforeClip) css += `clip-path:${ms.beforeClip}!important;`;
      css += '}';
    }
    if (ms.holeClip) {
      css += `body[data-has-browser-hole="true"] .agy-shell[data-ag-hole-active="1"]::after,body[data-has-browser-hole="true"] #ag-theme-media-layer,body[data-has-browser-hole="true"] #ag-theme-fx-canvas{clip-path:${ms.holeClip}!important;}`;
    }
    if (css === window.__AG_THEME_LAST_METRICS_CSS__) return;
    window.__AG_THEME_LAST_METRICS_CSS__ = css;
    const host = document.head || document.documentElement;
    if (!host) return;
    let el = document.getElementById('ag-theme-metrics');
    if (!el) {
      el = document.createElement('style');
      el.id = 'ag-theme-metrics';
      host.appendChild(el);
    }
    el.textContent = css;
  }

  function renderMeshSourceCanvas(mesh, w, h) {
    const src = document.createElement('canvas');
    src.width = w;
    src.height = h;
    const sctx = src.getContext('2d');
    if (!sctx) return src;
    sctx.fillStyle = sanitizeCssToken(mesh && mesh.base, '#070c1a');
    sctx.fillRect(0, 0, w, h);
    const stops = (mesh && Array.isArray(mesh.stops)) ? mesh.stops : [];
    const diag = Math.hypot(w, h);
    for (const stop of stops) {
      const cx = Math.min(1, Math.max(0, Number(stop.x) || 0.5)) * w;
      const cy = Math.min(1, Math.max(0, Number(stop.y) || 0.5)) * h;
      const rad = Math.max(16, Math.min(1.2, Math.max(0.1, Number(stop.r) || 0.5)) * diag * 0.65);
      const col = sanitizeCssToken(stop.color, 'rgba(56, 189, 248, 0.35)');
      const g = sctx.createRadialGradient(cx, cy, 0, cx, cy, rad);
      g.addColorStop(0, col);
      g.addColorStop(1, 'rgba(0, 0, 0, 0)');
      sctx.fillStyle = g;
      sctx.fillRect(0, 0, w, h);
    }
    return src;
  }

  function syncPrebakedGlass(params) {
    if (window.__AG_THEME_BLUR_TIMER__) {
      clearTimeout(window.__AG_THEME_BLUR_TIMER__);
      window.__AG_THEME_BLUR_TIMER__ = 0;
    }
    const ms = window.__AG_THEME_METRICS__ || (window.__AG_THEME_METRICS__ = {
      glassBg: '',
      beforeClip: '',
      holeClip: '',
    });

    if (!params || !params.enabled) {
      window.__AG_THEME_BLUR_GEN__ = (window.__AG_THEME_BLUR_GEN__ || 0) + 1;
      ms.glassBg = '';
      flushMetricsStyle();
      return;
    }

    const { wpUrl, mesh, overlayRgb, overlayAlpha, tintBg, blurPx, saturationPct, isLight, deferMs } = params;
    const hasImage = Boolean(wpUrl);
    const hasMesh = Boolean(mesh && Array.isArray(mesh.stops) && mesh.stops.length > 0);
    if ((!hasImage && !hasMesh) || !(blurPx > 0)) {
      window.__AG_THEME_BLUR_GEN__ = (window.__AG_THEME_BLUR_GEN__ || 0) + 1;
      ms.glassBg = '';
      flushMetricsStyle();
      return;
    }

    if (!(window.__AG_THEME_BLUR_CACHE__ instanceof Map)) {
      window.__AG_THEME_BLUR_CACHE__ = new Map();
    }
    const cache = window.__AG_THEME_BLUR_CACHE__;
    const srcSig = hasImage ? `${wpUrl.slice(0, 48)}|${wpUrl.length}` : JSON.stringify(mesh);
    const key = `${srcSig}|${overlayRgb}|${overlayAlpha.toFixed(3)}|${tintBg}|${blurPx}|${saturationPct}|${isLight ? 1 : 0}`;
    const cached = cache.get(key);
    if (cached) {
      putBlurCache(key, cached);
      ms.glassBg = `url("${sanitizeCssUrl(cached)}")`;
      flushMetricsStyle();
      return;
    }

    const gen = (window.__AG_THEME_BLUR_GEN__ = (window.__AG_THEME_BLUR_GEN__ || 0) + 1);

    const finalizeCanvas = (canvas) => {
      const applyBaked = (url) => {
        canvas.width = 0;
        canvas.height = 0;
        if (window.__AG_THEME_BLUR_GEN__ !== gen) {
          if (typeof url === 'string' && url.startsWith('blob:')) {
            try { URL.revokeObjectURL(url); } catch (e) {}
          }
          return;
        }
        putBlurCache(key, url);
        const curMs = window.__AG_THEME_METRICS__ || (window.__AG_THEME_METRICS__ = { glassBg: '', beforeClip: '', holeClip: '' });
        curMs.glassBg = `url("${sanitizeCssUrl(url)}")`;
        flushMetricsStyle();
      };

      if (typeof canvas.toBlob === 'function' && typeof URL !== 'undefined' && typeof URL.createObjectURL === 'function') {
        canvas.toBlob((blob) => {
          if (blob) applyBaked(URL.createObjectURL(blob));
          else applyBaked(toShortBlobUrl(canvas.toDataURL('image/webp', 0.86)));
        }, 'image/webp', 0.86);
      } else {
        applyBaked(toShortBlobUrl(canvas.toDataURL('image/webp', 0.86)));
      }
    };

    const paintFiltered = (sourceDrawable, srcW, srcH) => {
      const w = 720;
      const h = Math.max(220, Math.round((srcH || 900) * (w / Math.max(1, srcW || 1440))));
      const canvas = document.createElement('canvas');
      canvas.width = w;
      canvas.height = h;
      const ctx = canvas.getContext('2d');
      if (!ctx) return;
      const scaledBlur = Math.max(1, Math.min(20, Math.round(blurPx * 0.85)));
      const brightness = isLight ? 106 : 104;
      ctx.filter = `blur(${scaledBlur}px) saturate(${saturationPct}%) contrast(104%) brightness(${brightness}%)`;
      ctx.drawImage(sourceDrawable, -18, -18, w + 36, h + 36);
      ctx.filter = 'none';

      ctx.fillStyle = `rgba(${overlayRgb}, ${overlayAlpha})`;
      ctx.fillRect(0, 0, w, h);
      if (tintBg) {
        ctx.fillStyle = tintBg;
        ctx.fillRect(0, 0, w, h);
      }

      const sheen = ctx.createLinearGradient(0, 0, w * 0.72, h * 0.72);
      if (isLight) {
        sheen.addColorStop(0, 'rgba(255, 255, 255, 0.32)');
        sheen.addColorStop(0.45, 'rgba(255, 255, 255, 0.08)');
        sheen.addColorStop(1, 'rgba(255, 255, 255, 0.0)');
      } else {
        sheen.addColorStop(0, 'rgba(255, 255, 255, 0.10)');
        sheen.addColorStop(0.42, 'rgba(255, 255, 255, 0.02)');
        sheen.addColorStop(1, 'rgba(0, 0, 0, 0.08)');
      }
      ctx.fillStyle = sheen;
      ctx.fillRect(0, 0, w, h);

      finalizeCanvas(canvas);
    };

    const runBake = () => {
      if (window.__AG_THEME_BLUR_GEN__ !== gen) return;
      if (hasImage) {
        const img = new Image();
        img.onload = () => {
          if (window.__AG_THEME_BLUR_GEN__ !== gen) return;
          try {
            paintFiltered(img, img.naturalWidth || 1920, img.naturalHeight || 1080);
          } catch (e) {}
        };
        img.src = wpUrl;
      } else if (hasMesh) {
        try {
          const meshCanvas = renderMeshSourceCanvas(mesh, 720, 450);
          paintFiltered(meshCanvas, 720, 450);
          meshCanvas.width = 0;
          meshCanvas.height = 0;
        } catch (e) {}
      }
    };

    if (deferMs > 0) {
      window.__AG_THEME_BLUR_TIMER__ = setTimeout(() => {
        window.__AG_THEME_BLUR_TIMER__ = 0;
        runBake();
      }, deferMs);
    } else {
      runBake();
    }
  }

  // ==================== MEDIA LAYER (VIDEO / GIF / AURORA / BREATHE) ====================
  function teardownVideoEl() {
    const vid = document.getElementById('ag-theme-bg-video');
    if (vid) {
      try {
        vid.pause();
        vid.removeAttribute('src');
        vid.load();
      } catch (e) {}
      vid.remove();
    }
  }

  function stopFxCanvas(removeNode = false) {
    if (window.__AG_THEME_FX_RAF__) {
      cancelAnimationFrame(window.__AG_THEME_FX_RAF__);
      window.__AG_THEME_FX_RAF__ = 0;
    }
    window.__AG_THEME_FX_STATE__ = null;
    const cv = document.getElementById('ag-theme-fx-canvas');
    if (cv) {
      cv.width = 0;
      cv.height = 0;
      if (removeNode) cv.remove();
    }
  }

  function teardownMediaLayer() {
    teardownVideoEl();
    stopFxCanvas(true);
    const layer = document.getElementById('ag-theme-media-layer');
    if (layer) layer.remove();
  }

  function prefersReducedMotion() {
    return typeof window.matchMedia === 'function'
      && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  }

  function syncVideoPlayback() {
    const vid = document.getElementById('ag-theme-bg-video');
    if (!vid) return;
    const st = getState();
    const rate = Math.min(2, Math.max(0.25, st.videoSpeed / 100));
    try {
      if (Math.abs(vid.playbackRate - rate) > 0.01) {
        vid.playbackRate = rate;
      }
      if (document.hidden || st.videoPaused || !st.wpEnabled || prefersReducedMotion()) {
        vid.pause();
      } else {
        const p = vid.play();
        if (p && typeof p.catch === 'function') p.catch(() => {});
      }
    } catch (e) {}
  }

  function parseCssColorRgb(col, fallback) {
    if (typeof col !== 'string') return fallback;
    const hex = col.trim().match(/^#([0-9a-f]{6})$/i);
    if (hex) {
      const n = parseInt(hex[1], 16);
      return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
    }
    const rgb = col.match(/rgba?\(\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)/i);
    if (rgb) {
      return [
        Math.min(255, parseInt(rgb[1], 10)),
        Math.min(255, parseInt(rgb[2], 10)),
        Math.min(255, parseInt(rgb[3], 10)),
      ];
    }
    return fallback;
  }

  function syncFxCanvas(shell, params) {
    const mode = params && params.enabled ? params.bgAnimation : 'none';
    if (!shell || prefersReducedMotion() || (mode !== 'particles' && mode !== 'ripples')) {
      stopFxCanvas(true);
      return;
    }

    let cv = document.getElementById('ag-theme-fx-canvas');
    if (!cv) {
      cv = document.createElement('canvas');
      cv.id = 'ag-theme-fx-canvas';
      cv.setAttribute('aria-hidden', 'true');
      cv.style.position = 'absolute';
      cv.style.inset = '0';
      cv.style.width = '100%';
      cv.style.height = '100%';
      cv.style.zIndex = '1';
      cv.style.pointerEvents = 'none';
    }
    if (cv.parentElement !== shell) {
      shell.insertBefore(cv, shell.firstChild);
    }

    const speedMul = Math.min(2, Math.max(0.25, (params.animSpeed || 100) / 100));
    const intensity = Math.min(1, Math.max(0.1, (params.animIntensity || 60) / 100));
    const c1 = parseCssColorRgb(params.primary, [56, 189, 248]);
    const c2 = parseCssColorRgb(params.secondary, [129, 140, 248]);
    const isLight = Boolean(params.isLight);

    const existing = window.__AG_THEME_FX_STATE__;
    if (existing && existing.mode === mode && existing.canvas === cv) {
      existing.speedMul = speedMul;
      existing.intensity = intensity;
      existing.c1 = c1;
      existing.c2 = c2;
      existing.isLight = isLight;
      return;
    }

    stopFxCanvas(false);
    const entities = [];
    if (mode === 'particles') {
      const count = 32;
      for (let i = 0; i < count; i++) {
        entities.push({
          x: Math.random(),
          y: Math.random(),
          r: 2.2 + Math.random() * 5.8,
          vx: (Math.random() - 0.5) * 0.00024,
          vy: -(0.00010 + Math.random() * 0.00032),
          phase: Math.random() * Math.PI * 2,
          alt: i % 2 === 1,
        });
      }
    } else {
      const count = 6;
      for (let i = 0; i < count; i++) {
        entities.push({
          x: 0.14 + Math.random() * 0.72,
          y: 0.14 + Math.random() * 0.72,
          age: i / count,
          speed: 0.00018 + Math.random() * 0.00014,
          maxR: 0.22 + Math.random() * 0.26,
          alt: i % 2 === 1,
        });
      }
    }

    const state = {
      mode,
      canvas: cv,
      speedMul,
      intensity,
      c1,
      c2,
      isLight,
      entities,
      lastTs: 0,
      w: 0,
      h: 0,
    };
    window.__AG_THEME_FX_STATE__ = state;

    const step = (ts) => {
      if (window.__AG_THEME_FX_STATE__ !== state) return;
      window.__AG_THEME_FX_RAF__ = requestAnimationFrame(step);
      if (document.hidden) {
        state.lastTs = ts;
        return;
      }
      if (state.lastTs && ts - state.lastTs < 33) return;
      const dt = state.lastTs ? Math.min(80, ts - state.lastTs) : 33;
      state.lastTs = ts;

      const rect = shell.getBoundingClientRect();
      const dpr = Math.min(1.5, window.devicePixelRatio || 1);
      const cw = Math.max(1, Math.round(rect.width * dpr));
      const ch = Math.max(1, Math.round(rect.height * dpr));
      if (cv.width !== cw || cv.height !== ch) {
        cv.width = cw;
        cv.height = ch;
        state.w = cw;
        state.h = ch;
      }

      const ctx = cv.getContext('2d');
      if (!ctx) return;
      ctx.clearRect(0, 0, cw, ch);

      const mul = state.speedMul * (dt / 16.67);
      const alphaBase = (state.isLight ? 0.34 : 0.48) * state.intensity;

      if (state.mode === 'particles') {
        for (let i = 0; i < state.entities.length; i++) {
          const p = state.entities[i];
          p.x += p.vx * mul;
          p.y += p.vy * mul;
          p.phase += 0.025 * mul;
          if (p.y < -0.05) { p.y = 1.05; p.x = Math.random(); }
          if (p.x < -0.05) p.x = 1.05;
          if (p.x > 1.05) p.x = -0.05;

          const px = p.x * cw;
          const py = p.y * ch;
          const rad = p.r * dpr * (0.85 + 0.25 * Math.sin(p.phase));
          const col = p.alt ? state.c2 : state.c1;
          const a = alphaBase * (0.45 + 0.55 * Math.sin(p.phase));
          const grad = ctx.createRadialGradient(px, py, 0, px, py, rad * 2.4);
          grad.addColorStop(0, `rgba(${col[0]}, ${col[1]}, ${col[2]}, ${a.toFixed(3)})`);
          grad.addColorStop(0.45, `rgba(${col[0]}, ${col[1]}, ${col[2]}, ${(a * 0.36).toFixed(3)})`);
          grad.addColorStop(1, `rgba(${col[0]}, ${col[1]}, ${col[2]}, 0)`);
          ctx.fillStyle = grad;
          ctx.beginPath();
          ctx.arc(px, py, rad * 2.4, 0, Math.PI * 2);
          ctx.fill();
        }
      } else {
        const diag = Math.hypot(cw, ch);
        for (let i = 0; i < state.entities.length; i++) {
          const rp = state.entities[i];
          rp.age += rp.speed * dt * state.speedMul;
          if (rp.age >= 1) {
            rp.age = 0;
            rp.x = 0.14 + Math.random() * 0.72;
            rp.y = 0.14 + Math.random() * 0.72;
          }
          const radius = Math.max(6, rp.age * rp.maxR * diag);
          const fade = Math.sin(rp.age * Math.PI);
          const col = rp.alt ? state.c2 : state.c1;
          const a = alphaBase * 0.65 * fade;
          ctx.strokeStyle = `rgba(${col[0]}, ${col[1]}, ${col[2]}, ${a.toFixed(3)})`;
          ctx.lineWidth = Math.max(1.2, 2.4 * dpr * (1 - rp.age * 0.65));
          ctx.beginPath();
          ctx.arc(rp.x * cw, rp.y * ch, radius, 0, Math.PI * 2);
          ctx.stroke();
        }
      }
    };

    window.__AG_THEME_FX_RAF__ = requestAnimationFrame(step);
  }

  function syncMediaBackdrop(params) {
    window.__AG_THEME_MEDIA_PARAMS__ = params || null;
    const shell = findActiveShell();
    if (!shell || !params || !params.enabled) {
      teardownMediaLayer();
      return;
    }

    const {
      videoUrl,
      mediaImgUrl,
      breatheBgLayers,
      bgAnimation,
      overlayRgb,
      overlayAlpha,
      bgPosition,
      primary,
      secondary,
      animSpeed,
      animIntensity,
      isLight,
    } = params;

    const needsVideo = Boolean(videoUrl);
    const needsMediaImg = Boolean(!needsVideo && mediaImgUrl);
    const needsBreatheStatic = Boolean(!needsVideo && !needsMediaImg && bgAnimation === 'breathe' && breatheBgLayers);
    const needsAurora = bgAnimation === 'aurora';
    const needsLayer = needsVideo || needsMediaImg || needsBreatheStatic || needsAurora;

    if (!needsLayer) {
      teardownVideoEl();
      const oldLayer = document.getElementById('ag-theme-media-layer');
      if (oldLayer) oldLayer.remove();
    } else {
      let layer = document.getElementById('ag-theme-media-layer');
      if (!layer) {
        layer = document.createElement('ag-media-bg');
        layer.id = 'ag-theme-media-layer';
        layer.setAttribute('aria-hidden', 'true');
        layer.style.position = 'absolute';
        layer.style.inset = '0';
        layer.style.zIndex = '1';
        layer.style.pointerEvents = 'none';
        layer.style.overflow = 'hidden';
      }
      if (layer.parentElement !== shell) {
        shell.insertBefore(layer, shell.firstChild);
      }

      // 1. Live Video Element
      if (needsVideo) {
        let vid = document.getElementById('ag-theme-bg-video');
        if (!vid) {
          vid = document.createElement('video');
          vid.id = 'ag-theme-bg-video';
          vid.muted = true;
          vid.defaultMuted = true;
          vid.loop = true;
          vid.autoplay = true;
          vid.playsInline = true;
          vid.preload = 'auto';
          vid.setAttribute('muted', '');
          vid.setAttribute('loop', '');
          vid.setAttribute('playsinline', '');
          vid.setAttribute('disablepictureinpicture', '');
          vid.style.position = 'absolute';
          vid.style.inset = '0';
          vid.style.width = '100%';
          vid.style.height = '100%';
          vid.style.objectFit = 'cover';
          vid.style.objectPosition = bgPosition;
          layer.insertBefore(vid, layer.firstChild);
        }
        if (vid.dataset.agSrc !== videoUrl) {
          vid.dataset.agSrc = videoUrl;
          vid.src = videoUrl;
          try { vid.load(); } catch (e) {}
        }
        vid.className = bgAnimation === 'breathe' ? 'ag-anim-breathe' : '';
        syncVideoPlayback();
      } else {
        teardownVideoEl();
      }

      // 2. Saved Media Image / Animated GIF / Animated WebP Element
      if (needsMediaImg) {
        let img = document.getElementById('ag-theme-bg-img');
        if (!img) {
          img = document.createElement('img');
          img.id = 'ag-theme-bg-img';
          img.alt = '';
          img.decoding = 'async';
          img.style.position = 'absolute';
          img.style.inset = '0';
          img.style.width = '100%';
          img.style.height = '100%';
          img.style.objectFit = 'cover';
          layer.insertBefore(img, layer.firstChild);
        }
        img.style.objectPosition = bgPosition;
        if (img.dataset.agSrc !== mediaImgUrl) {
          img.dataset.agSrc = mediaImgUrl;
          img.src = mediaImgUrl;
        }
        img.className = bgAnimation === 'breathe' ? 'ag-anim-breathe' : '';
      } else {
        const oldImg = document.getElementById('ag-theme-bg-img');
        if (oldImg) oldImg.remove();
      }

      // 3. Static Wallpaper Ken Burns Breathe Layer
      if (needsBreatheStatic) {
        let br = document.getElementById('ag-theme-breathe-bg');
        if (!br) {
          br = document.createElement('div');
          br.id = 'ag-theme-breathe-bg';
          br.className = 'ag-anim-breathe';
          br.style.position = 'absolute';
          br.style.inset = '-4%';
          br.style.backgroundSize = 'cover';
          br.style.backgroundRepeat = 'no-repeat';
          layer.insertBefore(br, layer.firstChild);
        }
        br.style.backgroundImage = breatheBgLayers;
        br.style.backgroundPosition = bgPosition;
      } else {
        const oldBr = document.getElementById('ag-theme-breathe-bg');
        if (oldBr) oldBr.remove();
      }

      // 4. Scrim overlay above live video or saved media image
      const needsScrim = needsVideo || needsMediaImg;
      if (needsScrim) {
        let scrim = document.getElementById('ag-theme-media-scrim');
        if (!scrim) {
          scrim = document.createElement('div');
          scrim.id = 'ag-theme-media-scrim';
          scrim.style.position = 'absolute';
          scrim.style.inset = '0';
          scrim.style.pointerEvents = 'none';
          layer.appendChild(scrim);
        }
        scrim.style.background = `rgba(${overlayRgb}, ${overlayAlpha.toFixed(3)})`;
      } else {
        const oldScrim = document.getElementById('ag-theme-media-scrim');
        if (oldScrim) oldScrim.remove();
      }

      // 5. GPU-composited Aurora Drifting Light Orbs
      if (needsAurora) {
        let aurora = document.getElementById('ag-theme-aurora-wrap');
        if (!aurora) {
          aurora = h('div', {
            id: 'ag-theme-aurora-wrap',
            style: { position: 'absolute', inset: '0', pointerEvents: 'none', overflow: 'hidden' },
          },
            h('div', { className: 'ag-aurora-orb ag-aurora-1' }),
            h('div', { className: 'ag-aurora-orb ag-aurora-2' }),
            h('div', { className: 'ag-aurora-orb ag-aurora-3' })
          );
          layer.appendChild(aurora);
        }
        aurora.style.opacity = String(Math.min(1, Math.max(0.1, animIntensity / 100)));
      } else {
        const oldAurora = document.getElementById('ag-theme-aurora-wrap');
        if (oldAurora) oldAurora.remove();
      }
    }

    // 6. Canvas FX Layer (Particles / Ripples)
    syncFxCanvas(shell, {
      enabled: true,
      bgAnimation,
      primary,
      secondary,
      animSpeed,
      animIntensity,
      isLight,
    });
  }

  // ==================== APPLY LIQUID GLASS THEME ====================
  function applyTheme(overrides = {}, opts = {}) {
    if (opts && typeof opts.epoch === 'string' && opts.epoch && opts.epoch !== window.__AG_THEME_EPOCH__) {
      window.__AG_THEME_EPOCH__ = opts.epoch;
      window.__AG_THEME_LAST_REV__ = typeof opts.rev === 'number' ? opts.rev : 0;
    } else if (opts && typeof opts.rev === 'number') {
      const prevRev = typeof window.__AG_THEME_LAST_REV__ === 'number' ? window.__AG_THEME_LAST_REV__ : 0;
      if (opts.rev < prevRev) return;
      window.__AG_THEME_LAST_REV__ = opts.rev;
    }
    const cleanOverrides = sanitizeConfigPatch(overrides);
    const pendingLocal = (
      opts && opts.skipSave &&
      window.__AG_THEME_PENDING_PATCH__ &&
      typeof window.__AG_THEME_PENDING_PATCH__ === 'object'
    ) ? window.__AG_THEME_PENDING_PATCH__ : null;
    const st = pendingLocal
      ? { ...getState(), ...cleanOverrides, ...pendingLocal }
      : { ...getState(), ...cleanOverrides };

    try {
      localStorage.setItem(STORAGE.theme, st.themeName);
      localStorage.setItem(STORAGE.bubble, st.bubbleName);
      localStorage.setItem(STORAGE.input, st.inputStyle);
      localStorage.setItem(STORAGE.dimming, String(st.dimming));
      localStorage.setItem(STORAGE.wpEnabled, String(st.wpEnabled));
      localStorage.setItem(STORAGE.wpMode, st.wpMode);
      localStorage.setItem(STORAGE.customMedia, st.customMedia);
      localStorage.setItem(STORAGE.customVideo, st.customVideo);
      localStorage.setItem(STORAGE.bgAnimation, st.bgAnimation);
      localStorage.setItem(STORAGE.animSpeed, String(st.animSpeed));
      localStorage.setItem(STORAGE.animIntensity, String(st.animIntensity));
      localStorage.setItem(STORAGE.uiAnimations, String(st.uiAnimations));
      localStorage.setItem(STORAGE.responseCard, String(st.responseCard));
      localStorage.setItem(STORAGE.turboMode, String(st.turboMode));
      localStorage.setItem(STORAGE.videoSpeed, String(st.videoSpeed));
      localStorage.setItem(STORAGE.videoPaused, String(st.videoPaused));
      localStorage.setItem(STORAGE.glassBlur, String(st.glassBlur));
      localStorage.setItem(STORAGE.glassSaturation, String(st.glassSaturation));
      localStorage.setItem(STORAGE.specularStrength, String(st.specularStrength));
      localStorage.setItem(STORAGE.cursorGlint, String(st.cursorGlint));
      localStorage.setItem(STORAGE.prismRim, String(st.prismRim));
      localStorage.setItem(STORAGE.avatarSize, String(st.avatarSize));
      localStorage.setItem(STORAGE.avatarRadius, String(st.avatarRadius));
      if (cleanOverrides.customWp !== undefined) {
        localStorage.setItem(STORAGE.customWp, st.customWp);
      }
      if (cleanOverrides.userAvatar !== undefined) {
        localStorage.setItem(STORAGE.userAvatar, st.userAvatar);
      }
      if (cleanOverrides.agentAvatar !== undefined) {
        localStorage.setItem(STORAGE.agentAvatar, st.agentAvatar);
      }
    } catch (e) {}
    window.__AG_THEME_STATE_CACHE__ = st;

    if (!opts.skipSave && Object.keys(cleanOverrides).length > 0) {
      persistThemePatch(cleanOverrides, Boolean(opts.debounceSave));
    }

    const mainTheme = THEMES[st.themeName] || THEMES[DEFAULT_THEME_KEY] || {};
    const bubbleTheme = THEMES[st.bubbleName] || mainTheme;

    const styleRoot = document.head || document.documentElement;
    if (!styleRoot) return;
    let styleEl = document.getElementById('ag-theme-active');
    if (!styleEl) {
      styleEl = document.createElement('style');
      styleEl.id = 'ag-theme-active';
      styleRoot.appendChild(styleEl);
    }

    const isLight = Boolean(mainTheme.isLight);
    const primary = sanitizeCssToken(mainTheme.primary, '#38bdf8');
    const secondary = sanitizeCssToken(mainTheme.secondary, '#818cf8');
    const glow = sanitizeCssToken(mainTheme.glow, 'rgba(56, 189, 248, 0.24)');
    const secondaryGlow = sanitizeCssToken(mainTheme.secondaryGlow, 'rgba(129, 140, 248, 0.18)');
    const borderColor = sanitizeCssToken(mainTheme.borderColor, isLight ? 'rgba(15, 23, 42, 0.14)' : 'rgba(186, 230, 253, 0.24)');
    const overlayRgb = sanitizeCssToken(mainTheme.overlayRgb, isLight ? '244, 248, 255' : '5, 10, 22');
    const bgPosition = sanitizeCssToken(mainTheme.bgPosition, 'center center');
    const rimTop = sanitizeCssToken(mainTheme.rimTop, isLight ? 'rgba(255, 255, 255, 0.92)' : 'rgba(255, 255, 255, 0.44)');
    const rimBottom = sanitizeCssToken(mainTheme.rimBottom, primary);

    const specRatio = Math.min(1, Math.max(0, st.specularStrength / 100));
    const topBevelAlpha = (isLight ? 0.90 : 0.36) * specRatio;
    const sideBevelAlpha = (isLight ? 0.55 : 0.18) * specRatio;
    const glintAlpha = (isLight ? 0.42 : 0.16) * specRatio;

    const overlayAlpha = mainTheme.clearBackdrop
      ? Math.min(0.88, Math.max(0.0, ((st.dimming - 10) / 82) * (isLight ? 0.52 : 0.80)))
      : Math.min(0.90, Math.max(0.10, (st.dimming / 100) * 0.72));

    const activeVideoUrl = (st.wpEnabled && st.wpMode === 'video' && st.customVideo)
      ? resolveVirtualMediaUrl(st.customVideo)
      : '';
    const activeMediaImgUrl = (st.wpEnabled && !activeVideoUrl && st.customMedia)
      ? resolveVirtualMediaUrl(st.customMedia)
      : '';
    const isAnimatedMedia = Boolean(activeVideoUrl || (activeMediaImgUrl && isMediaFileAnimated(st.customMedia)));

    const rawWp = (!activeVideoUrl && !activeMediaImgUrl)
      ? (st.customWp || sanitizeImageDataUrl(mainTheme.wallpaper || '', MAX_WALLPAPER_B64_CHARS))
      : '';
    const wpBlobUrl = rawWp ? sanitizeCssUrl(toShortBlobUrl(rawWp)) : '';

    let bgLayers = '';
    if (wpBlobUrl) {
      bgLayers = `linear-gradient(180deg, rgba(${overlayRgb}, ${overlayAlpha.toFixed(3)}) 0%, rgba(${overlayRgb}, ${overlayAlpha.toFixed(3)}) 100%), url("${wpBlobUrl}")`;
    } else if (activeMediaImgUrl && !isAnimatedMedia) {
      const safeMediaUrl = sanitizeCssUrl(activeMediaImgUrl);
      bgLayers = safeMediaUrl
        ? `linear-gradient(180deg, rgba(${overlayRgb}, ${overlayAlpha.toFixed(3)}) 0%, rgba(${overlayRgb}, ${overlayAlpha.toFixed(3)}) 100%), url("${safeMediaUrl}")`
        : sanitizeCssToken(mainTheme.pureBg, '#070c1a');
    } else {
      const pureBg = sanitizeCssToken(
        mainTheme.pureBg,
        `radial-gradient(circle at 20% 25%, ${glow} 0%, transparent 50%), linear-gradient(155deg, #060b18 0%, #0b132b 100%)`
      );
      bgLayers = `linear-gradient(180deg, rgba(${overlayRgb}, ${(overlayAlpha * 0.55).toFixed(3)}) 0%, rgba(${overlayRgb}, ${(overlayAlpha * 0.65).toFixed(3)}) 100%), ${pureBg}`;
    }

    const useUnifiedGlass = Boolean(st.wpEnabled && mainTheme.unifiedGlass);
    const useBakedGlass = Boolean(useUnifiedGlass && st.glassBlur > 0 && !isAnimatedMedia);
    window.__AG_THEME_USE_BAKED_GLASS__ = useBakedGlass;

    const bakeWpUrl = wpBlobUrl || (!isAnimatedMedia && activeMediaImgUrl ? activeMediaImgUrl : '');
    syncPrebakedGlass({
      enabled: useBakedGlass,
      wpUrl: bakeWpUrl,
      mesh: mainTheme.mesh || null,
      overlayRgb,
      overlayAlpha: bakeWpUrl ? overlayAlpha : overlayAlpha * 0.55,
      tintBg: sanitizeCssToken(mainTheme.headerBg, ''),
      blurPx: st.glassBlur,
      saturationPct: st.glassSaturation,
      isLight,
      deferMs: opts.debounceSave ? 80 : 0,
    });

    syncMediaBackdrop({
      enabled: st.wpEnabled,
      videoUrl: activeVideoUrl,
      mediaImgUrl: activeMediaImgUrl,
      breatheBgLayers: bgLayers,
      bgAnimation: st.bgAnimation,
      overlayRgb,
      overlayAlpha,
      bgPosition,
      primary,
      secondary,
      animSpeed: st.animSpeed,
      animIntensity: st.animIntensity,
      isLight,
    });

    if (useUnifiedGlass && typeof hookShellMetrics === 'function') {
      hookShellMetrics(true);
    }

    const uiInk = sanitizeCssToken(mainTheme.uiTextColor, isLight ? '#0f172a' : 'rgba(248, 250, 252, 0.96)');
    const uiMutedInk = sanitizeCssToken(mainTheme.uiMutedColor, isLight ? '#334155' : 'rgba(226, 232, 240, 0.86)');
    const uiShadow = isLight ? 'none' : '0 1px 4px rgba(0, 0, 0, 0.82)';
    const pillBg = sanitizeCssToken(mainTheme.pillBg, isLight ? 'rgba(255, 255, 255, 0.82)' : `rgba(${overlayRgb}, 0.74)`);
    const pillHoverBg = sanitizeCssToken(mainTheme.pillHoverBg, isLight ? 'rgba(255, 255, 255, 0.96)' : `rgba(${overlayRgb}, 0.90)`);
    const pillText = sanitizeCssToken(mainTheme.pillTextColor, isLight ? '#0f172a' : '#f8fafc');
    const pillBorder = sanitizeCssToken(mainTheme.pillBorder, isLight ? 'rgba(15, 23, 42, 0.14)' : 'rgba(255, 255, 255, 0.18)');
    const sidebarBg = sanitizeCssToken(mainTheme.sidebarBg, isLight ? 'rgba(255, 255, 255, 0.46)' : 'rgba(12, 22, 42, 0.28)');
    const sidebarHoverBg = sanitizeCssToken(mainTheme.sidebarHoverBg, isLight ? 'rgba(2, 132, 199, 0.11)' : 'rgba(255, 255, 255, 0.10)');
    const sidebarSelectedBg = sanitizeCssToken(mainTheme.cardSelectedBg, isLight ? 'rgba(255, 255, 255, 0.78)' : 'rgba(255, 255, 255, 0.14)');
    const headerBg = sanitizeCssToken(mainTheme.headerBg, sidebarBg);
    const headerBorder = sanitizeCssToken(mainTheme.headerBorder, isLight ? 'rgba(15, 23, 42, 0.10)' : 'rgba(255, 255, 255, 0.12)');
    const aiCardBg = sanitizeCssToken(mainTheme.aiCardBg, isLight ? 'rgba(255, 255, 255, 0.76)' : 'rgba(9, 16, 32, 0.66)');
    const aiCardBorder = sanitizeCssToken(mainTheme.aiCardBorder, isLight ? 'rgba(15, 23, 42, 0.12)' : 'rgba(255, 255, 255, 0.16)');
    const btnBg = sanitizeCssToken(mainTheme.btnBg, isLight ? 'rgba(255, 255, 255, 0.72)' : 'rgba(20, 38, 68, 0.56)');
    const modalBg = sanitizeCssToken(mainTheme.modalBg, isLight ? 'rgba(248, 251, 255, 0.96)' : 'rgba(9, 15, 29, 0.95)');
    const cardBgToken = sanitizeCssToken(mainTheme.cardBg, isLight ? 'rgba(255, 255, 255, 0.84)' : 'rgba(14, 24, 46, 0.80)');
    const preCodeBg = isLight ? `rgba(${overlayRgb}, 0.76)` : `rgba(${overlayRgb}, 0.58)`;

    const bPrimary = sanitizeCssToken(bubbleTheme.primary, primary);
    const bSecondary = sanitizeCssToken(bubbleTheme.secondary, secondary);
    const bGlow = sanitizeCssToken(bubbleTheme.glow, glow);
    const bRimTop = sanitizeCssToken(bubbleTheme.rimTop, rimTop);
    const bRimBottom = sanitizeCssToken(bubbleTheme.rimBottom, rimBottom);
    const bBg = sanitizeCssToken(bubbleTheme.bg, 'linear-gradient(148deg, rgba(16, 28, 52, 0.76) 0%, rgba(8, 14, 29, 0.88) 100%)');
    const bFrameBg = sanitizeCssToken(bubbleTheme.frameBg, `linear-gradient(135deg, ${bRimTop} 0%, ${bPrimary} 50%, ${bSecondary} 100%)`);
    const bText = sanitizeCssToken(bubbleTheme.textColor, '#f8fafc');
    const bInnerBorder = sanitizeCssToken(bubbleTheme.innerBorder, '1px solid rgba(255, 255, 255, 0.12)');
    const bIsLight = Boolean(bubbleTheme.isLight);

    const usePrismBorder = st.inputStyle === 'prism' || st.prismRim;
    const composerOuterBg = st.inputStyle === 'minimal'
      ? `linear-gradient(135deg, rgba(255, 255, 255, ${(topBevelAlpha * 0.65).toFixed(3)}) 0%, ${borderColor} 100%)`
      : usePrismBorder
      ? `linear-gradient(132deg, ${bRimTop} 0%, ${bPrimary} 34%, ${bSecondary} 68%, ${bRimBottom} 100%)`
      : bFrameBg;

    const composerTrayBg = st.inputStyle === 'crystal'
      ? (bIsLight ? 'rgba(255, 255, 255, 0.42)' : `rgba(${overlayRgb}, 0.44)`)
      : (bIsLight ? 'rgba(255, 255, 255, 0.58)' : `rgba(${overlayRgb}, 0.62)`);
    const composerRimColor = st.inputStyle === 'minimal'
      ? borderColor
      : usePrismBorder
      ? bPrimary
      : (bIsLight ? 'rgba(255, 255, 255, 0.86)' : borderColor);
    const composerInk = bIsLight ? sanitizeCssToken(bubbleTheme.uiTextColor || bubbleTheme.textColor, '#0f172a') : '#f8fafc';
    const composerShadow = usePrismBorder
      ? `inset 0 1px 0 rgba(255, 255, 255, ${(topBevelAlpha * 0.85).toFixed(3)}), 0 0 0 1px ${bSecondary}, 0 12px 32px rgba(0, 0, 0, ${isLight ? '0.10' : '0.46'}), 0 0 22px ${bGlow}`
      : `inset 0 1px 0 rgba(255, 255, 255, ${(topBevelAlpha * 0.85).toFixed(3)}), 0 10px 28px rgba(0, 0, 0, ${isLight ? '0.10' : '0.44'}), 0 0 18px ${bGlow}`;

    const composerInnerBg = st.inputStyle === 'crystal'
      ? sanitizeCssToken(bubbleTheme.inputGlassBg, bIsLight ? 'rgba(255, 255, 255, 0.62)' : 'rgba(10, 18, 36, 0.48)')
      : sanitizeCssToken(bubbleTheme.inputCardBg, bBg);

    const liquidBevelShadow = `inset 0 1px 0.5px rgba(255, 255, 255, ${topBevelAlpha.toFixed(3)}), inset 1px 0 0.5px rgba(255, 255, 255, ${sideBevelAlpha.toFixed(3)}), inset 0 -1px 1px rgba(0, 0, 0, ${isLight ? '0.07' : '0.26'})`;

    const themeVarsCss = st.wpEnabled ? (isLight ? `
      :root, html, body {
        color-scheme: light !important;
        --foreground: ${uiInk} !important;
        --secondary-foreground: ${uiMutedInk} !important;
        --muted-foreground: ${uiMutedInk} !important;
        --placeholder: rgba(71, 85, 105, 0.72) !important;
        --background: ${modalBg} !important;
        --color-background: ${modalBg} !important;
        --content: transparent !important;
        --card: ${modalBg} !important;
        --glass: ${modalBg} !important;
        --popover: ${modalBg} !important;
        --popover-foreground: ${uiInk} !important;
        --card-border: ${borderColor} !important;
        --border: ${borderColor} !important;
        --glass-border: ${borderColor} !important;
        --glass-highlight: rgba(255, 255, 255, 0.92) !important;
        --secondary: rgba(15, 23, 42, 0.065) !important;
        --muted: rgba(15, 23, 42, 0.042) !important;
        --sidebar: ${headerBg} !important;
        --color-sidebar: ${headerBg} !important;
        --sidebar-secondary: ${sidebarHoverBg} !important;
        --sidebar-muted: ${sidebarHoverBg} !important;
        --shell: transparent !important;
        --onyx-frame: rgba(255, 255, 255, 0.58) !important;
        --onyx-well: rgba(15, 23, 42, 0.06) !important;
        --onyx-raised: ${cardBgToken} !important;
        --onyx-selected: ${sidebarSelectedBg} !important;
        --onyx-key: rgba(255, 255, 255, 0.92) !important;
        --primary: ${primary} !important;
        --primary-foreground: #ffffff !important;
        --scrim: rgba(15, 23, 42, 0.28) !important;
        --code-foreground: ${uiInk} !important;
        --syntax-default-fg: ${uiInk} !important;
      }
    ` : `
      :root, html, body {
        --card: ${modalBg} !important;
        --glass: ${modalBg} !important;
        --popover: ${modalBg} !important;
        --popover-foreground: ${uiInk} !important;
        --card-border: ${borderColor} !important;
        --glass-border: ${borderColor} !important;
        --sidebar: ${headerBg} !important;
        --color-sidebar: ${headerBg} !important;
        --sidebar-secondary: ${sidebarHoverBg} !important;
        --sidebar-muted: ${sidebarHoverBg} !important;
        --shell: transparent !important;
        --onyx-frame: rgba(${overlayRgb}, 0.62) !important;
        --onyx-raised: ${cardBgToken} !important;
        --onyx-selected: ${sidebarSelectedBg} !important;
      }
    `) : '';

    const rawUserAv = st.userAvatar === 'none' ? '' : (st.userAvatar || sanitizeImageDataUrl(mainTheme.userAvatar || '', MAX_AVATAR_B64_CHARS));
    const rawAgentAv = st.agentAvatar === 'none' ? '' : (st.agentAvatar || sanitizeImageDataUrl(mainTheme.agentAvatar || '', MAX_AVATAR_B64_CHARS));
    const userAvUrl = rawUserAv ? sanitizeCssUrl(toShortBlobUrl(rawUserAv)) : '';
    const agentAvUrl = rawAgentAv ? sanitizeCssUrl(toShortBlobUrl(rawAgentAv)) : '';
    const avSize = st.avatarSize;
    const avAgentSize = Math.max(22, avSize - 2);
    const avRadius = st.avatarRadius;

    const animSec = (baseSec) => (baseSec / Math.max(0.25, st.animSpeed / 100)).toFixed(2);
    const c1Rgb = parseCssColorRgb(primary, [56, 189, 248]).join(', ');
    const c2Rgb = parseCssColorRgb(secondary, [129, 140, 248]).join(', ');

    const animCss = `
      @keyframes ag-breathe {
        0% { transform: scale(1.0) translate3d(0%, 0%, 0); }
        50% { transform: scale(1.055) translate3d(-1.2%, -0.8%, 0); }
        100% { transform: scale(1.0) translate3d(0%, 0%, 0); }
      }
      @keyframes ag-aurora-a {
        0% { transform: translate3d(-12%, -10%, 0) scale(1.0); }
        50% { transform: translate3d(18%, 12%, 0) scale(1.18); }
        100% { transform: translate3d(-12%, -10%, 0) scale(1.0); }
      }
      @keyframes ag-aurora-b {
        0% { transform: translate3d(16%, 14%, 0) scale(1.06); }
        50% { transform: translate3d(-16%, -12%, 0) scale(0.92); }
        100% { transform: translate3d(16%, 14%, 0) scale(1.06); }
      }
      @keyframes ag-aurora-c {
        0% { transform: translate3d(0%, 16%, 0) scale(0.96); }
        50% { transform: translate3d(12%, -14%, 0) scale(1.14); }
        100% { transform: translate3d(0%, 16%, 0) scale(0.96); }
      }
      .ag-anim-breathe {
        animation: ag-breathe ${animSec(20)}s ease-in-out infinite !important;
        will-change: transform;
      }
      .ag-aurora-orb {
        position: absolute;
        width: 68vmax;
        height: 68vmax;
        border-radius: 50%;
        pointer-events: none;
        will-change: transform;
      }
      .ag-aurora-1 {
        top: -22vmax;
        left: -14vmax;
        background: radial-gradient(circle, rgba(${c1Rgb}, ${isLight ? '0.32' : '0.36'}) 0%, rgba(${c1Rgb}, 0.08) 44%, transparent 72%);
        animation: ag-aurora-a ${animSec(18)}s ease-in-out infinite;
      }
      .ag-aurora-2 {
        bottom: -24vmax;
        right: -12vmax;
        background: radial-gradient(circle, rgba(${c2Rgb}, ${isLight ? '0.30' : '0.34'}) 0%, rgba(${c2Rgb}, 0.08) 44%, transparent 72%);
        animation: ag-aurora-b ${animSec(23)}s ease-in-out infinite;
      }
      .ag-aurora-3 {
        top: 20%;
        left: 28%;
        width: 52vmax;
        height: 52vmax;
        background: radial-gradient(circle, rgba(${c1Rgb}, ${isLight ? '0.20' : '0.24'}) 0%, rgba(${c2Rgb}, 0.10) 40%, transparent 70%);
        animation: ag-aurora-c ${animSec(27)}s ease-in-out infinite;
      }
      ${st.uiAnimations ? `
      @keyframes ag-card-enter {
        from { opacity: 0.72; transform: translate3d(0, 6px, 0); }
        to { opacity: 1; transform: translate3d(0, 0, 0); }
      }
      .agy-shell [data-testid="agent-response"] {
        animation: ag-card-enter 0.24s cubic-bezier(0.22, 1, 0.36, 1);
        transition: border-color 0.2s ease, box-shadow 0.2s ease;
      }
      .surface-composer {
        transition: background-color 0.18s ease, border-color 0.18s ease, box-shadow 0.22s ease !important;
      }
      ` : ''}
      @media (prefers-reduced-motion: reduce) {
        .ag-anim-breathe,
        .ag-aurora-orb,
        .agy-shell [data-testid="agent-response"] {
          animation: none !important;
          transition: none !important;
        }
      }
    `;

    const turboCss = st.turboMode ? `
      [data-testid="autoscroll-viewport"].overflow-y-auto,
      [data-testid="conversation-list-sidebar"] {
        contain: strict !important;
      }
      .agy-shell .bg-sidebar {
        contain: layout style;
      }
      .surface-composer-card {
        contain: layout style;
      }
      .agy-shell [data-testid="agent-response"],
      .agy-shell [data-testid="user-message"],
      .agy-shell .agy-sidebar-row {
        contain: layout style;
      }
      .agy-shell [data-testid="conversation-list-sidebar"] :is(.agy-sidebar-row, .agy-sidebar-row a, .agy-sidebar-row button, .agy-sidebar-row .agy-row-actions, .agy-sidebar-row .transition-opacity, .group\\/headerbtn) {
        transition: none !important;
      }
      .agy-shell [data-testid="conversation-list-sidebar"] :is(a, span, button) {
        text-shadow: none !important;
      }
      body[data-agy-theme] [data-testid="conversation-list-sidebar"] .agy-sidebar-row :is(.agy-row-actions, .agy-row-shortcut-badge) {
        box-shadow: none !important;
      }
      .agy-shell [data-testid="conversation-row-history"] {
        content-visibility: auto;
        contain-intrinsic-size: auto 34px;
      }
      [data-ag-settled="1"] span,
      .agy-shell [data-testid="agent-response"] [data-markdown-root] :is(span, li, p, pre, blockquote, hr, .md-table-host) {
        animation: none !important;
      }
      [data-ag-offscreen="1"],
      html[data-ag-hidden="1"] [data-ag-inf-anim="1"],
      html[data-ag-hidden="1"] :is(.shimmer-text-mask, .shimmer-text-content, .ag-anim-breathe, .ag-aurora-orb, .animate-spin, .animate-pulse) {
        animation-play-state: paused !important;
      }
      html.overlay-scrollbars [data-ag-native-scroll="1"] {
        scrollbar-width: auto !important;
      }
      html.overlay-scrollbars [data-ag-native-scroll="1"]::-webkit-scrollbar {
        display: block !important;
        width: 6px !important;
        height: 6px !important;
      }
      html.overlay-scrollbars [data-ag-native-scroll="1"]::-webkit-scrollbar-track {
        background: transparent !important;
      }
      html.overlay-scrollbars [data-ag-native-scroll="1"]::-webkit-scrollbar-thumb {
        background: ${isLight ? 'rgba(15, 23, 42, 0.18)' : 'rgba(255, 255, 255, 0.16)'} !important;
        border-radius: 9999px !important;
      }
      html.overlay-scrollbars [data-ag-native-scroll="1"]:hover::-webkit-scrollbar-thumb {
        background: ${isLight ? 'rgba(15, 23, 42, 0.34)' : 'rgba(255, 255, 255, 0.30)'} !important;
      }
    ` : '';

    const hasLiveMediaBackdrop = Boolean(activeVideoUrl || activeMediaImgUrl);
    const wpCss = st.wpEnabled ? `
      .agy-shell {
        background-image: ${bgLayers} !important;
        background-size: cover !important;
        background-position: ${bgPosition} !important;
        background-repeat: no-repeat !important;
        image-rendering: auto !important;
      }
      .agy-shell .overflow-y-auto {
        will-change: scroll-position;
      }
      .agy-sheet,
      .agy-inset-shell,
      .browser-hole-opaque,
      [data-main-content-body="true"],
      [data-side-panel-body="true"],
      .bg-\\[var\\(--shell-canvas\\)\\],
      .agy-shell div.absolute.bottom-0.pointer-events-none,
      .agy-shell .z-50 .pointer-events-none.right-full,
      .agy-shell .bg-background:not(.settings-modal-container) {
        background: transparent !important;
        background-color: transparent !important;
        background-image: none !important;
      }
      ${!hasLiveMediaBackdrop ? `
      body[data-has-browser-hole="true"] .agy-shell[data-ag-hole-active="1"]::after {
        content: "";
        position: absolute;
        inset: 0;
        z-index: 0;
        pointer-events: none;
        background-image: ${bgLayers};
        background-size: cover;
        background-position: ${bgPosition};
        background-repeat: no-repeat;
        will-change: transform;
      }
      ` : ''}
      body[data-has-browser-hole="true"] .agy-shell[data-ag-hole-active="1"] > :not([data-has-browser-hole="true"]):not([data-browser-hole]:not([data-browser-hole="false"])):not(.settings-modal-container):not(#ag-theme-media-layer):not(#ag-theme-fx-canvas),
      body[data-has-browser-hole="true"] .agy-shell[data-ag-hole-active="1"] .browser-hole-opaque:not([data-has-browser-hole="true"]),
      body[data-has-browser-hole="true"] .agy-shell[data-ag-hole-active="1"] [data-pane-id]:not([data-has-browser-hole="true"]),
      body[data-has-browser-hole="true"] .agy-shell[data-ag-hole-active="1"] [data-tiling-pane]:not([data-has-browser-hole="true"]),
      body[data-has-browser-hole="true"] .agy-shell[data-ag-hole-active="1"] [data-main-content-header]:not([data-has-browser-hole="true"]),
      body[data-has-browser-hole="true"] .agy-shell[data-ag-hole-active="1"] [data-side-panel-strip]:not([data-has-browser-hole="true"]) {
        background: transparent !important;
        background-color: transparent !important;
        background-image: none !important;
      }
      body[data-has-browser-hole="true"] .agy-shell[data-ag-hole-active="1"] :is([data-main-content-body], [data-side-panel-body]):not([data-has-browser-hole="true"]) {
        box-shadow: none !important;
      }
      body[data-has-browser-hole="true"] .agy-shell[data-ag-hole-active="1"] [data-split-sash] {
        background: ${borderColor} !important;
        background-image: none !important;
      }
    ` : `
      .agy-shell {
        background: #111113 !important;
      }
    `;

    const headerCss = useUnifiedGlass ? `
      .agy-shell {
        position: relative !important;
      }
      .agy-shell > div:first-of-type {
        position: relative !important;
        z-index: 4 !important;
      }
      .agy-shell > div:not(:first-of-type) {
        position: relative !important;
        z-index: 3 !important;
      }
      .agy-shell::before {
        content: "";
        position: absolute;
        inset: 0;
        z-index: 2;
        pointer-events: none;
        background-color: ${headerBg};
        background-size: cover;
        background-position: ${bgPosition};
        background-repeat: no-repeat;
        backdrop-filter: none !important;
        box-shadow: inset 0 1px 0 rgba(255, 255, 255, ${(topBevelAlpha * 0.7).toFixed(3)});
        will-change: transform;
      }
      .agy-shell .\\@container\\/titlebar {
        background: transparent !important;
        backdrop-filter: none !important;
        border-bottom: 1px solid ${headerBorder} !important;
      }
    ` : `
      .agy-shell {
        position: relative !important;
      }
      .agy-shell > div:first-of-type {
        position: relative !important;
        z-index: 4 !important;
      }
      .agy-shell > div:not(:first-of-type) {
        position: relative !important;
        z-index: 3 !important;
      }
      .agy-shell .\\@container\\/titlebar {
        background: ${headerBg} !important;
        backdrop-filter: none !important;
        border-bottom: 1px solid ${headerBorder} !important;
      }
    `;

    const sidebarOuterCss = useUnifiedGlass ? `
      .agy-shell aside,
      .agy-shell [data-sidebar="true"],
      .agy-shell .bg-sidebar:not(.surface-opaque) {
        background: transparent !important;
        backdrop-filter: none !important;
      }
    ` : `
      .agy-shell aside,
      .agy-shell [data-sidebar="true"],
      .agy-shell .bg-sidebar:not(.surface-opaque) {
        background: ${sidebarBg} !important;
        backdrop-filter: none !important;
      }
    `;

    const sidebarTextCss = (mainTheme.sidebarEnhanceText || isLight) ? `
      .agy-shell .bg-sidebar:not(.surface-opaque) a,
      .agy-shell .bg-sidebar:not(.surface-opaque) span,
      .agy-shell .bg-sidebar:not(.surface-opaque) button {
        color: ${isLight ? uiInk : 'inherit'};
        text-shadow: ${isLight ? 'none' : '0 1px 3px rgba(0, 0, 0, 0.85)'};
      }
      .agy-shell .bg-sidebar:not(.surface-opaque) .text-muted-foreground,
      .agy-shell .bg-sidebar:not(.surface-opaque) .text-secondary-foreground {
        color: ${uiMutedInk} !important;
      }
    ` : '';

    const avatarCss = `
      ${userAvUrl ? `
      .agy-shell [data-testid="user-message"] {
        position: relative !important;
        padding-right: ${avSize + 10}px !important;
      }
      .agy-shell [data-testid="user-message"]::after {
        content: "";
        position: absolute;
        right: 0;
        bottom: 6px;
        width: ${avSize}px;
        height: ${avSize}px;
        border-radius: ${avRadius}%;
        background-image: url("${userAvUrl}");
        background-size: cover;
        background-position: center;
        border: 1.5px solid ${primary};
        box-shadow: 0 2px 10px rgba(0, 0, 0, 0.35), 0 0 8px ${glow};
        pointer-events: none;
      }
      ` : ''}
      ${agentAvUrl ? `
      .agy-shell [data-testid="agent-response"] {
        position: relative !important;
        padding-left: ${avAgentSize + 22}px !important;
        min-height: ${avAgentSize + 20}px !important;
      }
      .agy-shell [data-testid="agent-response"]::before {
        content: "";
        position: absolute;
        top: 12px;
        left: 12px;
        width: ${avAgentSize}px;
        height: ${avAgentSize}px;
        border-radius: ${avRadius}%;
        background-image: url("${agentAvUrl}");
        background-size: cover;
        background-position: center;
        border: 1.5px solid ${secondary};
        box-shadow: 0 2px 10px rgba(0, 0, 0, 0.35), 0 0 8px ${secondaryGlow};
        pointer-events: none;
      }
      ` : ''}
    `;

    const glintCss = (st.cursorGlint && glintAlpha > 0.01) ? `
      .surface-composer-card {
        position: relative !important;
        overflow: hidden !important;
      }
      .surface-composer-card::after {
        content: "";
        position: absolute;
        inset: 0;
        border-radius: inherit;
        pointer-events: none;
        opacity: var(--ag-glint-op, 0);
        transition: opacity 0.25s ease;
        background: radial-gradient(280px circle at var(--ag-gx, 50%) var(--ag-gy, 0%), rgba(255, 255, 255, ${glintAlpha.toFixed(3)}) 0%, rgba(255, 255, 255, ${(glintAlpha * 0.35).toFixed(3)}) 32%, transparent 70%);
      }
    ` : '';

    const sidePanelCss = st.wpEnabled ? `
      body:not([data-has-browser-hole="true"]) .agy-shell [data-side-panel-body="true"]:not([data-has-browser-hole="true"]):not([data-ag-has-hole="1"]) {
        background: ${aiCardBg} !important;
        ${isLight ? `color: ${uiInk} !important;` : ''}
        backdrop-filter: none !important;
        border-left: 1px solid ${aiCardBorder} !important;
        box-shadow: ${liquidBevelShadow} !important;
      }
      body:not([data-has-browser-hole="true"]) .agy-shell [data-side-panel-body="true"]:not([data-has-browser-hole="true"]):not([data-ag-has-hole="1"]) pre {
        background: ${preCodeBg} !important;
        border: 1px solid ${aiCardBorder} !important;
        border-radius: 12px !important;
      }
      .agy-shell [data-side-panel-body="true"] :is(h1, h2, h3, h4) {
        ${isLight ? `color: ${uiInk} !important;` : ''}
        text-shadow: ${isLight ? 'none' : '0 1px 6px rgba(0, 0, 0, 0.75)'};
      }
    ` : '';

    styleEl.textContent = `
      ${themeVarsCss}
      ${animCss}
      ${turboCss}
      ${wpCss}
      ${headerCss}
      ${sidebarOuterCss}
      .agy-shell .\\@container\\/titlebar [data-testid="breadcrumb-segment"],
      .agy-shell .\\@container\\/titlebar [data-testid="pane-titlebar-toolbar"] button,
      .agy-shell .\\@container\\/titlebar [data-testid="pane-titlebar-toolbar"] span {
        color: ${uiInk} !important;
        text-shadow: ${uiShadow};
      }
      .agy-shell .\\@container\\/titlebar [data-testid="pane-titlebar-toolbar"] button.border {
        background: ${isLight ? 'rgba(255, 255, 255, 0.58)' : 'rgba(10, 18, 36, 0.40)'} !important;
        border-color: ${pillBorder} !important;
        box-shadow: inset 0 1px 0 rgba(255, 255, 255, ${(topBevelAlpha * 0.65).toFixed(3)}) !important;
      }
      .agy-shell .bg-sidebar:not(.surface-opaque) .bg-sidebar:not(.surface-opaque),
      .agy-shell [data-sidebar="true"] .bg-sidebar:not(.surface-opaque),
      .agy-shell .bg-sidebar:not(.surface-opaque) .group\\/headerbtn,
      .agy-shell .bg-sidebar:not(.surface-opaque) .group\\/section-header {
        background: transparent !important;
        backdrop-filter: none !important;
      }
      body[data-agy-theme] .surface-opaque,
      body[data-agy-theme] .surface-glass,
      body[data-agy-theme] .agy-fastpick.surface-glass,
      body[data-agy-theme] .quick-input-widget.surface-glass,
      .agy-shell .surface-opaque.bg-sidebar,
      .agy-shell .surface-opaque.border-menu-border {
        background: ${modalBg} !important;
        background-color: ${modalBg} !important;
        color: ${uiInk} !important;
        border-color: ${borderColor} !important;
        box-shadow: ${liquidBevelShadow}, 0 14px 36px rgba(0, 0, 0, ${isLight ? '0.16' : '0.60'}) !important;
        backdrop-filter: none !important;
      }
      body[data-agy-theme] .agy-sidebar-row,
      body[data-agy-theme] [data-testid="conversation-row-history"] {
        --row-bg: transparent !important;
      }
      body[data-agy-theme] .agy-sidebar-row:hover,
      body[data-agy-theme].dark .agy-sidebar-row:hover,
      body[data-agy-theme] [data-testid="conversation-row-history"]:hover {
        background: ${sidebarHoverBg} !important;
        background-color: ${sidebarHoverBg} !important;
      }
      body[data-agy-theme] .agy-sidebar-row[data-selected="true"],
      body[data-agy-theme].dark .agy-sidebar-row[data-selected="true"] {
        background: ${sidebarSelectedBg} !important;
        background-color: ${sidebarSelectedBg} !important;
        color: ${uiInk} !important;
        box-shadow: ${liquidBevelShadow}, inset 0 0 0 1px ${borderColor}, 0 2px 10px rgba(0, 0, 0, ${isLight ? '0.06' : '0.26'}) !important;
        --row-bg: transparent !important;
      }
      body[data-agy-theme] .agy-sidebar-row[data-selected="true"] :is(span, a, div, p, svg),
      body[data-agy-theme].dark .agy-sidebar-row[data-selected="true"] :is(span, a, div, p, svg) {
        color: ${uiInk} !important;
      }
      body[data-agy-theme] .agy-sidebar-raised,
      body[data-agy-theme].dark .agy-sidebar-raised {
        background: ${pillBg} !important;
        background-color: ${pillBg} !important;
        color: ${uiInk} !important;
        border: 1px solid ${pillBorder} !important;
        box-shadow: ${liquidBevelShadow} !important;
      }
      body[data-agy-theme] :is(.agy-sidebar-row, [data-testid="conversation-row-history"]) .agy-row-actions,
      body[data-agy-theme] .agy-sidebar-row .agy-row-shortcut-badge {
        background: ${pillBg} !important;
        border: 1px solid ${pillBorder} !important;
        border-radius: 8px !important;
        padding: 1px 4px !important;
        box-shadow: ${liquidBevelShadow}, 0 2px 8px rgba(0, 0, 0, ${isLight ? '0.08' : '0.32'}) !important;
      }
      body[data-agy-theme] :is(.agy-sidebar-row, [data-testid="conversation-row-history"]) .agy-row-actions::before,
      body[data-agy-theme] .agy-sidebar-row .agy-row-shortcut-badge::before,
      body[data-agy-theme] [data-testid="conversation-row-history"] .agy-row-actions::before {
        background: transparent !important;
        background-image: none !important;
        display: none !important;
      }
      body[data-agy-theme] .agy-sidebar-row .agy-row-actions :is(button, svg) {
        color: ${uiInk} !important;
      }
      body[data-agy-theme] .agy-status-overflow,
      body[data-agy-theme] [data-testid="conversation-row-history"] .agy-status-overflow {
        background: ${pillBg} !important;
        color: ${uiInk} !important;
        box-shadow: 0 0 0 1px ${pillBorder} !important;
      }
      .agy-shell .bg-sidebar .ag-scrolled > .w-full.relative > .bg-sidebar[style*="position: sticky"] {
        opacity: 0 !important;
        pointer-events: none !important;
        transition: opacity 0.14s ease !important;
      }
      .agy-shell .bg-sidebar .group\\/headerbtn:hover,
      .agy-shell .bg-sidebar a:hover {
        background: ${sidebarHoverBg} !important;
      }
      .agy-shell .bg-sidebar .agy-sidebar-row a:hover {
        background: transparent !important;
      }
      ${sidebarTextCss}

      .agy-shell [data-testid="agent-response"] {
        ${st.responseCard ? `
        background: ${aiCardBg} !important;
        border: 1px solid ${aiCardBorder} !important;
        border-radius: 16px !important;
        padding: 13px 17px !important;
        box-shadow: ${liquidBevelShadow}, 0 8px 24px rgba(0, 0, 0, ${isLight ? '0.07' : '0.26'}) !important;
        overflow: hidden !important;
        ` : `
        background: transparent !important;
        border: none !important;
        border-radius: 0 !important;
        padding: 0 !important;
        box-shadow: none !important;
        `}
        ${isLight ? `color: ${uiInk} !important;` : ''}
        backdrop-filter: none !important;
        box-sizing: border-box !important;
      }
      .agy-shell [data-testid="agent-response"] .md-table-bleed,
      .agy-shell [data-testid="agent-response"] .md-table-host {
        width: 100% !important;
        min-width: 0 !important;
        max-width: 100% !important;
        margin-left: 0 !important;
        margin-right: 0 !important;
        margin-inline: 0 !important;
        left: auto !important;
        right: auto !important;
        transform: none !important;
        box-sizing: border-box !important;
      }
      .agy-shell [data-testid="agent-response"] .md-table-scroll,
      .agy-shell [data-testid="agent-response"] .ag-table-scroll-wrap {
        display: block !important;
        width: 100% !important;
        min-width: 0 !important;
        max-width: 100% !important;
        overflow-x: auto !important;
        overflow-y: hidden !important;
        padding-left: 0 !important;
        padding-right: 0 !important;
        padding-bottom: 2px !important;
        box-sizing: border-box !important;
        scrollbar-width: auto !important;
        scrollbar-color: auto !important;
      }
      .agy-shell [data-testid="agent-response"] .md-table-frame {
        width: fit-content !important;
        min-width: 100% !important;
        max-width: none !important;
        margin: 0 !important;
        transform: none !important;
        box-sizing: border-box !important;
      }
      .agy-shell [data-testid="agent-response"] :is(.md-math-display, .katex-display) {
        display: block !important;
        width: 100% !important;
        min-width: 0 !important;
        max-width: 100% !important;
        overflow-x: auto !important;
        overflow-y: hidden !important;
        padding-bottom: 4px !important;
        box-sizing: border-box !important;
        scrollbar-width: auto !important;
        scrollbar-color: auto !important;
      }
      .agy-shell [data-testid="agent-response"] :not(.md-math-display):not(.katex-display) > .katex {
        display: inline-block !important;
        max-width: 100% !important;
        overflow-x: auto !important;
        overflow-y: hidden !important;
        vertical-align: middle !important;
        box-sizing: border-box !important;
        scrollbar-width: auto !important;
        scrollbar-color: auto !important;
      }
      .agy-shell [data-testid="agent-response"] :is(.md-table-scroll, .ag-table-scroll-wrap, .md-math-display, .katex-display, :not(.md-math-display):not(.katex-display) > .katex)::-webkit-scrollbar {
        height: 8px !important;
        display: block !important;
      }
      .agy-shell [data-testid="agent-response"] :is(.md-table-scroll, .ag-table-scroll-wrap, .md-math-display, .katex-display, :not(.md-math-display):not(.katex-display) > .katex)::-webkit-scrollbar-track {
        background: ${isLight ? 'rgba(15, 23, 42, 0.06)' : 'rgba(255, 255, 255, 0.06)'} !important;
        border-radius: 9999px !important;
      }
      .agy-shell [data-testid="agent-response"] :is(.md-table-scroll, .ag-table-scroll-wrap, .md-math-display, .katex-display, :not(.md-math-display):not(.katex-display) > .katex)::-webkit-scrollbar-thumb {
        background: ${isLight ? 'rgba(15, 23, 42, 0.32)' : 'rgba(148, 163, 184, 0.46)'} !important;
        border-radius: 9999px !important;
      }
      .agy-shell [data-testid="agent-response"] :is(.md-table-scroll, .ag-table-scroll-wrap, .md-math-display, .katex-display, :not(.md-math-display):not(.katex-display) > .katex)::-webkit-scrollbar-thumb:hover {
        background: ${isLight ? 'rgba(15, 23, 42, 0.52)' : 'rgba(148, 163, 184, 0.72)'} !important;
      }
      .agy-shell [data-testid="agent-response"] table {
        width: 100% !important;
        min-width: 100% !important;
        max-width: none !important;
        margin: 0 !important;
        table-layout: auto !important;
        box-sizing: border-box !important;
      }
      .agy-shell [data-testid="agent-response"] :is(th, td) {
        max-width: none !important;
        white-space: normal !important;
        word-break: normal !important;
        overflow-wrap: break-word !important;
        padding: 8px 12px !important;
      }
      .agy-shell [data-testid="agent-response"] :is(td, th) .inline-pill-wrap {
        min-width: 0 !important;
      }
      ${isLight ? `
      .agy-shell [data-main-content-body="true"],
      .agy-shell .agy-home,
      .agy-shell .agy-home :is(h1, h2, h3, p, span),
      .agy-shell [data-testid="agent-response"] :is(p, li, span, code, h1, h2, h3, h4, strong, td, th) {
        color: ${uiInk};
      }
      .agy-shell .agy-home :is(h1, h2, h3) {
        text-shadow: none !important;
      }
      ` : ''}
      .agy-shell [data-main-content-body="true"] h1,
      .agy-shell [data-main-content-body="true"] h2 {
        text-shadow: ${isLight ? 'none' : '0 2px 10px rgba(0, 0, 0, 0.78)'};
      }

      ${sidePanelCss}
      ${avatarCss}

      .agy-button-custom.border.border-border {
        background: ${btnBg} !important;
        border-color: ${borderColor} !important;
        box-shadow: ${liquidBevelShadow}, 0 4px 14px rgba(0, 0, 0, ${isLight ? '0.08' : '0.28'}) !important;
      }

      .agy-user-bubble-frame {
        background: transparent !important;
        background-image: none !important;
        border: none !important;
        border-radius: 14px !important;
        box-shadow: none !important;
        position: relative !important;
        overflow: visible !important;
        padding: 0 !important;
      }
      .agy-user-bubble {
        background: ${bBg} !important;
        border-radius: 14px !important;
        padding: 8px 15px !important;
        color: ${bText} !important;
        --foreground: ${bText} !important;
        border: none !important;
        box-shadow: inset 0 1px 0 rgba(255, 255, 255, ${((bIsLight ? 0.72 : 0.12) * specRatio).toFixed(3)}), 0 2px 10px rgba(0, 0, 0, ${bIsLight ? '0.07' : '0.22'}) !important;
        font-weight: 450 !important;
      }
      .agy-user-bubble :is(p, span, div, a, code) {
        color: ${bText} !important;
      }

      body[data-agy-theme] .surface-composer,
      body[data-agy-theme].dark .surface-composer,
      .surface-composer {
        background: ${composerTrayBg} !important;
        background-color: ${composerTrayBg} !important;
        border: 1.5px solid ${composerRimColor} !important;
        border-radius: 20px !important;
        padding: 4px !important;
        box-shadow: ${composerShadow} !important;
        position: relative !important;
      }
      body[data-agy-theme] .surface-composer > .surface-composer-card,
      body[data-agy-theme].dark .surface-composer > .surface-composer-card,
      .surface-composer-card {
        background: ${composerInnerBg} !important;
        color: ${composerInk} !important;
        backdrop-filter: none !important;
        border-radius: 16px !important;
        border: ${bInnerBorder} !important;
        box-shadow: ${liquidBevelShadow} !important;
      }
      .surface-composer-card :is(textarea, input, [contenteditable="true"]) {
        color: ${composerInk} !important;
      }
      body[data-agy-theme] .surface-composer > :not(.surface-composer-card) {
        background: transparent !important;
        border-radius: 14px !important;
      }
      ${glintCss}

      .surface-composer [data-testid="project-selector-trigger"],
      .surface-composer [data-testid="branch-pill-trigger"],
      .surface-composer [aria-label="Select Environment"],
      .surface-composer > :not(.surface-composer-card) [data-testid="input-box-bottom-toolbar"] button,
      .surface-composer > :not(.surface-composer-card) [data-testid="input-box-bottom-toolbar"] [role="button"] {
        background: ${pillBg} !important;
        color: ${pillText} !important;
        border: 1px solid ${pillBorder} !important;
        border-radius: 9999px !important;
        font-weight: 500 !important;
        box-shadow: inset 0 1px 0 rgba(255, 255, 255, ${(topBevelAlpha * 0.72).toFixed(3)}), 0 2px 8px rgba(0, 0, 0, ${isLight ? '0.07' : '0.24'}) !important;
        margin: 1px 2px !important;
        transition: background-color 0.15s ease, border-color 0.15s ease !important;
      }
      .surface-composer [data-testid="branch-pill-trigger"],
      .surface-composer [aria-label="Select Environment"],
      .surface-composer > :not(.surface-composer-card) [data-testid="input-box-bottom-toolbar"] button:not([data-testid="project-selector-trigger"]),
      .surface-composer > :not(.surface-composer-card) [data-testid="input-box-bottom-toolbar"] [role="button"]:not([data-testid="project-selector-trigger"]) {
        padding-left: 8px !important;
        padding-right: 7px !important;
        gap: 4px !important;
      }
      .surface-composer [data-testid="project-selector-trigger"]:hover,
      .surface-composer [data-testid="branch-pill-trigger"]:hover,
      .surface-composer [aria-label="Select Environment"]:hover,
      .surface-composer > :not(.surface-composer-card) [data-testid="input-box-bottom-toolbar"] button:hover,
      .surface-composer > :not(.surface-composer-card) [data-testid="input-box-bottom-toolbar"] [role="button"]:hover {
        background: ${pillHoverBg} !important;
        border-color: ${primary} !important;
        color: ${pillText} !important;
      }
      .surface-composer [data-testid="project-selector-trigger"] :is(span, svg),
      .surface-composer [data-testid="branch-pill-trigger"] :is(span, svg),
      .surface-composer [aria-label="Select Environment"] :is(span, svg),
      .surface-composer > :not(.surface-composer-card) [data-testid="input-box-bottom-toolbar"] button :is(span, svg),
      .surface-composer > :not(.surface-composer-card) [data-testid="input-box-bottom-toolbar"] [role="button"] :is(span, svg) {
        color: ${pillText} !important;
      }
      .surface-composer > :not(.surface-composer-card) [data-testid="input-box-bottom-toolbar"] .ml-auto > :is(button, div, span) {
        background: ${pillBg} !important;
        color: ${pillText} !important;
        border-radius: 9999px !important;
        padding: 2px 8px !important;
      }

      .settings-modal-container {
        background: ${modalBg} !important;
        border: 1px solid ${borderColor} !important;
        box-shadow: ${liquidBevelShadow}, 0 18px 54px rgba(0, 0, 0, ${isLight ? '0.18' : '0.72'}), 0 0 28px ${glow} !important;
        backdrop-filter: none !important;
      }
      .settings-modal-container .bg-background {
        background: ${cardBgToken} !important;
      }
      #ag-theme-sidebar-btn svg {
        color: ${primary} !important;
      }
    `.replace(/\s*\n\s*/g, ' ').replace(/\s{2,}/g, ' ').trim();

    syncTurboEngine(st.turboMode);
    syncTitleBarOverlay(st);
    scheduleTitleBarSync(st);
  }

  // ==================== TITLEBAR OVERLAY & CURSOR GLINT ====================
  function syncTitleBarOverlay(stOverride) {
    const st = stOverride || getState();
    const activeTh = THEMES[st.themeName] || THEMES[DEFAULT_THEME_KEY] || {};
    if (window.electronNative && typeof window.electronNative.setTitleBarOverlay === 'function') {
      try {
        window.electronNative.setTitleBarOverlay({
          color: st.wpEnabled ? '#00000000' : '#111114',
          symbolColor: (st.wpEnabled && activeTh.isLight) ? '#0f172a' : '#f8fafc',
        });
      } catch (e) {}
    }
  }

  function clearTitleBarTimers() {
    if (Array.isArray(window.__AG_THEME_TBO_TIMERS__)) {
      window.__AG_THEME_TBO_TIMERS__.forEach((id) => clearTimeout(id));
    }
    window.__AG_THEME_TBO_TIMERS__ = [];
  }

  function scheduleTitleBarSync(stOverride) {
    clearTitleBarTimers();
    const st = stOverride || getState();
    syncTitleBarOverlay(st);
    [300, 900, 2000, 4000, 7000].forEach((ms) => {
      window.__AG_THEME_TBO_TIMERS__.push(setTimeout(() => syncTitleBarOverlay(), ms));
    });
  }

  function hookCursorGlint(signal) {
    let rafId = 0;
    let lastCard = null;
    let pendingEvent = null;

    document.addEventListener('pointermove', (e) => {
      const st = getState();
      if (!st.cursorGlint || st.specularStrength <= 0) return;
      const target = e.target;
      const card = target && typeof target.closest === 'function'
        ? target.closest('.surface-composer-card')
        : null;
      if (!card) {
        if (lastCard) {
          lastCard.style.setProperty('--ag-glint-op', '0');
          lastCard = null;
        }
        return;
      }
      pendingEvent = { card, x: e.clientX, y: e.clientY };
      if (rafId) return;
      rafId = requestAnimationFrame(() => {
        rafId = 0;
        if (!pendingEvent) return;
        const { card: curCard, x, y } = pendingEvent;
        pendingEvent = null;
        if (lastCard && lastCard !== curCard) {
          lastCard.style.setProperty('--ag-glint-op', '0');
        }
        lastCard = curCard;
        const rect = curCard.getBoundingClientRect();
        curCard.style.setProperty('--ag-gx', `${Math.round(x - rect.left)}px`);
        curCard.style.setProperty('--ag-gy', `${Math.round(y - rect.top)}px`);
        curCard.style.setProperty('--ag-glint-op', '1');
      });
    }, { passive: true, signal });
  }

  // ==================== DOM HOOKS, METRICS & CLEANUP ====================
  function injectMainSidebarButton() {
    if (document.getElementById('ag-theme-sidebar-btn')) return;

    const createSidebarBtn = () => {
      const label = h('span', {
        textContent: 'Liquid Glass',
        style: { flex: '1', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' },
      });
      return h('button', {
        id: 'ag-theme-sidebar-btn',
        type: 'button',
        className: 'w-full flex items-center gap-2 px-2.5 py-1.5 text-sm font-medium text-muted-foreground hover:text-foreground hover:bg-sidebar-muted rounded-lg transition-colors cursor-pointer select-none',
        style: { textAlign: 'left' },
        on: {
          click: (e) => {
            if (!e || !e.isTrusted) return;
            e.preventDefault();
            openStudioModal();
          },
        },
      }, createDropletIcon(16), label);
    };

    const ANCHOR_LABELS = ['Customizations', 'Plugins', 'Automations'];
    const navRoot = document.querySelector('[data-testid="sidebar-navigation-items"]');
    if (navRoot && navRoot.children.length > 0) {
      const kids = Array.from(navRoot.children);
      let anchorChild = null;
      for (let li = 0; li < ANCHOR_LABELS.length && !anchorChild; li++) {
        const want = ANCHOR_LABELS[li];
        anchorChild = kids.find((child) =>
          Array.from(child.querySelectorAll('span')).some((s) => s.textContent && s.textContent.trim() === want)
        ) || null;
      }
      const btn = createSidebarBtn();
      if (anchorChild && anchorChild.parentNode === navRoot) {
        navRoot.insertBefore(btn, anchorChild.nextSibling);
      } else {
        navRoot.appendChild(btn);
      }
      return;
    }

    let anchorSpan = null;
    const sidebars = document.querySelectorAll('.bg-sidebar');
    for (let li = 0; li < ANCHOR_LABELS.length && !anchorSpan; li++) {
      const want = ANCHOR_LABELS[li];
      for (let i = 0; i < sidebars.length; i++) {
        const found = Array.from(sidebars[i].querySelectorAll('span')).find(
          (s) => s.textContent && s.textContent.trim() === want
        );
        if (found) {
          anchorSpan = found;
          break;
        }
      }
    }
    if (!anchorSpan) return;

    let row = anchorSpan.closest('a, button, div[role="button"], .group\\/headerbtn') || anchorSpan.parentElement;
    if (!row || !row.parentNode) return;
    const parent = row.parentElement;
    if (
      parent &&
      parent.tagName === 'DIV' &&
      parent.classList.contains('flex') &&
      !parent.classList.contains('flex-col') &&
      parent.parentNode
    ) {
      row = parent;
    }

    row.parentNode.insertBefore(createSidebarBtn(), row.nextSibling);
  }

  function injectSettingsModalButton() {
    const modal = document.querySelector('.settings-modal-container');
    if (!modal || document.getElementById('ag-theme-settings-btn')) return;

    const headers = Array.from(modal.querySelectorAll('h2, h3'));
    const appearanceHeader = headers.find((hd) => hd.textContent && hd.textContent.trim() === 'Appearance');
    if (!appearanceHeader) return;

    let targetContainer = appearanceHeader.parentElement;
    while (targetContainer && !String(targetContainer.className || '').includes('justify-between') && targetContainer !== modal) {
      targetContainer = targetContainer.parentElement;
    }
    if (!targetContainer || !targetContainer.parentNode) return;

    const st = getState();
    const th = THEMES[st.themeName] || THEMES[DEFAULT_THEME_KEY] || {};
    const btn = h('button', {
      id: 'ag-theme-settings-btn',
      type: 'button',
      className: 'select-none rounded-lg px-3 py-1.5 text-sm font-medium transition-colors cursor-pointer',
      style: {
        background: sanitizeCssToken(th.btnBg, 'rgba(20, 38, 68, 0.72)'),
        color: th.isLight ? '#0f172a' : '#f8fafc',
        border: `1px solid ${sanitizeCssToken(th.borderColor, 'rgba(255, 255, 255, 0.24)')}`,
        boxShadow: `0 2px 10px ${sanitizeCssToken(th.glow, 'rgba(0, 0, 0, 0.25)')}`,
        marginTop: '8px',
        marginBottom: '8px',
        display: 'inline-flex',
        alignItems: 'center',
        gap: '6px',
      },
      on: {
        click: (e) => {
          if (!e || !e.isTrusted) return;
          openStudioModal();
        },
      },
    }, createDropletIcon(15), h('span', { textContent: 'Open Liquid Glass Studio' }));

    targetContainer.parentNode.insertBefore(btn, targetContainer.nextSibling);
  }

  function hookSidebarScroll() {
    if (!window.__AG_THEME_AC__) return;
    const signal = window.__AG_THEME_AC__.signal;
    const scrollers = document.querySelectorAll('.agy-shell .bg-sidebar .overflow-y-auto');
    scrollers.forEach((sc) => {
      if (sc.dataset.agScrollBound) return;
      sc.dataset.agScrollBound = '1';
      let rafId = 0;
      let lastScrolled = false;
      const sync = () => {
        rafId = 0;
        const next = sc.scrollTop > 2;
        if (next !== lastScrolled) {
          lastScrolled = next;
          sc.classList.toggle('ag-scrolled', next);
        }
      };
      sync();
      sc.addEventListener('scroll', () => {
        if (!rafId) rafId = requestAnimationFrame(sync);
      }, { passive: true, signal });

      let peTimer = 0;
      let lastWheelTs = 0;
      let peSuppressedEl = null;
      const restorePe = () => {
        if (peTimer) {
          clearTimeout(peTimer);
          peTimer = 0;
        }
        if (peSuppressedEl) {
          peSuppressedEl.style.pointerEvents = '';
          peSuppressedEl = null;
        }
      };
      if (sc.getAttribute('data-testid') === 'conversation-list-sidebar') {
        sc.addEventListener('wheel', () => {
          if (!getState().turboMode) return;
          const now = performance.now();
          const isRapidSwipe = (now - lastWheelTs) < 90;
          lastWheelTs = now;
          if (!isRapidSwipe) return;
          const inner = sc.firstElementChild;
          if (inner && inner.nodeType === 1) {
            if (peSuppressedEl !== inner) {
              if (peSuppressedEl) peSuppressedEl.style.pointerEvents = '';
              peSuppressedEl = inner;
            }
            if (inner.style.pointerEvents !== 'none') {
              inner.style.pointerEvents = 'none';
            }
            if (peTimer) clearTimeout(peTimer);
            peTimer = setTimeout(restorePe, 65);
          }
        }, { passive: true, signal });
        sc.addEventListener('pointerdown', restorePe, { passive: true, capture: true, signal });
      }
      signal.addEventListener('abort', () => {
        if (rafId) {
          cancelAnimationFrame(rafId);
          rafId = 0;
        }
        restorePe();
      }, { once: true });
    });
  }

  function syncMarkdownTableWrappers() {
    const tables = document.querySelectorAll('.agy-shell [data-testid="agent-response"] table:not([data-ag-tbl-wrapped])');
    for (let i = 0; i < tables.length; i++) {
      const tbl = tables[i];
      tbl.dataset.agTblWrapped = '1';
      const parent = tbl.parentElement;
      if (parent && !parent.classList.contains('md-table-frame') && !parent.classList.contains('md-table-scroll')) {
        parent.classList.add('ag-table-scroll-wrap');
      }
    }
  }

  function isSidePanelVisible(sideBody) {
    if (!sideBody || sideBody.children.length === 0) return false;
    if (sideBody.closest('[data-side-panel-open="false"], [data-aux-pane-open="false"]')) return false;
    const cs = getComputedStyle(sideBody);
    if (cs.display === 'none' || cs.visibility === 'hidden' || parseFloat(cs.opacity) === 0) return false;
    return true;
  }

  function findSidePanelWrap(sideBody) {
    if (!sideBody) return null;
    const sized = sideBody.closest('[data-split-sized]');
    return (sized && sized.parentElement) || sideBody.parentElement;
  }

  function syncShellMetrics() {
    const shell = findActiveShell();
    if (!shell) return;
    if (window.__AG_THEME_MEDIA_PARAMS__) {
      const mediaLayer = document.getElementById('ag-theme-media-layer');
      const fxCanvas = document.getElementById('ag-theme-fx-canvas');
      if (
        (mediaLayer && mediaLayer.parentElement !== shell) ||
        (fxCanvas && fxCanvas.parentElement !== shell) ||
        (!mediaLayer && !fxCanvas && (window.__AG_THEME_MEDIA_PARAMS__.videoUrl || window.__AG_THEME_MEDIA_PARAMS__.mediaImgUrl || window.__AG_THEME_MEDIA_PARAMS__.bgAnimation !== 'none'))
      ) {
        syncMediaBackdrop(window.__AG_THEME_MEDIA_PARAMS__);
      }
    }

    const split = shell.querySelector('[data-testid="sidebar-split"]');
    const sidebarPane = split ? split.firstElementChild : null;
    const titleBar = shell.querySelector('[class*="@container/titlebar"]');
    const sw = sidebarPane ? Math.round(sidebarPane.getBoundingClientRect().width) : 0;
    const shellRect = shell.getBoundingClientRect();
    const hdrBottom = titleBar ? Math.round(titleBar.getBoundingClientRect().bottom - shellRect.top) : 35;

    const ms = window.__AG_THEME_METRICS__ || (window.__AG_THEME_METRICS__ = {
      glassBg: '',
      beforeClip: '',
      holeClip: '',
    });
    const baseClip = `polygon(0 0, 100% 0, 100% ${hdrBottom}px, ${sw}px ${hdrBottom}px, ${sw}px 100%, 0 100%)`;

    const hasHoleAttr = document.body && document.body.getAttribute('data-has-browser-hole') === 'true';
    const holeEl = hasHoleAttr ? shell.querySelector('[data-browser-hole]:not([data-browser-hole="false"])') : null;
    if (holeEl) {
      if (window.__AG_THEME_RO__ && window.__AG_THEME_HOLE_EL__ !== holeEl) {
        try { window.__AG_THEME_RO__.observe(holeEl); } catch (e) {}
        window.__AG_THEME_HOLE_EL__ = holeEl;
      }
      const hRect = holeEl.getBoundingClientRect();
      if (hRect.width > 1 && hRect.height > 1) {
        const l = Math.max(0, Math.round(hRect.left - shellRect.left));
        const t = Math.max(0, Math.round(hRect.top - shellRect.top));
        const r = Math.max(l, Math.round(hRect.right - shellRect.left));
        const b = Math.max(t, Math.round(hRect.bottom - shellRect.top));
        ms.holeClip = `polygon(evenodd, 0 0, 100% 0, 100% 100%, 0 100%, 0 0, ${l}px ${t}px, ${r}px ${t}px, ${r}px ${b}px, ${l}px ${b}px, ${l}px ${t}px)`;
        ms.beforeClip = baseClip;
        shell.dataset.agHoleActive = '1';
        flushMetricsStyle();
        return;
      }
    }
    window.__AG_THEME_HOLE_EL__ = null;
    delete shell.dataset.agHoleActive;
    ms.holeClip = '';

    const sideBody = shell.querySelector('[data-side-panel-body="true"]');
    const sideWrap = findSidePanelWrap(sideBody);
    if (sideBody) {
      if (sideBody.querySelector('[data-browser-hole]:not([data-browser-hole="false"])')) {
        sideBody.dataset.agHasHole = '1';
      } else {
        delete sideBody.dataset.agHasHole;
      }
      if (window.__AG_THEME_RO__ && window.__AG_THEME_SIDE_EL__ !== sideBody) {
        try { window.__AG_THEME_RO__.observe(sideBody); } catch (e) {}
        window.__AG_THEME_SIDE_EL__ = sideBody;
      }
      if (window.__AG_THEME_RO__ && sideWrap && window.__AG_THEME_SIDE_WRAP_EL__ !== sideWrap) {
        try { window.__AG_THEME_RO__.observe(sideWrap); } catch (e) {}
        window.__AG_THEME_SIDE_WRAP_EL__ = sideWrap;
      }
      if (window.__AG_THEME_USE_BAKED_GLASS__ && isSidePanelVisible(sideBody)) {
        const sRect = sideBody.getBoundingClientRect();
        const wRect = sideWrap ? sideWrap.getBoundingClientRect() : sRect;
        const visLeft = Math.max(sRect.left, wRect.left);
        const visRight = Math.min(sRect.right, wRect.right);
        const visTop = Math.max(sRect.top, wRect.top);
        const visBottom = Math.min(sRect.bottom, wRect.bottom);
        if (visRight - visLeft > 24 && visBottom - visTop > 24 && visLeft < shellRect.right - 8 && visRight > shellRect.left + 8) {
          const sl = Math.max(sw, Math.round(visLeft - shellRect.left));
          const stp = Math.max(hdrBottom, Math.round(visTop - shellRect.top));
          const sr = Math.min(Math.round(shellRect.width), Math.max(sl, Math.round(visRight - shellRect.left)));
          const sb = Math.min(Math.round(shellRect.height), Math.max(stp, Math.round(visBottom - shellRect.top)));
          if (sr - sl > 20 && sb - stp > 20) {
            ms.beforeClip = `polygon(evenodd, 0 0, 100% 0, 100% ${hdrBottom}px, ${sw}px ${hdrBottom}px, ${sw}px 100%, 0 100%, 0 0, ${sl}px ${stp}px, ${sr}px ${stp}px, ${sr}px ${sb}px, ${sl}px ${sb}px, ${sl}px ${stp}px)`;
            flushMetricsStyle();
            return;
          }
        }
      }
    }
    ms.beforeClip = baseClip;
    flushMetricsStyle();
  }

  function hookShellMetrics(force = false) {
    const shell = findActiveShell();
    if (!shell) return;
    if (!shell.dataset.agTboMounted) {
      shell.dataset.agTboMounted = '1';
      scheduleTitleBarSync();
    }
    const shellChanged = window.__AG_THEME_METRICS_SHELL__ !== shell;
    if (shellChanged && window.__AG_THEME_RO__) {
      try { window.__AG_THEME_RO__.disconnect(); } catch (e) {}
      window.__AG_THEME_RO__ = null;
      window.__AG_THEME_HOLE_EL__ = null;
      window.__AG_THEME_SIDE_EL__ = null;
      window.__AG_THEME_SIDE_WRAP_EL__ = null;
    }
    window.__AG_THEME_METRICS_SHELL__ = shell;
    if (!window.__AG_THEME_RO__ && typeof ResizeObserver !== 'undefined') {
      const ro = new ResizeObserver(syncShellMetrics);
      ro.observe(shell);
      const sidebarPane = shell.querySelector('[data-testid="sidebar-split"]')?.firstElementChild;
      if (sidebarPane) ro.observe(sidebarPane);
      window.__AG_THEME_RO__ = ro;
    }
    const holeAttr = document.body ? (document.body.getAttribute('data-has-browser-hole') || '') : '';
    const holeAttrChanged = window.__AG_THEME_LAST_HOLE_ATTR__ !== holeAttr;
    window.__AG_THEME_LAST_HOLE_ATTR__ = holeAttr;
    const sideBody = shell.querySelector('[data-side-panel-body="true"]');
    const sideHasChild = sideBody ? sideBody.children.length > 0 : false;
    const sideOpen = isSidePanelVisible(sideBody);
    const sideChanged = window.__AG_THEME_LAST_SIDE_EL__ !== sideBody ||
      window.__AG_THEME_LAST_SIDE_HAS_CHILD__ !== sideHasChild ||
      window.__AG_THEME_LAST_SIDE_OPEN__ !== sideOpen;
    window.__AG_THEME_LAST_SIDE_EL__ = sideBody;
    window.__AG_THEME_LAST_SIDE_HAS_CHILD__ = sideHasChild;
    window.__AG_THEME_LAST_SIDE_OPEN__ = sideOpen;
    if (force || shellChanged || holeAttrChanged || sideChanged) {
      syncShellMetrics();
    }
  }

  // ==================== TURBO PERFORMANCE ENGINE v2 ====================
  const TURBO_ALERT_TABLE_ORIG = 'table.md-table-el:not(:has(> thead)) > tbody:first-of-type > tr:first-child > *';
  const TURBO_ALERT_TABLE_FAST = 'table.md-table-el > tbody:first-child > tr:first-child > *, table.md-table-el > colgroup + tbody > tr:first-child > *, table.md-table-el > caption + tbody > tr:first-child > *';
  const TURBO_MD_COL_RE = /\[data-md-table="([^"]+)"\]\s*>\s*table\s*>\s*:is\(thead,\s*tbody\)\s*>\s*tr\s*>\s*:nth-child\((\d+)\)\s*>\s*div/;
  const TURBO_MD_COL_REV_RE = /\[data-ag-md-col="([^"]+):(\d+)"\]/;

  const TURBO_ATTR_LIST = [
    'data-ag-fv',
    'data-ag-fv-direct',
    'data-ag-fv-row',
    'data-ag-has-home',
    'data-ag-has-term',
    'data-ag-before-composer',
    'data-ag-dragging',
    'data-ag-writein',
    'data-ag-perm-ed',
    'data-ag-has-hover',
    'data-ag-hover-b2',
    'data-ag-hover-b3',
    'data-ag-offscreen',
    'data-ag-inf-anim',
    'data-ag-md-col',
    'data-ag-md-row-count',
  ];

  function setBoolAttr(el, attr, active) {
    if (!el || el.nodeType !== 1) return;
    const has = el.hasAttribute(attr);
    if (active && !has) el.setAttribute(attr, '1');
    else if (!active && has) el.removeAttribute(attr);
  }

  function replaceRuleSafe(container, idx, origText, newText) {
    if (!container || !newText || newText === origText) return false;
    try {
      container.insertRule(newText, idx);
      try {
        container.deleteRule(idx + 1);
      } catch (delErr) {
        try { container.deleteRule(idx); } catch (_) {}
        return false;
      }
      return true;
    } catch (e) {
      return false;
    }
  }

  function rewriteUtilHasText(txt) {
    if (
      !txt.includes(':has(:is(:focus-visible))') &&
      !txt.includes(':has(> :focus-visible)') &&
      !txt.includes(':has(:is(.row-title:focus-visible))')
    ) {
      return txt;
    }
    return txt
      .replaceAll(':has(:is(:focus-visible))', '[data-ag-fv]')
      .replaceAll(':has(> :focus-visible)', '[data-ag-fv-direct]')
      .replaceAll(':has(:is(.row-title:focus-visible))', '[data-ag-fv-row]');
  }

  function revertUtilHasText(txt) {
    if (!txt.includes('[data-ag-fv')) return txt;
    return txt
      .replaceAll('[data-ag-fv-direct]', ':has(> :focus-visible)')
      .replaceAll('[data-ag-fv-row]', ':has(:is(.row-title:focus-visible))')
      .replaceAll('[data-ag-fv]', ':has(:is(:focus-visible))');
  }

  function rewriteTopHasText(txt) {
    let out = txt;
    if (out.includes('.agy-sheet:has(.agy-home)')) {
      out = out.replaceAll('.agy-sheet:has(.agy-home)', '.agy-sheet[data-ag-has-home]');
    }
    if (out.includes('[data-split-sash]:has([data-sash-handle][data-dragging])')) {
      out = out.replaceAll('[data-split-sash]:has([data-sash-handle][data-dragging])', '[data-split-sash][data-ag-dragging]');
    }
    if (out.includes('[data-main-content-body]:has(> [data-testid="bottom-terminal-panel"])')) {
      out = out.replaceAll('[data-main-content-body]:has(> [data-testid="bottom-terminal-panel"])', '[data-main-content-body][data-ag-has-term]');
    }
    if (out.includes('.agy-live-dock-slot:has(+ .surface-composer)')) {
      out = out.replaceAll('.agy-live-dock-slot:has(+ .surface-composer)', '.agy-live-dock-slot[data-ag-before-composer]');
    }
    if (out.includes('.agy-takeover-card') && out.includes(':has(')) {
      out = out
        .replaceAll('label:has([data-testid="ask-question-writein"])', 'label[data-ag-writein]')
        .replaceAll('div:has(> [data-testid="permission-target-editor"])', 'div[data-ag-perm-ed]');
    }
    if (out.includes(':has(> .agy-hover-actions') || out.includes(':has(:focus-visible)')) {
      out = out
        .replaceAll(':has(:focus-visible)', '[data-ag-fv]')
        .replaceAll(':has(> .agy-hover-actions > button:nth-of-type(3))', '[data-ag-has-hover][data-ag-hover-b2][data-ag-hover-b3]')
        .replaceAll(':has(> .agy-hover-actions > button:nth-of-type(2))', '[data-ag-has-hover][data-ag-hover-b2]')
        .replaceAll(':has(> .agy-hover-actions)', '[data-ag-has-hover]');
    }
    return out;
  }

  function revertTopHasText(txt) {
    let out = txt;
    if (out.includes('.agy-sheet[data-ag-has-home]')) {
      out = out.replaceAll('.agy-sheet[data-ag-has-home]', '.agy-sheet:has(.agy-home)');
    }
    if (out.includes('[data-split-sash][data-ag-dragging]')) {
      out = out.replaceAll('[data-split-sash][data-ag-dragging]', '[data-split-sash]:has([data-sash-handle][data-dragging])');
    }
    if (out.includes('[data-main-content-body][data-ag-has-term]')) {
      out = out.replaceAll('[data-main-content-body][data-ag-has-term]', '[data-main-content-body]:has(> [data-testid="bottom-terminal-panel"])');
    }
    if (out.includes('.agy-live-dock-slot[data-ag-before-composer]')) {
      out = out.replaceAll('.agy-live-dock-slot[data-ag-before-composer]', '.agy-live-dock-slot:has(+ .surface-composer)');
    }
    if (out.includes('.agy-takeover-card')) {
      out = out
        .replaceAll('label[data-ag-writein]', 'label:has([data-testid="ask-question-writein"])')
        .replaceAll('div[data-ag-perm-ed]', 'div:has(> [data-testid="permission-target-editor"])');
    }
    if (out.includes('[data-ag-has-hover]') || out.includes('[data-ag-fv]')) {
      out = out
        .replaceAll('[data-ag-has-hover][data-ag-hover-b2][data-ag-hover-b3]', ':has(> .agy-hover-actions > button:nth-of-type(3))')
        .replaceAll('[data-ag-has-hover][data-ag-hover-b2]', ':has(> .agy-hover-actions > button:nth-of-type(2))')
        .replaceAll('[data-ag-has-hover]', ':has(> .agy-hover-actions)')
        .replaceAll('[data-ag-fv]', ':has(:focus-visible)');
    }
    return out;
  }

  function syncTurboCssRewrites() {
    let backups = window.__AG_TURBO_CSS_BACKUPS__;
    if (!Array.isArray(backups)) {
      backups = [];
      window.__AG_TURBO_CSS_BACKUPS__ = backups;
    } else if (backups.length > 0) {
      for (let k = backups.length - 1; k >= 0; k--) {
        const owner = backups[k] && backups[k].ownerNode;
        if (owner && !owner.isConnected) backups.splice(k, 1);
      }
    }
    const patchedContainers = window.__AG_TURBO_PATCHED_SHEETS__ || (window.__AG_TURBO_PATCHED_SHEETS__ = new WeakSet());
    let newlyPatched = 0;

    const recordAndReplace = (ownerNode, container, idx, origText, newText) => {
      if (newText === origText) return;
      if (replaceRuleSafe(container, idx, origText, newText)) {
        const storedRewritten = (container.cssRules[idx] && container.cssRules[idx].cssText) || newText;
        backups.push({ ownerNode, container, idx, orig: origText, rewritten: storedRewritten });
        newlyPatched++;
      }
    };

    const sheets = document.styleSheets;
    for (let si = 0; si < sheets.length; si++) {
      const sheet = sheets[si];
      if (!sheet || sheet.disabled) continue;
      const owner = sheet.ownerNode;
      if (owner && (owner.id === 'ag-theme-active' || owner.id === 'ag-theme-metrics')) continue;
      if (patchedContainers.has(sheet)) continue;

      let rules;
      try {
        rules = sheet.cssRules;
      } catch (e) {
        continue;
      }
      if (!rules || !rules.length) continue;

      const href = sheet.href || '';
      if (href.includes('compiled_tailwind.css')) {
        for (let i = rules.length - 1; i >= 0; i--) {
          const r = rules[i];
          if (!r) continue;
          if (r.name === 'utilities' && r.cssRules) {
            const sub = r.cssRules;
            for (let j = sub.length - 1; j >= 0; j--) {
              const txt = sub[j].cssText || '';
              if (!txt.includes(':has(')) continue;
              const rw = rewriteUtilHasText(txt);
              if (rw !== txt) recordAndReplace(owner, r, j, txt, rw);
            }
            continue;
          }
          if (typeof CSSMediaRule !== 'undefined' && r instanceof CSSMediaRule && r.cssRules) {
            const sub = r.cssRules;
            for (let j = sub.length - 1; j >= 0; j--) {
              const txt = sub[j].cssText || '';
              if (!txt.includes(':has(')) continue;
              const rw = rewriteTopHasText(txt);
              if (rw !== txt) recordAndReplace(owner, r, j, txt, rw);
            }
            continue;
          }
          const txt = r.cssText || '';
          if (!txt.includes(':has(')) continue;
          const rw = rewriteTopHasText(txt);
          if (rw !== txt) recordAndReplace(owner, sheet, i, txt, rw);
        }
        patchedContainers.add(sheet);
      } else if (!href) {
        for (let i = rules.length - 1; i >= 0; i--) {
          const txt = rules[i].cssText || '';
          if (txt.includes(TURBO_ALERT_TABLE_ORIG)) {
            const rw = txt.replace(TURBO_ALERT_TABLE_ORIG, TURBO_ALERT_TABLE_FAST);
            recordAndReplace(owner, sheet, i, txt, rw);
          } else if (txt.includes('[data-md-table=')) {
            const m = txt.match(TURBO_MD_COL_RE);
            if (m) {
              const key = `${m[1]}:${m[2]}`;
              const rw = txt.replace(TURBO_MD_COL_RE, `[data-ag-md-col="${key}"]`);
              recordAndReplace(owner, sheet, i, txt, rw);
            }
          }
        }
        patchedContainers.add(sheet);
      }
    }

    if (document.documentElement) {
      document.documentElement.dataset.agTurboRewritten = String(backups.length);
    }
    return newlyPatched;
  }

  function teardownTurboCssRewrites() {
    const backups = window.__AG_TURBO_CSS_BACKUPS__;
    if (Array.isArray(backups) && backups.length > 0) {
      for (let i = backups.length - 1; i >= 0; i--) {
        const b = backups[i];
        const c = b && b.container;
        if (!c) continue;
        try {
          const rules = c.cssRules;
          let targetIdx = -1;
          if (rules[b.idx] && rules[b.idx].cssText === b.rewritten) {
            targetIdx = b.idx;
          } else {
            for (let j = 0; j < rules.length; j++) {
              if (rules[j].cssText === b.rewritten) {
                targetIdx = j;
                break;
              }
            }
          }
          if (targetIdx >= 0) {
            replaceRuleSafe(c, targetIdx, b.rewritten, b.orig);
          }
        } catch (e) {}
      }
      backups.length = 0;
    } else {
      const sheets = document.styleSheets;
      for (let si = 0; si < sheets.length; si++) {
        const sheet = sheets[si];
        if (!sheet) continue;
        const owner = sheet.ownerNode;
        if (owner && (owner.id === 'ag-theme-active' || owner.id === 'ag-theme-metrics')) continue;
        let rules;
        try { rules = sheet.cssRules; } catch (e) { continue; }
        const href = sheet.href || '';
        if (href.includes('compiled_tailwind.css')) {
          for (let i = rules.length - 1; i >= 0; i--) {
            const r = rules[i];
            if (r && r.name === 'utilities' && r.cssRules) {
              for (let j = r.cssRules.length - 1; j >= 0; j--) {
                const txt = r.cssRules[j].cssText || '';
                const rev = revertUtilHasText(txt);
                if (rev !== txt) replaceRuleSafe(r, j, txt, rev);
              }
            } else if (typeof CSSMediaRule !== 'undefined' && r instanceof CSSMediaRule && r.cssRules) {
              for (let j = r.cssRules.length - 1; j >= 0; j--) {
                const txt = r.cssRules[j].cssText || '';
                const rev = revertTopHasText(txt);
                if (rev !== txt) replaceRuleSafe(r, j, txt, rev);
              }
            } else if (r) {
              const txt = r.cssText || '';
              const rev = revertTopHasText(txt);
              if (rev !== txt) replaceRuleSafe(sheet, i, txt, rev);
            }
          }
        } else if (!href) {
          for (let i = rules.length - 1; i >= 0; i--) {
            const txt = rules[i].cssText || '';
            if (txt.includes(TURBO_ALERT_TABLE_FAST)) {
              const rev = txt.replace(TURBO_ALERT_TABLE_FAST, TURBO_ALERT_TABLE_ORIG);
              replaceRuleSafe(sheet, i, txt, rev);
            } else if (txt.includes('[data-ag-md-col=')) {
              const m = txt.match(TURBO_MD_COL_REV_RE);
              if (m) {
                const rev = txt.replace(
                  TURBO_MD_COL_REV_RE,
                  `[data-md-table="${m[1]}"] > table > :is(thead, tbody) > tr > :nth-child(${m[2]}) > div`
                );
                replaceRuleSafe(sheet, i, txt, rev);
              }
            }
          }
        }
      }
    }
    window.__AG_TURBO_CSS_BACKUPS__ = [];
    window.__AG_TURBO_PATCHED_SHEETS__ = new WeakSet();
    if (document.documentElement) {
      delete document.documentElement.dataset.agTurboRewritten;
    }
  }

  function clearTurboFocusVisible() {
    const stamped = window.__AG_TURBO_FV_STAMPED__;
    if (!Array.isArray(stamped) || stamped.length === 0) return;
    for (let i = 0; i < stamped.length; i++) {
      const item = stamped[i];
      if (item && item.el && item.el.removeAttribute) {
        try { item.el.removeAttribute(item.attr); } catch (e) {}
      }
    }
    stamped.length = 0;
  }

  function applyTurboFocusVisible(target) {
    clearTurboFocusVisible();
    if (!target || target.nodeType !== 1) return;
    let isFv = false;
    try { isFv = target.matches(':focus-visible'); } catch (e) {}
    if (!isFv) return;
    const stamped = window.__AG_TURBO_FV_STAMPED__ || (window.__AG_TURBO_FV_STAMPED__ = []);
    const stamp = (el, attr) => {
      if (!el || el.nodeType !== 1) return;
      if (!el.hasAttribute(attr)) {
        el.setAttribute(attr, '1');
        stamped.push({ el, attr });
      }
    };
    const isRowTitle = Boolean(target.classList && target.classList.contains('row-title'));
    const parent = target.parentElement;
    if (parent && parent !== document.documentElement) {
      stamp(parent, 'data-ag-fv-direct');
    }
    let cur = parent;
    while (cur && cur !== document.documentElement) {
      stamp(cur, 'data-ag-fv');
      if (isRowTitle) stamp(cur, 'data-ag-fv-row');
      cur = cur.parentElement;
    }
  }

  function hookTurboFocusVisible() {
    if (window.__AG_TURBO_AC__) return;
    const ac = new AbortController();
    window.__AG_TURBO_AC__ = ac;
    const signal = ac.signal;
    document.addEventListener('focusin', (e) => {
      applyTurboFocusVisible(e && e.target);
    }, { passive: true, capture: true, signal });
    document.addEventListener('focusout', (e) => {
      if (!e || !e.relatedTarget) clearTurboFocusVisible();
    }, { passive: true, capture: true, signal });
    window.addEventListener('blur', clearTurboFocusVisible, { passive: true, signal });
    if (document.activeElement && document.activeElement !== document.body) {
      applyTurboFocusVisible(document.activeElement);
    }
  }

  function syncTurboSashDragging(targetEl) {
    if (targetEl && targetEl.closest) {
      const sash = targetEl.closest('[data-split-sash]');
      if (sash) {
        setBoolAttr(sash, 'data-ag-dragging', Boolean(sash.querySelector('[data-sash-handle][data-dragging]')));
        return;
      }
    }
    const sashes = document.querySelectorAll('[data-split-sash]');
    for (let i = 0; i < sashes.length; i++) {
      const s = sashes[i];
      setBoolAttr(s, 'data-ag-dragging', Boolean(s.querySelector('[data-sash-handle][data-dragging]')));
    }
  }

  function syncTurboLayoutAttrs() {
    const sheets = document.querySelectorAll('.agy-sheet');
    for (let i = 0; i < sheets.length; i++) {
      setBoolAttr(sheets[i], 'data-ag-has-home', Boolean(sheets[i].querySelector('.agy-home')));
    }

    const mains = document.querySelectorAll('[data-main-content-body]');
    for (let i = 0; i < mains.length; i++) {
      const m = mains[i];
      let hasTerm = false;
      const kids = m.children;
      for (let j = 0; j < kids.length; j++) {
        if (kids[j].getAttribute('data-testid') === 'bottom-terminal-panel') {
          hasTerm = true;
          break;
        }
      }
      setBoolAttr(m, 'data-ag-has-term', hasTerm);
    }

    const docks = document.querySelectorAll('.agy-live-dock-slot');
    for (let i = 0; i < docks.length; i++) {
      const next = docks[i].nextElementSibling;
      setBoolAttr(docks[i], 'data-ag-before-composer', Boolean(next && next.classList.contains('surface-composer')));
    }

    const takeovers = document.querySelectorAll('.agy-takeover-card');
    for (let i = 0; i < takeovers.length; i++) {
      const card = takeovers[i];
      const labels = card.querySelectorAll('label');
      for (let j = 0; j < labels.length; j++) {
        setBoolAttr(labels[j], 'data-ag-writein', Boolean(labels[j].querySelector('[data-testid="ask-question-writein"]')));
      }
      const permEds = card.querySelectorAll('[data-testid="permission-target-editor"]');
      for (let j = 0; j < permEds.length; j++) {
        const p = permEds[j].parentElement;
        if (p && p.tagName === 'DIV') setBoolAttr(p, 'data-ag-perm-ed', true);
      }
    }

    const hoverRows = document.querySelectorAll('.agy-hover-row, .agy-aux-tab');
    for (let i = 0; i < hoverRows.length; i++) {
      const row = hoverRows[i];
      let actions = null;
      const kids = row.children;
      for (let j = 0; j < kids.length; j++) {
        if (kids[j].classList && kids[j].classList.contains('agy-hover-actions')) {
          actions = kids[j];
          break;
        }
      }
      let btnCount = 0;
      if (actions) {
        const ak = actions.children;
        for (let j = 0; j < ak.length; j++) {
          if (ak[j].tagName === 'BUTTON') btnCount++;
        }
      }
      setBoolAttr(row, 'data-ag-has-hover', Boolean(actions));
      setBoolAttr(row, 'data-ag-hover-b2', btnCount >= 2);
      setBoolAttr(row, 'data-ag-hover-b3', btnCount >= 3);
    }

    syncTurboSashDragging(null);
  }

  function syncTurboAnimations() {
    if (typeof document.getAnimations !== 'function' || typeof IntersectionObserver === 'undefined') return;
    let io = window.__AG_TURBO_IO__;
    if (!io) {
      io = new IntersectionObserver((entries) => {
        for (let i = 0; i < entries.length; i++) {
          const entry = entries[i];
          const el = entry.target;
          if (!el || el.nodeType !== 1) continue;
          if (entry.isIntersecting) delete el.dataset.agOffscreen;
          else el.dataset.agOffscreen = '1';
        }
      }, { root: null, rootMargin: '120px 0px' });
      window.__AG_TURBO_IO__ = io;
    }

    let anims;
    try {
      anims = document.getAnimations({ subtree: true });
    } catch (e) {
      return;
    }
    const vh = window.innerHeight || 900;
    const vw = window.innerWidth || 1440;
    for (let i = 0; i < anims.length; i++) {
      const a = anims[i];
      if (!a || a.playState === 'finished') continue;
      const eff = a.effect;
      if (!eff || typeof eff.getTiming !== 'function') continue;
      const timing = eff.getTiming();
      if (!timing || timing.iterations !== Infinity) continue;
      const el = eff.target;
      if (!el || el.nodeType !== 1) continue;
      if (el.closest && el.closest('#ag-theme-media-layer')) continue;
      if (!el.dataset.agInfAnim) {
        el.dataset.agInfAnim = '1';
        try {
          const r = el.getBoundingClientRect();
          const inView = r.width > 0 && r.height > 0 && r.bottom >= -120 && r.top <= vh + 120 && r.right >= -120 && r.left <= vw + 120;
          if (!inView) el.dataset.agOffscreen = '1';
          io.observe(el);
        } catch (e) {}
      }
    }
  }

  function syncTurboMdTableCells() {
    const hosts = document.querySelectorAll('[data-md-table]');
    for (let i = 0; i < hosts.length; i++) {
      const host = hosts[i];
      const tblId = host.getAttribute('data-md-table');
      if (!tblId) continue;
      let table = null;
      const hKids = host.children;
      for (let j = 0; j < hKids.length; j++) {
        if (hKids[j].tagName === 'TABLE') {
          table = hKids[j];
          break;
        }
      }
      if (!table) continue;
      const rows = [];
      const tKids = table.children;
      for (let j = 0; j < tKids.length; j++) {
        const sec = tKids[j];
        if (sec.tagName === 'THEAD' || sec.tagName === 'TBODY') {
          const rKids = sec.children;
          for (let k = 0; k < rKids.length; k++) {
            if (rKids[k].tagName === 'TR') rows.push(rKids[k]);
          }
        }
      }
      const rowSig = String(rows.length);
      if (host.dataset.agMdRowCount === rowSig) continue;
      host.dataset.agMdRowCount = rowSig;
      for (let r = 0; r < rows.length; r++) {
        const cells = rows[r].children;
        for (let c = 0; c < cells.length; c++) {
          const cell = cells[c];
          const key = `${tblId}:${c + 1}`;
          const cKids = cell.children;
          for (let d = 0; d < cKids.length; d++) {
            const ch = cKids[d];
            if (ch.tagName === 'DIV' && ch.getAttribute('data-ag-md-col') !== key) {
              ch.setAttribute('data-ag-md-col', key);
            }
          }
        }
      }
    }
  }

  function syncTurboNativeScrollbars() {
    const targets = document.querySelectorAll('[data-testid="conversation-list-sidebar"], [data-testid="autoscroll-viewport"].overflow-y-auto');
    for (let i = 0; i < targets.length; i++) {
      const el = targets[i];
      if (!el.classList.contains('scrollbar-none')) {
        el.dataset.agNativeScroll = '1';
        el.classList.add('scrollbar-none');
        try {
          if (typeof TransitionEvent === 'function') {
            el.dispatchEvent(new TransitionEvent('transitionrun', { propertyName: 'transform', bubbles: true }));
            el.dispatchEvent(new TransitionEvent('transitionend', { propertyName: 'transform', bubbles: true }));
          }
        } catch (e) {}
      }
    }
  }

  function teardownTurboDom() {
    clearTurboFocusVisible();
    if (window.__AG_TURBO_AC__) {
      try { window.__AG_TURBO_AC__.abort(); } catch (e) {}
      window.__AG_TURBO_AC__ = null;
    }
    if (window.__AG_TURBO_IO__) {
      try { window.__AG_TURBO_IO__.disconnect(); } catch (e) {}
      window.__AG_TURBO_IO__ = null;
    }
    teardownTurboCssRewrites();
    document.querySelectorAll('[data-ag-native-scroll="1"]').forEach((el) => {
      el.classList.remove('scrollbar-none');
      delete el.dataset.agNativeScroll;
    });
    document.querySelectorAll('style[data-ag-dedup-disabled="1"]').forEach((s) => {
      s.disabled = false;
      delete s.dataset.agDedupDisabled;
    });
    document.querySelectorAll('[data-ag-turn-opt]').forEach((el) => {
      delete el.dataset.agTurnOpt;
      delete el.dataset.agSettled;
      el.style.contentVisibility = '';
      el.style.containIntrinsicSize = '';
      el.style.contain = '';
    });
    for (let i = 0; i < TURBO_ATTR_LIST.length; i++) {
      const attr = TURBO_ATTR_LIST[i];
      document.querySelectorAll('[' + attr + ']').forEach((el) => el.removeAttribute(attr));
    }
    if (document.documentElement) {
      delete document.documentElement.dataset.agHidden;
    }
  }

  function syncStyleDedup() {
    const seen = new Set();
    const styles = document.querySelectorAll('style');
    for (let i = 0; i < styles.length; i++) {
      const s = styles[i];
      if (s.id === 'ag-theme-active' || s.id === 'ag-theme-metrics') continue;
      const txt = s.textContent || '';
      if (txt.length <= 64) continue;
      const key = hashString64(txt);
      if (!seen.has(key)) {
        seen.add(key);
        if (s.dataset.agDedupDisabled === '1') {
          s.disabled = false;
          delete s.dataset.agDedupDisabled;
        }
      } else if (!s.disabled) {
        s.disabled = true;
        s.dataset.agDedupDisabled = '1';
      }
    }
  }

  function syncTurboTurns() {
    const vp = document.querySelector('[data-testid="autoscroll-viewport"]');
    if (!vp) return;
    let turnsList = vp.querySelector('.relative.flex.flex-col.gap-y-3');
    if (!turnsList) {
      const firstResp = vp.querySelector('[data-testid="agent-response"]');
      let cur = firstResp;
      while (cur && cur.parentElement && cur.parentElement !== vp) {
        if (cur.parentElement.children.length >= 2 && cur.parentElement.classList.contains('flex-col')) {
          turnsList = cur.parentElement;
          break;
        }
        cur = cur.parentElement;
      }
    }
    if (turnsList) {
      const kids = turnsList.children;
      const lastIdx = kids.length - 1;
      for (let i = 0; i < kids.length; i++) {
        const el = kids[i];
        if (!el || el.nodeType !== 1) continue;
        if (el.children.length === 0 && !(el.textContent && el.textContent.trim())) continue;
        el.dataset.agTurnOpt = '1';
        if (i < lastIdx) {
          if (el.dataset.agSettled !== '1') {
            const rawH = Math.round(el.getBoundingClientRect().height || 0);
            if (rawH < 8) continue;
            const hPx = Math.max(80, rawH);
            el.dataset.agSettled = '1';
            el.style.contentVisibility = 'auto';
            el.style.containIntrinsicSize = `auto ${hPx}px`;
            el.style.contain = '';
          }
        } else {
          if (el.dataset.agSettled === '1') {
            delete el.dataset.agSettled;
            el.style.contentVisibility = '';
            el.style.containIntrinsicSize = '';
          }
          if (el.style.contain !== 'layout style') {
            el.style.contain = 'layout style';
          }
        }
      }
    }
    const imgs = vp.querySelectorAll('img:not([data-ag-img-opt])');
    for (let i = 0; i < imgs.length; i++) {
      const img = imgs[i];
      img.dataset.agImgOpt = '1';
      img.decoding = 'async';
      if (img.closest('[data-ag-settled="1"]')) {
        img.loading = 'lazy';
      }
    }
  }

  function syncTurboEngine(enabled) {
    if (!enabled) {
      teardownTurboDom();
      return;
    }
    if (document.documentElement) {
      if (document.hidden) document.documentElement.dataset.agHidden = '1';
      else delete document.documentElement.dataset.agHidden;
    }
    syncStyleDedup();
    syncTurboCssRewrites();
    syncTurboMdTableCells();
    syncTurboNativeScrollbars();
    hookTurboFocusVisible();
    syncTurboLayoutAttrs();
    syncTurboTurns();
    syncTurboAnimations();
  }

  function tick(forceMetrics = false) {
    injectMainSidebarButton();
    injectSettingsModalButton();
    hookSidebarScroll();
    hookShellMetrics(forceMetrics);
    syncMarkdownTableWrappers();
    syncTurboEngine(getState().turboMode);
  }

  function scheduleShellSync() {
    if (window.__AG_THEME_SHELL_RAF__) return;
    window.__AG_THEME_SHELL_RAF__ = requestAnimationFrame(() => {
      window.__AG_THEME_SHELL_RAF__ = 0;
      hookShellMetrics(true);
    });
  }

  function scheduleTick() {
    if (window.__AG_THEME_TICK_TIMER__ || window.__AG_THEME_TICK_RAF__) return;
    window.__AG_THEME_TICK_TIMER__ = setTimeout(() => {
      window.__AG_THEME_TICK_TIMER__ = 0;
      window.__AG_THEME_TICK_RAF__ = requestAnimationFrame(() => {
        window.__AG_THEME_TICK_RAF__ = 0;
        tick(false);
      });
    }, 200);
  }

  function onDomMutation(mutations) {
    let attrChanged = false;
    let relevantChildChange = false;
    const sidebarBtnExists = Boolean(document.getElementById('ag-theme-sidebar-btn'));
    for (let i = 0; i < mutations.length; i++) {
      const m = mutations[i];
      if (m.type === 'attributes') {
        if (m.attributeName === 'data-dragging') {
          if (getState().turboMode) syncTurboSashDragging(m.target);
          continue;
        }
        attrChanged = true;
        break;
      }
      if (m.type === 'childList') {
        const t = m.target;
        if (sidebarBtnExists && t && t.nodeType === 1 && t.closest) {
          if (t.closest('[data-testid="conversation-list-sidebar"]')) {
            continue;
          }
          if (t.closest('[data-testid="agent-response"]')) {
            if (m.addedNodes && m.addedNodes.length > 0) {
              for (let j = 0; j < m.addedNodes.length; j++) {
                const n = m.addedNodes[j];
                if (n.nodeType === 1 && (n.tagName === 'TABLE' || n.tagName === 'STYLE' || n.tagName === 'TR' || (n.querySelector && n.querySelector('table, style')))) {
                  relevantChildChange = true;
                  break;
                }
              }
            }
            continue;
          }
        }
        relevantChildChange = true;
      }
    }
    if (attrChanged) {
      scheduleShellSync();
    } else if (relevantChildChange || !sidebarBtnExists) {
      scheduleTick();
    }
  }

  function removeCustomTheme() {
    clearTitleBarTimers();
    clearPendingActions();
    teardownMediaLayer();
    teardownTurboDom();
    for (const key of ['__AG_THEME_SAVE_TIMER__', '__AG_THEME_BLUR_TIMER__', '__AG_THEME_TICK_TIMER__']) {
      if (window[key]) {
        clearTimeout(window[key]);
        window[key] = 0;
      }
    }
    for (const key of ['__AG_THEME_TICK_RAF__', '__AG_THEME_SHELL_RAF__']) {
      if (window[key]) {
        cancelAnimationFrame(window[key]);
        window[key] = 0;
      }
    }
    if (window.__AG_THEME_MO__) {
      try { window.__AG_THEME_MO__.disconnect(); } catch (e) {}
      window.__AG_THEME_MO__ = null;
    }
    if (window.__AG_THEME_RO__) {
      try { window.__AG_THEME_RO__.disconnect(); } catch (e) {}
      window.__AG_THEME_RO__ = null;
    }
    if (window.__AG_THEME_AC__) {
      try { window.__AG_THEME_AC__.abort(); } catch (e) {}
      window.__AG_THEME_AC__ = null;
    }
    if (window.__AG_THEME_MODAL_AC__) {
      try { window.__AG_THEME_MODAL_AC__.abort(); } catch (e) {}
      window.__AG_THEME_MODAL_AC__ = null;
    }
    revokeAllBlobs();
    invalidateStateCache();
    window.__AG_THEME_METRICS__ = null;
    window.__AG_THEME_LAST_METRICS_CSS__ = '';
    window.__AG_THEME_USE_BAKED_GLASS__ = false;
    window.__AG_THEME_MEDIA_PARAMS__ = null;
    window.__AG_THEME_ON_CATALOG_UPDATE__ = null;
    window.__AG_THEME_PENDING_PATCH__ = null;

    for (const id of [
      'ag-theme-active',
      'ag-theme-metrics',
      'ag-theme-sidebar-btn',
      'ag-theme-settings-btn',
      'ag-theme-modal-backdrop',
      'ag-theme-media-layer',
      'ag-theme-fx-canvas',
    ]) {
      const node = document.getElementById(id);
      if (node) node.remove();
    }

    document.querySelectorAll('.ag-table-scroll-wrap').forEach((el) => el.classList.remove('ag-table-scroll-wrap'));
    document.querySelectorAll('[data-ag-tbl-wrapped]').forEach((el) => delete el.dataset.agTblWrapped);
    document.querySelectorAll('[data-ag-has-hole]').forEach((el) => delete el.dataset.agHasHole);
    document.querySelectorAll('[data-ag-scroll-bound]').forEach((el) => {
      delete el.dataset.agScrollBound;
      el.classList.remove('ag-scrolled');
    });

    const shell = findActiveShell();
    if (shell) {
      delete shell.dataset.agHoleActive;
      delete shell.dataset.agTboMounted;
    }
    if (window.electronNative && typeof window.electronNative.setTitleBarOverlay === 'function') {
      try {
        window.electronNative.setTitleBarOverlay({ color: '#111114', symbolColor: '#f8fafc' });
      } catch (e) {}
    }
  }

  /*__STUDIO_MODULE_PLACEHOLDER__*/

  function openStudioModal() {
    if (typeof mountLiquidGlassStudio === 'function') {
      mountLiquidGlassStudio({
        THEMES,
        THEME_KEYS,
        DEFAULT_THEME_KEY,
        STORAGE,
        INPUT_STYLES,
        BG_ANIMATIONS,
        h,
        createCheckIcon,
        createDropletIcon,
        sanitizeCssToken,
        sanitizeImageDataUrl,
        sanitizeCssUrl,
        sanitizeConfigPatch,
        isSafeMediaFileName,
        resolveVirtualMediaUrl,
        toShortBlobUrl,
        getState,
        applyTheme,
        invalidateStateCache,
        invokeDaemonAction,
        getMediaCatalog,
        getShortcutsList,
      });
    }
  }

  window.__AG_THEME_APPLY__ = applyTheme;
  window.__AG_THEME_REMOVE__ = removeCustomTheme;
  window.__AG_THEME_OPEN_STUDIO__ = openStudioModal;
  window.__ANTIGRAVITY_REMOVE_CUSTOM_THEME__ = removeCustomTheme;
  window.__AG_THEME_ON_SAVE_ACK__ = (epoch, rev) => {
    if (typeof epoch === 'string' && epoch && epoch !== window.__AG_THEME_EPOCH__) {
      window.__AG_THEME_EPOCH__ = epoch;
      window.__AG_THEME_LAST_REV__ = typeof rev === 'number' ? rev : 0;
    } else if (typeof rev === 'number' && rev > (window.__AG_THEME_LAST_REV__ || 0)) {
      window.__AG_THEME_LAST_REV__ = rev;
    }
  };

  function boot() {
    try { window.dispatchEvent(new CustomEvent('ag-theme-cleanup')); } catch (e) {}
    clearTitleBarTimers();
    clearPendingActions();
    teardownMediaLayer();
    teardownTurboDom();
    for (const key of ['__AG_THEME_TICK_TIMER__', '__AG_THEME_SAVE_TIMER__', '__AG_THEME_BLUR_TIMER__']) {
      if (window[key]) {
        clearTimeout(window[key]);
        window[key] = 0;
      }
    }
    for (const key of ['__AG_THEME_TICK_RAF__', '__AG_THEME_SHELL_RAF__']) {
      if (window[key]) {
        cancelAnimationFrame(window[key]);
        window[key] = 0;
      }
    }
    if (window.__AG_THEME_RO__) {
      try { window.__AG_THEME_RO__.disconnect(); } catch (e) {}
      window.__AG_THEME_RO__ = null;
    }
    if (window.__AG_THEME_AC__) {
      try { window.__AG_THEME_AC__.abort(); } catch (e) {}
    }
    if (window.__AG_THEME_MODAL_AC__) {
      try { window.__AG_THEME_MODAL_AC__.abort(); } catch (e) {}
      window.__AG_THEME_MODAL_AC__ = null;
    }
    window.__AG_THEME_AC__ = new AbortController();
    const signal = window.__AG_THEME_AC__.signal;

    window.addEventListener('ag-theme-cleanup', () => removeCustomTheme(), { signal });
    window.addEventListener('storage', invalidateStateCache, { signal });
    window.addEventListener('load', () => scheduleTitleBarSync(), { signal });
    window.addEventListener('focus', () => {
      syncTitleBarOverlay();
      syncVideoPlayback();
    }, { signal });
    document.addEventListener('visibilitychange', () => {
      syncVideoPlayback();
      if (document.documentElement) {
        if (document.hidden && getState().turboMode) document.documentElement.dataset.agHidden = '1';
        else delete document.documentElement.dataset.agHidden;
      }
      if (!document.hidden) syncTitleBarOverlay();
    }, { signal });
    if (typeof window.matchMedia === 'function') {
      try {
        const rmq = window.matchMedia('(prefers-reduced-motion: reduce)');
        if (typeof rmq.addEventListener === 'function') {
          rmq.addEventListener('change', () => {
            syncVideoPlayback();
            if (window.__AG_THEME_MEDIA_PARAMS__) {
              syncMediaBackdrop(window.__AG_THEME_MEDIA_PARAMS__);
            }
          }, { signal });
        }
      } catch (e) {}
    }
    hookCursorGlint(signal);

    document.querySelectorAll('[data-ag-scroll-bound]').forEach((el) => delete el.dataset.agScrollBound);
    document.querySelectorAll('[data-ag-tbo-mounted]').forEach((el) => delete el.dataset.agTboMounted);
    for (const staleId of ['ag-theme-modal-backdrop', 'ag-theme-sidebar-btn', 'ag-theme-settings-btn']) {
      const node = document.getElementById(staleId);
      if (node) node.remove();
    }

    window.__AG_THEME_HOLE_EL__ = null;
    window.__AG_THEME_SIDE_EL__ = null;
    window.__AG_THEME_SIDE_WRAP_EL__ = null;
    window.__AG_THEME_METRICS_SHELL__ = null;
    invalidateStateCache();
    applyTheme({}, { skipSave: true });

    if (window.__AG_THEME_MO__) {
      window.__AG_THEME_MO__.disconnect();
    }
    const observeRoot = document.body || document.documentElement;
    if (observeRoot) {
      window.__AG_THEME_MO__ = new MutationObserver(onDomMutation);
      window.__AG_THEME_MO__.observe(observeRoot, {
        childList: true,
        subtree: true,
        attributes: true,
        attributeFilter: ['data-has-browser-hole', 'data-browser-hole', 'data-side-panel-open', 'data-aux-pane-open', 'data-dragging'],
      });
    }
    tick(true);
  }

  if (document.body && (document.head || document.documentElement)) {
    boot();
  } else {
    document.addEventListener('DOMContentLoaded', boot, { once: true });
  }

  return 'ag-theme Clean Liquid Glass Ready!';
})();
