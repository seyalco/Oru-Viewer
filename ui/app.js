const I18N = {
  en: {
    appTitle: 'Oru Viewer',
    tabLibrary: 'Library',
    tabReader: 'Reader',
    tabSubs: 'Subscriptions',
    tabSettings: 'Settings',
    importOru: '+ Import .oru',
    openOru: 'Open Path',
    toc: 'TOC',
    notes: 'Notes',
    bookmarks: 'Bookmarks',
    aiTranslate: 'AI Translate',
    bookmark: '★ Bookmark',
    resetState: 'Reset State',
    noBookOpen: 'Open or import any .oru book from the Library to begin reading.',
    saveNote: 'Save Note',
    translateNow: 'Translate',
    addSub: 'Serverless Subscriptions (oru-feed.json)',
    subHint: 'Subscribe directly to any static oru-feed.json URL. Updates are verified with SHA-256 while preserving your highlights and reading position.',
    syncFeed: 'Subscribe & Sync',
    appearance: 'Appearance & Reading Comfort',
    themeLabel: 'Theme',
    fontScale: 'Font Scale (%)',
    typoOverride: 'Enable Reader Typography Override',
    einkMode: 'E-Ink / Low-Motion Mode',
    allowEmbeds: 'Allow declared external embeds (e.g. YouTube in manifest.permissions.network)',
    aiSettings: 'BYOK AI Translation (Host-Only Keyring)',
    networkSettings: 'Network & Proxy',
    saveSettings: 'Save Settings',
    exportBackup: 'Export State Backup (JSON)',
  },
  fa: {
    appTitle: 'اورو ویور',
    tabLibrary: 'کتابخانه',
    tabReader: 'مطالعه',
    tabSubs: 'اشتراک‌ها',
    tabSettings: 'تنظیمات',
    importOru: '+ افزودن .oru',
    openOru: 'باز کردن مسیر',
    toc: 'فهرست',
    notes: 'یادداشت‌ها',
    bookmarks: 'نشانک‌ها',
    aiTranslate: 'ترجمه هوش مصنوعی',
    bookmark: '★ نشانک',
    resetState: 'بازنشانی وضعیت',
    noBookOpen: 'برای شروع مطالعه، یک کتاب .oru را از کتابخانه وارد یا باز کنید.',
    saveNote: 'ذخیره یادداشت',
    translateNow: 'ترجمه کن',
    addSub: 'لینک‌های اشتراک بدون سرور (oru-feed.json)',
    subHint: 'مستقیماً به هر لینک استاتیک oru-feed.json مشترک شوید. آپدیت‌ها با SHA-256 بررسی می‌شوند و یادداشت‌های شما حفظ می‌ماند.',
    syncFeed: 'افزودن و همگام‌سازی',
    appearance: 'ظاهر و راحتی مطالعه',
    themeLabel: 'پوسته',
    fontScale: 'بزرگ‌نمایی فونت (%)',
    typoOverride: 'فعال‌سازی تنظیمات تایپوگرافی خواننده',
    einkMode: 'حالت E-Ink / بدون انیمیشن',
    allowEmbeds: 'اجازه نمایش امبدهای خارجی اعلام‌شده (مثل یوتیوب در manifest)',
    aiSettings: 'ترجمه با هوش مصنوعی شخصی (BYOK در هسته امن)',
    networkSettings: 'شبکه و پروکسی',
    saveSettings: 'ذخیره تنظیمات',
    exportBackup: 'خروجی پشتیبان وضعیت (JSON)',
  },
};

const isTauri = () => Boolean(window.__TAURI__ && window.__TAURI__.core && window.__TAURI__.core.invoke);

function bookAssetUrl(bookId, archivePath) {
  const [rawPath, hashPart] = String(archivePath || '').split('#');
  const cleanPath = rawPath.replace(/^\/+/, '');
  const hashSuffix = hashPart ? `#${hashPart}` : '';
  const encodedId = encodeURIComponent(bookId);
  if (isTauri()) {
    // Tauri v2 maps custom URI schemes to http://<scheme>.localhost on Android & Windows,
    // and <scheme>://localhost on Linux, macOS, and iOS.
    const ua = navigator.userAgent || '';
    const usesHttpLocalhost = /Android|Windows/i.test(ua);
    const origin = usesHttpLocalhost ? 'http://oru.localhost' : 'oru://localhost';
    return `${origin}/${encodedId}/${cleanPath}${hashSuffix}`;
  }
  return `/books/${encodedId}/${cleanPath}${hashSuffix}`;
}

async function httpJson(path, opts = {}) {
  const res = await fetch(path, {
    headers: { 'Content-Type': 'application/json', ...(opts.headers || {}) },
    ...opts,
  });
  const text = await res.text();
  let data = null;
  try { data = text ? JSON.parse(text) : null; } catch { data = text; }
  if (!res.ok) throw new Error((data && data.error) || data || `HTTP ${res.status}`);
  return data;
}

const transport = {
  async snapshot() {
    if (isTauri()) return window.__TAURI__.core.invoke('cmd_snapshot');
    return httpJson('/api/snapshot');
  },
  async openBook(path) {
    if (isTauri()) return window.__TAURI__.core.invoke('cmd_open_book', { path });
    return httpJson('/api/library/open', { method: 'POST', body: JSON.stringify({ path }) });
  },
  async importBookBytes(bytesBase64) {
    if (isTauri()) return window.__TAURI__.core.invoke('cmd_import_book_bytes', { bytesBase64 });
    return httpJson('/api/library/import', { method: 'POST', body: JSON.stringify({ bytes_base64: bytesBase64 }) });
  },
  async bookManifest(bookId) {
    if (isTauri()) return window.__TAURI__.core.invoke('cmd_book_manifest', { bookId });
    return httpJson(`/api/books/${encodeURIComponent(bookId)}/manifest`);
  },
  async getKv(bookId, key) {
    if (isTauri()) return window.__TAURI__.core.invoke('cmd_get_kv', { bookId, key });
    const d = await httpJson(`/api/books/${encodeURIComponent(bookId)}/kv/${encodeURIComponent(key)}`);
    return d?.value ?? null;
  },
  async setKv(bookId, key, value) {
    if (isTauri()) return window.__TAURI__.core.invoke('cmd_set_kv', { bookId, key, value });
    return httpJson(`/api/books/${encodeURIComponent(bookId)}/kv/${encodeURIComponent(key)}`, {
      method: 'PUT',
      body: JSON.stringify({ value }),
    });
  },
  async deleteKv(bookId, key) {
    if (isTauri()) return window.__TAURI__.core.invoke('cmd_delete_kv', { bookId, key });
    return httpJson(`/api/books/${encodeURIComponent(bookId)}/kv/${encodeURIComponent(key)}`, { method: 'DELETE' });
  },
  async reportProgress(bookId, progress) {
    const route = progress?.route || state.activeRoute || '';
    const percent = typeof progress?.percent === 'number' ? progress.percent : null;
    const anchor = typeof progress?.anchor === 'string' ? progress.anchor : null;
    if (isTauri()) {
      return window.__TAURI__.core.invoke('cmd_report_progress', { bookId, route, percent, anchor });
    }
    return httpJson(`/api/books/${encodeURIComponent(bookId)}/progress`, {
      method: 'POST',
      body: JSON.stringify({ route, percent, anchor }),
    });
  },
  async addAnnotation(bookId, route, quote, note, color) {
    if (isTauri()) {
      return window.__TAURI__.core.invoke('cmd_add_annotation', { bookId, route, quote, note, color });
    }
    return httpJson(`/api/books/${encodeURIComponent(bookId)}/annotations`, {
      method: 'POST',
      body: JSON.stringify({ route, quote, note, color }),
    });
  },
  async addBookmark(bookId, route, title) {
    if (isTauri()) return window.__TAURI__.core.invoke('cmd_add_bookmark', { bookId, route, title });
    return httpJson(`/api/books/${encodeURIComponent(bookId)}/bookmarks`, {
      method: 'POST',
      body: JSON.stringify({ route, title }),
    });
  },
  async resetBook(bookId, keepNotes) {
    if (isTauri()) return window.__TAURI__.core.invoke('cmd_reset_book', { bookId, keepNotes });
    return httpJson(`/api/books/${encodeURIComponent(bookId)}/reset`, {
      method: 'POST',
      body: JSON.stringify({ keep_notes: keepNotes }),
    });
  },
  async syncSubscription(url) {
    if (isTauri()) return window.__TAURI__.core.invoke('cmd_sync_subscription', { url });
    return httpJson('/api/subscriptions/sync', { method: 'POST', body: JSON.stringify({ url }) });
  },
  async fetchOmittedAsset(bookId, path) {
    if (isTauri()) return window.__TAURI__.core.invoke('cmd_fetch_omitted_asset', { bookId, path });
    return httpJson(`/api/books/${encodeURIComponent(bookId)}/fetch-asset`, {
      method: 'POST',
      body: JSON.stringify({ path }),
    });
  },
  async translate(req) {
    if (isTauri()) return window.__TAURI__.core.invoke('cmd_translate', { req });
    return httpJson('/api/translate', { method: 'POST', body: JSON.stringify(req) });
  },
  async updateSettings(settings, apiKey = null) {
    if (isTauri()) return window.__TAURI__.core.invoke('cmd_update_settings', { settings, apiKey });
    return httpJson('/api/settings', {
      method: 'POST',
      body: JSON.stringify({ settings, api_key: apiKey }),
    });
  },
  async exportBackup() {
    if (isTauri()) {
      const jsonStr = await window.__TAURI__.core.invoke('cmd_export_backup');
      const blob = new Blob([jsonStr], { type: 'application/json' });
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = 'oru-state-backup.json';
      a.click();
      setTimeout(() => URL.revokeObjectURL(url), 1000);
      return;
    }
    window.location.href = '/api/backup/export';
  },
};

const state = {
  snapshot: null,
  manifests: {},
  searchIndexes: {},
  openTabs: [],
  activeBookId: null,
  activeRoute: null,
  uiLocale: 'en',
};

function applyUiLocale(locale) {
  state.uiLocale = locale === 'fa' ? 'fa' : 'en';
  document.documentElement.lang = state.uiLocale;
  document.documentElement.dir = state.uiLocale === 'fa' ? 'rtl' : 'ltr';
  const dict = I18N[state.uiLocale];
  document.querySelectorAll('[data-i18n]').forEach((el) => {
    const key = el.getAttribute('data-i18n');
    if (dict[key]) el.textContent = dict[key];
  });
}

function resolveTheme(mode) {
  if (mode === 'dark' || mode === 'light') return mode;
  return window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
}

function applyTheme(mode) {
  const resolved = resolveTheme(mode);
  document.documentElement.setAttribute('data-theme', resolved);
  const frame = document.getElementById('bookFrame');
  if (frame && frame.contentWindow) {
    frame.contentWindow.postMessage({ type: 'oru:theme', theme: resolved }, '*');
  }
}

function switchView(name) {
  document.querySelectorAll('.tab-btn').forEach((b) => {
    b.classList.toggle('active', b.dataset.view === name);
  });
  document.querySelectorAll('.view').forEach((v) => {
    v.classList.toggle('active', v.id === `view-${name}`);
  });
}

async function refreshSnapshot() {
  state.snapshot = await transport.snapshot();
  const s = state.snapshot.settings;
  applyTheme(s.theme);
  applyUiLocale(s.ui_locale || 'en');
  document.body.classList.toggle('e-ink', Boolean(s.e_ink_mode));
  renderLibrary();
  renderSubscriptions();
  populateSettings();
  if (state.activeBookId) renderBookPanels();
}

function renderLibrary() {
  const grid = document.getElementById('libraryGrid');
  const query = (document.getElementById('librarySearch').value || '').trim().toLowerCase();
  const books = Object.values(state.snapshot.library || {}).filter((b) => {
    if (!query) return true;
    return (
      b.title.toLowerCase().includes(query) ||
      (b.description || '').toLowerCase().includes(query) ||
      b.id.toLowerCase().includes(query)
    );
  });

  if (books.length === 0) {
    grid.innerHTML = `<div class="empty-state"><p>No .oru books loaded yet. Tap "+ Import .oru" or subscribe to an oru-feed.json URL.</p></div>`;
    return;
  }

  grid.innerHTML = '';
  for (const book of books) {
    const card = document.createElement('article');
    card.className = 'book-card';
    const coverHtml = book.cover
      ? `<img class="book-cover" src="${bookAssetUrl(book.id, book.cover)}" alt="${escapeHtml(book.title)}" />`
      : `<div class="book-cover">.oru</div>`;
    const progress = state.snapshot.books?.[book.id]?.progress?.percent;
    const progText = typeof progress === 'number' ? ` · ${Math.round(progress)}%` : '';
    card.innerHTML = `
      ${coverHtml}
      <div class="book-card-body">
        <div class="book-card-title">${escapeHtml(book.title)}</div>
        <div class="book-card-meta">v${escapeHtml(book.edition)} · ${escapeHtml(book.default_locale)}${progText}</div>
        <div class="book-card-meta">${escapeHtml(book.description || book.id)}</div>
      </div>
    `;
    card.addEventListener('click', () => openBookInTab(book.id));
    grid.appendChild(card);
  }
}

async function openBookInTab(bookId, customRoute = null) {
  if (!state.manifests[bookId]) {
    state.manifests[bookId] = await transport.bookManifest(bookId);
  }
  const manifest = state.manifests[bookId];
  const savedRoute = state.snapshot.books?.[bookId]?.progress?.route;
  const route = customRoute || savedRoute || manifest.entry;

  if (!state.openTabs.includes(bookId)) {
    state.openTabs.push(bookId);
  }
  state.activeBookId = bookId;
  state.activeRoute = route;

  renderReaderTabs();
  renderBookPanels();
  loadFrame(bookId, route);
  switchView('reader');
}

function loadFrame(bookId, archivePath) {
  const frame = document.getElementById('bookFrame');
  const empty = document.getElementById('readerEmpty');
  empty.hidden = true;
  frame.hidden = false;
  const normalized = String(archivePath || '').replace(/^\/+/, '');
  frame.src = bookAssetUrl(bookId, normalized);
  state.activeRoute = normalized;
}

function renderReaderTabs() {
  const bar = document.getElementById('readerTabs');
  bar.innerHTML = '';
  for (const id of state.openTabs) {
    const lib = state.snapshot.library[id];
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = `doc-tab ${id === state.activeBookId ? 'active' : ''}`;
    btn.innerHTML = `<span>${escapeHtml(lib ? lib.title : id)}</span><span class="close-x" title="Close">✕</span>`;
    btn.addEventListener('click', (e) => {
      if (e.target.classList.contains('close-x')) {
        state.openTabs = state.openTabs.filter((t) => t !== id);
        if (state.activeBookId === id) {
          state.activeBookId = state.openTabs[0] || null;
          if (state.activeBookId) {
            openBookInTab(state.activeBookId);
          } else {
            document.getElementById('bookFrame').hidden = true;
            document.getElementById('readerEmpty').hidden = false;
          }
        }
        renderReaderTabs();
        return;
      }
      openBookInTab(id);
    });
    bar.appendChild(btn);
  }
}

function renderBookPanels() {
  const bookId = state.activeBookId;
  const manifest = state.manifests[bookId];
  if (!manifest) return;

  const searchBtn = document.getElementById('toggleSearchBtn');
  if (searchBtn) {
    searchBtn.hidden = !manifest.search?.path;
  }

  const localeSelect = document.getElementById('localeSelect');
  const localeEntries = Object.entries(manifest.locales || {});
  if (localeEntries.length > 1) {
    localeSelect.hidden = false;
    localeSelect.innerHTML = localeEntries
      .map(([code, loc]) => `<option value="${escapeHtml(loc.entry)}">${escapeHtml(loc.label)} (${escapeHtml(code)})</option>`)
      .join('');
    const current = localeEntries.find(([, loc]) => state.activeRoute?.startsWith(loc.entry.replace(/index\.html$/, '')));
    if (current) localeSelect.value = current[1].entry;
  } else {
    localeSelect.hidden = true;
  }

  const tocList = document.getElementById('tocList');
  tocList.innerHTML = '';
  const items = manifest.toc || [];
  if (items.length === 0) {
    tocList.innerHTML = `<p class="muted">No TOC entries declared.</p>`;
  } else {
    for (const item of items) {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'toc-item';
      btn.textContent = item.title;
      btn.addEventListener('click', () => {
        loadFrame(bookId, item.path);
        if (window.innerWidth <= 768) document.getElementById('tocDrawer').hidden = true;
      });
      tocList.appendChild(btn);
    }
  }

  const bstate = state.snapshot.books?.[bookId] || { bookmarks: [], annotations: [] };
  const bmList = document.getElementById('bookmarksList');
  bmList.innerHTML = bstate.bookmarks.length
    ? bstate.bookmarks
        .map((b) => `<li><a href="#" data-route="${escapeHtml(b.route)}">${escapeHtml(b.title)}</a></li>`)
        .join('')
    : '<li class="muted">No bookmarks yet.</li>';
  bmList.querySelectorAll('a[data-route]').forEach((a) => {
    a.addEventListener('click', (e) => {
      e.preventDefault();
      loadFrame(bookId, a.dataset.route);
    });
  });

  const notesList = document.getElementById('notesList');
  notesList.innerHTML = bstate.annotations.length
    ? bstate.annotations
        .map((n) => `<li>${n.quote ? `<em>“${escapeHtml(n.quote)}”</em><br/>` : ''}${escapeHtml(n.note)}</li>`)
        .join('')
    : '<li class="muted">No notes yet.</li>';

  // Render Skipped Media (On-Demand Download) drawer when SyncPolicy omitted files
  const omittedMap = bstate.omitted_assets || {};
  const omittedEntries = Object.values(omittedMap);
  const omBtn = document.getElementById('toggleOmittedBtn');
  const omList = document.getElementById('omittedList');
  if (omBtn && omList) {
    omBtn.hidden = omittedEntries.length === 0;
    omBtn.textContent = `⬇ Skipped Media (${omittedEntries.length})`;
    omList.innerHTML = '';
    if (!omittedEntries.length) {
      omList.innerHTML = '<li class="muted">All media files for this book are downloaded locally.</li>';
    } else {
      for (const asset of omittedEntries) {
        const li = document.createElement('li');
        li.style.display = 'flex';
        li.style.justifyContent = 'space-between';
        li.style.alignItems = 'center';
        li.style.gap = '0.5rem';
        const shortName = asset.path.split('/').pop() || asset.path;
        li.innerHTML = `
          <div>
            <strong>${escapeHtml(shortName)}</strong>
            <div class="book-card-meta">${escapeHtml(asset.category)} · ${formatBytes(asset.size)}</div>
          </div>
          <button type="button" class="ghost-btn">⬇ Download</button>
        `;
        const dlBtn = li.querySelector('button');
        dlBtn.addEventListener('click', async () => {
          dlBtn.disabled = true;
          dlBtn.textContent = 'Downloading...';
          try {
            await transport.fetchOmittedAsset(bookId, asset.path);
            await refreshSnapshot();
            if (state.activeBookId === bookId && state.activeRoute) {
              loadFrame(bookId, state.activeRoute);
            }
          } catch (err) {
            dlBtn.disabled = false;
            dlBtn.textContent = 'Retry';
            alert(`Download failed: ${err.message || err}`);
          }
        });
        omList.appendChild(li);
      }
    }
  }
}

function formatBytes(n) {
  const bytes = Number(n || 0);
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
  if (bytes >= 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${bytes} B`;
}

function ruleToSelectValue(rule) {
  if (!rule) return 'all';
  if (rule.enabled === false) return 'off';
  if (typeof rule.max_bytes === 'number') return String(rule.max_bytes);
  return 'all';
}

function selectValueToRule(val) {
  if (val === 'off') return { enabled: false, max_bytes: null };
  if (val === 'all') return { enabled: true, max_bytes: null };
  const n = Number(val);
  return Number.isFinite(n) && n > 0 ? { enabled: true, max_bytes: n } : { enabled: true, max_bytes: null };
}

function describeRule(name, rule) {
  if (!rule || (rule.enabled !== false && rule.max_bytes == null)) return `${name}: All`;
  if (rule.enabled === false) return `${name}: Skip`;
  return `${name}: ≤ ${formatBytes(rule.max_bytes)}`;
}

function renderSubscriptions() {
  const polBox = document.getElementById('subPolicySummary');
  if (polBox && state.snapshot?.settings?.sync_policy) {
    const p = state.snapshot.settings.sync_policy;
    polBox.innerHTML = `Active Sync Filter — ${escapeHtml(describeRule('Images', p.images))} · ${escapeHtml(describeRule('Audio', p.audio))} · ${escapeHtml(describeRule('Video', p.video))} · ${escapeHtml(describeRule('Files', p.attachments))} <button type="button" id="editSyncFilterBtn" class="ghost-btn" style="padding:0.15rem 0.5rem;font-size:0.78rem;margin-inline-start:0.4rem;">Edit Filters</button>`;
    polBox.querySelector('#editSyncFilterBtn')?.addEventListener('click', () => switchView('settings'));
  }

  const list = document.getElementById('subscriptionsList');
  const subs = Object.values(state.snapshot.subscriptions || {});
  if (!subs.length) {
    list.innerHTML = `<p class="muted">No subscriptions added yet.</p>`;
    return;
  }
  list.innerHTML = '';
  for (const sub of subs) {
    const row = document.createElement('div');
    row.className = 'sub-row';
    row.innerHTML = `
      <div>
        <strong>${escapeHtml(sub.title || sub.url)}</strong>
        <div class="book-card-meta">${escapeHtml(sub.url)} · Checked: ${escapeHtml(sub.last_checked_at || 'never')}</div>
      </div>
      <button class="ghost-btn" type="button">Delta Sync</button>
    `;
    row.querySelector('button').addEventListener('click', () => triggerSync(sub.url));
    list.appendChild(row);
  }
}

async function triggerSync(url) {
  const status = document.getElementById('subStatus');
  status.hidden = false;
  status.textContent = 'Running delta sync...';
  try {
    const res = await transport.syncSubscription(url);
    if (res.not_modified) {
      status.textContent = 'Feed up to date (304 Not Modified — 0 bytes downloaded).';
    } else if (res.reports && res.reports.length) {
      const lines = res.reports.map(
        (r) =>
          `${r.book_id} v${r.edition} [${r.strategy}]: downloaded ${r.downloaded_files} files (${formatBytes(r.downloaded_bytes)}), reused ${r.reused_files} (${formatBytes(r.reused_bytes)} saved), skipped ${r.skipped_files} by filter (${formatBytes(r.skipped_bytes)})`
      );
      status.textContent = `Synced "${res.feed_title || url}": ${lines.join(' | ')}`;
    } else {
      status.textContent = `Synced "${res.feed_title || url}": ${res.updated_books.length} updated, ${res.skipped_books.length} unchanged.`;
    }
    await refreshSnapshot();
  } catch (err) {
    status.textContent = `Sync failed: ${err.message || err}`;
  }
}

function populateSettings() {
  const s = state.snapshot.settings;
  document.getElementById('setUiLocale').value = s.ui_locale || 'en';
  document.getElementById('setTheme').value = s.theme;
  document.getElementById('setFontScale').value = s.font_scale;
  document.getElementById('setTypoOverride').checked = s.typography_override;
  document.getElementById('setEink').checked = s.e_ink_mode;
  document.getElementById('setEmbeds').checked = s.allow_declared_embeds;
  document.getElementById('setAiProvider').value = s.ai_provider;
  document.getElementById('setAiBaseUrl').value = s.ai_base_url;
  document.getElementById('setAiModel').value = s.ai_model;
  document.getElementById('setAiTargetLang').value = s.ai_target_lang;
  document.getElementById('setAiCache').checked = s.ai_cache_translations;
  document.getElementById('setProxy').value = s.proxy_url || '';

  const p = s.sync_policy || {};
  document.getElementById('syncPolicyImages').value = ruleToSelectValue(p.images);
  document.getElementById('syncPolicyAudio').value = ruleToSelectValue(p.audio);
  document.getElementById('syncPolicyVideo').value = ruleToSelectValue(p.video);
  document.getElementById('syncPolicyAttachments').value = ruleToSelectValue(p.attachments);
}

function escapeHtml(str) {
  return String(str || '')
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;');
}

function arrayBufferToBase64(buffer) {
  const bytes = new Uint8Array(buffer);
  const chunkSize = 0x8000;
  let binary = '';
  for (let i = 0; i < bytes.length; i += chunkSize) {
    binary += String.fromCharCode(...bytes.subarray(i, i + chunkSize));
  }
  return btoa(binary);
}

// Strict host-guest postMessage RPC dispatcher (works identically across Android, iOS, Desktop, and Browser).
window.addEventListener('message', async (ev) => {
  const frame = document.getElementById('bookFrame');
  if (!frame || ev.source !== frame.contentWindow) return;
  const msg = ev.data;
  if (!msg || typeof msg !== 'object') return;

  if (msg.type === 'oru:external-link' && typeof msg.url === 'string') {
    const dlg = document.getElementById('linkGuardDialog');
    document.getElementById('linkGuardUrl').textContent = msg.url;
    document.getElementById('linkGuardProceed').href = msg.url;
    dlg.showModal();
  } else if (msg.type === 'oru:selection' && typeof msg.text === 'string') {
    document.getElementById('translateInput').value = msg.text;
    document.getElementById('noteQuote').value = msg.text;
  } else if (msg.type === 'oru:rpc' && typeof msg.id === 'string') {
    const bookId = state.activeBookId;
    const reply = (payload) => frame.contentWindow?.postMessage({ type: 'oru:rpc-result', id: msg.id, ...payload }, '*');
    if (!bookId) return reply({ error: 'no active book' });
    try {
      let result = null;
      if (msg.method === 'getState') {
        result = await transport.getKv(bookId, String(msg.params?.key || ''));
      } else if (msg.method === 'setState') {
        await transport.setKv(bookId, String(msg.params?.key || ''), msg.params?.value ?? null);
      } else if (msg.method === 'deleteState') {
        await transport.deleteKv(bookId, String(msg.params?.key || ''));
      } else if (msg.method === 'reportProgress') {
        await transport.reportProgress(bookId, msg.params || {});
      } else {
        throw new Error(`unknown method: ${msg.method}`);
      }
      reply({ result });
    } catch (err) {
      reply({ error: err?.message || String(err) });
    }
  }
});

// Wire UI controls
document.querySelectorAll('.tab-btn').forEach((btn) => {
  btn.addEventListener('click', () => switchView(btn.dataset.view));
});

document.getElementById('setUiLocale')?.addEventListener('change', (e) => {
  applyUiLocale(e.target.value);
});

document.getElementById('themeToggle').addEventListener('click', async () => {
  const next = resolveTheme(state.snapshot?.settings?.theme || 'system') === 'dark' ? 'light' : 'dark';
  applyTheme(next);
  if (state.snapshot) {
    state.snapshot.settings.theme = next;
    await transport.updateSettings(state.snapshot.settings);
  }
});

document.getElementById('librarySearch').addEventListener('input', renderLibrary);

// Native mobile/desktop file picker import (.oru)
document.getElementById('importFileInput').addEventListener('change', async (ev) => {
  const file = ev.target.files?.[0];
  if (!file) return;
  try {
    const buf = await file.arrayBuffer();
    const b64 = arrayBufferToBase64(buf);
    const lib = await transport.importBookBytes(b64);
    await refreshSnapshot();
    await openBookInTab(lib.id);
  } catch (err) {
    alert(`Failed to import .oru: ${err.message || err}`);
  } finally {
    ev.target.value = '';
  }
});

document.getElementById('openBookBtn').addEventListener('click', async () => {
  const filePath = document.getElementById('openPathInput').value.trim();
  if (!filePath) return;
  try {
    const lib = await transport.openBook(filePath);
    document.getElementById('openPathInput').value = '';
    await refreshSnapshot();
    await openBookInTab(lib.id);
  } catch (err) {
    alert(`Failed to open .oru: ${err.message || err}`);
  }
});

document.getElementById('localeSelect').addEventListener('change', (e) => {
  if (state.activeBookId) loadFrame(state.activeBookId, e.target.value);
});

for (const [btnId, drawerId] of [
  ['toggleTocBtn', 'tocDrawer'],
  ['toggleSearchBtn', 'searchDrawer'],
  ['toggleNotesBtn', 'notesDrawer'],
  ['toggleTranslateBtn', 'translateDrawer'],
  ['toggleOmittedBtn', 'omittedDrawer'],
]) {
  document.getElementById(btnId).addEventListener('click', () => {
    const el = document.getElementById(drawerId);
    el.hidden = !el.hidden;
    if (drawerId === 'searchDrawer' && !el.hidden) {
      document.getElementById('bookSearchInput')?.focus();
    }
  });
}

document.getElementById('bookSearchInput')?.addEventListener('input', async (ev) => {
  const q = (ev.target.value || '').trim().toLowerCase();
  const list = document.getElementById('bookSearchResults');
  const bookId = state.activeBookId;
  const manifest = state.manifests[bookId];
  if (!q || !bookId || !manifest?.search?.path) {
    list.innerHTML = '';
    return;
  }
  if (!state.searchIndexes[bookId]) {
    try {
      const res = await fetch(bookAssetUrl(bookId, manifest.search.path));
      state.searchIndexes[bookId] = res.ok ? await res.json() : [];
    } catch {
      state.searchIndexes[bookId] = [];
    }
  }
  const hits = (state.searchIndexes[bookId] || [])
    .filter(
      (d) =>
        (d.title || '').toLowerCase().includes(q) ||
        (d.text || '').toLowerCase().includes(q) ||
        (d.tags || []).some((t) => t.toLowerCase().includes(q))
    )
    .slice(0, 25);
  list.innerHTML = '';
  if (!hits.length) {
    list.innerHTML = '<li class="muted">No matching passages found.</li>';
    return;
  }
  for (const h of hits) {
    const li = document.createElement('li');
    const a = document.createElement('a');
    a.href = '#';
    a.innerHTML = `<strong>${escapeHtml(h.icon || '📓')} ${escapeHtml(h.title)}</strong><br/><span class="muted">${escapeHtml((h.text || '').slice(0, 100))}</span>`;
    a.addEventListener('click', (e) => {
      e.preventDefault();
      const target = h.path.startsWith('site/') ? h.path : `site/${h.path}`;
      loadFrame(bookId, target);
      if (window.innerWidth <= 768) document.getElementById('searchDrawer').hidden = true;
    });
    li.appendChild(a);
    list.appendChild(li);
  }
});

document.querySelectorAll('.close-drawer').forEach((b) => {
  b.addEventListener('click', () => {
    document.getElementById(b.dataset.target).hidden = true;
  });
});

document.getElementById('bookmarkBtn').addEventListener('click', async () => {
  if (!state.activeBookId || !state.activeRoute) return;
  await transport.addBookmark(state.activeBookId, state.activeRoute, state.activeRoute);
  await refreshSnapshot();
});

document.getElementById('noteForm').addEventListener('submit', async (e) => {
  e.preventDefault();
  if (!state.activeBookId) return;
  const note = document.getElementById('noteText').value.trim();
  if (!note) return;
  const quote = document.getElementById('noteQuote').value.trim();
  await transport.addAnnotation(state.activeBookId, state.activeRoute || '', quote, note, 'indigo');
  document.getElementById('noteText').value = '';
  document.getElementById('noteQuote').value = '';
  await refreshSnapshot();
});

document.getElementById('resetStateBtn').addEventListener('click', async () => {
  if (!state.activeBookId) return;
  if (!confirm('Reset reading progress and interactive quiz state? Personal notes will be preserved.')) return;
  await transport.resetBook(state.activeBookId, true);
  await refreshSnapshot();
  loadFrame(state.activeBookId, state.activeRoute);
});

document.getElementById('fullscreenBtn').addEventListener('click', () => {
  if (!document.fullscreenElement) {
    document.getElementById('view-reader').requestFullscreen?.();
  } else {
    document.exitFullscreen?.();
  }
});

document.getElementById('translateForm').addEventListener('submit', async (e) => {
  e.preventDefault();
  const text = document.getElementById('translateInput').value.trim();
  if (!text) return;
  const targetLang = document.getElementById('translateTargetLang').value.trim();
  const out = document.getElementById('translateOutput');
  out.textContent = 'Translating...';
  try {
    const res = await transport.translate({
      book_id: state.activeBookId || 'global',
      text,
      target_lang: targetLang || null,
    });
    out.dir = res.dir || 'auto';
    out.textContent = res.translated_text + (res.from_cache ? '\n\n(cached)' : '');
  } catch (err) {
    out.textContent = `Error: ${err.message || err}`;
  }
});

document.getElementById('subForm').addEventListener('submit', async (e) => {
  e.preventDefault();
  const url = document.getElementById('subUrlInput').value.trim();
  if (!url) return;
  await triggerSync(url);
  document.getElementById('subUrlInput').value = '';
});

document.getElementById('settingsForm').addEventListener('submit', async (e) => {
  e.preventDefault();
  const settings = {
    theme: document.getElementById('setTheme').value,
    ui_locale: document.getElementById('setUiLocale')?.value || state.uiLocale,
    font_scale: Number(document.getElementById('setFontScale').value) || 100,
    typography_override: document.getElementById('setTypoOverride').checked,
    e_ink_mode: document.getElementById('setEink').checked,
    allow_declared_embeds: document.getElementById('setEmbeds').checked,
    proxy_url: document.getElementById('setProxy').value.trim() || null,
    ai_provider: document.getElementById('setAiProvider').value,
    ai_base_url: document.getElementById('setAiBaseUrl').value.trim(),
    ai_model: document.getElementById('setAiModel').value.trim(),
    ai_target_lang: document.getElementById('setAiTargetLang').value.trim(),
    ai_cache_translations: document.getElementById('setAiCache').checked,
    sync_policy: {
      images: selectValueToRule(document.getElementById('syncPolicyImages').value),
      audio: selectValueToRule(document.getElementById('syncPolicyAudio').value),
      video: selectValueToRule(document.getElementById('syncPolicyVideo').value),
      attachments: selectValueToRule(document.getElementById('syncPolicyAttachments').value),
    },
  };
  const apiKey = document.getElementById('setAiKey').value.trim();
  await transport.updateSettings(settings, apiKey || null);
  document.getElementById('setAiKey').value = '';
  const banner = document.getElementById('settingsStatus');
  banner.hidden = false;
  banner.textContent = 'Settings saved cleanly.';
  await refreshSnapshot();
});

document.getElementById('exportBackupBtn').addEventListener('click', () => {
  transport.exportBackup();
});

document.getElementById('linkGuardCancel').addEventListener('click', () => {
  document.getElementById('linkGuardDialog').close();
});

refreshSnapshot().then(() => {
  const books = Object.keys(state.snapshot?.library || {});
  if (books.length === 1) {
    openBookInTab(books[0]);
  }
});
