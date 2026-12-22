  const IC = {
    search: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="M20 20l-4-4"/></svg>',
    play: '<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M7 5l12 7-12 7z"/></svg>',
    pause: '<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M6 5h4v14H6zM14 5h4v14h-4z"/></svg>',
    back: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M19 12H5M11 6l-6 6 6 6"/></svg>',
    home: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M4 11l8-7 8 7v9h-5v-6H9v6H4z"/></svg>',
    tv: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><rect x="3" y="5" width="18" height="12" rx="2"/><path d="M8 21h8"/></svg>',
    film: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><rect x="4" y="4" width="16" height="16" rx="2"/><path d="M9 4v16M15 4v16"/></svg>',
    series: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><rect x="3" y="7" width="14" height="12" rx="2"/><path d="M7 4h14v12"/></svg>',
    guide: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><rect x="3" y="5" width="18" height="16" rx="2"/><path d="M3 10h18M8 3v4M16 3v4"/></svg>',
    prev: '<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M6 5h2v14H6zM20 5v14L9 12z"/></svg>',
    next: '<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M16 5h2v14h-2zM4 5v14l11-7z"/></svg>'
  };

  /* ----- Settings (redesigned 2026-12-22): the categories and their panels, for both pages ----- */
  const SCATS = [['provider', 'Provider'], ['playback', 'Playback'], ['library', 'Library'], ['shortcuts', 'Shortcuts'], ['about', 'About'], ['states', 'Mockup only']];
  const SPATHS = {
    provider: 'M5 4H19A1.5 1.5 0 0 1 20.5 5.5V9.5A1.5 1.5 0 0 1 19 11H5A1.5 1.5 0 0 1 3.5 9.5V5.5A1.5 1.5 0 0 1 5 4ZM5 13H19A1.5 1.5 0 0 1 20.5 14.5V18.5A1.5 1.5 0 0 1 19 20H5A1.5 1.5 0 0 1 3.5 18.5V14.5A1.5 1.5 0 0 1 5 13ZM7.5 7.5H7.6M7.5 16.5H7.6',
    playback: 'M7 4.5L19 12L7 19.5Z',
    library: 'M3.5 6.5A1.5 1.5 0 0 1 5 5H9.5L12 8H19A1.5 1.5 0 0 1 20.5 9.5V17.5A1.5 1.5 0 0 1 19 19H5A1.5 1.5 0 0 1 3.5 17.5Z',
    shortcuts: 'M4 6H20A1.5 1.5 0 0 1 21.5 7.5V16.5A1.5 1.5 0 0 1 20 18H4A1.5 1.5 0 0 1 2.5 16.5V7.5A1.5 1.5 0 0 1 4 6ZM6.5 10H6.6M10 10H10.1M14 10H14.1M17.5 10H17.6M8 14H16',
    about: 'M21 12A9 9 0 1 1 3 12A9 9 0 1 1 21 12ZM12 11V16M12 7.8V7.9',
    states: 'M12 3.5L21 8L12 12.5L3 8ZM3 12.5L12 17L21 12.5M3 16.5L12 21L21 16.5',
    refresh: 'M20 11A8.1 8.1 0 0 0 4.5 9M4 5V9H8M4 13A8.1 8.1 0 0 0 19.5 15M20 19V15H16',
    signout: 'M14 5H6A1.5 1.5 0 0 0 4.5 6.5V17.5A1.5 1.5 0 0 0 6 19H14M10 12H21M17.5 8.5L21 12L17.5 15.5',
    clear: 'M4 7H20M9 7V4H15V7M6 7L7 20H17L18 7M10 11V16M14 11V16',
    export: 'M12 15V4M7.5 8.5L12 4L16.5 8.5M4 15V20H20V15',
    import: 'M12 4V15M7.5 10.5L12 15L16.5 10.5M4 15V20H20V15',
    settings: 'M4 7H11M17 7H20M4 17H7M13 17H20M17 7A3 3 0 1 1 11 7A3 3 0 1 1 17 7ZM13 17A3 3 0 1 1 7 17A3 3 0 1 1 13 17Z',
    chevron: 'M9 6L15 12L9 18'
  };
  const sicon = n => `<svg class="sic" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="${SPATHS[n]}"/></svg>`;
  // big: the big screen (the phone has no sign-in or sync screens to open, so it says so)
  function settingsPanel(cat, S, make, big) {
    const say = big ? 'toast:' : 'snack:';
    const row = (act, ic, label, side, warn) => make(act, 'srow', (ic ? sicon(ic) : '') + `<span class="rtitle">${label}</span>` + (side ? `<span class="rside${warn ? ' warn' : ''}">${side}</span>` : ''));
    const sw = (k, label) => make('set:' + k, 'srow', `<span class="rtitle">${label}</span><i class="switch${setting(k) === 'On' ? ' on' : ''}"></i>`, `role="switch" aria-checked="${setting(k) === 'On'}"`);
    const pill = (k, label) => make('set:' + k, 'srow', `<span class="rtitle">${label}</span><span class="spill">${setting(k)}${sicon('chevron')}</span>`);
    const clear = (k, label) => row('confirm:' + k, 'clear', label, S.confirm === k ? 'Press again to clear' : '', true);
    const tile = (n, label) => `<div class="stile"><b>${n}</b><span>${label}</span></div>`;
    const keys = [['Space or K', 'Play / pause'], ['← →', 'Back / forward 10 seconds'], ['↑ ↓', 'Volume'], ['M', 'Mute'], ['F', 'Full screen'], ['S or A', 'Subtitles and audio'], ['C', 'Channel list (live)'], ['G', 'Guide (live)'], ['N', 'Next episode'], ['I', 'Skip intro'], ['O', 'Skip outro / next episode'], ['0 – 9', 'Jump to 0% – 90%'], ['/', 'Search'], ['Esc or Backspace', 'Back']];
    if (cat === 'provider') return `<div class="sstate"><i></i>Active until 14 June 2027</div><div class="stiles">${tile('1,341', 'Channels')}${tile('17,116', 'Movies')}${tile('6,487', 'Series')}</div>`
      + row(big ? 'go:sync' : say + 'Catalogue updated', 'refresh', 'Refresh catalogue now', 'Last synced today at 20:58') + row(big ? 'signout' : say + 'Signed out', 'signout', 'Sign out');
    if (cat === 'playback') return sw('autoskip', 'Skip intro automatically') + pill('audio', 'Preferred audio') + pill('subs', 'Subtitles by default');
    if (cat === 'library') return clear('history', 'Clear watch history') + clear('marks', 'Clear skip marks')
      + row(say + 'Settings saved to IPTViewer-settings.json', 'export', 'Export settings', 'To a file') + row(say + 'Choose a settings file to import', 'import', 'Import settings', 'From a file');
    if (cat === 'shortcuts') return `<div class="skeylist">${keys.map(([a, b]) => `<div><span class="kcap"><kbd>${a}</kbd></span><span>${b}</span></div>`).join('')}</div>`;
    if (cat === 'about') return '<div class="srow info"><span class="rtitle">Version</span><span class="rside">0.1 (mockup)</span></div>';
    return row('offline', '', 'No internet', S.offline ? 'Showing' : 'Show') + row('go:expired', '', 'Account expired', 'Show') + row('demoerror', '', 'Stream that will not play', 'Show');
  }

  const ui = document.body.dataset.ui;

  /* =====================================================================
     BIG SCREEN (PC, Google TV, Samsung TV)
     ===================================================================== */
  if (ui === 'tv') {
    const stage = $('#stage'), screenEl = $('#screen'), playerEl = $('#player'), toastEl = $('#toast');
    const S = { screen: 'home', param: null, hist: [], liveCat: 'Favourites', guideCat: 'Favourites', filters: { movies: {}, series: {}, live: {} }, season: 1, q: '', kb: 'en', scat: SCATS[0][0] };
    let P = null, F = null, M = false, scale = 1;   // player, open filter, profile menu
    const listBtn = it => btn('mylist:' + it.id, 'cta', inList(it) ? 'In my list' : 'Add to my list');
    const STAR = on => `<svg viewBox="0 0 24 24" fill="${on ? 'currentColor' : 'none'}" stroke="currentColor" stroke-width="2" stroke-linejoin="round" aria-hidden="true"><path d="M12 3.5l2.6 5.4 5.9.8-4.3 4.1 1 5.8L12 16.9l-5.2 2.7 1-5.8-4.3-4.1 5.9-.8z"/></svg>`;

    const btn = (act, cls, inner, extra = '') => `<button class="f ${cls}" data-act="${esc(act)}" ${extra}>${inner}</button>`;
    const art = (color, title, cls = '', it) => `<span class="art ${cls}" style="--c:${color}"><span dir="auto">${esc(title)}</span>${it ? posterImg(it) : ''}</span>`;
    const bar = p => `<i class="bar"><b style="width:${p}%"></b></i>`;
    const poster = it => btn('detail:' + it.id, 'tile poster', art(it.color, it.title, '', it) + `<span class="cap name" dir="auto">${esc(it.title)}</span><span class="cap">${esc(caption(it)) || '&nbsp;'}</span>`);
    const row = (title, inner, cls) => `<section class="row"><h2>${title}</h2><div class="items ${cls}">${inner}</div></section>`;
    const tabs = (list, cur, verb) => `<div class="tabs">${list.map(c => btn(verb + ':' + c, 'tab' + (c === cur ? ' on' : ''), esc(c))).join('')}</div>`;

    // the filter names, and under them (when one is open) a second row with its values
    const filterRow = key => {
      const f = S.filters[key], open = F && F.key === key ? F : null;
      const names = `<div class="tabs filters">${usableFacets(key).map(n => btn(`fopen:${key}:${n}`, 'tab' + (f[n] ? ' on' : '') + (open && open.facet === n ? ' open' : ''), f[n] ? `${n}: ${esc(f[n])}` : n)).join('')}${Object.keys(f).length ? btn('fclear:' + key, 'tab', 'Clear filters') : ''}</div>`;
      if (!open) return names;
      const cur = f[open.facet] || '';
      const val = (v, label, n) => btn('fset:' + v, 'tab' + (cur === v ? ' on' : ''), esc(label) + (n ? `<small>${n}</small>` : ''), cur === v ? 'data-autofocus' : '');
      return names + `<div class="tabs filters values${open.fresh ? ' slide' : ''}">${val('', 'All', '')}${facetValues(key, open.facet, f).map(o => val(o.v, o.v, o.n)).join('')}</div>`;
    };

    function fit() {
      scale = Math.min(innerWidth / 1920, innerHeight / 1080);
      stage.style.transform = `scale(${scale})`;
      stage.style.left = (innerWidth - 1920 * scale) / 2 + 'px';
      stage.style.top = (innerHeight - 1080 * scale) / 2 + 'px';
    }
    addEventListener('resize', fit); fit();

    /* ----- screens ----- */
    const R = {
      home() {
        const f = tagged('movies', 'Collection', 'Recently added').find(m => m.poster) || D.movieList[0];
        const cont = continueList().map(c => btn(c.act, 'tile wide', `<span class="art" style="--c:${c.color}"><span dir="auto">${esc(c.title)}</span>${still(c.it, c.key)}</span>` + bar(c.pct) + `<span class="cap name" dir="auto">${esc(c.title)}</span><span class="cap">${esc(c.sub)}</span>`)).join('');
        const live = stationsIn('Favourites').slice(0, 5).map(st => {
          const n = nowOf(st);
          return btn('play:' + st.id, 'chan', `<span class="chname"><i class="dot" style="background:${st.color}"></i>${esc(st.name)}</span><span class="chshow" dir="auto">${esc(n.title)}</span>${bar(pct(n))}`);
        }).join('');
        return `<div class="scroll home">
          <div class="hero">
            <div class="heroart" style="--c:${f.color}" aria-hidden="true">${posterImg(f)}<i class="side"></i><i class="fade"></i></div>
            <div class="herotext">
              <div class="kicker">Movie · Recently added</div>
              <h1 dir="auto">${esc(f.title)}</h1>
              <div class="meta">${esc([metaLine(f), tagLine(f)].filter(Boolean).join(' · '))}</div>
              <div class="actions">
                ${btn('play:' + f.id, 'cta primary', IC.play + 'Play', 'data-autofocus')}
                ${btn('detail:' + f.id, 'cta', 'More info')}
                ${listBtn(f)}
              </div>
            </div>
          </div>
          ${row('Continue watching', cont, 'g5')}
          ${myList().length ? row('My list', myList().slice(0, 8).map(poster).join(''), 'g8') : ''}
          ${row('On now on your channels', live, 'g5')}
          ${row('Recently added movies', tagged('movies', 'Collection', 'Recently added').filter(m => m !== f).slice(0, 8).map(poster).join(''), 'g8')}
          ${row('Ramadan 2026', tagged('series', 'Collection', 'Ramadan 2026').slice(0, 8).map(poster).join(''), 'g8')}
          ${row('Recently added series', tagged('series', 'Collection', 'Recently added').slice(0, 8).map(poster).join(''), 'g8')}
          ${row('Arabic movies 2026', D.movieList.filter(m => has(m, 'Language', 'Arabic') && has(m, 'Year', '2026')).slice(0, 8).map(poster).join(''), 'g8')}
          ${row('Tom Cruise', tagged('movies', 'Actor', 'Tom Cruise').slice(0, 8).map(poster).join(''), 'g8')}
        </div>`;
      },
      live() {
        const cats = ['Favourites', 'All', ...D.categories], list = stationsIn(S.liveCat).filter(st => matches(st, S.filters.live));
        return `<div class="live">
          <div class="scroll cats" data-m="80">${cats.map(c => btn('lcat:' + c, 'cat' + (c === S.liveCat ? ' on' : ''), esc(c) + `<small>${stationsIn(c).length}</small>`)).join('')}
            <h3>Filter</h3>${usableFacets('live').map(n => btn('fopen:live:' + n, 'cat' + (S.filters.live[n] ? ' on' : ''), n + `<small>${esc(S.filters.live[n] || 'All')}</small>`)).join('')}</div>
          <div class="scroll chlist" data-m="100">${list.map((st, i) => {
            const n = nowOf(st);
            return '<div class="chwrap">' + btn('fav:' + st.id, 'favb' + (st.fav ? ' on' : ''), STAR(st.fav), `aria-label="${st.fav ? 'Remove from favourites' : 'Add to favourites'}"`) + btn('play:' + st.id, 'chrow', `<span class="num">${st.num}</span><span class="chmain"><span class="chname"><i class="dot" style="background:${st.color}"></i>${esc(st.name)}</span><span class="chshow" dir="auto">${esc(n.title)}</span></span><span class="chtime">${hhmm(n.start)} – ${hhmm(n.end)}</span>${bar(pct(n))}`, `data-st="${st.id}"` + (i === 0 ? ' data-autofocus' : '')) + '</div>';
          }).join('') || `<p class="empty">${S.liveCat === 'Favourites' && !stationsIn('Favourites').length ? 'No favourite channels yet. Open All and press the star beside a channel.' : 'No channels match these filters.'}</p>`}</div>
          <div class="preview" id="preview"></div>
        </div>`;
      },
      guide() {
        const W0 = 20 * 60 + 30, SPAN = 180, PX = 8, list = stationsIn(S.guideCat);
        const times = [0, 30, 60, 90, 120, 150].map(m => `<span style="left:${m * PX}px">${hhmm(W0 + m)}</span>`).join('');
        const rows = list.map(st => {
          const cells = st.progs.filter(p => p.end > W0 && p.start < W0 + SPAN).map(p => {
            const a = Math.max(p.start, W0), b = Math.min(p.end, W0 + SPAN), live = p.start <= NOW && NOW < p.end;
            return btn(live ? 'play:' + st.id : p.end <= NOW ? 'toast:This programme has ended' : 'toast:Reminder set for ' + hhmm(p.start), 'prog' + (live ? ' now' : ''), `<span dir="auto">${esc(p.title)}</span>`,
              `style="left:${(a - W0) * PX}px;width:${(b - a) * PX - 4}px" data-info="${esc(p.title)}|${esc(st.name)} · ${hhmm(p.start)} – ${hhmm(p.end)}${live ? ' · Live now' : ''}"` + (live && st === list[0] ? ' data-autofocus' : ''));
          }).join('');
          return `<div class="grow"><div class="gch"><span class="num">${st.num}</span><i class="dot" style="background:${st.color}"></i>${esc(st.name)}</div><div class="gline">${cells}</div></div>`;
        }).join('');
        return `<div class="guide">
          <div class="ginfo" id="ginfo"><h1>TV guide</h1><div class="meta">Saturday 12 December · sample schedule</div></div>
          ${tabs(['Favourites', 'All', ...D.categories.slice().sort((a, b) => stationsIn(b).length - stationsIn(a).length).slice(0, 5)], S.guideCat, 'gcat')}
          <div class="gtimes"><div class="gline">${times}</div></div>
          <div class="scroll grows" data-m="90"><div class="ginner"><i class="nowline" style="left:${320 + (NOW - W0) * PX}px"></i>${rows}</div></div>
        </div>`;
      },
      mylist() {
        const list = myList();
        return `<div class="library"><h1>My list<small>${list.length} ${list.length === 1 ? 'title' : 'titles'}</small></h1>
          <div class="scroll grid" data-m="140">${list.length ? `<div class="items g8">${list.map(poster).join('')}</div>` : '<p class="empty">Nothing here yet. Press “Add to my list” on any movie or series.</p>'}</div></div>`;
      },
      login() {
        const field = (id, label, type, ph) => `<label class="field"><span>${label}</span><input class="f" id="${id}" type="${type}" placeholder="${ph}" autocomplete="off" spellcheck="false"${id === 'lg-url' ? ' data-autofocus' : ''}></label>`;
        return `<div class="auth"><div class="authbox">
          <div class="logo big">IPT<b>V</b><span>iewer</span></div>
          <h1>Sign in to your provider</h1>
          <p class="meta">Use the address, username and password your IPTV provider gave you.</p>
          ${field('lg-url', 'Provider address', 'text', 'http://provider.example:8080')}
          ${field('lg-user', 'Username', 'text', '')}
          <div class="pwrow">${field('lg-pass', 'Password', 'password', '')}${btn('pwshow', 'cta small', 'Show')}</div>
          <p class="err" id="lg-err"></p>
          <div class="actions">${btn('signin', 'cta primary', 'Sign in')}</div>
          <p class="from">Your login stays on this PC, in Windows’ own credential store. Mockup: type anything; nothing is saved or sent.</p>
        </div></div>`;
      },
      sync() {
        const line = (k, label) => `<div class="syncrow" id="sy-${k}"><span class="slabel">${label}</span><span class="scount">Waiting</span>${bar(0)}</div>`;
        return `<div class="auth"><div class="authbox">
          <div class="logo big">IPT<b>V</b><span>iewer</span></div>
          <h1>Getting your catalogue</h1>
          <p class="meta" id="sy-note">This happens once, then once a day in the background.</p>
          ${line('live', 'Channels')}${line('movies', 'Movies')}${line('series', 'Series')}${line('tags', 'Reading names and tags')}
        </div></div>`;
      },
      expired() {
        return `<div class="auth"><div class="authbox">
          <div class="logo big">IPT<b>V</b><span>iewer</span></div>
          <h1>Your account has expired</h1>
          <p class="meta">The provider says this account ended on 1 December 2026. Renew it with your provider, then try again.</p>
          <div class="actions">${btn('go:sync', 'cta primary', 'Try again', 'data-autofocus')}${btn('go:login', 'cta', 'Sign in with another account')}</div>
        </div></div>`;
      },
      settings() {
        const cat = S.scat;
        return `<div class="settings"><h1>Settings</h1>
          <div class="scats">${SCATS.map(([id, t]) => btn('scat:' + id, 'scat' + (id === cat ? ' on' : ''), sicon(id) + `<span>${t}</span>`, id === cat ? 'data-autofocus' : '')).join('')}</div>
          <div class="spanel"><h2>${SCATS.find(c => c[0] === cat)[1]}</h2><div class="scroll sbody" data-m="60">${settingsPanel(cat, S, btn, true)}</div></div>
        </div>`;
      },
      movies() { return R.library('movies', 'Movies', D.movieList); },
      series() { return R.library('series', 'Series', D.seriesList); },
      library(key, title, all) {
        const list = all.filter(x => matches(x, S.filters[key]));
        return `<div class="library"><h1>${title}<small>${list.length} of ${all.length}${list.length > 160 ? ' · showing the first 160' : ''}</small></h1>${filterRow(key)}
          <div class="scroll grid" data-m="140">${list.length ? `<div class="items g8">${list.slice(0, 160).map(poster).join('')}</div>` : '<p class="empty">Nothing matches these filters.</p>'}</div></div>`;
      },
      detail() {
        const it = find(S.param), isS = kind(it) === 'series';
        let side = '', primary;
        if (isS) {
          const se = S.season, n = it.seasons[se - 1], r = it.resume;
          let pe = r ? [r[0], r[1]] : [1, 1];
          if (r && r[2] >= 95 && r[1] < it.seasons[r[0] - 1]) pe = [r[0], r[1] + 1];   // finished: offer the next one
          const from = startPos(it, pe[0], pe[1]);
          primary = btn(`play:${it.id}:${pe[0]}:${pe[1]}`, 'cta primary', IC.play + (from ? `Resume S${pe[0]} E${pe[1]} from ${fmt(from)}` : `Play S${pe[0]} E${pe[1]}`), 'data-autofocus');
          const eps = Array.from({ length: n }, (_, i) => {
            const e = i + 1, k = `${it.id}:${se}:${e}`, p = pctOf(k);
            return btn('play:' + k, 'ep', `${thumb(it, k)}<span class="num">${e}</span><span class="eptitle">${esc(epTitle(it, se, e))}</span><span class="epstate">${p >= 95 ? 'Watched' : p ? fmt(W[k][1] - W[k][0]) + ' left' : fmt(lenOf(it, se, e))}</span>`);
          }).join('');
          side = `<div class="episodes">${tabs(it.seasons.map((_, i) => 'Season ' + (i + 1)), 'Season ' + se, 'season')}<div class="scroll eplist" data-m="90">${eps}</div></div>`;
        } else {
          const from = startPos(it, 0, 0);
          primary = btn('play:' + it.id, 'cta primary', IC.play + (from ? 'Resume from ' + fmt(from) : 'Play'), 'data-autofocus');
          const more = similar(it).slice(0, 4);
          side = more.length ? `<div class="more"><h2>More ${esc(similarLabel(it))}</h2><div class="items g4">${more.map(poster).join('')}</div></div>` : '';
        }
        return `<div class="detail" style="--c:${it.color}">
          <div class="dart" aria-hidden="true"><i></i><b></b></div>
          <div class="dinfo">
            ${it.poster ? `<span class="dposter">${posterImg(it)}</span>` : ''}
            <div class="kicker">${isS ? 'Series' : 'Movie'}${it.t.Genre.length ? ' · ' + esc(it.t.Genre.join(' · ')) : ''}</div>
            <h1 dir="auto">${esc(it.title)}</h1>
            <div class="meta">${esc(metaLine(it))}</div>
            ${tagLine(it) ? `<div class="meta dim">${esc(tagLine(it))}</div>` : ''}
            <div class="actions">${primary}${listBtn(it)}</div>
            <div class="from">Provider category: ${esc(it.cats.join(', '))}</div>
            <div class="from" dir="auto">Listed as: ${esc(listed(it))}</div>
          </div>${side}</div>`;
      },
      search() {
        const en = 'abcdefghijklmnopqrstuvwxyz0123456789', ar = 'ابتثجحخدذرزسشصضطظعغفقكلمنهويءةىأ1234';
        const keys = [...(S.kb === 'en' ? en : ar)].map((k, i) => btn('key:' + k, 'key', k, i === 0 ? 'data-autofocus' : '')).join('');
        return `<div class="search">
          <div class="kbd">
            <div class="qbox">${IC.search}<span id="qtext" dir="auto"></span><i class="caret"></i></div>
            <div class="keys">${keys}</div>
            <div class="keys wide">${btn('key:space', 'key', 'Space')}${btn('key:del', 'key', 'Delete')}${btn('key:clear', 'key', 'Clear')}${btn('kb:' + (S.kb === 'en' ? 'ar' : 'en'), 'key', S.kb === 'en' ? 'عربي' : 'English')}</div>
            <div class="hint">You can also type on a keyboard</div>
          </div>
          <div class="scroll results" id="results" data-m="100"></div>
        </div>`;
      }
    };

    function resultsHTML() {
      if (!S.q.trim()) {
        return `<h2>Try a search</h2><div class="suggest">${SUGGEST.map(s => btn('q:' + s, 'res', `<span class="rmain"><span class="rtitle" dir="auto">${esc(s)}</span></span>`)).join('')}</div>`;
      }
      const r = search(S.q), parts = [];
      const group = (title, html) => html && parts.push(`<h2>${title}</h2>${html}`);
      group('Channels', r.channels.map(st => { const n = nowOf(st); return btn('play:' + st.id, 'res', `<i class="dot big" style="background:${st.color}"></i><span class="rmain"><span class="rtitle">${esc(st.name)}</span><span class="rsub" dir="auto">Now: ${esc(n.title)}</span></span><span class="rside">${esc(versions(st))}</span>`); }).join(''));
      group('On now and next', r.programmes.map(p => btn('play:' + p.st.id, 'res', `<i class="dot big" style="background:${p.st.color}"></i><span class="rmain"><span class="rtitle" dir="auto">${esc(p.title)}</span><span class="rsub">${esc(p.st.name)} · ${hhmm(p.start)} – ${hhmm(p.end)}</span></span><span class="rside${p.start <= NOW ? ' onair' : ''}">${p.start <= NOW ? 'Live' : 'Later'}</span>`)).join(''));
      const vod = (label, list) => list.map(m => btn('detail:' + m.id, 'res', `<i class="dot big sq" style="background:${m.color}"></i><span class="rmain"><span class="rtitle" dir="auto">${esc(m.title)}</span><span class="rsub">${label}${caption(m) ? ' · ' + esc(caption(m)) : ''}</span></span><span class="rside">${m.t.Quality.join(' · ')}</span>`)).join('');
      group('Movies', vod('Movie', r.movies));
      group('Series', vod('Series', r.series));
      const understood = r.tags.length ? `<div class="understood">Filters understood: ${esc(r.tags.join(' · '))}</div>` : '';
      return parts.length ? understood + parts.join('') : `<h2>No results for “${esc(S.q)}”</h2><p class="empty">Check the spelling, or try a channel number or a programme name.</p>`;
    }
    function updateResults() {
      if (S.screen !== 'search') return;
      const res = $('#results'), had = res.contains(document.activeElement), was = actOf(document.activeElement);
      $('#qtext').textContent = S.q;
      res.innerHTML = resultsHTML();
      res.scrollTop = 0;
      // keep the focus when the list under it was rebuilt (for example after picking a suggestion)
      if (had) focusAct(was) || setFocus($('.f', res)) || focusDefault();
    }
    function updatePreview(st) {
      const el = $('#preview'); if (!el) return;
      const n = nowOf(st), nx = nextOf(st);
      el.innerHTML = `${art(st.color, st.name, 'pv')}
        <div class="kicker">${st.num} · ${esc(st.cat)}${versions(st) ? ' · ' + esc(versions(st)) : ''}</div>
        <h2 dir="auto">${esc(n.title)}</h2>
        <div class="meta">${hhmm(n.start)} – ${hhmm(n.end)}</div>${bar(pct(n))}
        <div class="next"><span>Next</span><span dir="auto">${hhmm(nx.start)} ${esc(nx.title)}</span></div>
        <div class="hint">OK to watch · Back to return</div>`;
    }

    /* ----- filter panel: the values the app extracted for one filter ----- */
    function renderFilter() {
      let el = $('#fpanel');
      if (!F || F.key !== 'live') { if (el) el.remove(); return; }
      if (!el) { el = document.createElement('div'); el.id = 'fpanel'; el.className = 'ppanel'; stage.appendChild(el); }
      const f = S.filters[F.key], cur = f[F.facet] || '';
      const opt = (v, label, n) => btn('fset:' + v, 'popt' + (cur === v ? ' on' : ''), `<span class="rtitle">${esc(label)}</span><span class="rside">${n}</span>`, cur === v ? 'data-autofocus' : '');
      el.innerHTML = `<h2>${F.facet}</h2><div class="scroll plist" data-m="80">${opt('', 'All', '')}${facetValues(F.key, F.facet, f, F.key === 'live' ? stationsIn(S.liveCat) : null).map(o => opt(o.v, o.v, o.n)).join('')}</div>`;
    }
    function closeFilter() { const o = F; F = null; renderFilter(); return o; }

    /* ----- player ----- */
    function renderPlayer() {
      const it = P.it, k = kind(it);
      let title, sub, controls, progress;
      if (k === 'live') {
        const n = nowOf(it);
        title = n.title; sub = `${it.num} · ${it.name} · ${P.quality || it.variants[0]}`;
        progress = `<div class="ptime"><span>${hhmm(n.start)}</span>${bar(pct(n))}<span>${hhmm(n.end)}</span></div>`;
        controls = btn('pl:prev', 'pbtn', IC.prev + 'Previous channel') + btn('pl:panel:channels', 'pbtn', 'Channels', 'data-autofocus') + btn('pl:next', 'pbtn', 'Next channel' + IC.next)
          + btn('pl:restart', 'pbtn', 'Start over') + btn('pl:panel:tracks', 'pbtn', 'Audio and subtitles') + btn('pl:guide', 'pbtn', 'Guide') + btn('pl:fav', 'pbtn', STAR(it.fav) + (it.fav ? 'Favourite' : 'Add to favourites')) + btn('pl:panel:keys', 'pbtn', 'Shortcuts');
      } else {
        title = k === 'movie' ? it.title : epTitle(it, P.se, P.ep);
        sub = k === 'movie' ? metaLine(it) : `${it.title} · Season ${P.se} · Episode ${P.ep}`;
        progress = `<div class="ptime"><span id="ppos">${fmt(P.pos)}</span><i class="bar" id="pbar"><b style="width:${P.pos / P.len * 100}%"></b></i><span>${fmt(P.len)}</span></div>`;
        controls = btn('pl:seek:-10', 'pbtn', '−10s') + btn('pl:toggle', 'pbtn', (P.paused ? IC.play + 'Play' : IC.pause + 'Pause'), 'data-autofocus') + btn('pl:seek:10', 'pbtn', '+10s')
          + btn('pl:panel:tracks', 'pbtn', 'Audio and subtitles') + (k === 'series' ? btn('pl:nextep', 'pbtn', 'Next episode' + IC.next) : '') + markButtons(P, (a, l) => btn(a, 'pbtn', l)) + btn('pl:panel:keys', 'pbtn', 'Shortcuts');
      }
      let panel = '';
      if (P.panel === 'channels') {
        panel = `<div class="ppanel"><h2>${esc(it.cat)}</h2><div class="scroll plist" data-m="80">${stationsIn(it.cat).map(st => btn('pl:ch:' + st.id, 'popt' + (st === it ? ' on' : ''), `<span class="num">${st.num}</span><span class="rmain"><span class="rtitle">${esc(st.name)}</span><span class="rsub" dir="auto">${esc(nowOf(st).title)}</span></span>`, st === it ? 'data-autofocus' : '')).join('')}</div></div>`;
      } else if (P.panel === 'tracks') {
        const opt = (grp, v, cur) => btn(`pl:${grp}:${v}`, 'popt' + (v === cur ? ' on' : ''), `<span class="rtitle">${v}</span><span class="rside">${v === cur ? 'Selected' : ''}</span>`, v === cur && grp === 'audio' ? 'data-autofocus' : '');
        const quals = k === 'live' && it.variants.length > 1 ? `<h2>Quality</h2>${it.variants.map(v => opt('quality', v, P.quality || it.variants[0])).join('')}` : '';
        panel = `<div class="ppanel"><h2>Audio</h2>${['Arabic', 'English'].map(v => opt('audio', v, P.audio)).join('')}<h2>Subtitles</h2>${['Off', 'Arabic', 'English'].map(v => opt('subs', v, P.subs)).join('')}${quals}</div>`;
      }
      else if (P.panel === 'keys') {
        const keys = [['Space or K', 'Play / pause'], ['← →', k === 'live' ? 'Previous / next channel' : 'Back / forward 10 seconds'], ['↑ ↓', 'Volume'], ['M', 'Mute'], ['F', 'Full screen'], ['S or A', 'Subtitles and audio'],
          ...(k === 'live' ? [['C', 'Channel list'], ['G', 'Guide']] : [['0 – 9', 'Jump to 0% – 90%']]), ...(k === 'series' ? [['N', 'Next episode']] : []), ...(k === 'live' ? [] : [['I', 'Skip intro'], ['O', 'Skip outro / next episode']]), ['Enter', 'Show the controls'], ['Esc or Backspace', 'Back'], ['?', 'This list']];
        panel = `<div class="ppanel"><h2>Keyboard shortcuts</h2><div class="klist">${keys.map(([a, b]) => `<b>${a}</b><span>${b}</span>`).join('')}</div><p class="hint">Arrows work as shortcuts while the controls are hidden.</p>${btn('back', 'popt', '<span class="rtitle">Close</span>', 'data-autofocus')}</div>`;
      }
      const offer = k === 'live' ? null : skipOffer(it, P.se, P.ep, P.pos, P.len);
      P.offer = offer ? offer.label : '';
      const skip = offer && !P.panel ? `<div class="pskip">${btn('pl:skip', 'pbtn skip', offer.label + (offer.k === 'outro' && !offer.last ? IC.next : ''))}</div>` : '';
      if (P.error) {
        playerEl.classList.remove('hideui');
        playerEl.innerHTML = `<div class="pvideo dead" style="--c:${it.color}"><i></i><b></b></div>
          <div class="ptop">${btn('back', 'pbtn pback', IC.back + 'Back')}</div>
          <div class="perror"><h1>This stream isn’t playing</h1>
            <p class="meta" dir="auto">${esc(k === 'live' ? it.name : it.title)} · the provider did not answer.</p>
            <div class="actions">${btn('pl:retry', 'cta primary', 'Try again', 'data-autofocus')}${k === 'live' && it.variants.length > 1 ? btn('pl:otherversion', 'cta', 'Try another version') : ''}${btn('back', 'cta', 'Back')}</div></div>`;
        playerEl.hidden = false; return;
      }
      playerEl.classList.toggle('hideui', !P.ui);
      playerEl.innerHTML = `<div class="pvideo" style="--c:${it.color}"><i></i><b></b><span dir="auto">${esc(k === 'live' ? it.name : it.title)}</span></div>
        <div class="ptop">${btn('back', 'pbtn pback', IC.back + 'Back')}<div class="kicker">${k === 'live' ? '<em class="livebadge">Live</em>' : ''}${esc(sub)}</div><h1 dir="auto">${esc(title)}</h1></div>
        <div class="pbottom${P.panel ? ' dim' : ''}">${progress}<div class="pcontrols">${controls}</div></div>${skip}${panel}`;
      playerEl.hidden = false;
    }
    function loadPos() {
      if (kind(P.it) === 'live') return;
      P.len = lenOf(P.it, P.se, P.ep); P.pos = startPos(P.it, P.se, P.ep);
      if (P.pos > 0) toast('Resuming from ' + fmt(P.pos));
    }
    function keepPos() { if (P && kind(P.it) !== 'live') savePos(P.it, P.se, P.ep, P.pos); }
    // The controls hide after 5 seconds of playing; any key or mouse move brings them back.
    function wake(focus) {
      if (!P) return;
      const was = P.ui; P.ui = true; playerEl.classList.remove('hideui');
      clearTimeout(wake.t);
      wake.t = setTimeout(() => { if (P && !P.panel && !P.paused) { P.ui = false; playerEl.classList.add('hideui'); if (playerEl.contains(document.activeElement)) document.activeElement.blur(); } }, 5000);
      if (!was && focus) focusDefault();
    }
    const redraw = () => { if (P.ui) rerender(renderPlayer); else renderPlayer(); };
    function openPlayer(arg) {
      const [id, se, ep] = arg.split(':'), it = find(id);
      P = { it, se: +se || 0, ep: +ep || 0, panel: null, paused: false, audio: 'Arabic', subs: 'Off', quality: null, pos: 0, len: 0, vol: 80, muted: false, ui: true, markStart: null, offer: '', returnTo: actOf(document.activeElement) };
      loadPos(); renderPlayer(); focusDefault(); wake();
    }
    function closePlayer() {
      keepPos();
      const back = P.returnTo; P = null; playerEl.hidden = true; playerEl.innerHTML = ''; clearTimeout(wake.t);
      // redraw the screen underneath so its progress bars and Resume buttons show the new position
      const tops = $$('.scroll', screenEl).map(el => el.scrollTop);
      render(); $$('.scroll', screenEl).forEach((el, i) => { el.scrollTop = tops[i] || 0; });
      focusAct(back) || focusDefault();
    }
    // the mockup has no video, so a clock stands in for playback
    setInterval(() => {
      if (!P || P.error || kind(P.it) === 'live' || P.paused) return;
      P.pos = Math.min(P.len, P.pos + 1);
      if (P.pos >= P.len) { P.paused = true; keepPos(); wake(); redraw(); return; }
      const o = skipOffer(P.it, P.se, P.ep, P.pos, P.len);
      if (o && o.k === 'intro' && setting('autoskip') === 'On') { seekTo(o.to, 'Intro skipped'); return; }
      if ((o ? o.label : '') !== P.offer) { redraw(); return; }           // a Skip button appears or goes away
      const a = $('#ppos'); if (a) { a.textContent = fmt(P.pos); $('#pbar b').style.width = P.pos / P.len * 100 + '%'; }
      if (P.pos % 5 === 0) keepPos();
    }, 1000);
    function seekTo(pos, label) { P.pos = Math.max(0, Math.min(P.len - 1, Math.floor(pos))); keepPos(); redraw(); if (!P.ui) toast((label ? label + ' · ' : '') + fmt(P.pos)); }
    // PC keyboard shortcuts. Returns true when the key was used.
    function playerKey(e) {
      if (P.error) return false;                                   // only the buttons of the error message work
      const k = e.key, low = k.toLowerCase(), type = kind(P.it), live = type === 'live';
      if (e.ctrlKey || e.metaKey || e.altKey || k === 'Escape' || k === 'Backspace') return false;
      const arrow = /^Arrow/.test(k);
      if (P.panel) return false;                                   // arrows and Enter work inside an open panel
      if (k === ' ' || low === 'k') { if (live) toast('Live channels cannot be paused'); else playerAct(['toggle']); return true; }
      if (low === 'm') { P.muted = !P.muted; toast(P.muted ? 'Muted' : 'Sound on · ' + P.vol + '%'); return true; }
      if (low === 'f') { try { if (document.fullscreenElement) document.exitFullscreen(); else document.documentElement.requestFullscreen().catch(() => {}); } catch (x) { /* not available in a preview */ } toast('Full screen'); return true; }
      if (low === 's' || low === 'a') { playerAct(['panel', 'tracks']); return true; }
      if (k === '?') { playerAct(['panel', 'keys']); return true; }
      if (low === 'c' && live) { playerAct(['panel', 'channels']); return true; }
      if (low === 'g' && live) { playerAct(['guide']); return true; }
      if (low === 'n' && type === 'series') { playerAct(['nextep']); return true; }
      if ((low === 'i' || low === 'o') && !live) {
        const o = skipOffer(P.it, P.se, P.ep, P.pos, P.len), want = low === 'i' ? 'intro' : 'outro';
        if (o && o.k === want) playerAct(['skip']); else toast(marksOf(P.it)[want === 'intro' ? 'ie' : 'oe'] == null ? `No ${want} marked yet · use Mark ${want}` : `Not in the ${want} now`);
        return true;
      }
      if (/^\d$/.test(k) && !live) { seekTo(P.len * k / 10, k * 10 + '%'); return true; }
      if (!P.ui) {
        if (k === 'Enter') { if (P.offer) playerAct(['skip']); else wake(true); return true; }   // OK presses Skip when it is showing
        if (k === 'ArrowLeft' || k === 'ArrowRight') { const fwd = k === 'ArrowRight'; if (live) playerAct([fwd ? 'next' : 'prev']); else seekTo(P.pos + (fwd ? 10 : -10), fwd ? '+10s' : '−10s'); return true; }
        if (k === 'ArrowUp' || k === 'ArrowDown') { P.vol = Math.max(0, Math.min(100, P.vol + (k === 'ArrowUp' ? 5 : -5))); P.muted = false; toast('Volume ' + P.vol + '%'); return true; }
      } else if (arrow || k === 'Enter') wake();                   // controls are showing: arrows move between them
      return false;
    }
    function playerAct(parts) {
      const [v, a] = parts, it = P.it;
      if (v === 'panel') { P.panel = a; P.ui = true; renderPlayer(); focusDefault(); return; }
      if (v === 'prev' || v === 'next') { const i = stations.indexOf(it), n = stations.length; P.it = stations[(i + (v === 'next' ? 1 : n - 1)) % n]; P.quality = null; redraw(); if (!P.ui) toast(P.it.num + ' · ' + P.it.name); return; }
      if (v === 'ch') { P.it = find(a); P.quality = null; P.panel = null; renderPlayer(); focusDefault(); return; }
      if (v === 'audio' || v === 'subs' || v === 'quality') { P[v] = a; rerender(renderPlayer); toast(`${v === 'subs' ? 'Subtitles' : v === 'audio' ? 'Audio' : 'Quality'}: ${a}`); return; }
      if (v === 'toggle') { P.paused = !P.paused; if (P.paused) keepPos(); wake(); redraw(); return; }
      if (v === 'restart') return toast('Playing from the start');
      if (v === 'seek') return seekTo(P.pos + +a);
      if (v === 'fav') { const on = toggleFav(it); redraw(); return toast(on ? 'Added to favourites' : 'Removed from favourites'); }
      if (v === 'retry') { P.error = false; P.ui = true; renderPlayer(); focusDefault(); wake(); return toast('Trying again…'); }
      if (v === 'otherversion') { const i = it.variants.indexOf(P.quality || it.variants[0]); P.quality = it.variants[(i + 1) % it.variants.length]; P.error = false; P.ui = true; renderPlayer(); focusDefault(); wake(); return toast('Trying ' + P.quality); }
      if (v === 'mark') { const msg = mark(P, a); redraw(); return toast(msg); }
      if (v === 'skip') {
        const o = skipOffer(it, P.se, P.ep, P.pos, P.len); if (!o) return;
        if (o.k === 'intro') return seekTo(o.to, 'Intro skipped');
        if (o.last) return seekTo(P.len); return playerAct(['nextep']);
      }
      if (v === 'guide') { closePlayer(); go('guide'); return; }
      if (v === 'nextep') {
        if (P.ep >= it.seasons[P.se - 1] && P.se >= it.seasons.length) return toast('This is the last episode');
        keepPos();
        if (P.ep < it.seasons[P.se - 1]) P.ep++; else { P.se++; P.ep = 1; }
        P.paused = false; P.markStart = null; loadPos(); redraw();
      }
    }

    /* ----- navigation between screens ----- */
    const actOf = el => (el && el.dataset && el.dataset.act) || null;
    function render() {
      screenEl.innerHTML = R[S.screen]();
      stage.classList.toggle('bare', ['login', 'sync', 'expired'].includes(S.screen));   // no top bar before the catalogue is there
      stage.classList.toggle('offline', !!S.offline);
      if (S.screen === 'sync') runSync();
      // the top bar turns solid once the home page is scrolled, so rows never show through it
      stage.classList.remove('scrolled');
      const home = $('.home', screenEl);
      if (home) home.addEventListener('scroll', () => stage.classList.toggle('scrolled', home.scrollTop > 8));
      const navKey = S.screen === 'detail' ? (S.param[0] === 'm' ? 'movies' : 'series') : S.screen;
      $$('#topbar [data-act]').forEach(b => b.classList.toggle('on', b.dataset.act === 'go:' + navKey));
      if (S.screen === 'search') updateResults();
    }
    function go(screen, param, push = true) {
      if (F) closeFilter();
      closeMenu(); S.confirm = null;
      if (screen === 'settings') S.scat = SCATS[0][0];
      if (push) S.hist.push({ screen: S.screen, param: S.param, focus: actOf(document.activeElement), season: S.season });
      S.screen = screen; S.param = param || null;
      if (screen === 'detail') { const it = find(param); S.season = it.resume ? it.resume[0] : 1; }
      render(); focusDefault();
    }
    function back() {
      if (M) { closeMenu(); focusAct('menu'); return; }
      if (['login', 'sync', 'expired'].includes(S.screen)) return;
      if (F) { const o = closeFilter(); if (o.key !== 'live') render(); focusAct(`fopen:${o.key}:${o.facet}`) || focusDefault(); return; }
      if (P) { if (P.panel) { const p = P.panel; P.panel = null; renderPlayer(); focusAct('pl:panel:' + p) || focusDefault(); wake(); } else closePlayer(); return; }
      if (inPanel()) { focusAct('scat:' + S.scat); return; }                 // Settings: from a panel back to the categories
      const h = S.hist.pop();
      if (!h) { if (S.screen !== 'home') go('home', null, false); return; }
      S.screen = h.screen; S.param = h.param; S.season = h.season; render();
      focusAct(h.focus) || focusDefault();
    }
    /* ----- profile menu ----- */
    function openMenu() {
      M = true;
      const el = document.createElement('div'); el.id = 'pmenu';
      el.innerHTML = btn('go:mylist', 'popt', '<span class="rtitle">My list</span>', 'data-autofocus') + btn('go:settings', 'popt', '<span class="rtitle">Settings</span>') + btn('go:sync', 'popt', '<span class="rtitle">Refresh catalogue</span>') + btn('signout', 'popt', '<span class="rtitle">Sign out</span>');
      stage.appendChild(el); setFocus($('[data-autofocus]', el));
    }
    function closeMenu() { M = false; const el = $('#pmenu'); if (el) el.remove(); }
    /* ----- first sync: counts run up, then Home (the real app reports real progress) ----- */
    function runSync() {
      clearInterval(runSync.t);
      const steps = [['live', 1642], ['movies', 20448], ['series', 8237], ['tags', 0]]; let i = 0, n = 0;
      const fmtN = x => x.toLocaleString('en-US');
      runSync.t = setInterval(() => {
        if (S.screen !== 'sync') return clearInterval(runSync.t);
        const [k, total] = steps[i], el = $('#sy-' + k);
        n = Math.min(100, n + (k === 'movies' ? 9 : 17));
        $('.scount', el).textContent = n >= 100 ? (total ? fmtN(total) : 'Done') : total ? `${fmtN(Math.round(total * n / 100))} of ${fmtN(total)}` : n + '%';
        $('.bar b', el).style.width = n + '%'; el.classList.toggle('done', n >= 100);
        if (n >= 100) { i++; n = 0; if (i === steps.length) { clearInterval(runSync.t); S.hist = []; setTimeout(() => { if (S.screen === 'sync') go('home', null, false); }, 500); } }
      }, 110);
    }
    function rerender(fn) { const a = actOf(document.activeElement); fn(); focusAct(a) || focusDefault(); }
    function toast(msg) { toastEl.textContent = msg; toastEl.classList.add('show'); clearTimeout(toast.t); toast.t = setTimeout(() => toastEl.classList.remove('show'), 1800); }

    function act(a) {
      const i = a.indexOf(':'), verb = i < 0 ? a : a.slice(0, i), arg = i < 0 ? '' : a.slice(i + 1);
      switch (verb) {
        case 'go': if (arg !== S.screen || S.param) go(arg); break;
        case 'back': back(); break;
        case 'menu': if (M) { closeMenu(); focusAct('menu'); } else openMenu(); break;
        case 'mylist': { const on = toggleList(find(arg)); rerender(render); toast(on ? 'Added to My list' : 'Removed from My list'); break; }
        case 'fav': { const on = toggleFav(find(arg)); rerender(render); if (!focusables().includes(document.activeElement)) focusDefault(); toast(on ? 'Added to favourites' : 'Removed from favourites'); break; }
        case 'pwshow': { const p = $('#lg-pass'); p.type = p.type === 'password' ? 'text' : 'password'; document.activeElement.textContent = p.type === 'password' ? 'Show' : 'Hide'; break; }
        case 'signin': {
          const v = ['#lg-url', '#lg-user', '#lg-pass'].map(q => $(q).value.trim());
          if (v.some(x => !x)) { $('#lg-err').textContent = 'Enter the provider address, username and password.'; setFocus($(['#lg-url', '#lg-user', '#lg-pass'][v.findIndex(x => !x)])); break; }
          if (!/^https?:\/\/\S+\.\S+/.test(v[0])) { $('#lg-err').textContent = 'The address should look like http://provider.example:8080'; setFocus($('#lg-url')); break; }
          S.hist = []; go(v[1].toLowerCase() === 'expired' ? 'expired' : 'sync', null, false); break;
        }
        case 'signout': S.hist = []; go('login', null, false); break;
        case 'set': cycleSetting(arg); rerender(render); break;
        case 'scat': if (S.scat === arg) enterPanel(); else openCat(arg); break;
        case 'confirm':
          if (S.confirm === arg) { if (arg === 'history') clearHistory(); else clearMarks(); S.confirm = null; rerender(render); toast(arg === 'history' ? 'Watch history cleared' : 'Skip marks cleared'); }
          else { S.confirm = arg; rerender(render); }
          break;
        case 'offline': S.offline = !S.offline; rerender(render); break;
        case 'demoerror': openPlayer(stations[0].id); P.error = true; renderPlayer(); focusDefault(); break;
        case 'detail': go('detail', arg); break;
        case 'play': openPlayer(arg); break;
        case 'pl': playerAct(arg.split(':')); break;
        case 'toast': toast(arg); break;
        case 'lcat': S.liveCat = arg; rerender(render); break;
        case 'gcat': S.guideCat = arg; rerender(render); break;
        case 'fopen': {
          const [key, facet] = arg.split(':');
          if (key === 'live') { F = { key, facet }; renderFilter(); focusDefault(); break; }           // Live TV keeps its side panel
          const same = F && F.key === key && F.facet === facet;                                       // pressing the open filter again closes its row
          F = same ? null : { key, facet, fresh: !F };
          render();
          if (F) { F.fresh = false; focusDefault(); } else focusAct(a);
          break;
        }
        case 'fset': { const o = closeFilter(); if (arg) S.filters[o.key][o.facet] = arg; else delete S.filters[o.key][o.facet]; render(); focusAct(`fopen:${o.key}:${o.facet}`) || focusDefault(); break; }
        case 'fclear': if (F) closeFilter(); S.filters[arg] = {}; render(); focusDefault(); break;
        case 'season': S.season = +arg.replace('Season ', ''); rerender(render); break;
        case 'kb': S.kb = arg; render(); focusAct('kb:' + (arg === 'en' ? 'ar' : 'en')); break;
        case 'q': S.q = arg; updateResults(); break;
        case 'key': S.q = arg === 'space' ? S.q + ' ' : arg === 'del' ? S.q.slice(0, -1) : arg === 'clear' ? '' : S.q + arg; updateResults(); break;
      }
    }

    /* ----- Settings: the keys open each category they reach; Right or Enter goes into its
       panel, Left or Back returns; Up and Down never cross between the two ----- */
    const inPanel = () => S.screen === 'settings' && !P && !M && !!document.activeElement.closest('.spanel');
    function openCat(id) { S.scat = id; S.confirm = null; render(); focusAct('scat:' + id); }
    function enterPanel() { setFocus($('.spanel .f', screenEl)); }
    function settingsMove(dir, cur) {                                // true when the key was used here
      if (S.screen !== 'settings' || P || M || !cur.closest('.settings')) return false;
      const panel = inPanel();
      if (dir === 'right' || dir === 'left') { if (dir === 'right' && !panel) enterPanel(); else if (dir === 'left' && panel) focusAct('scat:' + S.scat); return true; }
      const list = $$(panel ? '.spanel .f' : '.scat', screenEl), to = list[list.indexOf(cur) + (dir === 'down' ? 1 : -1)];
      if (to) { if (panel) setFocus(to); else openCat(actOf(to).slice(5)); return true; }
      return dir === 'down' || panel;
    }

    /* ----- focus engine: arrows move to the nearest control in that direction ----- */
    const scopeEl = () => M ? $('#pmenu') : F && F.key === 'live' ? $('#fpanel') : P ? (P.panel ? $('.ppanel', playerEl) : playerEl) : stage;
    const focusables = () => $$('.f', scopeEl()).filter(el => el.offsetParent !== null);
    function setFocus(el) {
      if (!el) return false;
      el.focus({ preventScroll: true });
      // rows of tabs and filter values scroll sideways to keep the focused one in view
      const hs = el.closest('.tabs');
      if (hs) { const l = el.offsetLeft, r = l + el.offsetWidth; if (l < hs.scrollLeft + 60) hs.scrollLeft = l - 60; else if (r > hs.scrollLeft + hs.clientWidth - 60) hs.scrollLeft = r - hs.clientWidth + 60; }
      const sc = el.closest('.scroll');
      if (sc) {
        if (el.closest('.hero')) sc.scrollTop = 0;
        else {
          const r = el.getBoundingClientRect(), c = sc.getBoundingClientRect(), m = +(sc.dataset.m || 150);
          const top = (r.top - c.top) / scale, bot = (r.bottom - c.top) / scale, h = sc.clientHeight;
          if (top < m) sc.scrollTop += top - m; else if (bot > h - m) sc.scrollTop += bot - (h - m);
        }
      }
      return true;
    }
    function focusAct(a) { return a ? setFocus(focusables().find(el => el.dataset.act === a)) : false; }
    function focusDefault() { const list = focusables(), sc = (M || P || (F && F.key === 'live')) ? scopeEl() : screenEl; return setFocus($('[data-autofocus]', sc) || list.find(el => sc.contains(el)) || list[0]); }
    function move(dir) {
      const list = focusables(), cur = document.activeElement;
      if (!list.includes(cur)) return focusDefault();
      if (settingsMove(dir, cur)) return;
      const a = cur.getBoundingClientRect(), horiz = dir === 'left' || dir === 'right';
      // Up/down stay inside the current scrolling area (or the top bar) while it has
      // something in that direction; only then do they jump to another area.
      const zone = el => el.closest('.scroll, #topbar');
      let best = null, bestScore = Infinity, bestZone = false;
      for (const el of list) {
        if (el === cur) continue;
        const b = el.getBoundingClientRect(), same = !horiz && zone(el) === zone(cur);
        if (bestZone && !same) continue;
        const gap = dir === 'right' ? b.left - a.right : dir === 'left' ? a.left - b.right : dir === 'down' ? b.top - a.bottom : a.top - b.bottom;
        if (gap < -6 * scale) continue;
        const off = horiz ? Math.max(0, Math.max(a.top, b.top) - Math.min(a.bottom, b.bottom)) : Math.max(0, Math.max(a.left, b.left) - Math.min(a.right, b.right));
        if (horiz && off > 0) continue; // left/right never jump to another row: the end of a row is the end
        const align = horiz ? Math.abs(a.top - b.top) : Math.abs(a.left - b.left);
        const s = Math.max(gap, 0) + off * 4 + (off ? 400 * scale : 0) + align * 0.05;
        if (s < bestScore || (same && !bestZone)) { bestScore = s; best = el; bestZone = same; }
      }
      if (best) setFocus(best);
      if (best && best.classList.contains('scat') && actOf(best) !== 'scat:' + S.scat) openCat(actOf(best).slice(5));
    }

    document.addEventListener('click', e => { const b = e.target.closest('[data-act]'); if (b) act(b.dataset.act); });
    document.addEventListener('mouseover', e => { const b = e.target.closest('.f'); if (b && b !== document.activeElement) b.focus({ preventScroll: true }); });
    document.addEventListener('focusin', e => {
      const el = e.target;
      if (el.dataset.st) updatePreview(find(el.dataset.st));
      if (el.dataset.info) { const [t, s] = el.dataset.info.split('|'); $('#ginfo').innerHTML = `<h1 dir="auto">${esc(t)}</h1><div class="meta">${esc(s)}</div>`; }
    });
    document.addEventListener('keydown', e => {
      if (e.target.tagName === 'INPUT') {                          // typing in a sign-in field: only Up, Down and Enter navigate
        if (e.key === 'ArrowUp' || e.key === 'ArrowDown') { e.preventDefault(); move(e.key === 'ArrowUp' ? 'up' : 'down'); }
        else if (e.key === 'Enter') { e.preventDefault(); move('down'); }
        else if (e.key === 'ArrowRight' && e.target.selectionStart === e.target.value.length) { e.preventDefault(); move('right'); }   // past the end of the text: on to the next control
        else if (e.key === 'ArrowLeft' && e.target.selectionEnd === 0) { e.preventDefault(); move('left'); }
        return;
      }
      if (P && playerKey(e)) { e.preventDefault(); return; }
      const dirs = { ArrowLeft: 'left', ArrowRight: 'right', ArrowUp: 'up', ArrowDown: 'down' };
      if (dirs[e.key]) { e.preventDefault(); move(dirs[e.key]); return; }
      if (e.key === 'Escape') { e.preventDefault(); back(); return; }
      const typing = S.screen === 'search' && !P;
      if (e.key === 'Backspace') { e.preventDefault(); if (typing && S.q) act('key:del'); else back(); return; }
      if (typing && e.key.length === 1 && !e.ctrlKey && !e.metaKey && !e.altKey) { e.preventDefault(); S.q += e.key; updateResults(); return; }
      if (e.key === '/' && !P) { e.preventDefault(); act('go:search'); return; }
      if (e.key === 'Enter' && !focusables().includes(document.activeElement)) { e.preventDefault(); focusDefault(); }
    });
    document.addEventListener('keyup', e => { if (e.key === ' ' && S.screen === 'search' && !P) e.preventDefault(); });

    $('#topbar .me').outerHTML = btn('menu', 'me', 'A', 'aria-label="Profile menu"');
    stage.insertAdjacentHTML('beforeend', '<div id="offbar">No internet · showing the catalogue saved today at 20:58. Playback needs a connection.</div>');
    playerEl.addEventListener('mousemove', () => wake());
    render(); focusDefault();
    window.MOCK = { S, search, stations, go, act, player: () => P };
  }

