function mountLiquidGlassStudio(ctx) {
  const {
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
    resolveVirtualMediaUrl,
    toShortBlobUrl,
    getState,
    applyTheme,
    invalidateStateCache,
    invokeDaemonAction,
    getMediaCatalog,
    getShortcutsList,
  } = ctx;

  if (!window.__AG_THEME_STUDIO_TAB__) {
    window.__AG_THEME_STUDIO_TAB__ = 'theme';
  }
  if (!window.__AG_THEME_PRESET_FILTER__) {
    window.__AG_THEME_PRESET_FILTER__ = 'all';
  }
  if (!window.__AG_THEME_STUDIO_DRAFT__) {
    window.__AG_THEME_STUDIO_DRAFT__ = {
      name: 'Antigravity (Liquid Glass)',
      shape: 'squircle',
      rawDataUrl: '',
      pngDataUri: '',
      alsoStartMenu: false,
      busy: false,
      message: '',
      isError: false,
    };
  }
  if (!window.__AG_THEME_MEDIA_STATUS__) {
    window.__AG_THEME_MEDIA_STATUS__ = { busy: false, text: '', isError: false };
  }

  function formatBytes(bytes) {
    const n = Number(bytes) || 0;
    if (n >= 1024 * 1024) return `${(n / (1024 * 1024)).toFixed(1)} MB`;
    if (n >= 1024) return `${Math.round(n / 1024)} KB`;
    return `${n} B`;
  }

  function compressImageToWebP(file, maxDim, squareCrop, quality, callback) {
    if (!file || typeof FileReader === 'undefined') return;
    const reader = new FileReader();
    reader.onload = () => {
      const rawUrl = String(reader.result || '');
      const img = new Image();
      img.onload = () => {
        try {
          const natW = img.naturalWidth || 0;
          const natH = img.naturalHeight || 0;
          if (!natW || !natH) {
            callback('');
            return;
          }
          const canvas = document.createElement('canvas');
          if (squareCrop) {
            canvas.width = maxDim;
            canvas.height = maxDim;
            const c = canvas.getContext('2d');
            if (!c) { callback(''); return; }
            const side = Math.min(natW, natH);
            const sx = Math.max(0, Math.floor((natW - side) / 2));
            const sy = Math.max(0, Math.floor((natH - side) / 2));
            c.drawImage(img, sx, sy, side, side, 0, 0, maxDim, maxDim);
          } else {
            const longest = Math.max(natW, natH);
            const scale = longest > maxDim ? (maxDim / longest) : 1;
            canvas.width = Math.max(1, Math.round(natW * scale));
            canvas.height = Math.max(1, Math.round(natH * scale));
            const c = canvas.getContext('2d');
            if (!c) { callback(''); return; }
            c.drawImage(img, 0, 0, canvas.width, canvas.height);
          }
          let out = canvas.toDataURL('image/webp', quality);
          if (!out || !out.startsWith('data:image/webp;base64,')) {
            out = canvas.toDataURL('image/png');
          }
          canvas.width = 0;
          canvas.height = 0;
          callback(sanitizeImageDataUrl(out));
        } catch (e) {
          callback('');
        }
      };
      img.onerror = () => callback('');
      img.src = rawUrl;
    };
    reader.onerror = () => callback('');
    reader.readAsDataURL(file);
  }

  function traceRoundedRectPath(c, x, y, w, hVal, r) {
    c.beginPath();
    c.moveTo(x + r, y);
    c.lineTo(x + w - r, y);
    c.quadraticCurveTo(x + w, y, x + w, y + r);
    c.lineTo(x + w, y + hVal - r);
    c.quadraticCurveTo(x + w, y + hVal, x + w - r, y + hVal);
    c.lineTo(x + r, y + hVal);
    c.quadraticCurveTo(x, y + hVal, x, y + hVal - r);
    c.lineTo(x, y + r);
    c.quadraticCurveTo(x, y, x + r, y);
    c.closePath();
  }

  function renderShortcutIconPng(rawDataUrl, shape, callback) {
    if (!rawDataUrl) {
      callback('');
      return;
    }
    const img = new Image();
    img.onload = () => {
      try {
        const natW = img.naturalWidth || 0;
        const natH = img.naturalHeight || 0;
        if (!natW || !natH) { callback(''); return; }
        const size = 256;
        const canvas = document.createElement('canvas');
        canvas.width = size;
        canvas.height = size;
        const c = canvas.getContext('2d');
        if (!c) { callback(''); return; }

        c.clearRect(0, 0, size, size);
        c.save();
        if (shape === 'circle') {
          c.beginPath();
          c.arc(size / 2, size / 2, size / 2 - 4, 0, Math.PI * 2);
          c.closePath();
          c.clip();
        } else if (shape === 'squircle') {
          traceRoundedRectPath(c, 4, 4, size - 8, size - 8, 56);
          c.clip();
        }

        const side = Math.min(natW, natH);
        const sx = Math.max(0, Math.floor((natW - side) / 2));
        const sy = Math.max(0, Math.floor((natH - side) / 2));
        c.imageSmoothingEnabled = true;
        c.imageSmoothingQuality = 'high';
        c.drawImage(img, sx, sy, side, side, 0, 0, size, size);

        if (shape !== 'square') {
          const sheen = c.createLinearGradient(0, 0, 0, size * 0.55);
          sheen.addColorStop(0, 'rgba(255, 255, 255, 0.24)');
          sheen.addColorStop(1, 'rgba(255, 255, 255, 0)');
          c.fillStyle = sheen;
          c.fillRect(0, 0, size, size * 0.55);
        }
        c.restore();

        if (shape === 'circle') {
          c.beginPath();
          c.arc(size / 2, size / 2, size / 2 - 5, 0, Math.PI * 2);
          c.strokeStyle = 'rgba(255, 255, 255, 0.34)';
          c.lineWidth = 3;
          c.stroke();
        } else if (shape === 'squircle') {
          traceRoundedRectPath(c, 5.5, 5.5, size - 11, size - 11, 55);
          c.strokeStyle = 'rgba(255, 255, 255, 0.34)';
          c.lineWidth = 3;
          c.stroke();
        }

        const out = canvas.toDataURL('image/png');
        canvas.width = 0;
        canvas.height = 0;
        callback(sanitizeImageDataUrl(out, 2_800_000));
      } catch (e) {
        callback('');
      }
    };
    img.onerror = () => callback('');
    img.src = rawDataUrl;
  }

  function clearNode(node) {
    while (node.firstChild) {
      node.removeChild(node.firstChild);
    }
  }

  function getPalette(mainTheme) {
    const isLight = Boolean(mainTheme.isLight);
    return {
      isLight,
      primary: sanitizeCssToken(mainTheme.primary, '#38bdf8'),
      secondary: sanitizeCssToken(mainTheme.secondary, '#818cf8'),
      glow: sanitizeCssToken(mainTheme.glow, 'rgba(56, 189, 248, 0.24)'),
      border: sanitizeCssToken(mainTheme.borderColor, isLight ? 'rgba(15, 23, 42, 0.14)' : 'rgba(255, 255, 255, 0.14)'),
      modalBg: sanitizeCssToken(mainTheme.modalBg, isLight ? 'rgba(248, 251, 255, 0.97)' : 'rgba(9, 15, 29, 0.96)'),
      modalHeaderBg: sanitizeCssToken(mainTheme.modalHeaderBg, isLight ? 'rgba(238, 245, 255, 0.95)' : 'rgba(15, 26, 48, 0.90)'),
      cardBg: sanitizeCssToken(mainTheme.cardBg, isLight ? 'rgba(255, 255, 255, 0.86)' : 'rgba(14, 24, 46, 0.78)'),
      cardSelBg: sanitizeCssToken(mainTheme.cardSelectedBg, isLight ? 'rgba(224, 242, 254, 0.92)' : 'rgba(26, 52, 92, 0.80)'),
      text: isLight ? '#0f172a' : '#f4f4f5',
      heading: isLight ? '#0f172a' : '#ffffff',
      label: isLight ? '#334155' : '#d4d4d8',
      muted: isLight ? '#475569' : '#94a3b8',
      divider: isLight ? 'rgba(15, 23, 42, 0.10)' : 'rgba(255, 255, 255, 0.08)',
      subtleBorder: isLight ? 'rgba(15, 23, 42, 0.14)' : 'rgba(255, 255, 255, 0.12)',
      btnBg: isLight ? 'rgba(15, 23, 42, 0.05)' : 'rgba(255, 255, 255, 0.08)',
      inputBg: isLight ? 'rgba(15, 23, 42, 0.04)' : 'rgba(0, 0, 0, 0.34)',
      dangerText: isLight ? '#b91c1c' : '#fca5a5',
      okText: isLight ? '#047857' : '#6ee7b7',
      bevel: isLight
        ? 'inset 0 1px 0 rgba(255, 255, 255, 0.90), 0 4px 16px rgba(15, 23, 42, 0.06)'
        : 'inset 0 1px 0 rgba(255, 255, 255, 0.16), 0 6px 20px rgba(0, 0, 0, 0.34)',
    };
  }

  let backdrop = document.getElementById('ag-theme-modal-backdrop');
  if (!backdrop) {
    const closeBtn = h('button', {
      id: 'ag-theme-modal-close',
      type: 'button',
      textContent: '\u2715',
      attrs: { 'aria-label': 'Close Liquid Glass Studio' },
      style: {
        cursor: 'pointer',
        width: '30px',
        height: '30px',
        borderRadius: '9px',
        fontSize: '14px',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        transition: 'background-color 0.15s ease',
      },
      on: {
        click: () => { backdrop.style.display = 'none'; },
      },
    });

    const titleWrap = h('div', {
      style: { display: 'flex', alignItems: 'center', gap: '10px', flexWrap: 'wrap' },
    },
      h('span', { id: 'ag-theme-modal-icon', style: { display: 'inline-flex', alignItems: 'center' } }, createDropletIcon(18)),
      h('span', {
        id: 'ag-theme-modal-title',
        textContent: 'Liquid Glass Studio',
        style: { fontSize: '16.5px', fontWeight: '600', letterSpacing: '-0.2px' },
      }),
      h('span', {
        id: 'ag-theme-modal-badge',
        textContent: `${THEME_KEYS.length} Presets`,
        style: {
          fontSize: '11px',
          padding: '2.5px 9px',
          borderRadius: '9999px',
          fontWeight: '600',
        },
      }),
      h('span', {
        id: 'ag-theme-security-pill',
        textContent: 'CSP Intact \u2022 Isolated Bridge \u2022 0 HTTP Ports',
        style: {
          fontSize: '10.5px',
          padding: '2.5px 8px',
          borderRadius: '9999px',
          fontWeight: '500',
          letterSpacing: '0.2px',
        },
      })
    );

    const header = h('div', {
      id: 'ag-theme-modal-header',
      style: {
        display: 'flex',
        justifyContent: 'space-between',
        alignItems: 'center',
        padding: '14px 24px',
      },
    }, titleWrap, closeBtn);

    const tabBar = h('div', {
      id: 'ag-theme-modal-tabs',
      style: {
        display: 'flex',
        gap: '8px',
        padding: '10px 24px',
        flexWrap: 'wrap',
      },
    });

    const body = h('div', {
      id: 'ag-theme-modal-body',
      style: { flex: '1', overflowY: 'auto', height: '100%' },
    });

    const dialog = h('div', {
      id: 'ag-theme-modal-dialog',
      attrs: {
        role: 'dialog',
        'aria-modal': 'true',
        'aria-labelledby': 'ag-theme-modal-title',
        tabindex: '-1',
      },
      style: {
        borderRadius: '20px',
        width: '100%',
        maxWidth: '920px',
        height: '88vh',
        maxHeight: '880px',
        display: 'flex',
        flexDirection: 'column',
        overflow: 'hidden',
        outline: 'none',
        fontFamily: 'system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif',
      },
    }, header, tabBar, body);

    backdrop = h('div', {
      id: 'ag-theme-modal-backdrop',
      style: {
        position: 'fixed',
        inset: '0',
        zIndex: '99999',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        padding: '24px',
        background: 'radial-gradient(circle at 50% 35%, rgba(4, 8, 18, 0.58) 0%, rgba(2, 5, 12, 0.78) 100%)',
        backdropFilter: 'none',
      },
      on: {
        click: (e) => {
          if (e.target === backdrop) backdrop.style.display = 'none';
        },
      },
    }, dialog);

    document.body.appendChild(backdrop);

    if (window.__AG_THEME_MODAL_AC__) {
      try { window.__AG_THEME_MODAL_AC__.abort(); } catch (e) {}
    }
    window.__AG_THEME_MODAL_AC__ = new AbortController();
    window.addEventListener('keydown', (e) => {
      if (e.key === 'Escape' && backdrop.style.display !== 'none') {
        backdrop.style.display = 'none';
      }
    }, { signal: window.__AG_THEME_MODAL_AC__.signal });
  }

  function isTrustedEvent(e) {
    return Boolean(e && e.isTrusted === true);
  }

  function isDeleteArmed(confirmKey) {
    const cur = window.__AG_THEME_CONFIRM_DELETE__;
    return Boolean(cur && cur.key === confirmKey && cur.expiresAt > Date.now());
  }

  function armOrConfirmDelete(confirmKey) {
    const now = Date.now();
    const cur = window.__AG_THEME_CONFIRM_DELETE__;
    if (cur && cur.key === confirmKey && cur.expiresAt > now) {
      window.__AG_THEME_CONFIRM_DELETE__ = null;
      return true;
    }
    window.__AG_THEME_CONFIRM_DELETE__ = { key: confirmKey, expiresAt: now + 4500 };
    if (window.__AG_THEME_CONFIRM_TIMER__) {
      clearTimeout(window.__AG_THEME_CONFIRM_TIMER__);
    }
    window.__AG_THEME_CONFIRM_TIMER__ = setTimeout(() => {
      window.__AG_THEME_CONFIRM_TIMER__ = 0;
      if (window.__AG_THEME_CONFIRM_DELETE__ && window.__AG_THEME_CONFIRM_DELETE__.key === confirmKey) {
        window.__AG_THEME_CONFIRM_DELETE__ = null;
        renderStudio();
      }
    }, 4600);
    renderStudio();
    return false;
  }

  function makeSlider(labelText, min, max, value, unit, accent, mutedColor, onInput) {
    const valEl = h('span', {
      textContent: `${value}${unit}`,
      style: { minWidth: '40px', textAlign: 'right', fontSize: '12px', color: mutedColor },
    });
    const input = h('input', {
      type: 'range',
      min: String(min),
      max: String(max),
      value: String(value),
      style: { width: '92px', cursor: 'pointer', accentColor: accent, height: '5px' },
      on: {
        input: (e) => {
          if (!isTrustedEvent(e)) return;
          const v = parseInt(e.target.value, 10);
          valEl.textContent = `${v}${unit}`;
          onInput(v);
        },
      },
    });
    return h('label', {
      style: { display: 'inline-flex', alignItems: 'center', gap: '6px', fontSize: '12px', color: mutedColor },
    }, labelText, input, valEl);
  }

  function makeToggle(labelText, checked, accent, labelColor, onChange) {
    const input = h('input', {
      type: 'checkbox',
      checked: Boolean(checked),
      style: { accentColor: accent, cursor: 'pointer' },
      on: {
        change: (e) => {
          if (!isTrustedEvent(e)) return;
          onChange(Boolean(e.target.checked));
        },
      },
    });
    return h('label', {
      style: { display: 'inline-flex', alignItems: 'center', gap: '6px', fontSize: '12.5px', color: labelColor, cursor: 'pointer' },
    }, input, labelText);
  }

  function makeButton(labelText, pal, extraStyle, onClick, disabled = false) {
    return h('button', {
      type: 'button',
      textContent: labelText,
      disabled,
      style: {
        padding: '6px 12px',
        borderRadius: '9px',
        background: pal.btnBg,
        border: `1px solid ${pal.subtleBorder}`,
        color: pal.text,
        fontSize: '12px',
        cursor: disabled ? 'not-allowed' : 'pointer',
        opacity: disabled ? '0.6' : '1',
        whiteSpace: 'nowrap',
        ...(extraStyle || {}),
      },
      on: {
        click: (e) => {
          if (!isTrustedEvent(e)) return;
          if (typeof onClick === 'function') onClick(e);
        },
      },
    });
  }

  function makeFileButton(labelText, accept, pal, onFile) {
    const input = h('input', {
      type: 'file',
      accept,
      style: { display: 'none' },
      on: {
        change: (e) => {
          if (!isTrustedEvent(e)) return;
          const file = e.target.files && e.target.files[0];
          e.target.value = '';
          if (file) onFile(file);
        },
      },
    });
    return h('label', {
      style: {
        padding: '6px 12px',
        borderRadius: '9px',
        background: pal.btnBg,
        border: `1px solid ${pal.border}`,
        color: pal.text,
        fontSize: '12px',
        cursor: 'pointer',
        whiteSpace: 'nowrap',
        display: 'inline-flex',
        alignItems: 'center',
      },
    }, labelText, input);
  }

  function buildThemeTab(st, mainTheme, pal) {
    const statusLine = h('span', { style: { fontSize: '11.5px', color: pal.primary } });
    const importMsg = h('span', { style: { fontSize: '12px', color: pal.dangerText } });
    const importText = h('textarea', {
      rows: 3,
      placeholder: 'Paste exported theme JSON here (strict allowlist; SVG & external URLs rejected)...',
      style: {
        width: '100%',
        boxSizing: 'border-box',
        background: pal.inputBg,
        color: pal.text,
        border: `1px solid ${pal.border}`,
        borderRadius: '10px',
        padding: '8px 10px',
        fontFamily: 'ui-monospace, Consolas, monospace',
        fontSize: '12px',
        resize: 'vertical',
      },
    });
    const importBox = h('div', {
      style: {
        display: 'none',
        flexDirection: 'column',
        gap: '8px',
        paddingTop: '10px',
        borderTop: `1px solid ${pal.divider}`,
      },
    },
      importText,
      h('div', { style: { display: 'flex', justifyContent: 'flex-end', alignItems: 'center', gap: '8px' } },
        importMsg,
        h('button', {
          type: 'button',
          textContent: 'Apply JSON',
          style: {
            padding: '5px 13px',
            borderRadius: '8px',
            background: pal.primary,
            color: pal.isLight ? '#ffffff' : '#08101d',
            fontWeight: '600',
            fontSize: '12px',
            border: 'none',
            cursor: 'pointer',
          },
          on: {
            click: (e) => {
              if (!isTrustedEvent(e)) return;
              try {
                const parsed = JSON.parse(importText.value.trim());
                if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
                  throw new Error('Config must be a JSON object');
                }
                const sanitized = sanitizeConfigPatch(parsed);
                if (Object.keys(sanitized).length === 0) {
                  throw new Error('No valid allowlisted fields found in JSON');
                }
                applyTheme(sanitized);
                renderStudio();
              } catch (err) {
                importMsg.textContent = `Rejected: ${err.message}`;
              }
            },
          },
        })
      )
    );

    const exportBtn = makeButton('Export JSON', pal, null, () => {
      const json = JSON.stringify(getState(), null, 2);
      if (navigator.clipboard && typeof navigator.clipboard.writeText === 'function') {
        navigator.clipboard.writeText(json).then(() => {
          exportBtn.textContent = 'Copied \u2713';
          setTimeout(() => { exportBtn.textContent = 'Export JSON'; }, 1500);
        }).catch(() => {
          importBox.style.display = 'flex';
          importText.value = json;
          importText.select();
        });
      } else {
        importBox.style.display = 'flex';
        importText.value = json;
        importText.select();
      }
    });

    const hasAnyCustomBg = Boolean(st.customWp || st.customMedia || (st.wpMode === 'video' && st.customVideo));

    const controlsCard = h('div', {
      style: {
        border: `1px solid ${pal.border}`,
        background: pal.cardBg,
        borderRadius: '14px',
        padding: '16px 20px',
        marginBottom: '16px',
        boxShadow: pal.bevel,
        display: 'flex',
        flexDirection: 'column',
        gap: '12px',
      },
    },
      h('div', { style: { display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: '10px' } },
        h('div', null,
          h('div', { textContent: 'Liquid Glass Optics', style: { fontSize: '14.5px', fontWeight: '600', color: pal.heading, marginBottom: '2px' } }),
          h('div', { textContent: 'Pre-baked saturated glass (0 live blur), asymmetric specular bevels, and safe JSON config.', style: { fontSize: '12px', color: pal.muted } })
        ),
        h('div', { style: { display: 'flex', alignItems: 'center', gap: '8px', flexWrap: 'wrap' } },
          makeFileButton('Quick 2K Image', 'image/webp,image/png,image/jpeg', pal, (file) => {
            statusLine.textContent = 'Compressing to 2K WebP...';
            compressImageToWebP(file, 2560, false, 0.86, (dataUrl) => {
              if (!dataUrl) {
                statusLine.textContent = 'Unsupported image format.';
                return;
              }
              applyTheme({ wpMode: 'image', customMedia: '', customWp: dataUrl, wpEnabled: true });
              statusLine.textContent = 'Wallpaper updated!';
              renderStudio();
            });
          }),
          hasAnyCustomBg ? makeButton('Clear Custom BG', pal, null, () => {
            applyTheme({ wpMode: 'image', customWp: '', customMedia: '', customVideo: '' });
            renderStudio();
          }) : null,
          exportBtn,
          makeButton('Import JSON', pal, null, () => {
            importBox.style.display = importBox.style.display === 'none' ? 'flex' : 'none';
            importMsg.textContent = '';
          }),
          makeButton('Reset All', pal, {
            background: 'rgba(239, 68, 68, 0.14)',
            border: '1px solid rgba(239, 68, 68, 0.35)',
            color: pal.dangerText,
          }, () => {
            for (const k of Object.values(STORAGE)) {
              try { localStorage.removeItem(k); } catch (e) {}
            }
            invalidateStateCache();
            applyTheme({
              themeName: DEFAULT_THEME_KEY,
              bubbleName: DEFAULT_THEME_KEY,
              inputStyle: 'liquid',
              dimming: 56,
              wpEnabled: true,
              wpMode: 'image',
              customMedia: '',
              customVideo: '',
              bgAnimation: 'none',
              animSpeed: 100,
              animIntensity: 60,
              uiAnimations: true,
              responseCard: false,
              turboMode: true,
              videoSpeed: 100,
              videoPaused: false,
              glassBlur: 6,
              glassSaturation: 165,
              specularStrength: 75,
              cursorGlint: true,
              prismRim: false,
              customWp: '',
              userAvatar: '',
              agentAvatar: '',
              avatarSize: 32,
              avatarRadius: 50,
            });
            renderStudio();
          })
        )
      ),
      h('div', {
        style: {
          display: 'flex',
          alignItems: 'center',
          gap: '14px',
          flexWrap: 'wrap',
          paddingTop: '8px',
          borderTop: `1px solid ${pal.divider}`,
        },
      },
        makeToggle('Backdrop', st.wpEnabled, pal.primary, pal.label, (v) => applyTheme({ wpEnabled: v })),
        makeToggle('Turbo Engine', st.turboMode, pal.primary, pal.label, (v) => applyTheme({ turboMode: v })),
        makeToggle('Response Card', st.responseCard, pal.primary, pal.label, (v) => applyTheme({ responseCard: v })),
        makeToggle('Cursor Glint', st.cursorGlint, pal.primary, pal.label, (v) => applyTheme({ cursorGlint: v })),
        makeToggle('Prism Rim', st.prismRim, pal.primary, pal.label, (v) => applyTheme({ prismRim: v })),
        makeToggle('UI Motion', st.uiAnimations, pal.primary, pal.label, (v) => applyTheme({ uiAnimations: v })),
        statusLine
      ),
      h('div', { style: { display: 'flex', alignItems: 'center', gap: '16px', flexWrap: 'wrap' } },
        makeSlider('Dim', 10, 92, st.dimming, '%', pal.primary, pal.muted, (v) => applyTheme({ dimming: v }, { debounceSave: true })),
        makeSlider('Blur', 0, 18, st.glassBlur, 'px', pal.primary, pal.muted, (v) => applyTheme({ glassBlur: v }, { debounceSave: true })),
        makeSlider('Saturation', 100, 220, st.glassSaturation, '%', pal.primary, pal.muted, (v) => applyTheme({ glassSaturation: v }, { debounceSave: true })),
        makeSlider('Specular', 0, 100, st.specularStrength, '%', pal.primary, pal.muted, (v) => applyTheme({ specularStrength: v }, { debounceSave: true }))
      ),
      importBox
    );

    const effUserAv = st.userAvatar === 'none' ? '' : (st.userAvatar || sanitizeImageDataUrl(mainTheme.userAvatar || ''));
    const effAgentAv = st.agentAvatar === 'none' ? '' : (st.agentAvatar || sanitizeImageDataUrl(mainTheme.agentAvatar || ''));

    function makeAvatarPreview(dataUri, borderColor, fallbackLetter) {
      const box = h('div', {
        textContent: dataUri ? '' : fallbackLetter,
        style: {
          width: '32px',
          height: '32px',
          borderRadius: `${st.avatarRadius}%`,
          border: `1.5px solid ${borderColor}`,
          backgroundColor: pal.btnBg,
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          fontSize: '11px',
          color: pal.muted,
          backgroundSize: 'cover',
          backgroundPosition: 'center',
          backgroundRepeat: 'no-repeat',
        },
      });
      if (dataUri) {
        const blobUrl = sanitizeCssUrl(toShortBlobUrl(dataUri));
        if (blobUrl) box.style.backgroundImage = `url("${blobUrl}")`;
      }
      return box;
    }

    const userAvBox = makeAvatarPreview(effUserAv, pal.primary, 'U');
    const agentAvBox = makeAvatarPreview(effAgentAv, pal.secondary, 'AI');

    const avatarsCard = h('div', {
      style: {
        border: `1px solid ${pal.border}`,
        background: pal.cardBg,
        borderRadius: '14px',
        padding: '14px 20px',
        marginBottom: '22px',
        boxShadow: pal.bevel,
        display: 'flex',
        flexDirection: 'column',
        gap: '10px',
      },
    },
      h('div', { style: { display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: '12px' } },
        h('div', null,
          h('div', { textContent: 'Chat Avatars (User & Agent)', style: { fontSize: '14px', fontWeight: '600', color: pal.heading, marginBottom: '2px' } }),
          h('div', { textContent: 'Center-cropped 192px WebP badges verified with Rust magic-byte checks.', style: { fontSize: '12px', color: pal.muted } })
        ),
        h('div', { style: { display: 'flex', alignItems: 'center', gap: '16px', flexWrap: 'wrap' } },
          h('div', { style: { display: 'flex', alignItems: 'center', gap: '8px' } },
            userAvBox,
            makeFileButton('User', 'image/webp,image/png,image/jpeg', pal, (file) => {
              compressImageToWebP(file, 192, true, 0.88, (dataUrl) => {
                if (!dataUrl) return;
                applyTheme({ userAvatar: dataUrl });
                renderStudio();
              });
            }),
            makeButton('Off', pal, { background: 'transparent', color: pal.muted, padding: '4px 8px' }, () => {
              applyTheme({ userAvatar: 'none' });
              renderStudio();
            })
          ),
          h('div', { style: { display: 'flex', alignItems: 'center', gap: '8px' } },
            agentAvBox,
            makeFileButton('Agent', 'image/webp,image/png,image/jpeg', pal, (file) => {
              compressImageToWebP(file, 192, true, 0.88, (dataUrl) => {
                if (!dataUrl) return;
                applyTheme({ agentAvatar: dataUrl });
                renderStudio();
              });
            }),
            makeButton('Off', pal, { background: 'transparent', color: pal.muted, padding: '4px 8px' }, () => {
              applyTheme({ agentAvatar: 'none' });
              renderStudio();
            })
          )
        )
      ),
      h('div', {
        style: {
          display: 'flex',
          alignItems: 'center',
          gap: '20px',
          flexWrap: 'wrap',
          paddingTop: '6px',
          borderTop: `1px solid ${pal.divider}`,
        },
      },
        makeSlider('Size', 22, 52, st.avatarSize, 'px', pal.primary, pal.muted, (v) => applyTheme({ avatarSize: v }, { debounceSave: true })),
        makeSlider('Radius', 0, 50, st.avatarRadius, '%', pal.primary, pal.muted, (v) => {
          userAvBox.style.borderRadius = `${v}%`;
          agentAvBox.style.borderRadius = `${v}%`;
          applyTheme({ avatarRadius: v }, { debounceSave: true });
        })
      )
    );

    const curFilter = window.__AG_THEME_PRESET_FILTER__ || 'all';
    const isDiscordPreset = (name) => String((THEMES[name] && THEMES[name].concept) || '').startsWith('Discord');
    const filteredKeys = THEME_KEYS.filter((name) => {
      const th = THEMES[name] || {};
      if (curFilter === 'discord') return isDiscordPreset(name);
      if (curFilter === 'glass') return !isDiscordPreset(name);
      if (curFilter === 'dark') return !th.isLight;
      if (curFilter === 'light') return Boolean(th.isLight);
      return true;
    });

    const filterPills = [
      { id: 'all', label: `All (${THEME_KEYS.length})` },
      { id: 'discord', label: `Discord (${THEME_KEYS.filter(isDiscordPreset).length})` },
      { id: 'glass', label: `Liquid Glass (${THEME_KEYS.filter((n) => !isDiscordPreset(n)).length})` },
      { id: 'dark', label: `Dark (${THEME_KEYS.filter((n) => !(THEMES[n] && THEMES[n].isLight)).length})` },
      { id: 'light', label: `Light (${THEME_KEYS.filter((n) => Boolean(THEMES[n] && THEMES[n].isLight)).length})` },
    ].map((f) => {
      const active = curFilter === f.id;
      return makeButton(f.label, pal, {
        padding: '4px 10px',
        borderRadius: '9999px',
        fontSize: '11.5px',
        background: active ? pal.primary : pal.btnBg,
        color: active ? (pal.isLight ? '#ffffff' : '#08101d') : pal.label,
        border: active ? `1px solid ${pal.primary}` : `1px solid ${pal.subtleBorder}`,
        fontWeight: active ? '600' : '500',
      }, () => {
        window.__AG_THEME_PRESET_FILTER__ = f.id;
        renderStudio();
      });
    });

    const presetCards = filteredKeys.map((name) => {
      const th = THEMES[name] || {};
      const isSelected = name === st.themeName && !hasAnyCustomBg;
      const wpThumb = th.wallpaper ? sanitizeCssUrl(toShortBlobUrl(th.wallpaper)) : '';
      const thumbBg = wpThumb
        ? `linear-gradient(180deg, rgba(0,0,0,0.12), rgba(10,14,24,0.82)), url("${wpThumb}")`
        : sanitizeCssToken(th.pureBg || th.bg, '#0b132b');

      const modeTag = h('span', {
        textContent: th.isLight ? 'LIGHT' : 'DARK',
        style: {
          position: 'absolute',
          top: '7px',
          right: '8px',
          fontSize: '9px',
          fontWeight: '700',
          letterSpacing: '0.5px',
          padding: '2px 6px',
          borderRadius: '9999px',
          background: th.isLight ? 'rgba(255, 255, 255, 0.85)' : 'rgba(8, 14, 28, 0.72)',
          color: th.isLight ? '#0f172a' : '#e2e8f0',
          border: `1px solid ${th.isLight ? 'rgba(15, 23, 42, 0.16)' : 'rgba(255, 255, 255, 0.20)'}`,
        },
      });

      return h('div', {
        dataset: { name },
        style: {
          borderRadius: '13px',
          border: isSelected ? `1.6px solid ${pal.primary}` : `1px solid ${pal.subtleBorder}`,
          background: isSelected ? pal.cardSelBg : pal.cardBg,
          overflow: 'hidden',
          cursor: 'pointer',
          display: 'flex',
          flexDirection: 'column',
          boxShadow: pal.bevel,
        },
        on: {
          click: (e) => {
            if (!isTrustedEvent(e)) return;
            applyTheme({
              themeName: name,
              bubbleName: name,
              wpMode: 'image',
              customWp: '',
              customMedia: '',
              wpEnabled: true,
            });
            renderStudio();
          },
        },
      },
        h('div', {
          style: {
            height: '58px',
            width: '100%',
            backgroundImage: thumbBg,
            backgroundSize: 'cover',
            backgroundPosition: sanitizeCssToken(th.bgPosition, 'center center'),
            position: 'relative',
            display: 'flex',
            alignItems: 'flex-end',
            padding: '7px 11px',
          },
        },
          modeTag,
          h('span', {
            textContent: name,
            style: {
              fontSize: '12.5px',
              fontWeight: '600',
              color: th.isLight ? '#0f172a' : '#ffffff',
              textShadow: th.isLight ? '0 1px 6px rgba(255,255,255,0.85)' : '0 1px 6px rgba(0,0,0,0.8)',
            },
          })
        ),
        h('div', { style: { padding: '8px 11px', display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: '6px' } },
          h('span', {
            textContent: th.concept || '',
            style: {
              fontSize: '11px',
              color: pal.muted,
              overflow: 'hidden',
              textOverflow: 'ellipsis',
              whiteSpace: 'nowrap',
            },
          }),
          h('div', { style: { color: pal.primary, display: 'inline-flex', flexShrink: '0' } }, isSelected ? createCheckIcon(15) : null)
        )
      );
    });

    const presetsSection = h('div', { style: { marginBottom: '24px' } },
      h('div', { style: { display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: '8px', marginBottom: '6px' } },
        h('div', { textContent: `Theme Presets (${THEME_KEYS.length})`, style: { fontSize: '15px', fontWeight: '600', color: pal.heading } }),
        h('div', { style: { display: 'flex', alignItems: 'center', gap: '6px', flexWrap: 'wrap' } }, filterPills)
      ),
      h('div', { textContent: 'Includes all 5 Liquid Glass presets + 22 Discord Nitro color themes (Dark & Light).', style: { fontSize: '12.5px', color: pal.muted, marginBottom: '12px' } }),
      h('div', { style: { display: 'grid', gridTemplateColumns: 'repeat(3, 1fr)', gap: '10px' } }, presetCards)
    );

    const activeBubbleTh = THEMES[st.bubbleName] || mainTheme;
    const inputCards = Object.entries(INPUT_STYLES).map(([key, item]) => {
      const isSelected = key === st.inputStyle;
      const outerBg = key === 'minimal'
        ? `linear-gradient(135deg, rgba(255,255,255,0.35), ${pal.border})`
        : key === 'prism'
        ? `linear-gradient(132deg, ${sanitizeCssToken(activeBubbleTh.rimTop, '#ffffff')}, ${sanitizeCssToken(activeBubbleTh.primary, '#38bdf8')}, ${sanitizeCssToken(activeBubbleTh.secondary, '#818cf8')})`
        : sanitizeCssToken(activeBubbleTh.frameBg, pal.border);
      const innerBg = key === 'crystal'
        ? sanitizeCssToken(activeBubbleTh.inputGlassBg, 'rgba(10, 18, 36, 0.48)')
        : sanitizeCssToken(activeBubbleTh.inputCardBg, 'rgba(13, 24, 46, 0.80)');

      return h('div', {
        dataset: { style: key },
        style: {
          borderRadius: '14px',
          border: isSelected ? `1.6px solid ${pal.primary}` : `1px solid ${pal.subtleBorder}`,
          background: isSelected ? pal.cardSelBg : pal.cardBg,
          padding: '15px 16px',
          cursor: 'pointer',
          display: 'flex',
          flexDirection: 'column',
          gap: '12px',
          boxShadow: pal.bevel,
        },
        on: {
          click: (e) => {
            if (!isTrustedEvent(e)) return;
            applyTheme({ inputStyle: key });
            renderStudio();
          },
        },
      },
        h('div', { style: { padding: '1.5px', borderRadius: '12px', background: outerBg } },
          h('div', {
            style: {
              background: innerBg,
              borderRadius: '10.5px',
              padding: '8px 12px',
              fontSize: '12px',
              color: activeBubbleTh.isLight ? '#475569' : '#94a3b8',
              display: 'flex',
              justifyContent: 'space-between',
              alignItems: 'center',
              boxShadow: 'inset 0 1px 0 rgba(255, 255, 255, 0.24)',
            },
          },
            h('span', { textContent: 'Ask anything...' }),
            h('span', {
              textContent: 'Send \u2192',
              style: { color: sanitizeCssToken(activeBubbleTh.primary, '#38bdf8'), fontSize: '11px', fontWeight: '600' },
            })
          )
        ),
        h('div', { style: { display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: '8px' } },
          h('div', null,
            h('div', { textContent: item.label, style: { fontSize: '13.5px', fontWeight: '500', color: pal.text } }),
            h('div', { textContent: item.desc, style: { fontSize: '11.5px', color: pal.muted } })
          ),
          h('div', { style: { color: pal.primary, display: 'inline-flex' } }, isSelected ? createCheckIcon(16) : null)
        )
      );
    });

    const composerSection = h('div', { style: { marginBottom: '24px' } },
      h('div', { textContent: 'Composer Glass Style', style: { fontSize: '15px', fontWeight: '600', color: pal.heading, marginBottom: '4px' } }),
      h('div', { textContent: 'Choose the liquid optical rim treatment around the chat composer & user bubble.', style: { fontSize: '12.5px', color: pal.muted, marginBottom: '12px' } }),
      h('div', { style: { display: 'grid', gridTemplateColumns: 'repeat(2, 1fr)', gap: '12px' } }, inputCards)
    );

    const bubbleCards = filteredKeys.map((name) => {
      const th = THEMES[name] || {};
      const isSelected = name === st.bubbleName;
      return h('div', {
        dataset: { name },
        style: {
          borderRadius: '13px',
          border: isSelected ? `1.6px solid ${pal.primary}` : `1px solid ${pal.subtleBorder}`,
          background: isSelected ? pal.cardSelBg : pal.cardBg,
          padding: '12px 12px 10px 12px',
          cursor: 'pointer',
          display: 'flex',
          flexDirection: 'column',
          justifyContent: 'space-between',
          gap: '10px',
          boxShadow: pal.bevel,
        },
        on: {
          click: (e) => {
            if (!isTrustedEvent(e)) return;
            applyTheme({ bubbleName: name });
            renderStudio();
          },
        },
      },
        h('div', { style: { display: 'flex', justifyContent: 'center', alignItems: 'center' } },
          h('div', {
            style: {
              width: '100%',
              height: '38px',
              padding: '1.25px',
              borderRadius: '12px',
              background: sanitizeCssToken(th.frameBg, pal.border),
              boxShadow: `0 4px 14px rgba(0,0,0,0.24), 0 0 10px ${sanitizeCssToken(th.glow, 'transparent')}`,
            },
          },
            h('div', {
              style: {
                width: '100%',
                height: '100%',
                borderRadius: '10.75px',
                background: sanitizeCssToken(th.bg, '#0f172a'),
                border: sanitizeCssToken(th.innerBorder, '1px solid rgba(255,255,255,0.12)'),
                boxShadow: 'inset 0 1px 0 rgba(255, 255, 255, 0.28)',
                display: 'flex',
                alignItems: 'center',
                padding: '0 12px',
              },
            },
              h('span', {
                textContent: 'Liquid Glass \u2728',
                style: { fontSize: '12px', fontWeight: '500', color: sanitizeCssToken(th.textColor, '#f8fafc') },
              })
            )
          )
        ),
        h('div', { style: { display: 'flex', justifyContent: 'space-between', alignItems: 'center' } },
          h('span', { textContent: name, style: { fontSize: '12.5px', fontWeight: '500', color: pal.text } }),
          h('div', { style: { color: pal.primary, display: 'inline-flex' } }, isSelected ? createCheckIcon(15) : null)
        )
      );
    });

    const bubblesSection = h('div', null,
      h('div', { textContent: 'User Chat Bubble Palette', style: { fontSize: '15px', fontWeight: '600', color: pal.heading, marginBottom: '4px' } }),
      h('div', { textContent: 'Mix and match user bubble tint independently from the active backdrop (follows preset filter above).', style: { fontSize: '12.5px', color: pal.muted, marginBottom: '12px' } }),
      h('div', { style: { display: 'grid', gridTemplateColumns: 'repeat(3, 1fr)', gap: '10px' } }, bubbleCards)
    );

    return [controlsCard, avatarsCard, presetsSection, composerSection, bubblesSection];
  }

  function buildMediaTab(st, pal) {
    const catalog = getMediaCatalog();
    const mediaStatus = window.__AG_THEME_MEDIA_STATUS__;

    const pickFromDisk = (kind) => {
      if (mediaStatus.busy) return;
      mediaStatus.busy = true;
      mediaStatus.isError = false;
      mediaStatus.text = kind === 'video'
        ? 'Opening native picker for MP4 / WebM video...'
        : 'Opening native picker for Image / GIF / WebP...';
      renderStudio();

      invokeDaemonAction({ action: 'pickMedia', kind }).then((res) => {
        mediaStatus.busy = false;
        if (!res || !res.ok) {
          mediaStatus.isError = true;
          mediaStatus.text = (res && res.error) ? res.error : 'Failed importing media.';
          renderStudio();
          return;
        }
        if (res.canceled) {
          mediaStatus.isError = false;
          mediaStatus.text = 'Canceled.';
          renderStudio();
          return;
        }
        const item = res.item;
        if (item && item.fileName) {
          mediaStatus.isError = false;
          mediaStatus.text = `Applied ${item.name || item.fileName} (${formatBytes(item.size)}).`;
          if (item.kind === 'video') {
            applyTheme({
              wpMode: 'video',
              customVideo: item.fileName,
              videoPaused: false,
              wpEnabled: true,
            });
          } else {
            applyTheme({
              wpMode: 'image',
              customMedia: item.fileName,
              customWp: '',
              wpEnabled: true,
            });
          }
        }
        renderStudio();
      });
    };

    const modeBtnStyle = (active) => ({
      background: active ? pal.primary : pal.btnBg,
      color: active ? (pal.isLight ? '#ffffff' : '#08101d') : pal.text,
      border: active ? `1px solid ${pal.primary}` : `1px solid ${pal.subtleBorder}`,
      fontWeight: active ? '600' : '500',
    });

    const isVideoMode = st.wpMode === 'video';
    const items = isVideoMode ? catalog.videos : catalog.images;

    const mediaHeaderCard = h('div', {
      style: {
        border: `1px solid ${pal.border}`,
        background: pal.cardBg,
        borderRadius: '14px',
        padding: '16px 20px',
        marginBottom: '18px',
        boxShadow: pal.bevel,
        display: 'flex',
        flexDirection: 'column',
        gap: '12px',
      },
    },
      h('div', { style: { display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: '10px' } },
        h('div', null,
          h('div', { textContent: 'Custom Images, Animated GIFs & Live Video Wallpapers', style: { fontSize: '14.5px', fontWeight: '600', color: pal.heading, marginBottom: '2px' } }),
          h('div', { textContent: 'Streamed via same-origin CDP Fetch (206 Range, 0 HTTP listening ports, CSP intact, strict magic-byte checks).', style: { fontSize: '12px', color: pal.muted } })
        ),
        h('div', { style: { display: 'flex', alignItems: 'center', gap: '6px' } },
          makeButton(`Images / GIF (${catalog.images.length})`, pal, modeBtnStyle(!isVideoMode), () => {
            applyTheme({ wpMode: 'image' });
            renderStudio();
          }),
          makeButton(`Live Videos (${catalog.videos.length})`, pal, modeBtnStyle(isVideoMode), () => {
            applyTheme({ wpMode: 'video' });
            renderStudio();
          })
        )
      ),
      h('div', {
        style: {
          display: 'flex',
          alignItems: 'center',
          gap: '8px',
          flexWrap: 'wrap',
          paddingTop: '8px',
          borderTop: `1px solid ${pal.divider}`,
        },
      },
        makeButton('Import Image / GIF (Disk)', pal, {
          border: `1px solid ${pal.primary}`,
        }, () => pickFromDisk('image'), mediaStatus.busy),
        makeButton('Import Video MP4 / WebM (Disk)', pal, {
          border: `1px solid ${pal.secondary}`,
        }, () => pickFromDisk('video'), mediaStatus.busy),
        makeFileButton('Quick 2K WebP (Inline)', 'image/webp,image/png,image/jpeg', pal, (file) => {
          mediaStatus.text = 'Compressing to 2K WebP...';
          mediaStatus.isError = false;
          renderStudio();
          compressImageToWebP(file, 2560, false, 0.86, (dataUrl) => {
            if (!dataUrl) {
              mediaStatus.isError = true;
              mediaStatus.text = 'Unsupported image format.';
              renderStudio();
              return;
            }
            mediaStatus.isError = false;
            mediaStatus.text = 'Applied inline 2K WebP wallpaper.';
            applyTheme({ wpMode: 'image', customMedia: '', customWp: dataUrl, wpEnabled: true });
            renderStudio();
          });
        }),
        makeButton('Refresh', pal, null, () => {
          invokeDaemonAction({ action: 'listMedia' }).then(() => renderStudio());
        }, mediaStatus.busy),
        (st.customMedia || st.customVideo || st.customWp) ? makeButton('Reset to Preset', pal, {
          color: pal.dangerText,
          border: '1px solid rgba(239, 68, 68, 0.35)',
        }, () => {
          applyTheme({ wpMode: 'image', customMedia: '', customVideo: '', customWp: '' });
          mediaStatus.text = 'Restored theme preset backdrop.';
          mediaStatus.isError = false;
          renderStudio();
        }) : null
      ),
      mediaStatus.text ? h('div', {
        textContent: mediaStatus.text,
        style: {
          fontSize: '12px',
          color: mediaStatus.isError ? pal.dangerText : pal.okText,
        },
      }) : null,
      (isVideoMode || st.customVideo) ? h('div', {
        style: {
          display: 'flex',
          alignItems: 'center',
          gap: '14px',
          flexWrap: 'wrap',
          paddingTop: '8px',
          borderTop: `1px solid ${pal.divider}`,
        },
      },
        makeButton(st.videoPaused ? 'Resume Video' : 'Pause Video', pal, null, () => {
          applyTheme({ videoPaused: !st.videoPaused });
          renderStudio();
        }),
        makeSlider('Video Speed', 25, 200, st.videoSpeed, '%', pal.primary, pal.muted, (v) => {
          applyTheme({ videoSpeed: v }, { debounceSave: true });
        }),
        h('span', {
          textContent: st.customVideo ? `Active: ${st.customVideo} (auto-pauses when minimized)` : 'No video selected yet',
          style: { fontSize: '11.5px', color: pal.muted },
        })
      ) : null
    );

    const mediaCards = items.map((item) => {
      const url = resolveVirtualMediaUrl(item.fileName);
      const isActive = isVideoMode
        ? (st.wpMode === 'video' && st.customVideo === item.fileName)
        : (st.wpMode === 'image' && st.customMedia === item.fileName);

      let previewEl;
      if (isVideoMode) {
        const vidPreview = h('video', {
          src: url,
          muted: true,
          loop: true,
          playsInline: true,
          preload: 'metadata',
          style: {
            width: '100%',
            height: '100%',
            objectFit: 'cover',
            display: 'block',
          },
        });
        previewEl = h('div', {
          style: { height: '104px', width: '100%', position: 'relative', background: '#070b14', overflow: 'hidden' },
          on: {
            mouseenter: () => { try { const p = vidPreview.play(); if (p && p.catch) p.catch(() => {}); } catch (e) {} },
            mouseleave: () => { try { vidPreview.pause(); } catch (e) {} },
          },
        }, vidPreview);
      } else {
        previewEl = h('div', {
          style: { height: '104px', width: '100%', position: 'relative', background: '#070b14', overflow: 'hidden' },
        },
          h('img', {
            src: url,
            style: { width: '100%', height: '100%', objectFit: 'cover', display: 'block' },
          })
        );
      }

      const typeBadge = h('span', {
        textContent: isVideoMode ? 'VIDEO' : (item.animated ? 'ANIMATED' : 'IMAGE'),
        style: {
          position: 'absolute',
          top: '8px',
          left: '8px',
          fontSize: '9.5px',
          fontWeight: '700',
          padding: '2px 7px',
          borderRadius: '9999px',
          background: 'rgba(8, 14, 28, 0.78)',
          color: '#f8fafc',
          border: '1px solid rgba(255, 255, 255, 0.22)',
        },
      });
      previewEl.appendChild(typeBadge);

      const mediaConfirmKey = `media:${item.fileName}`;
      const mediaArmed = isDeleteArmed(mediaConfirmKey);
      const delBtn = h('button', {
        type: 'button',
        textContent: mediaArmed ? 'Confirm?' : 'Delete',
        style: {
          padding: '3px 8px',
          borderRadius: '7px',
          background: mediaArmed ? 'rgba(220, 38, 38, 0.85)' : 'rgba(239, 68, 68, 0.16)',
          border: '1px solid rgba(239, 68, 68, 0.45)',
          color: mediaArmed ? '#ffffff' : pal.dangerText,
          fontSize: '11px',
          fontWeight: mediaArmed ? '600' : '500',
          cursor: 'pointer',
        },
        on: {
          click: (e) => {
            if (!isTrustedEvent(e)) return;
            e.stopPropagation();
            if (!armOrConfirmDelete(mediaConfirmKey)) return;
            invokeDaemonAction({ action: 'deleteMedia', fileName: item.fileName }).then((res) => {
              if (res && res.ok) {
                if (st.customMedia === item.fileName) applyTheme({ customMedia: '' }, { skipSave: true });
                if (st.customVideo === item.fileName) applyTheme({ customVideo: '', wpMode: 'image' }, { skipSave: true });
                mediaStatus.isError = false;
                mediaStatus.text = `Deleted ${item.name || item.fileName}.`;
              } else {
                mediaStatus.isError = true;
                mediaStatus.text = (res && res.error) ? res.error : 'Failed deleting file.';
              }
              renderStudio();
            });
          },
        },
      });

      return h('div', {
        style: {
          borderRadius: '14px',
          border: isActive ? `1.6px solid ${pal.primary}` : `1px solid ${pal.subtleBorder}`,
          background: isActive ? pal.cardSelBg : pal.cardBg,
          overflow: 'hidden',
          cursor: 'pointer',
          display: 'flex',
          flexDirection: 'column',
          boxShadow: pal.bevel,
        },
        on: {
          click: (e) => {
            if (!isTrustedEvent(e)) return;
            if (isVideoMode) {
              applyTheme({ wpMode: 'video', customVideo: item.fileName, videoPaused: false, wpEnabled: true });
            } else {
              applyTheme({ wpMode: 'image', customMedia: item.fileName, customWp: '', wpEnabled: true });
            }
            renderStudio();
          },
        },
      },
        previewEl,
        h('div', {
          style: {
            padding: '9px 12px',
            display: 'flex',
            justifyContent: 'space-between',
            alignItems: 'center',
            gap: '8px',
          },
        },
          h('div', { style: { minWidth: '0', flex: '1' } },
            h('div', {
              textContent: item.name || item.fileName,
              title: item.fileName,
              style: {
                fontSize: '12.5px',
                fontWeight: '500',
                color: pal.text,
                overflow: 'hidden',
                textOverflow: 'ellipsis',
                whiteSpace: 'nowrap',
              },
            }),
            h('div', {
              textContent: `${formatBytes(item.size)} \u2022 ${item.mime || ''}`,
              style: { fontSize: '11px', color: pal.muted },
            })
          ),
          h('div', { style: { display: 'flex', alignItems: 'center', gap: '6px' } },
            isActive ? h('span', { style: { color: pal.primary, display: 'inline-flex' } }, createCheckIcon(15)) : null,
            delBtn
          )
        )
      );
    });

    const librarySection = h('div', { style: { marginBottom: '24px' } },
      h('div', {
        textContent: isVideoMode ? `Saved Video Library (${catalog.videos.length})` : `Saved Image & GIF Library (${catalog.images.length})`,
        style: { fontSize: '15px', fontWeight: '600', color: pal.heading, marginBottom: '4px' },
      }),
      h('div', {
        textContent: isVideoMode
          ? 'Hover any video card to preview; click to set as your live wallpaper (up to 100 MB MP4/WebM).'
          : 'Supports high-resolution PNG/JPG/WebP and animated GIF/WebP stored securely in themes/media/.',
        style: { fontSize: '12.5px', color: pal.muted, marginBottom: '12px' },
      }),
      mediaCards.length > 0
        ? h('div', { style: { display: 'grid', gridTemplateColumns: 'repeat(2, 1fr)', gap: '12px' } }, mediaCards)
        : h('div', {
          textContent: isVideoMode
            ? 'No saved videos yet. Click "Import Video MP4 / WebM (Disk)" above or run: ag-theme media add <file.mp4>'
            : 'No saved images or GIFs yet. Click "Import Image / GIF (Disk)" above or run: ag-theme media add <file.gif>',
          style: {
            padding: '20px',
            borderRadius: '14px',
            border: `1px dashed ${pal.border}`,
            background: pal.cardBg,
            color: pal.muted,
            fontSize: '12.5px',
            textAlign: 'center',
          },
        })
    );

    const animCards = Object.entries(BG_ANIMATIONS).map(([key, item]) => {
      const isSelected = st.bgAnimation === key;
      return h('div', {
        style: {
          borderRadius: '12px',
          border: isSelected ? `1.6px solid ${pal.primary}` : `1px solid ${pal.subtleBorder}`,
          background: isSelected ? pal.cardSelBg : pal.cardBg,
          padding: '12px 14px',
          cursor: 'pointer',
          display: 'flex',
          justifyContent: 'space-between',
          alignItems: 'center',
          gap: '8px',
          boxShadow: pal.bevel,
        },
        on: {
          click: (e) => {
            if (!isTrustedEvent(e)) return;
            applyTheme({ bgAnimation: key, wpEnabled: true });
            renderStudio();
          },
        },
      },
        h('div', null,
          h('div', { textContent: item.label, style: { fontSize: '13px', fontWeight: '600', color: pal.text, marginBottom: '2px' } }),
          h('div', { textContent: item.desc, style: { fontSize: '11.5px', color: pal.muted } })
        ),
        h('div', { style: { color: pal.primary, display: 'inline-flex' } }, isSelected ? createCheckIcon(16) : null)
      );
    });

    const animSection = h('div', {
      style: {
        border: `1px solid ${pal.border}`,
        background: pal.cardBg,
        borderRadius: '14px',
        padding: '16px 20px',
        boxShadow: pal.bevel,
        display: 'flex',
        flexDirection: 'column',
        gap: '12px',
      },
    },
      h('div', null,
        h('div', { textContent: 'Ambient Animations & Visual FX', style: { fontSize: '15px', fontWeight: '600', color: pal.heading, marginBottom: '2px' } }),
        h('div', { textContent: 'Combine GPU-composited Aurora/Breathe or 30 FPS Bokeh/Ripples with any preset, image, GIF, or video.', style: { fontSize: '12px', color: pal.muted } })
      ),
      h('div', { style: { display: 'grid', gridTemplateColumns: 'repeat(2, 1fr)', gap: '10px' } }, animCards),
      h('div', {
        style: {
          display: 'flex',
          alignItems: 'center',
          gap: '18px',
          flexWrap: 'wrap',
          paddingTop: '8px',
          borderTop: `1px solid ${pal.divider}`,
        },
      },
        makeSlider('FX Speed', 25, 200, st.animSpeed, '%', pal.primary, pal.muted, (v) => applyTheme({ animSpeed: v }, { debounceSave: true })),
        makeSlider('FX Intensity', 10, 100, st.animIntensity, '%', pal.primary, pal.muted, (v) => applyTheme({ animIntensity: v }, { debounceSave: true })),
        makeToggle('UI Micro-Animations', st.uiAnimations, pal.primary, pal.label, (v) => applyTheme({ uiAnimations: v }))
      )
    );

    return [mediaHeaderCard, librarySection, animSection];
  }

  function buildShortcutsTab(pal) {
    const draft = window.__AG_THEME_STUDIO_DRAFT__;
    const shortcuts = getShortcutsList();

    const previewBox = h('div', {
      style: {
        width: '72px',
        height: '72px',
        borderRadius: draft.shape === 'circle' ? '50%' : (draft.shape === 'squircle' ? '18px' : '6px'),
        border: `1.5px solid ${pal.border}`,
        backgroundColor: pal.inputBg,
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        overflow: 'hidden',
        flexShrink: '0',
        color: pal.primary,
      },
    },
      draft.pngDataUri
        ? h('img', { src: draft.pngDataUri, style: { width: '100%', height: '100%', objectFit: 'cover' } })
        : createDropletIcon(28)
    );

    const nameInput = h('input', {
      id: 'ag-theme-shortcut-name-input',
      type: 'text',
      value: draft.name,
      maxLength: 64,
      placeholder: 'e.g. Antigravity (My Glass)',
      style: {
        width: '100%',
        boxSizing: 'border-box',
        padding: '8px 12px',
        borderRadius: '10px',
        background: pal.inputBg,
        color: pal.text,
        border: `1px solid ${pal.border}`,
        fontSize: '13px',
      },
      on: {
        input: (e) => {
          draft.name = e.target.value;
        },
      },
    });

    const shapeBtn = (shapeKey, label) => makeButton(
      label,
      pal,
      {
        padding: '4px 10px',
        background: draft.shape === shapeKey ? pal.primary : pal.btnBg,
        color: draft.shape === shapeKey ? (pal.isLight ? '#ffffff' : '#08101d') : pal.text,
        border: draft.shape === shapeKey ? `1px solid ${pal.primary}` : `1px solid ${pal.subtleBorder}`,
        fontWeight: draft.shape === shapeKey ? '600' : '500',
      },
      () => {
        draft.shape = shapeKey;
        if (draft.rawDataUrl) {
          renderShortcutIconPng(draft.rawDataUrl, draft.shape, (pngUri) => {
            draft.pngDataUri = pngUri;
            renderStudio();
          });
        } else {
          renderStudio();
        }
      }
    );

    const createCard = h('div', {
      style: {
        border: `1px solid ${pal.border}`,
        background: pal.cardBg,
        borderRadius: '14px',
        padding: '18px 20px',
        marginBottom: '20px',
        boxShadow: pal.bevel,
        display: 'flex',
        flexDirection: 'column',
        gap: '14px',
      },
    },
      h('div', null,
        h('div', { textContent: 'Create Custom Desktop Shortcut', style: { fontSize: '15px', fontWeight: '600', color: pal.heading, marginBottom: '2px' } }),
        h('div', {
          textContent: 'Set your own custom shortcut name and custom icon image (converted natively in Rust to a 256px Windows .ico). Original Antigravity shortcuts are never touched.',
          style: { fontSize: '12px', color: pal.muted },
        })
      ),
      h('div', { style: { display: 'flex', alignItems: 'center', gap: '16px', flexWrap: 'wrap' } },
        previewBox,
        h('div', { style: { flex: '1', minWidth: '240px', display: 'flex', flexDirection: 'column', gap: '10px' } },
          h('div', null,
            h('div', { textContent: 'Shortcut Name', style: { fontSize: '12px', fontWeight: '500', color: pal.label, marginBottom: '4px' } }),
            nameInput
          ),
          h('div', { style: { display: 'flex', alignItems: 'center', gap: '8px', flexWrap: 'wrap' } },
            makeFileButton('Choose Icon Image', 'image/png,image/jpeg,image/webp,image/gif,image/bmp', pal, (file) => {
              const reader = new FileReader();
              reader.onload = () => {
                const rawUrl = String(reader.result || '');
                draft.rawDataUrl = rawUrl;
                renderShortcutIconPng(rawUrl, draft.shape, (pngUri) => {
                  if (!pngUri) {
                    draft.isError = true;
                    draft.message = 'Could not decode selected icon image.';
                  } else {
                    draft.pngDataUri = pngUri;
                    draft.isError = false;
                    draft.message = 'Icon preview ready (256x256 PNG-in-ICO).';
                  }
                  renderStudio();
                });
              };
              reader.readAsDataURL(file);
            }),
            shapeBtn('squircle', 'Squircle'),
            shapeBtn('circle', 'Circle'),
            shapeBtn('square', 'Square'),
            draft.pngDataUri ? makeButton('Default Icon', pal, { padding: '4px 10px' }, () => {
              draft.rawDataUrl = '';
              draft.pngDataUri = '';
              draft.message = 'Switched back to default Antigravity icon.';
              draft.isError = false;
              renderStudio();
            }) : null
          )
        )
      ),
      h('div', {
        style: {
          display: 'flex',
          justifyContent: 'space-between',
          alignItems: 'center',
          flexWrap: 'wrap',
          gap: '12px',
          paddingTop: '10px',
          borderTop: `1px solid ${pal.divider}`,
        },
      },
        makeToggle('Also add to Start Menu', draft.alsoStartMenu, pal.primary, pal.label, (v) => {
          draft.alsoStartMenu = v;
        }),
        h('div', { style: { display: 'flex', alignItems: 'center', gap: '10px' } },
          draft.message ? h('span', {
            textContent: draft.message,
            style: { fontSize: '12px', color: draft.isError ? pal.dangerText : pal.okText },
          }) : null,
          h('button', {
            type: 'button',
            textContent: draft.busy ? 'Creating...' : 'Create Shortcut',
            disabled: draft.busy,
            style: {
              padding: '7px 16px',
              borderRadius: '10px',
              background: pal.primary,
              color: pal.isLight ? '#ffffff' : '#08101d',
              fontWeight: '600',
              fontSize: '12.5px',
              border: 'none',
              cursor: draft.busy ? 'not-allowed' : 'pointer',
              opacity: draft.busy ? '0.65' : '1',
            },
            on: {
              click: (e) => {
                if (!isTrustedEvent(e)) return;
                if (draft.busy) return;
                const cleanName = (draft.name || '').trim();
                if (!cleanName) {
                  draft.isError = true;
                  draft.message = 'Please enter a shortcut name.';
                  renderStudio();
                  return;
                }
                draft.busy = true;
                draft.isError = false;
                draft.message = 'Creating dedicated shortcut...';
                renderStudio();
                invokeDaemonAction({
                  action: 'createShortcut',
                  name: cleanName,
                  iconPngDataUri: draft.pngDataUri || '',
                  alsoStartMenu: Boolean(draft.alsoStartMenu),
                }).then((res) => {
                  draft.busy = false;
                  if (res && res.ok) {
                    const count = Array.isArray(res.created) ? res.created.length : 1;
                    draft.isError = false;
                    draft.message = `Created ${count} shortcut(s) for "${cleanName}".`;
                  } else {
                    draft.isError = true;
                    draft.message = (res && res.error) ? res.error : 'Shortcut creation failed.';
                  }
                  renderStudio();
                });
              },
            },
          })
        )
      )
    );

    const listRows = shortcuts.map((sc) => h('div', {
      style: {
        borderRadius: '12px',
        border: `1px solid ${pal.subtleBorder}`,
        background: pal.cardBg,
        padding: '12px 14px',
        display: 'flex',
        justifyContent: 'space-between',
        alignItems: 'center',
        gap: '12px',
        boxShadow: pal.bevel,
      },
    },
      h('div', { style: { minWidth: '0', flex: '1' } },
        h('div', { style: { display: 'flex', alignItems: 'center', gap: '8px', flexWrap: 'wrap' } },
          h('span', { textContent: sc.name || 'Custom Shortcut', style: { fontSize: '13.5px', fontWeight: '600', color: pal.heading } }),
          sc.hasCustomIcon ? h('span', {
            textContent: 'Custom Icon',
            style: {
              fontSize: '10px',
              padding: '2px 7px',
              borderRadius: '9999px',
              background: pal.glow,
              color: pal.primary,
              border: `1px solid ${pal.border}`,
              fontWeight: '600',
            },
          }) : null,
          sc.exists === false ? h('span', {
            textContent: 'Missing on Disk',
            style: {
              fontSize: '10px',
              padding: '2px 7px',
              borderRadius: '9999px',
              background: 'rgba(239, 68, 68, 0.14)',
              color: pal.dangerText,
              border: '1px solid rgba(239, 68, 68, 0.32)',
            },
          }) : null
        ),
        h('div', {
          textContent: sc.path || '',
          style: {
            fontSize: '11.5px',
            color: pal.muted,
            fontFamily: 'ui-monospace, Consolas, monospace',
            marginTop: '3px',
            wordBreak: 'break-all',
          },
        })
      ),
      (() => {
        const scConfirmKey = `shortcut:${sc.path}`;
        const scArmed = isDeleteArmed(scConfirmKey);
        return makeButton(scArmed ? 'Confirm Remove?' : 'Remove', pal, {
          background: scArmed ? 'rgba(220, 38, 38, 0.85)' : 'rgba(239, 68, 68, 0.14)',
          border: '1px solid rgba(239, 68, 68, 0.42)',
          color: scArmed ? '#ffffff' : pal.dangerText,
          fontWeight: scArmed ? '600' : '500',
          padding: '5px 10px',
        }, () => {
          if (!armOrConfirmDelete(scConfirmKey)) return;
          invokeDaemonAction({ action: 'deleteShortcut', path: sc.path }).then((res) => {
            if (res && res.ok) {
              draft.isError = false;
              draft.message = `Removed shortcut "${sc.name}".`;
            } else {
              draft.isError = true;
              draft.message = (res && res.error) ? res.error : 'Failed removing shortcut.';
            }
            renderStudio();
          });
        });
      })()
    ));

    const listSection = h('div', null,
      h('div', {
        style: { display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: '10px' },
      },
        h('div', null,
          h('div', { textContent: `Tracked Custom Shortcuts (${shortcuts.length})`, style: { fontSize: '15px', fontWeight: '600', color: pal.heading, marginBottom: '2px' } }),
          h('div', { textContent: 'Only shortcuts recorded in install_manifest.json can be managed or removed here.', style: { fontSize: '12px', color: pal.muted } })
        ),
        makeButton('Refresh', pal, null, () => {
          invokeDaemonAction({ action: 'listMedia' }).then(() => renderStudio());
        })
      ),
      listRows.length > 0
        ? h('div', { style: { display: 'flex', flexDirection: 'column', gap: '10px' } }, listRows)
        : h('div', {
          textContent: 'No tracked custom shortcuts recorded yet. Create one above with your favorite name and icon!',
          style: {
            padding: '20px',
            borderRadius: '14px',
            border: `1px dashed ${pal.border}`,
            background: pal.cardBg,
            color: pal.muted,
            fontSize: '12.5px',
            textAlign: 'center',
          },
        })
    );

    return [createCard, listSection];
  }

  function renderStudio() {
    const st = getState();
    const mainTheme = THEMES[st.themeName] || THEMES[DEFAULT_THEME_KEY] || {};
    const pal = getPalette(mainTheme);
    const activeTab = window.__AG_THEME_STUDIO_TAB__ || 'theme';

    const dialog = document.getElementById('ag-theme-modal-dialog');
    const header = document.getElementById('ag-theme-modal-header');
    const tabBar = document.getElementById('ag-theme-modal-tabs');
    const titleEl = document.getElementById('ag-theme-modal-title');
    const iconEl = document.getElementById('ag-theme-modal-icon');
    const badgeEl = document.getElementById('ag-theme-modal-badge');
    const secPill = document.getElementById('ag-theme-security-pill');
    const closeBtn = document.getElementById('ag-theme-modal-close');
    const body = document.getElementById('ag-theme-modal-body');

    if (dialog) {
      dialog.style.background = pal.modalBg;
      dialog.style.border = `1.2px solid ${pal.border}`;
      dialog.style.boxShadow = `${pal.bevel}, 0 24px 68px rgba(0, 0, 0, ${pal.isLight ? '0.24' : '0.84'}), 0 0 36px ${pal.glow}`;
    }
    if (header) {
      header.style.background = pal.modalHeaderBg;
      header.style.borderBottom = `1px solid ${pal.divider}`;
    }
    if (titleEl) titleEl.style.color = pal.heading;
    if (iconEl) iconEl.style.color = pal.primary;
    if (badgeEl) {
      badgeEl.style.background = pal.glow;
      badgeEl.style.color = pal.primary;
      badgeEl.style.border = `1px solid ${pal.border}`;
    }
    if (secPill) {
      secPill.style.background = pal.isLight ? 'rgba(16, 185, 129, 0.14)' : 'rgba(52, 211, 153, 0.14)';
      secPill.style.color = pal.okText;
      secPill.style.border = `1px solid ${pal.isLight ? 'rgba(16, 185, 129, 0.30)' : 'rgba(52, 211, 153, 0.28)'}`;
    }
    if (closeBtn) {
      closeBtn.style.background = pal.btnBg;
      closeBtn.style.border = `1px solid ${pal.subtleBorder}`;
      closeBtn.style.color = pal.label;
    }

    if (tabBar) {
      tabBar.style.background = pal.modalHeaderBg;
      tabBar.style.borderBottom = `1px solid ${pal.divider}`;
      clearNode(tabBar);
      const tabs = [
        { id: 'theme', label: 'Theme & Glass' },
        { id: 'media', label: 'Images, Video & FX' },
        { id: 'shortcuts', label: 'Custom Shortcuts' },
      ];
      for (const t of tabs) {
        const isCur = activeTab === t.id;
        tabBar.appendChild(h('button', {
          type: 'button',
          textContent: t.label,
          style: {
            padding: '6px 14px',
            borderRadius: '9999px',
            background: isCur ? pal.primary : pal.btnBg,
            color: isCur ? (pal.isLight ? '#ffffff' : '#08101d') : pal.label,
            border: isCur ? `1px solid ${pal.primary}` : `1px solid ${pal.subtleBorder}`,
            fontSize: '12.5px',
            fontWeight: isCur ? '600' : '500',
            cursor: 'pointer',
          },
          on: {
            click: (e) => {
              if (!isTrustedEvent(e)) return;
              window.__AG_THEME_STUDIO_TAB__ = t.id;
              renderStudio();
            },
          },
        }));
      }
    }

    if (!body) return;
    clearNode(body);

    let sections;
    if (activeTab === 'media') {
      sections = buildMediaTab(st, pal);
    } else if (activeTab === 'shortcuts') {
      sections = buildShortcutsTab(pal);
    } else {
      sections = buildThemeTab(st, mainTheme, pal);
    }

    const scrollContainer = h('div', {
      style: {
        padding: '20px 26px 40px 26px',
        maxWidth: '880px',
        margin: '0 auto',
        color: pal.text,
      },
    }, sections);

    body.appendChild(scrollContainer);
  }

  window.__AG_THEME_ON_CATALOG_UPDATE__ = () => {
    const bd = document.getElementById('ag-theme-modal-backdrop');
    if (!bd || bd.style.display === 'none') return;
    const activeEl = document.activeElement;
    if (activeEl && (activeEl.tagName === 'INPUT' || activeEl.tagName === 'TEXTAREA')) {
      return;
    }
    renderStudio();
  };

  backdrop.style.display = 'flex';
  renderStudio();
  const focusDialog = document.getElementById('ag-theme-modal-dialog');
  if (focusDialog && typeof focusDialog.focus === 'function') {
    try { focusDialog.focus({ preventScroll: true }); } catch (e) {}
  }
  invokeDaemonAction({ action: 'listMedia' }).then(() => {
    const bd = document.getElementById('ag-theme-modal-backdrop');
    const activeEl = document.activeElement;
    if (bd && bd.style.display !== 'none' && !(activeEl && (activeEl.tagName === 'INPUT' || activeEl.tagName === 'TEXTAREA'))) {
      renderStudio();
    }
  });
}
