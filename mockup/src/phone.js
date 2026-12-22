  /* =====================================================================
     ANDROID PHONE: same look, branding and features as the big screen,
     laid out for a narrow touch screen (bottom bar in place of the top bar;
     the guide is not in the bar, it opens from the live player)
     ===================================================================== */
  if (ui === 'phone') {
    const scr = $('#pscreen'), nav = $('#pnav'), sheet = $('#psheet'), snack = $('#psnack');
    const TABS = ['home', 'live', 'movies', 'series'];
    const S = { screen: 'home', param: null, hist: [], liveCat: 'Favourites', filters: { movies: {}, series: {}, live: {} }, season: 1, q: '', scat: null };
    let P = null, SH = null;

    const a = (act, cls, inner, extra = '') => `<button class="${cls}" data-act="${esc(act)}" ${extra}>${inner}</button>`;
    const art = (color, title, cls = '', it) => `<span class="art ${cls}" style="--c:${color}"><span dir="auto">${esc(title)}</span>${it ? posterImg(it) : ''}</span>`;
    const bar = p => `<i class="bar"><b style="width:${p}%"></b></i>`;
    const dot = (c, cls = '') => `<i class="dot ${cls}" style="background:${c}"></i>`;
    const tabs = (list, cur, verb) => `<div class="tabs">${list.map(c => a(verb + ':' + c, 'tab' + (c === cur ? ' on' : ''), esc(c))).join('')}</div>`;
    const header = (title, backBtn, actions = '') => `<header class="bar">${backBtn ? a('back', 'icon', IC.back, 'aria-label="Back"') : ''}<h1>${esc(title)}</h1><span class="grow"></span>${actions}</header>`;
    const searchBtn = a('go:search', 'icon', IC.search, 'aria-label="Search"');
    const poster = it => a('detail:' + it.id, 'tile poster', art(it.color, it.title, '', it) + `<span class="cap name" dir="auto">${esc(it.title)}</span><span class="cap">${esc(caption(it)) || '&nbsp;'}</span>`);
    const chRow = (st, act, sel) => { const n = nowOf(st); return a(act + st.id, 'chrow' + (sel ? ' on' : ''), `<span class="num">${st.num}</span><span class="chmain"><span class="chname">${dot(st.color)}${esc(st.name)}</span><span class="chshow" dir="auto">${esc(n.title)}</span></span><span class="chtime">${hhmm(n.start)} – ${hhmm(n.end)}</span>${bar(pct(n))}`); };
    // the filter names, and under them (when one is open) a second row with its values
    const filterRow = (key, base) => {
      const f = S.filters[key], open = S.open && S.open.key === key ? S.open : null;
      const names = `<div class="tabs filters">${usableFacets(key).map(n => a(`fopen:${key}:${n}`, 'tab' + (f[n] ? ' on' : '') + (open && open.facet === n ? ' open' : ''), f[n] ? `${n}: ${esc(f[n])}` : n)).join('')}${Object.keys(f).length ? a('fclear:' + key, 'tab', 'Clear filters') : ''}</div>`;
      if (!open) return names;
      const cur = f[open.facet] || '';
      const val = (v, label, n) => a(`fset:${key}:${open.facet}:${v}`, 'tab' + (cur === v ? ' on' : ''), esc(label) + (n ? `<small>${n}</small>` : ''));
      return names + `<div class="tabs filters values${open.fresh ? ' slide' : ''}">${val('', 'All', '')}${facetValues(key, open.facet, f, base).map(o => val(o.v, o.v, o.n)).join('')}</div>`;
    };
    const hrow = (title, inner) => inner ? `<h2>${title}</h2><div class="hscroll">${inner}</div>` : '';

    const R = {
      home() {
        const f = tagged('movies', 'Collection', 'Recently added').find(m => m.poster) || D.movieList[0];
        return `<header class="bar over"><div class="logo">IPT<b>V</b><span>iewer</span></div><span class="grow"></span>${searchBtn}${a('go:settings', 'icon', sicon('settings'), 'aria-label="Settings"')}</header>
          <div class="hero"><div class="heroart" style="--c:${f.color}" aria-hidden="true">${posterImg(f)}<i class="fade"></i></div>
            <div class="herotext"><div class="kicker">Movie · Recently added</div><h1 dir="auto">${esc(f.title)}</h1>
              <div class="meta">${esc([metaLine(f), tagLine(f)].filter(Boolean).join(' · '))}</div>
              <div class="actions">${a('play:' + f.id, 'cta primary', IC.play + 'Play')}${a('detail:' + f.id, 'cta', 'More info')}</div></div></div>
          ${hrow('Continue watching', continueList().map(c => a(c.act, 'tile wide', `<span class="art" style="--c:${c.color}"><span dir="auto">${esc(c.title)}</span>${still(c.it, c.key)}</span>` + bar(c.pct) + `<span class="cap name" dir="auto">${esc(c.title)}</span><span class="cap">${esc(c.sub)}</span>`)).join(''))}
          ${hrow('On now on your channels', stationsIn('Favourites').slice(0, 5).map(st => { const n = nowOf(st); return a('play:' + st.id, 'chan', `<span class="chname">${dot(st.color)}${esc(st.name)}</span><span class="chshow" dir="auto">${esc(n.title)}</span>${bar(pct(n))}`); }).join(''))}
          ${hrow('Recently added movies', tagged('movies', 'Collection', 'Recently added').filter(m => m !== f).slice(0, 10).map(poster).join(''))}
          ${hrow('Ramadan 2026', tagged('series', 'Collection', 'Ramadan 2026').slice(0, 10).map(poster).join(''))}
          ${hrow('Recently added series', tagged('series', 'Collection', 'Recently added').slice(0, 10).map(poster).join(''))}
          ${hrow('Arabic movies 2026', D.movieList.filter(m => has(m, 'Language', 'Arabic') && has(m, 'Year', '2026')).slice(0, 10).map(poster).join(''))}
          ${hrow('Tom Cruise', tagged('movies', 'Actor', 'Tom Cruise').slice(0, 10).map(poster).join(''))}`;
      },
      live() {
        const list = stationsIn(S.liveCat).filter(st => matches(st, S.filters.live));
        return header('Live TV', false, searchBtn) + tabs(['Favourites', 'All', ...D.categories], S.liveCat, 'lcat') + filterRow('live', stationsIn(S.liveCat))
          + (list.length ? `<div class="list">${list.map(st => chRow(st, 'play:')).join('')}</div>` : '<p class="empty">No channels match these filters.</p>');
      },
      guide() {
        const W0 = 20 * 60 + 30, SPAN = 180, PX = 4;
        const times = [0, 30, 60, 90, 120, 150].map(m => `<span style="left:${m * PX}px">${hhmm(W0 + m)}</span>`).join('');
        const names = stations.map(st => `<div class="gname">${esc(st.name)}</div>`).join('');
        const lines = stations.map(st => `<div class="gline">${st.progs.filter(p => p.end > W0 && p.start < W0 + SPAN).map(p => {
          const s = Math.max(p.start, W0), e = Math.min(p.end, W0 + SPAN), live = p.start <= NOW && NOW < p.end;
          return a(live ? 'play:' + st.id : p.end <= NOW ? 'snack:This programme has ended' : 'snack:Reminder set for ' + hhmm(p.start), 'gprog' + (live ? ' now' : ''), `<span dir="auto">${esc(p.title)}</span>`, `style="left:${(s - W0) * PX}px;width:${(e - s) * PX - 2}px"`);
        }).join('')}</div>`).join('');
        return header('Guide (sample)', true, searchBtn) + `<div class="pguide"><div class="gnames"><div class="gcorner">Sat 12 Dec</div>${names}</div>
          <div class="gscroll"><div class="gtimes" style="width:${SPAN * PX}px">${times}</div><div class="glines" style="width:${SPAN * PX}px"><i class="nowline" style="left:${(NOW - W0) * PX}px"></i>${lines}</div></div></div>`;
      },
      // Settings: the list of categories; tapping one opens its panel, Back returns to the list
      settings() {
        const cats = SCATS.filter(c => !['shortcuts', 'states'].includes(c[0])), cur = cats.find(c => c[0] === S.param);
        if (!cur) return header('Settings', true) + `<div class="scats">${cats.map(([id, t]) => a('scat:' + id, 'scat', sicon(id) + `<span>${t}</span>` + sicon('chevron'))).join('')}</div>`;
        return header(cur[1], true) + `<div class="spanel">${settingsPanel(cur[0], S, a, false)}</div>`;
      },
      movies() { return R.library('movies', 'Movies', D.movieList); },
      series() { return R.library('series', 'Series', D.seriesList); },
      library(key, title, all) {
        const list = all.filter(it => matches(it, S.filters[key]));
        return header(title, false, searchBtn) + filterRow(key) + `<div class="count">${list.length} of ${all.length}${list.length > 90 ? ' · showing the first 90' : ''}</div>`
          + (list.length ? `<div class="pgrid">${list.slice(0, 90).map(poster).join('')}</div>` : '<p class="empty">Nothing matches these filters.</p>');
      },
      detail() {
        const it = find(S.param), isS = kind(it) === 'series', r = it.resume, t = it.t;
        let extra, primary;
        if (isS) {
          const se = S.season;
          let pe = r ? [r[0], r[1]] : [1, 1];
          if (r && r[2] >= 95 && r[1] < it.seasons[r[0] - 1]) pe = [r[0], r[1] + 1];   // finished: offer the next one
          const from = startPos(it, pe[0], pe[1]);
          primary = a(`play:${it.id}:${pe[0]}:${pe[1]}`, 'cta primary', IC.play + (from ? `Resume S${pe[0]} E${pe[1]} · ${fmt(from)}` : `Play S${pe[0]} E${pe[1]}`));
          extra = tabs(it.seasons.map((_, i) => 'Season ' + (i + 1)), 'Season ' + se, 'season') + `<div class="list">${Array.from({ length: it.seasons[se - 1] }, (_, i) => {
            const e = i + 1, k = `${it.id}:${se}:${e}`, p = pctOf(k);
            return a('play:' + k, 'ep', `${thumb(it, k)}<span class="num">${e}</span><span class="eptitle">${esc(epTitle(it, se, e))}</span><span class="epstate">${p >= 95 ? 'Watched' : p ? fmt(W[k][1] - W[k][0]) + ' left' : fmt(lenOf(it, se, e))}</span>`);
          }).join('')}</div>`;
        } else {
          const from = startPos(it, 0, 0);
          primary = a('play:' + it.id, 'cta primary', IC.play + (from ? 'Resume · ' + fmt(from) : 'Play'));
          extra = hrow('More ' + esc(similarLabel(it)), similar(it).map(poster).join(''));
        }
        return `<div class="dhead">${art(it.color, it.title, 'wide', it)}${a('back', 'icon over', IC.back, 'aria-label="Back"')}</div>
          <div class="pad"><div class="kicker">${isS ? 'Series' : 'Movie'}${t.Genre.length ? ' · ' + esc(t.Genre.join(' · ')) : ''}</div>
          <h1 class="dtitle" dir="auto">${esc(it.title)}</h1>
          <div class="meta">${esc(metaLine(it))}</div>
          ${tagLine(it) ? `<div class="meta dim">${esc(tagLine(it))}</div>` : ''}
          <div class="actions">${primary}${a('snack:Added to My list', 'cta', 'Add to my list')}</div>
          <div class="from">Provider category: ${esc(it.cats.join(', '))}</div>
          <div class="from" dir="auto">Listed as: ${esc(listed(it))}</div></div>${extra}`;
      },
      search() {
        return `<header class="bar">${a('back', 'icon', IC.back, 'aria-label="Back"')}<label class="sr" for="pq">Search</label><div class="qbox">${IC.search}<input id="pq" type="text" dir="auto" autocomplete="off" placeholder="Channels, movies, series" value="${esc(S.q)}"></div></header><div id="presults"></div>`;
      }
    };
    function resultsHTML() {
      if (!S.q.trim()) return `<h2>Try a search</h2><div class="list">${SUGGEST.map(s => a('q:' + s, 'res', `<span class="rmain"><span class="rtitle" dir="auto">${esc(s)}</span></span>`)).join('')}</div>`;
      const r = search(S.q), parts = [];
      const group = (t, html) => html && parts.push(`<h2>${t}</h2><div class="list">${html}</div>`);
      group('Channels', r.channels.map(st => a('play:' + st.id, 'res', `${dot(st.color, 'big')}<span class="rmain"><span class="rtitle">${esc(st.name)}</span><span class="rsub" dir="auto">Now: ${esc(nowOf(st).title)}</span></span><span class="rside">${esc(versions(st))}</span>`)).join(''));
      group('On now and next', r.programmes.map(p => a('play:' + p.st.id, 'res', `${dot(p.st.color, 'big')}<span class="rmain"><span class="rtitle" dir="auto">${esc(p.title)}</span><span class="rsub">${esc(p.st.name)} · ${hhmm(p.start)} – ${hhmm(p.end)}</span></span><span class="rside${p.start <= NOW ? ' onair' : ''}">${p.start <= NOW ? 'Live' : 'Later'}</span>`)).join(''));
      const vod = (label, list) => list.map(m => a('detail:' + m.id, 'res', `${dot(m.color, 'big sq')}<span class="rmain"><span class="rtitle" dir="auto">${esc(m.title)}</span><span class="rsub">${label}${caption(m) ? ' · ' + esc(caption(m)) : ''}</span></span><span class="rside">${m.t.Quality.join(' · ')}</span>`)).join('');
      group('Movies', vod('Movie', r.movies));
      group('Series', vod('Series', r.series));
      const understood = r.tags.length ? `<div class="understood">Filters understood: ${esc(r.tags.join(' · '))}</div>` : '';
      return parts.length ? understood + parts.join('') : `<h2>No results for “${esc(S.q)}”</h2><p class="empty">Check the spelling, or try a programme name.</p>`;
    }
    function playerHTML() {
      const it = P.it, k = kind(it);
      let title, sub, p, left = '', right = '', list = '';
      if (k === 'live') {
        const n = nowOf(it); title = n.title; sub = `${it.num} · ${it.name} · ${P.quality || it.variants[0]}`; p = pct(n); left = hhmm(n.start); right = hhmm(n.end);
        list = `<h2>${esc(it.cat)}</h2><div class="list">${stationsIn(it.cat).map(st => chRow(st, 'pl:ch:', st === it)).join('')}</div>`;
      } else { title = k === 'movie' ? it.title : epTitle(it, P.se, P.ep); sub = k === 'movie' ? metaLine(it) : `${it.title} · Season ${P.se} · Episode ${P.ep}`; p = P.pos / P.len * 100; left = fmt(P.pos); right = fmt(P.len); }
      const live = k === 'live';
      const offer = live ? null : skipOffer(it, P.se, P.ep, P.pos, P.len);
      P.offer = offer ? offer.label : '';
      const skip = offer ? `<div class="pskip">${a('pl:skip', 'cta primary', offer.label + (offer.k === 'outro' && !offer.last ? IC.next : ''))}</div>` : '';
      return `<div class="pvideo">${art(it.color, live ? it.name : it.title, 'wide')}${a('back', 'icon over', IC.back, 'aria-label="Close player"')}</div>
        <div class="pad"><div class="kicker plain">${live ? '<em class="livebadge">Live</em>' : ''}${esc(sub)}</div><h1 class="ptitle" dir="auto">${esc(title)}</h1>
        <div class="ptime"><span id="ppos">${left}</span><i class="bar" id="pbar"><b style="width:${p}%"></b></i><span>${right}</span></div>
        <div class="pcontrols">${a('pl:prev', 'pbtn', live ? IC.prev + 'Previous' : '−10s')}${a('pl:toggle', 'pbtn', P.paused ? IC.play + 'Play' : IC.pause + 'Pause')}${a('pl:next', 'pbtn', live ? 'Next' + IC.next : '+10s')}${a('pl:tracks', 'pbtn', 'Audio and subtitles')}${live ? a('pl:guide', 'pbtn', 'Guide') : (k === 'series' ? a('pl:nextep', 'pbtn', 'Next episode' + IC.next) : '')}${live ? '' : markButtons(P, (x, l) => a(x, 'pbtn', l))}</div>${skip}</div>${list}`;
    }
    function sheetHTML() {
      let body;
      if (SH.kind === 'tracks') {
        const opt = (grp, v, cur) => a(`pl:${grp}:${v}`, 'popt' + (v === cur ? ' on' : ''), `<span class="rtitle">${v}</span><span class="rside">${v === cur ? 'Selected' : ''}</span>`);
        const it = P.it, quals = kind(it) === 'live' && it.variants.length > 1 ? `<h2>Quality</h2>${it.variants.map(v => opt('quality', v, P.quality || it.variants[0])).join('')}` : '';
        body = `<h2>Audio</h2>${['Arabic', 'English'].map(v => opt('audio', v, P.audio)).join('')}<h2>Subtitles</h2>${['Off', 'Arabic', 'English'].map(v => opt('subs', v, P.subs)).join('')}${quals}`;
      }
      return `<div class="scrim" data-act="closesheet"></div><div class="sheet">${body}</div>`;
    }
    function loadPos() {
      if (kind(P.it) === 'live') return;
      P.len = lenOf(P.it, P.se, P.ep); P.pos = startPos(P.it, P.se, P.ep);
      if (P.pos > 0) snackbar('Resuming from ' + fmt(P.pos));
    }
    function keepPos() { if (P && kind(P.it) !== 'live') savePos(P.it, P.se, P.ep, P.pos); }
    // the mockup has no video, so a clock stands in for playback
    setInterval(() => {
      if (!P || kind(P.it) === 'live' || P.paused) return;
      P.pos = Math.min(P.len, P.pos + 1);
      if (P.pos >= P.len) { keepPos(); keep(() => { P.paused = true; }); return; }
      const o = skipOffer(P.it, P.se, P.ep, P.pos, P.len);
      if ((o ? o.label : '') !== P.offer) { keep(() => {}); return; }      // a Skip button appears or goes away
      const el = $('#ppos'); if (el) { el.textContent = fmt(P.pos); $('#pbar b').style.width = P.pos / P.len * 100 + '%'; }
      if (P.pos % 5 === 0) keepPos();
    }, 1000);
    function showSheet(s) { SH = s; sheet.hidden = !s; sheet.innerHTML = s ? sheetHTML() : ''; }

    function render() {
      scr.innerHTML = P ? playerHTML() : R[S.screen]();
      nav.hidden = !!P || !TABS.includes(S.screen);
      $$('[data-act]', nav).forEach(b => b.classList.toggle('on', b.dataset.act === 'go:' + S.screen));
      if (!P && S.screen === 'search') { $('#presults').innerHTML = resultsHTML(); const i = $('#pq'); i.focus(); i.setSelectionRange(i.value.length, i.value.length); }
    }
    function go(screen, param, push = true) {
      S.open = null; S.confirm = null;
      if (push) S.hist.push({ screen: S.screen, param: S.param, season: S.season, top: scr.scrollTop });
      S.screen = screen; S.param = param || null;
      if (screen === 'detail') { const it = find(param); S.season = it.resume ? it.resume[0] : 1; }
      render(); scr.scrollTop = 0;
    }
    function back() {
      if (SH) return showSheet(null);
      if (P) { keepPos(); P = null; render(); scr.scrollTop = S.keepTop || 0; return; }
      const h = S.hist.pop(); if (!h) return go('home', null, false);
      S.screen = h.screen; S.param = h.param; S.season = h.season; render(); scr.scrollTop = h.top;
    }
    function keep(fn) { const t = scr.scrollTop; fn(); render(); scr.scrollTop = t; }
    function snackbar(msg) { snack.textContent = msg; snack.classList.add('show'); clearTimeout(snackbar.t); snackbar.t = setTimeout(() => snack.classList.remove('show'), 1800); }
    function act(x) {
      const i = x.indexOf(':'), verb = i < 0 ? x : x.slice(0, i), arg = i < 0 ? '' : x.slice(i + 1);
      switch (verb) {
        case 'go': if (TABS.includes(arg)) { S.hist = []; go(arg, null, false); } else go(arg); break;
        case 'back': back(); break;
        case 'detail': go('detail', arg); break;
        case 'play': { const [id, se, ep] = arg.split(':'); S.keepTop = scr.scrollTop; P = { it: find(id), se: +se || 0, ep: +ep || 0, paused: false, audio: 'Arabic', subs: 'Off', quality: null, pos: 0, len: 0, markStart: null, offer: '' }; loadPos(); render(); scr.scrollTop = 0; break; }
        case 'snack': snackbar(arg); break;
        case 'scat': go('settings', arg); break;
        case 'set': keep(() => { cycleSetting(arg); }); break;
        case 'confirm':
          if (S.confirm !== arg) { keep(() => { S.confirm = arg; }); break; }
          keep(() => { if (arg === 'history') clearHistory(); else clearMarks(); S.confirm = null; });
          snackbar(arg === 'history' ? 'Watch history cleared' : 'Skip marks cleared'); break;
        case 'lcat': keep(() => { S.liveCat = arg; }); break;
        case 'season': keep(() => { S.season = +arg.replace('Season ', ''); }); break;
        case 'q': S.q = arg; render(); break;
        case 'fopen': { const [key, facet] = arg.split(':'), same = S.open && S.open.key === key && S.open.facet === facet; keep(() => { S.open = same ? null : { key, facet, fresh: !S.open }; }); if (S.open) S.open.fresh = false; break; }   // pressing the open filter again closes its row
        case 'fset': { const [key, facet, ...v] = arg.split(':'), val = v.join(':'); keep(() => { if (val) S.filters[key][facet] = val; else delete S.filters[key][facet]; S.open = null; }); break; }
        case 'fclear': keep(() => { S.filters[arg] = {}; S.open = null; }); break;
        case 'closesheet': showSheet(null); break;
        case 'pl': {
          const [v, val] = arg.split(':'), it = P.it, live = kind(it) === 'live';
          if (v === 'ch') { P.it = find(val); P.quality = null; render(); scr.scrollTop = 0; }
          else if (v === 'prev' || v === 'next') { if (live) { const n = stations.length, j = stations.indexOf(it); P.it = stations[(j + (v === 'next' ? 1 : n - 1)) % n]; P.quality = null; keep(() => {}); } else { P.pos = Math.max(0, Math.min(P.len - 1, P.pos + (v === 'next' ? 10 : -10))); keepPos(); keep(() => {}); } }
          else if (v === 'toggle') { keepPos(); keep(() => { P.paused = !P.paused; }); }
          else if (v === 'tracks') showSheet({ kind: 'tracks' });
          else if (v === 'mark') { const msg = mark(P, val); keep(() => {}); snackbar(msg); }
          else if (v === 'skip') {
            const o = skipOffer(it, P.se, P.ep, P.pos, P.len); if (!o) return;
            if (o.k === 'intro') { P.pos = o.to; keepPos(); keep(() => {}); snackbar('Intro skipped'); }
            else if (o.last) { P.pos = P.len - 1; keepPos(); keep(() => {}); }
            else act('pl:nextep');
          }
          else if (v === 'audio' || v === 'subs' || v === 'quality') { P[v] = val; showSheet(SH); keep(() => {}); }
          else if (v === 'guide') { P = null; go('guide'); }
          else if (v === 'nextep') { if (P.ep >= it.seasons[P.se - 1] && P.se >= it.seasons.length) return snackbar('This is the last episode'); keepPos(); if (P.ep < it.seasons[P.se - 1]) P.ep++; else { P.se++; P.ep = 1; } P.paused = false; P.markStart = null; loadPos(); keep(() => {}); }
          break;
        }
      }
    }
    document.addEventListener('click', e => { const b = e.target.closest('[data-act]'); if (b) act(b.dataset.act); });
    document.addEventListener('input', e => { if (e.target.id === 'pq') { S.q = e.target.value; $('#presults').innerHTML = resultsHTML(); } });
    document.addEventListener('keydown', e => { if (e.key === 'Escape') back(); });
    render();
    window.MOCK = { S, search, stations, go, act, player: () => P };
  }
})();
