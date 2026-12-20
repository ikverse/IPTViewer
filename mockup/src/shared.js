// Mockup logic: reads a slice of the real provider lists, works out tags and merges
// copies, then search, then the big-screen UI (index.html) and the phone UI (phone.html).
// Views are switched in script only, and the script sits inside the page, so the mockup
// also works in a file preview.
(function () {
  'use strict';
  const D = window.DATA, NOW = window.MOCK_NOW, E0 = window.EPG_START;
  const $ = (s, r = document) => r.querySelector(s);
  const $$ = (s, r = document) => [...r.querySelectorAll(s)];
  const esc = s => String(s).replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
  const hhmm = m => { m = ((m % 1440) + 1440) % 1440; return String(Math.floor(m / 60)).padStart(2, '0') + ':' + String(m % 60).padStart(2, '0'); };

  function norm(s) {
    return String(s).toLowerCase()
      .replace(/[أإآٱ]/g, 'ا').replace(/ى/g, 'ي').replace(/ة/g, 'ه').replace(/ؤ/g, 'و').replace(/ئ/g, 'ي')
      .normalize('NFD').replace(/[̀-ͯؐ-ًؚ-ٰٟـ]/g, '')
      .replace(/[^a-z0-9ء-ي]+/g, ' ').trim();
  }
  // the key two copies of one title share: "MBC 1" = "MBC1", "It's" = "Its"; works in any script
  const keyOf = s => String(s).toLowerCase().replace(/[أإآٱ]/g, 'ا').replace(/ى/g, 'ي').replace(/ة/g, 'ه').replace(/[^\p{L}\p{M}\p{N}]+/gu, '');
  const hash = s => { let h = 7; for (const c of s) h = (h * 31 + c.codePointAt(0)) >>> 0; return h; };
  const COLORS = ['#8A4B2A', '#4A3A1C', '#28303E', '#3A1F1F', '#1F3A5A', '#2A3A4A', '#6E3A1E', '#2F4A3A', '#5A2A3A', '#5A3A6A', '#1F3F6A', '#6A2A1F', '#1F6A4A', '#3A5A9A', '#4A4A1F', '#33304A', '#24402E', '#7A2E2E'];
  const titleCase = s => s.toLowerCase().replace(/(^|[\s&])([a-z])/g, (m, a, b) => a + b.toUpperCase());

  /* ---------- tags extracted from the provider's own text ----------
     The provider sends no genre, year, plot or rating, so everything comes from two
     places: the category name ("RAMADAN 2026 EGYPT HD", "ENGLISH ACTION 2026",
     "TOM CRUISE MOVIES", "EGYPT CHANNELS") and the raw title ("HD الكينج",
     "[SD] Knight And Day", "الضحايا 2026 HD", "BEIN SPORT 1 H265 FHD 4M"). */
  const FACETS = ['Language', 'Country', 'Year', 'Genre', 'Quality', 'Collection', 'Actor', 'Audio'];
  const QUALS = ['4K', 'FHD', 'HD', 'SD', 'CAM'];
  const byQuality = (a, b) => QUALS.indexOf(a) - QUALS.indexOf(b);
  const LANG = { ARABIC: 'Arabic', ENGLISH: 'English', TURKY: 'Turkish', HENDY: 'Hindi', ASIAN: 'Asian', SPANISH: 'Spanish', ITALIAN: 'Italian', FRENCH: 'French', RUSSIA: 'Russian' };
  const COUNTRY = { EGYPT: 'Egypt', EG: 'Egypt', MASR: 'Egypt', SYRIA: 'Syria', KUWAIT: 'Kuwait', GULF: 'Gulf', IRAQ: 'Iraq', JORDAN: 'Jordan', LEBANON: 'Lebanon' };
  const GENRE = { ACTION: 'Action', HORROR: 'Horror', COMEDY: 'Comedy', CRIME: 'Crime', WAR: 'War', THRILLER: 'Thriller', FANTASY: 'Fantasy', SCI: 'Sci-fi', DRAMA: 'Drama', ROMANCE: 'Romance', ADVENTURE: 'Adventure',
    DOCUMENTARY: 'Documentary', KIDS: 'Kids', ANIME: 'Anime', ANIMATION: 'Animation', TVSHOW: 'TV show', TV: 'TV show', MASRAHYAT: 'Theatre', MASRAH: 'Theatre', ISLAMIC: 'Religious', MUSIC: 'Music', SPY: 'Spy', WWE: 'Wrestling' };
  const SHELF = { NETFLIX: 'Netflix', IMDB: 'Top IMDb', MARVEL: 'Marvel & DC', CLASSIC: 'Classic', OLD: 'Classic', ZAMAN: 'Classic', TRILOGY: 'Trilogies' };
  const NOT_ACTOR = ['DISCOVERY', 'NOVA', 'CINEMA', 'TOP', 'GENERAL'];
  // channel categories: "EGYPT CHANNELS" is a country, "NEWS CHANNELS" is a kind of channel
  const CH_COUNTRY = { EGYPT: 'Egypt', SYRIA: 'Syria', KUWAIT: 'Kuwait', LEBANAN: 'Lebanon', YAMEN: 'Yemen', LIBYA: 'Libya', SAUDIA: 'Saudi Arabia', IRAQ: 'Iraq', DUBAI: 'UAE', SUDAN: 'Sudan', TURKY: 'Turkey', NEDERLAND: 'Netherlands', ITALY: 'Italy', GERMANY: 'Germany', PORTUGAL: 'Portugal', SPANISH: 'Spain', FRENCH: 'France', USA: 'USA' };
  const CH_GENRE = { SPORT: 'Sports', SPORTS: 'Sports', NEWS: 'News', MOVIES: 'Movies', CINEMA: 'Movies', KIDS: 'Kids', MUSIC: 'Music', ISLAMIC: 'Religious', CHRISTIAN: 'Religious', DISCOVERY: 'Documentary' };
  // bracket codes are the provider's shorthand for the category a copy came from ("[D]" drama,
  // "(AC)" Arabic classic or action). They mean different things in different categories, so
  // they are dropped and the category itself is read instead.
  const CODES = 'D C T V K CL S G RO IN F DOC OL AS W ST AC NET DO TOP IM HO CR WA AD HEVC H265'.split(' ');
  const Q_RX = /(?<![A-Za-z0-9])(4K|UHD|FHD|HD|SD|CAM)(?![A-Za-z0-9])/gi;
  const CODEC_RX = /(?<![A-Za-z0-9])(HEVC\+?|H\.?265|720P?|1080P?)(?![A-Za-z0-9])/gi;
  const YEAR = /^(19|20)\d\d$/;
  const blank = () => { const t = {}; FACETS.forEach(f => { t[f] = []; }); return t; };
  const add = (arr, v) => { if (v && !arr.includes(v)) arr.push(v); };

  const catMemo = {};
  function readCategory(cat) {
    if (catMemo[cat]) return catMemo[cat];
    const t = blank();
    const text = cat.toUpperCase().replace(/TO\s+(19|20)\d\d/g, ' ').replace(/(19|20)\d\d\s*-\s*(19|20)\d\d/g, ' ');   // "TO 2021" and "2022-2023" are ranges, not a year
    const words = text.replace(/[()&+]/g, ' ').split(/[\s\-]+/).filter(Boolean);
    words.forEach(w => {
      if (LANG[w]) add(t.Language, LANG[w]);
      else if (COUNTRY[w]) add(t.Country, COUNTRY[w]);
      else if (GENRE[w]) add(t.Genre, GENRE[w]);
      else if (SHELF[w]) add(t.Collection, SHELF[w]);
      else if (YEAR.test(w)) add(t.Year, w);
      else if (QUALS.includes(w)) add(t.Quality, w);
      else if (w === '720P') add(t.Quality, 'HD');
      else if (w === 'SUB' || w === 'مترجم') add(t.Audio, 'Subtitled');
      else if (w === 'مدبلج') add(t.Audio, 'Dubbed');
      else if (w === 'حديثا') add(t.Collection, 'Recently added');
    });
    if (words.includes('RAMADAN')) { add(t.Collection, t.Year.length ? 'Ramadan ' + t.Year[0] : 'Ramadan'); add(t.Language, 'Arabic'); }
    const m = words.indexOf('MOVIES');
    if (m > 0 && m === words.length - 1 && FACETS.every(f => !t[f].length) && !NOT_ACTOR.includes(words[0])) add(t.Actor, titleCase(words.slice(0, m).join(' ')));
    t.sub = words.includes('SUB');
    return (catMemo[cat] = t);
  }
  // "HD الكينج" -> الكينج + HD;  "[SD] Knight And Day" -> Knight And Day + SD;  "(AC) رسايل" -> رسايل
  function readTitle(raw, cat) {
    const q = [];
    let year = '', audio = '';
    let s = raw.replace(/[\[(]([^\])]*)[\])]/g, (m, inner) => {
      const v = inner.trim().toUpperCase();
      if (QUALS.includes(v)) { q.push(v); return ' '; }
      if (YEAR.test(v)) { year = v; return ' '; }
      if (v === 'DB') { audio = 'Dubbed'; return ' '; }
      return CODES.includes(v) ? ' ' : ' ' + inner + ' ';
    });
    // the provider sometimes forgets to close a bracket: "Zootopia ( 2016", "[ We Can Be Heroes"
    s = s.replace(/[\[(]\s*((?:19|20)\d\d)\s*$/, (m, y) => { year = y; return ' '; }).replace(/[\[\]()]/g, ' ');
    s = s.replace(Q_RX, (m, a) => { q.push(a.toUpperCase() === 'UHD' ? '4K' : a.toUpperCase()); return ' '; });
    s = s.replace(CODEC_RX, (m, a) => { if (/^(720|1080)/.test(a)) q.push(a.startsWith('1080') ? 'FHD' : 'HD'); return ' '; });
    if (!/\s/.test(s.trim())) s = s.replace(/(?<=[A-Za-z])\.(?=[A-Za-z])/g, ' ');   // "The.Whisper" -> "The Whisper"
    if (/مدبلج|دبلج[هة]/.test(s)) audio = 'Dubbed'; else if (/مترجم/.test(s)) audio = 'Subtitled';
    s = s.replace(/[\s\-–]*(مدبلج|مترجم)\s*$/, ' ');
    if (cat.sub) s = s.replace(/\s(FR|SP|IT|RU)\s*$/, ' ');
    // a bare year at the end is only a tag when it repeats the category's year or follows an
    // Arabic title; "Wonder Woman 1984" keeps its number
    const ym = s.match(/\s((?:19|20)\d\d)\s*$/);
    if (ym && (cat.Year.includes(ym[1]) || !/[a-z]/i.test(s))) { year = year || ym[1]; s = s.slice(0, ym.index); }
    s = s.replace(/^[\s\-–:.]+|[\s\-–:]+$/g, '').replace(/\s+/g, ' ');
    return { title: s, q, year, audio };
  }
  // Every copy of a title (other qualities, other categories) becomes one entry that carries
  // the tags of all its copies.
  function buildTitles(rows, cats, prefix) {
    const list = [], byKey = {};
    rows.forEach(([ci, raw, img]) => {
      const cat = cats[ci], ct = readCategory(cat), r = readTitle(raw, ct), key = keyOf(r.title);
      if (!key) return;
      let it = byKey[key];
      if (!it) { it = byKey[key] = { id: prefix + list.length, title: r.title, color: COLORS[hash(key) % COLORS.length], poster: '', cats: [], raws: [], t: blank(), titleYear: '' }; list.push(it); }
      add(it.cats, cat); add(it.raws, raw);
      if (img && !it.poster) it.poster = D.posterBase + img;
      FACETS.forEach(f => ct[f].forEach(v => add(it.t[f], v)));
      r.q.forEach(v => add(it.t.Quality, v));
      add(it.t.Audio, r.audio);
      it.titleYear = it.titleYear || r.year;
    });
    list.forEach(it => {
      const t = it.t;
      t.Quality.sort(byQuality);
      t.Year = it.titleYear ? [it.titleYear] : t.Year.sort().slice(-1);
      if (!t.Language.length && /[ء-ي]/.test(it.title)) t.Language.push('Arabic');
    });
    return list;
  }
  D.movieList = buildTitles(D.movies, D.movieCats, 'm');
  D.seriesList = buildTitles(D.series, D.seriesCats, 's');
  // The lists carry no episode counts, so those are sample values.
  D.seriesList.forEach(s => { s.seasons = [s.t.Collection.some(c => c.startsWith('Ramadan')) ? 30 : 10]; });
  const firstIn = (list, cat) => list.find(x => x.cats[0] === cat) || list[0];

  /* ---------- channels ----------
     "BEIN SPORT 1 H265 FHD 4M", "BEIN SPORT 1 MINI 512K" and eight more are one channel
     with ten versions; "MBC 1" and "MBC1 HD" are one channel with two. */
  const RATE_RX = /(?<![A-Za-z0-9])(\d+(?:\/\d+)?[MK])(?![A-Za-z0-9])/gi;
  const TIER_RX = /(?<![A-Za-z0-9])(MINI|LOW|NANO|HQ|PURE|POWER)(?![A-Za-z0-9])/gi;
  const prettyCat = c => c.split(/\s+/).map(w => w.toUpperCase() === 'BEIN' ? 'beIN' : (w.length <= 3 || /\d/.test(w)) ? w.toUpperCase() : w[0].toUpperCase() + w.slice(1).toLowerCase()).join(' ');
  function readChannel(raw, cat) {
    const parts = [];
    let q = '', rate = 0;
    const take = (m, a) => { parts.push(a.toUpperCase()); return ' '; };
    const ladder = RATE_RX.test(raw + ' ' + cat); RATE_RX.lastIndex = 0;
    let s = raw.replace(CODEC_RX, (m, a) => { parts.push('H265'); return ' '; });
    s = s.replace(Q_RX, (m, a) => { q = a.toUpperCase() === 'UHD' ? '4K' : a.toUpperCase(); parts.push(q); return ' '; });
    if (ladder) s = s.replace(TIER_RX, take);
    s = s.replace(RATE_RX, (m, a) => { const n = parseFloat(a.split('/').pop()); rate = /K$/i.test(a) ? n / 1000 : n; parts.push(a.toUpperCase()); return ' '; });
    // the category name minus its version words is the shelf the channel belongs to
    const shelf = cat.replace(CODEC_RX, ' ').replace(Q_RX, ' ').replace(RATE_RX, ' ').replace(ladder ? TIER_RX : /$^/, ' ').replace(/\s+/g, ' ').trim();
    return { name: s.replace(/\s+/g, ' ').trim(), label: parts.join(' ') || 'Standard', q, rate, shelf: prettyCat(shelf) };
  }
  const FAVS = ['beinsport1', 'beinsport2', 'mbc1', 'mbc2', 'mbcmasr', 'aljazeeranews', 'onsport', 'rotanacinema', 'mbcaction'];
  const SCHED = {
    Sports: [['Live match', 120], ['Studio analysis', 45], ['Match highlights', 30], ['Sports news', 30], ['Classic matches', 60]],
    News: [['News bulletin', 30], ['Evening report', 60], ['Press review', 30], ['Interview', 45], ['World news', 30]],
    Movies: [['Evening film', 120], ['Late film', 110], ['Behind the scenes', 25]],
    Kids: [['Cartoons', 30], ['Kids club', 45], ['Animated film', 90]],
    Religious: [['Recitation', 60], ['Lecture', 45]],
    '': [['Evening series', 45], ['Talk show', 90], ['Drama episode', 50], ['Late programme', 60]]
  };
  const stations = [], byName = {};
  D.live.forEach(([ci, raw]) => {
    const cat = D.liveCats[ci], c = readChannel(raw, cat), key = keyOf(c.name);
    if (!key) return;
    let st = byName[key];
    if (!st) { st = byName[key] = { id: 'st' + stations.length, name: c.name, cat: c.shelf, color: COLORS[hash(key) % COLORS.length], fav: FAVS.includes(key), versions: [], raws: [], t: blank() }; stations.push(st); }
    if (!st.versions.some(v => v.label === c.label)) st.versions.push(c);
    st.raws.push(raw); add(st.t.Quality, c.q);
    cat.toUpperCase().split(/\s+/).forEach(w => { if (CH_COUNTRY[w]) add(st.t.Country, CH_COUNTRY[w]); if (CH_GENRE[w]) add(st.t.Genre, CH_GENRE[w]); });
  });
  D.categories = [...new Set(stations.map(st => st.cat))];
  stations.forEach((st, i) => {
    st.versions.sort((a, b) => byQuality(a.q || 'SD', b.q || 'SD') || b.rate - a.rate);
    st.variants = st.versions.map(v => v.label);
    st.t.Quality.sort(byQuality);
    st.num = i + 1;
    // The provider's list has no guide links, so the programmes here are sample schedules.
    const plan = SCHED[st.t.Genre[0]] || SCHED[''], h = hash(st.name);
    st.progs = [];
    for (let t = E0 - (h % 4) * 15, k = h % plan.length; t < E0 + 540; k++) { const [name, d] = plan[k % plan.length]; st.progs.push({ title: name, start: t, end: t + d, st }); t += d; }
  });
  const nowOf = st => st.progs.find(p => p.start <= NOW && NOW < p.end);
  const nextOf = st => st.progs[st.progs.indexOf(nowOf(st)) + 1];
  const pct = p => Math.round((NOW - p.start) / (p.end - p.start) * 100);
  const find = id => id.startsWith('st') ? stations.find(x => x.id === id) : (id[0] === 'm' ? D.movieList : D.seriesList).find(x => x.id === id);
  const kind = it => it.id.startsWith('st') ? 'live' : it.id[0] === 'm' ? 'movie' : 'series';
  const epTitle = (s, se, ep) => 'Episode ' + ep;
  const stationsIn = cat => cat === 'All' ? stations : cat === 'Favourites' ? stations.filter(s => s.fav) : stations.filter(s => s.cat === cat);

  /* ---------- filters built from the tags ---------- */
  const pool = key => key === 'movies' ? D.movieList : key === 'series' ? D.seriesList : stations;
  const has = (it, facet, v) => it.t[facet].includes(v);
  const matches = (it, f) => Object.keys(f).every(k => has(it, k, f[k]));
  // the values of one filter, each with how many titles it would leave given the other filters
  function facetValues(key, facet, f, base) {
    const rest = Object.assign({}, f); delete rest[facet];
    const count = {};
    (base || pool(key)).filter(it => matches(it, rest)).forEach(it => it.t[facet].forEach(v => { count[v] = (count[v] || 0) + 1; }));
    const vals = Object.keys(count).map(v => ({ v, n: count[v] }));
    if (facet === 'Year') vals.sort((a, b) => b.v - a.v);
    else if (facet === 'Quality') vals.sort((a, b) => byQuality(a.v, b.v));
    else vals.sort((a, b) => b.n - a.n || a.v.localeCompare(b.v));
    return vals;
  }
  // a filter is only offered where the provider's text actually gives two or more values
  const usableFacets = key => FACETS.filter(n => facetValues(key, n, {}).length > 1);
  const caption = it => [it.t.Year[0], it.t.Genre[0] || it.t.Language[0]].filter(Boolean).join(' · ');
  const metaLine = it => [it.t.Year[0], it.t.Quality.join(' / ')].filter(Boolean).join(' · ');
  const tagLine = it => [...it.t.Language, ...it.t.Country, ...it.t.Genre, ...it.t.Collection, ...it.t.Actor, ...it.t.Audio].join(' · ');
  const similarBy = it => ['Actor', 'Collection', 'Genre', 'Language'].find(k => it.t[k].length) || '';
  const similar = it => { const k = similarBy(it); return k ? pool(kind(it) === 'movie' ? 'movies' : 'series').filter(x => x !== it && x.t[k].includes(it.t[k][0])).slice(0, 8) : []; };
  const similarLabel = it => { const k = similarBy(it); return k ? it.t[k][0] : ''; };
  // "H265 FHD 4M · H265 HD 2M · …" is too long for a list row once a channel has many versions
  const versions = st => st.variants.length > 3 ? st.variants.length + ' versions' : st.variants.filter(v => v !== 'Standard').join(' · ');
  const listed = it => it.raws.slice(0, 4).join('  /  ') + (it.raws.length > 4 ? '  / …' : '');
  const tagged = (key, facet, v) => pool(key).filter(it => it.t[facet].includes(v));
  const posterImg = it => it.poster ? `<img src="${esc(it.poster)}" alt="" loading="lazy">` : '';
  // a poster that fails to load is removed, leaving the colour tile with the title on it
  document.addEventListener('error', e => { if (e.target.tagName === 'IMG') e.target.remove(); }, true);

  /* ---------- search ---------- */
  function lev(a, b, max) {
    if (Math.abs(a.length - b.length) > max) return max + 1;
    let prev = Array.from({ length: b.length + 1 }, (_, i) => i);
    for (let i = 1; i <= a.length; i++) {
      const cur = [i];
      for (let j = 1; j <= b.length; j++) cur[j] = Math.min(prev[j] + 1, cur[j - 1] + 1, prev[j - 1] + (a[i - 1] === b[j - 1] ? 0 : 1));
      prev = cur;
    }
    return prev[b.length];
  }
  function tokenScore(q, t) {
    if (t === q) return 3;
    if (/^\d+$/.test(q)) return 0; // numbers must match exactly: "1" is not "10"
    if (t.startsWith(q)) return 2;
    if (q.length >= 3 && t.includes(q)) return 1.5;
    if (q.length >= 5) {
      const max = q.length >= 8 ? 2 : 1;
      const d = Math.min(lev(q, t, max), lev(q, t.slice(0, q.length), max), lev(q, t.slice(0, q.length + 1), max));
      if (d <= max) return 1;
    }
    return 0;
  }
  function score(qn, text) {
    if (!text) return 0;
    const tn = norm(text), qt = qn.split(' '), tt = tn.split(' ');
    let sum = 0;
    for (const q of qt) {
      let best = 0;
      for (const t of tt) best = Math.max(best, tokenScore(q, t));
      if (!best) {
        // "bein1" should still find "bein sports 1"
        const sq = qn.replace(/ /g, ''), st = tn.replace(/ /g, '');
        return sq.length >= 3 && st.includes(sq) ? 1.5 * qt.length : 0;
      }
      sum += best;
    }
    if (tn === qn) sum += 5; else if (tn.startsWith(qn)) sum += 2;
    return sum - tt.length * 0.05;
  }

  // Words in a query that mean a filter rather than part of a name, in English and Arabic.
  const WORDS = {};
  const word = (list, facet, value) => list.split(' ').forEach(w => { WORDS[norm(w)] = [facet, value]; });
  word('arabic arabi arab عربي عربى عربية', 'Language', 'Arabic');
  word('english انجليزي اجنبي', 'Language', 'English');
  word('turkish turky turki تركي تركية', 'Language', 'Turkish');
  word('hindi hendy indian هندي هندية', 'Language', 'Hindi');
  word('asian korean اسيوي كوري', 'Language', 'Asian');
  word('french فرنسي', 'Language', 'French');
  word('egyptian مصري مصرية', 'Country', 'Egypt');
  word('syrian سوري سورية', 'Country', 'Syria');
  word('kuwaiti كويتي', 'Country', 'Kuwait');
  word('خليجي', 'Country', 'Gulf');
  word('comedy كوميدي كوميديا', 'Genre', 'Comedy');
  word('drama دراما', 'Genre', 'Drama');
  word('action اكشن', 'Genre', 'Action');
  word('horror رعب', 'Genre', 'Horror');
  word('thriller اثارة', 'Genre', 'Thriller');
  word('crime جريمة', 'Genre', 'Crime');
  word('romance romantic رومانسي', 'Genre', 'Romance');
  word('adventure مغامرات', 'Genre', 'Adventure');
  word('fantasy', 'Genre', 'Fantasy');
  word('scifi', 'Genre', 'Sci-fi');
  word('war', 'Genre', 'War');
  word('kids اطفال', 'Genre', 'Kids');
  word('anime انمي', 'Genre', 'Anime');
  word('documentary وثائقي', 'Genre', 'Documentary');
  word('theatre play مسرحية مسرحيات', 'Genre', 'Theatre');
  word('sports sport رياضة', 'Genre', 'Sports');
  word('ramadan رمضان', 'Collection', 'Ramadan');
  word('classic old قديم', 'Collection', 'Classic');
  word('dubbed مدبلج', 'Audio', 'Dubbed');
  word('subtitled مترجم', 'Audio', 'Subtitled');
  word('4k uhd', 'Quality', '4K');
  word('fhd', 'Quality', 'FHD');
  word('hd', 'Quality', 'HD');
  word('sd', 'Quality', 'SD');
  word('cam', 'Quality', 'CAM');
  word('movie movies film films فيلم افلام', 'Type', 'Movies');
  word('series show shows مسلسل مسلسلات', 'Type', 'Series');
  word('channel channels قناة قنوات', 'Type', 'Channels');
  // whole values the provider's text produced ("tom cruise", "saudi arabia", "marvel & dc") work as typed
  const PHRASES = [];
  ['Actor', 'Country', 'Collection', 'Language', 'Genre'].forEach(f => ['movies', 'series', 'live'].forEach(k => facetValues(k, f, {}).forEach(o => {
    const p = norm(o.v);
    if (p && !/^ramadan \d/.test(p) && !PHRASES.some(x => x[0] === p)) PHRASES.push([p, f, o.v]);
  })));
  PHRASES.sort((a, b) => b[0].length - a[0].length);

  function plainSearch(qn, f, type, limit) {
    const out = { channels: [], programmes: [], movies: [], series: [], tags: [] };
    const filtered = Object.keys(f).length > 0;
    const ok = it => Object.keys(f).every(k => f[k] === 'Ramadan' ? it.t.Collection.some(c => c.startsWith('Ramadan')) : has(it, k, f[k]));
    const top = arr => arr.filter(x => x.s > 0).sort((a, b) => b.s - a.s).slice(0, limit).map(x => x.item);
    if (!type || type === 'Channels') {
      out.channels = top(stations.filter(ok).map((st, i) => {
        const s = qn ? Math.max(score(qn, st.name), score(qn, st.cat) * 0.6) : 1 - i * 0.0001;
        return { item: st, s: s ? s + (st.fav ? 1.5 : 0) : 0 };
      }));
    }
    if (qn && !filtered && !type) {
      const progs = [];
      stations.forEach(st => {
        const seen = {};
        st.progs.forEach(p => {
          if (p.end <= NOW || p.start > NOW + 240 || seen[p.title]) return;
          const s = score(qn, p.title);
          if (s) { seen[p.title] = 1; progs.push({ item: p, s: s + (p.start <= NOW ? 4.5 : 0) + (st.fav ? 0.5 : 0) }); }
        });
      });
      out.programmes = top(progs);
    }
    const vod = (list, started) => top(list.filter(ok).map((m, i) => {
      const s = qn ? score(qn, m.title) : 1 - i * 0.0001;
      return { item: m, s: s ? s + (started(m) ? 1 : 0) : 0 };
    }));
    if (!type || type === 'Movies') out.movies = vod(D.movieList, m => posOf(m.id));
    if (!type || type === 'Series') out.series = vod(D.seriesList, s => W['last:' + s.id]);
    return out;
  }
  const total = r => r.channels.length + r.programmes.length + r.movies.length + r.series.length;
  const split = s => s.replace(/([a-zء-ي])(\d)/g, '$1 $2');   // "bein1" -> "bein 1"
  function search(query) {
    let q = norm(query);
    if (!q) return plainSearch('', {}, '', 0);
    // a pasted provider name ("BEIN SPORT 1 H265 FHD 4M", "[SD] Knight And Day") is cleaned like one
    const pasted = norm(readChannel(readTitle(query, readCategory('')).title, '').name);
    // "arabic series 2026", "tom cruise action": words that name a tag become filters
    const f = {}, tags = [], rest = [];
    let type = '';
    PHRASES.forEach(([p, facet, v]) => { if (p.includes(' ') && (' ' + q + ' ').includes(' ' + p + ' ') && !f[facet]) { f[facet] = v; tags.push(v); q = (' ' + q + ' ').replace(' ' + p + ' ', ' ').trim(); } });
    q.split(' ').filter(Boolean).forEach(w => {
      const hit = WORDS[w] || (PHRASES.find(x => x[0] === w) || []).slice(1);
      if (hit.length && hit[0] === 'Type') { type = hit[1]; tags.push(hit[1]); }
      else if (hit.length && !f[hit[0]]) { f[hit[0]] = hit[1]; tags.push(hit[1]); }
      else if (YEAR.test(w) && !f.Year) { f.Year = w; tags.push(w); }
      else rest.push(w);
    });
    const plain = plainSearch(split(pasted || norm(query)), {}, '', 6);
    if (tags.length) {
      const r = plainSearch(split(rest.join(' ')), f, type, rest.length ? 6 : 12);
      // a name that matches as typed wins over reading its words as filters ("Kids Club", "War Machine")
      const exact = [...plain.channels, ...plain.movies, ...plain.series].some(x => norm(x.name || x.title) === norm(query));
      if (total(r) && !exact) { r.tags = tags; return r; }
    }
    return plain;
  }
  const SUGGEST = ['bein 1', 'ramadan 2026 egypt', 'arabic comedy movies', 'tom cruise', 'مسلسلات تركي مدبلج', 'english horror 2026', 'egypt channels', 'BEIN SPORT 1 H265 FHD 4M'];

  /* ---------- where I left off ----------
     One saved position per movie and per episode. Coming back starts 5 seconds earlier.
     Lengths are sample values: the provider's lists do not carry them. */
  const W = (() => { try { return JSON.parse(localStorage.getItem('iptviewer-mock-positions') || '{}'); } catch (e) { return {}; } })();
  const persist = () => { try { localStorage.setItem('iptviewer-mock-positions', JSON.stringify(W)); } catch (e) { /* a file preview may have no storage: positions then last until the page closes */ } };
  const pkey = (it, se, ep) => kind(it) === 'series' ? `${it.id}:${se}:${ep}` : it.id;
  const lenOf = (it, se, ep) => kind(it) === 'movie' ? 5400 + hash(it.id) % 2400 : 2400 + hash(pkey(it, se, ep)) % 600;
  const posOf = k => W[k] ? W[k][0] : 0;
  const pctOf = k => W[k] ? Math.min(100, Math.round(W[k][0] / W[k][1] * 100)) : 0;
  const REWIND = 5;
  function savePos(it, se, ep, pos, at) {
    const k = pkey(it, se, ep);
    W[k] = [Math.floor(pos), lenOf(it, se, ep), at || Date.now()];
    if (kind(it) === 'series') W['last:' + it.id] = [se, ep];
    persist();
  }
  // a finished title starts again from the beginning; anything else resumes 5 seconds back
  const startPos = (it, se, ep) => { const p = posOf(pkey(it, se, ep)), l = lenOf(it, se, ep); return p >= l * 0.95 ? 0 : Math.max(0, p - REWIND); };
  const fmt = s => { s = Math.max(0, Math.floor(s)); const h = Math.floor(s / 3600), m = Math.floor(s % 3600 / 60), x = String(s % 60).padStart(2, '0'); return h ? `${h}:${String(m).padStart(2, '0')}:${x}` : `${m}:${x}`; };
  D.seriesList.forEach(s => Object.defineProperty(s, 'resume', { get() { const l = W['last:' + s.id]; return l ? [l[0], l[1], pctOf(`${s.id}:${l[0]}:${l[1]}`)] : null; } }));
  D.movieList.forEach(m => Object.defineProperty(m, 'pct', { get() { return pctOf(m.id); } }));
  if (!W.seeded) {
    // sample history so the mockup has something to continue
    const seed = (it, se, ep, pct, ago) => { for (let e = 1; e < ep; e++) savePos(it, se, e, lenOf(it, se, e), Date.now() - ago - 1000); savePos(it, se, ep, lenOf(it, se, ep) * pct / 100, Date.now() - ago); };
    seed(firstIn(D.seriesList, 'RAMADAN 2026 EGYPT HD'), 1, 7, 80, 1000);
    seed(firstIn(D.seriesList, 'ENGLISH SERIES 2025'), 1, 4, 42, 2000);
    seed(firstIn(D.movieList, 'ENGLISH MOVIES 2025'), 0, 0, 55, 3000);
    seed(firstIn(D.seriesList, 'TURKY SERIES 2026'), 1, 2, 25, 4000);
    seed(firstIn(D.movieList, 'ARABIC MOVIES 2025'), 0, 0, 20, 5000);
    W.seeded = 1; persist();
  }
  /* ---------- skip intro / skip outro ----------
     The provider marks nothing, so the viewer marks a series once and every episode uses it.
     Intro: start and end, counted from the beginning. Outro: counted back from the end,
     because episodes differ a little in length. */
  const marksOf = it => W['marks:' + it.id] || {};
  function setMarks(it, m) { if (m) W['marks:' + it.id] = Object.assign({}, marksOf(it), m); else delete W['marks:' + it.id]; persist(); }
  const hasMarks = it => !!W['marks:' + it.id];
  const lastEp = (it, se, ep) => kind(it) === 'movie' || (ep >= it.seasons[se - 1] && se >= it.seasons.length);
  // what the player should offer at this moment, if anything
  function skipOffer(it, se, ep, pos, len) {
    const m = marksOf(it);
    if (m.ie != null && pos >= m.is && pos < m.ie) return { k: 'intro', label: 'Skip intro', to: m.ie };
    if (m.oe != null && pos >= len - m.oe && pos < len) return { k: 'outro', label: lastEp(it, se, ep) ? 'Skip credits' : 'Next episode', last: lastEp(it, se, ep) };
    return null;
  }
  // one step of marking; returns the message to show
  function mark(P, what) {
    const it = P.it;
    if (what === 'clear') { setMarks(it, null); P.markStart = null; return 'Marks cleared'; }
    if (what === 'outro') { setMarks(it, { oe: P.len - P.pos }); return `Credits marked: the last ${fmt(P.len - P.pos)}` + (kind(it) === 'series' ? ' of every episode' : ''); }
    if (P.markStart == null) { P.markStart = P.pos; return `Intro starts at ${fmt(P.pos)} · press again where it ends`; }
    if (P.pos <= P.markStart) return 'The end must be after the start';
    setMarks(it, { is: P.markStart, ie: P.pos }); const a = P.markStart; P.markStart = null;
    return `Intro marked ${fmt(a)} – ${fmt(P.pos)} for every episode`;
  }
  // the marking buttons of a movie or episode player
  const markButtons = (P, b) => (kind(P.it) === 'series' ? b('pl:mark:intro', P.markStart == null ? 'Mark intro' : 'Mark intro end') : '') + b('pl:mark:outro', 'Mark outro') + (hasMarks(P.it) ? b('pl:mark:clear', 'Clear marks') : '');

  // the picture where I stopped: the real apps save a frame of the video; the mockup has no
  // video, so it shows a band of the poster, a different one for each position
  const still = (it, key) => it.poster ? `<img src="${esc(it.poster)}" alt="" loading="lazy" style="object-position:50% ${10 + hash(key) % 70}%">` : '';
  const thumb = (it, key) => { const p = pctOf(key); return `<span class="thumb" style="--c:${it.color}">${still(it, key)}${p > 0 && p < 95 ? `<i class="bar"><b style="width:${p}%"></b></i>` : ''}</span>`; };
  // most recently watched first; finished titles drop out
  const continueList = () => {
    const out = [];
    const push = (it, se, ep, label) => { const k = pkey(it, se, ep), p = pctOf(k); if (posOf(k) > 0 && p < 95) out.push({ it, key: k, act: 'play:' + k, color: it.color, title: it.title, sub: label + fmt(W[k][1] - W[k][0]) + ' left', pct: p, at: W[k][2] }); };
    D.seriesList.forEach(s => { const l = W['last:' + s.id]; if (l) push(s, l[0], l[1], `S${l[0]} E${l[1]} · `); });
    D.movieList.forEach(m => push(m, 0, 0, ''));
    return out.sort((a, b) => b.at - a.at);
  };

  /* ---------- my list, favourite channels, settings ---------- */
  const inList = it => !!(W.mylist && W.mylist[it.id]);
  function toggleList(it) { W.mylist = W.mylist || {}; if (W.mylist[it.id]) delete W.mylist[it.id]; else W.mylist[it.id] = Date.now(); persist(); return inList(it); }
  const myList = () => Object.keys(W.mylist || {}).sort((a, b) => W.mylist[b] - W.mylist[a]).map(find).filter(Boolean);
  if (W.favs) stations.forEach(st => { st.fav = W.favs.includes(st.name); });
  function toggleFav(st) { st.fav = !st.fav; W.favs = stations.filter(x => x.fav).map(x => x.name); persist(); return st.fav; }
  const SETTINGS = { autoskip: ['Off', 'On'], audio: ['Arabic', 'English', 'Original'], subs: ['Off', 'Arabic', 'English'] };
  const setting = k => (W.settings && W.settings[k]) || SETTINGS[k][0];
  function cycleSetting(k) { const l = SETTINGS[k]; W.settings = W.settings || {}; W.settings[k] = l[(l.indexOf(setting(k)) + 1) % l.length]; persist(); return W.settings[k]; }
  function clearHistory() { Object.keys(W).forEach(k => { if (!/^(marks:|mylist$|favs$|settings$|seeded$)/.test(k)) delete W[k]; }); persist(); }
  function clearMarks() { Object.keys(W).forEach(k => { if (k.startsWith('marks:')) delete W[k]; }); persist(); }
