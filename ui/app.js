const I18N = {
  en: {
    appTitle: 'Oru Viewer',
    tabLibrary: 'Library',
    tabReader: 'Reader',
    tabSubs: 'Subscriptions',
    tabSettings: 'Settings',
    openOru: 'Open .oru',
    toc: 'TOC',
    notes: 'Notes',
    bookmarks: 'Bookmarks',
    aiTranslate: 'AI Translate',
    bookmark: '★ Bookmark',
    resetState: 'Reset State',
    noBookOpen: 'Open any .oru book from the Library to begin reading.',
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
    openOru: 'باز کردن .oru',
    toc: 'فهرست',
    notes: 'یادداشت‌ها',
    bookmarks: 'نشانک‌ها',
    aiTranslate: 'ترجمه هوش مصنوعی',
    bookmark: '★ نشانک',
    resetState: 'بازنشانی وضعیت',
    noBookOpen: 'برای شروع مطالعه، یک کتاب .oru را از کتابخانه باز کنید.',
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

const state = {
  snapshot: null,
  manifests: {},
  openTabs: [],
  activeBookId: null,
  activeRoute: null,
  uiLocale: 'en',
};

async function api(path, opts = {}) {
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
  state.snapshot = await api('/api/snapshot');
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
    grid.innerHTML = `<div class="empty-state"><p>No .oru books loaded yet. Open a local .oru file or subscribe to an oru-feed.json URL.</p></div>`;
    return;
  }

  grid.innerHTML = '';
  for (const book of books) {
    const card = document.createElement('article');
    card.className = 'book-card';
    const coverHtml = book.cover
      ? `<img class="book-cover" src="/books/${encodeURIComponent(book.id)}/${book.cover}" alt="${book.title}" />`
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
    state.manifests[bookId] = await api(`/api/books/${encodeURIComponent(bookId)}/manifest`);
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
  const normalized = archivePath.replace(/^\/+/, '');
  frame.src = `/books/${encodeURIComponent(bookId)}/${normalized}`;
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

  // Native multi-edition locale switcher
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

  // TOC drawer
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
      btn.addEventListener('click', () => loadFrame(bookId, item.path));
      tocList.appendChild(btn);
    }
  }

  // Bookmarks & Notes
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
}

function renderSubscriptions() {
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
      <button class="ghost-btn" type="button">Sync</button>
    `;
    row.querySelector('button').addEventListener('click', () => triggerSync(sub.url));
    list.appendChild(row);
  }
}

async function triggerSync(url) {
  const status = document.getElementById('subStatus');
  status.hidden = false;
  status.textContent = 'Syncing subscription...';
  try {
    const res = await api('/api/subscriptions/sync', {
      method: 'POST',
      body: JSON.stringify({ url }),
    });
    status.textContent = res.not_modified
      ? 'Feed up to date (304 Not Modified).'
      : `Synced "${res.feed_title || url}": ${res.updated_books.length} updated, ${res.skipped_books.length} unchanged.`;
    await refreshSnapshot();
  } catch (err) {
    status.textContent = `Sync failed: ${err.message}`;
  }
}

function populateSettings() {
  const s = state.snapshot.settings;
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
}

function escapeHtml(str) {
  return String(str || '')
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;');
}

// Listen for host-guest bridge external link requests from the book iframe.
window.addEventListener('message', (ev) => {
  if (!ev.data || typeof ev.data !== 'object') return;
  if (ev.data.type === 'oru:external-link' && typeof ev.data.url === 'string') {
    const dlg = document.getElementById('linkGuardDialog');
    document.getElementById('linkGuardUrl').textContent = ev.data.url;
    document.getElementById('linkGuardProceed').href = ev.data.url;
    dlg.showModal();
  } else if (ev.data.type === 'oru:selection' && typeof ev.data.text === 'string') {
    document.getElementById('translateInput').value = ev.data.text;
    document.getElementById('noteQuote').value = ev.data.text;
  }
});

// Wire UI event handlers
document.querySelectorAll('.tab-btn').forEach((btn) => {
  btn.addEventListener('click', () => switchView(btn.dataset.view));
});

document.getElementById('uiLangToggle').addEventListener('click', async () => {
  const next = state.uiLocale === 'en' ? 'fa' : 'en';
  applyUiLocale(next);
  if (state.snapshot) {
    state.snapshot.settings.ui_locale = next;
    await api('/api/settings', {
      method: 'POST',
      body: JSON.stringify({ settings: state.snapshot.settings }),
    });
  }
});

document.getElementById('themeToggle').addEventListener('click', async () => {
  const next = resolveTheme(state.snapshot?.settings?.theme || 'system') === 'dark' ? 'light' : 'dark';
  applyTheme(next);
  if (state.snapshot) {
    state.snapshot.settings.theme = next;
    await api('/api/settings', {
      method: 'POST',
      body: JSON.stringify({ settings: state.snapshot.settings }),
    });
  }
});

document.getElementById('librarySearch').addEventListener('input', renderLibrary);

document.getElementById('openBookBtn').addEventListener('click', async () => {
  const filePath = document.getElementById('openPathInput').value.trim();
  if (!filePath) return;
  try {
    const lib = await api('/api/library/open', {
      method: 'POST',
      body: JSON.stringify({ path: filePath }),
    });
    document.getElementById('openPathInput').value = '';
    await refreshSnapshot();
    await openBookInTab(lib.id);
  } catch (err) {
    alert(`Failed to open .oru: ${err.message}`);
  }
});

document.getElementById('localeSelect').addEventListener('change', (e) => {
  if (state.activeBookId) loadFrame(state.activeBookId, e.target.value);
});

for (const [btnId, drawerId] of [
  ['toggleTocBtn', 'tocDrawer'],
  ['toggleNotesBtn', 'notesDrawer'],
  ['toggleTranslateBtn', 'translateDrawer'],
]) {
  document.getElementById(btnId).addEventListener('click', () => {
    const el = document.getElementById(drawerId);
    el.hidden = !el.hidden;
  });
}

document.querySelectorAll('.close-drawer').forEach((b) => {
  b.addEventListener('click', () => {
    document.getElementById(b.dataset.target).hidden = true;
  });
});

document.getElementById('bookmarkBtn').addEventListener('click', async () => {
  if (!state.activeBookId || !state.activeRoute) return;
  await api(`/api/books/${encodeURIComponent(state.activeBookId)}/bookmarks`, {
    method: 'POST',
    body: JSON.stringify({ route: state.activeRoute, title: state.activeRoute }),
  });
  await refreshSnapshot();
});

document.getElementById('noteForm').addEventListener('submit', async (e) => {
  e.preventDefault();
  if (!state.activeBookId) return;
  const note = document.getElementById('noteText').value.trim();
  if (!note) return;
  const quote = document.getElementById('noteQuote').value.trim();
  await api(`/api/books/${encodeURIComponent(state.activeBookId)}/annotations`, {
    method: 'POST',
    body: JSON.stringify({ route: state.activeRoute || '', quote, note, color: 'indigo' }),
  });
  document.getElementById('noteText').value = '';
  document.getElementById('noteQuote').value = '';
  await refreshSnapshot();
});

document.getElementById('resetStateBtn').addEventListener('click', async () => {
  if (!state.activeBookId) return;
  if (!confirm('Reset reading progress and interactive quiz state? Personal notes will be preserved.')) return;
  await api(`/api/books/${encodeURIComponent(state.activeBookId)}/reset`, {
    method: 'POST',
    body: JSON.stringify({ keep_notes: true }),
  });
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
    const res = await api('/api/translate', {
      method: 'POST',
      body: JSON.stringify({
        book_id: state.activeBookId || 'global',
        text,
        target_lang: targetLang || null,
      }),
    });
    out.dir = res.dir || 'auto';
    out.textContent = res.translated_text + (res.from_cache ? '\n\n(cached)' : '');
  } catch (err) {
    out.textContent = `Error: ${err.message}`;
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
    ui_locale: state.uiLocale,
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
  };
  const apiKey = document.getElementById('setAiKey').value.trim();
  await api('/api/settings', {
    method: 'POST',
    body: JSON.stringify({ settings, api_key: apiKey || null }),
  });
  document.getElementById('setAiKey').value = '';
  const banner = document.getElementById('settingsStatus');
  banner.hidden = false;
  banner.textContent = 'Settings saved cleanly.';
  await refreshSnapshot();
});

document.getElementById('exportBackupBtn').addEventListener('click', () => {
  window.location.href = '/api/backup/export';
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
