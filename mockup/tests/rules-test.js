const fs = require('fs');
global.window = {}; global.document = { body: { dataset: { ui: 'none' } }, addEventListener() {} };
const full = process.argv[2] === 'full';
if (full) {
  const SD = __dirname + '/../../sample/';
  const L = n => JSON.parse(fs.readFileSync(SD + n + '.json', 'utf8').replace(/^\uFEFF/, ''));
  const mk = (cats, items, img) => { const names = [], idx = {}; cats.forEach(c => { idx[c.category_id] = names.length; names.push(c.category_name.trim()); }); return [names, items.filter(x => x.name).map(x => [idx[x.category_id], x.name.trim(), ''])]; };
  const [lc, l] = mk(L('get_live_categories'), L('get_live_streams')), [vc, v] = mk(L('get_vod_categories'), L('get_vod_streams')), [sc, s] = mk(L('get_series_categories'), L('get_series'));
  window.MOCK_NOW = 1264; window.EPG_START = 1080; window.DATA = { posterBase: '', liveCats: lc, live: l, movieCats: vc, movies: v, seriesCats: sc, series: s };
} else eval(fs.readFileSync(__dirname + '/../src/data.js', 'utf8'));
let src = fs.readFileSync(__dirname + '/../src/shared.js', 'utf8') + "\n window.T = { search, D, stations, usableFacets, facetValues, tagLine, metaLine, caption, readCategory };\n})();";
eval(src);
const T = window.T, D = T.D;
console.log('channels', D.live.length, '->', T.stations.length, '| movies', D.movies.length, '->', D.movieList.length, '| series', D.series.length, '->', D.seriesList.length);
for (const [k, list] of [['movies', D.movieList], ['series', D.seriesList], ['live', T.stations]]) {
  const cov = {}; ['Language','Country','Year','Genre','Quality','Collection','Actor','Audio'].forEach(f => cov[f] = Math.round(list.filter(x => x.t[f].length).length / list.length * 100) + '%');
  console.log(k, 'tagged:', JSON.stringify(cov));
  console.log('  ', T.usableFacets(k).map(n => n + '=' + T.facetValues(k, n, {}).slice(0, 14).map(o => o.v + '(' + o.n + ')').join(',')).join('\n   '));
}
if (full) {
  const un = {}; [...D.movieCats, ...D.seriesCats].forEach(c => { const t = T.readCategory(c); if (!['Language','Country','Year','Genre','Quality','Collection','Actor','Audio'].some(f => t[f].length)) un[c] = 1; });
  console.log('categories that give no tag:', Object.keys(un).join(' | '));
  const b = T.stations.find(s => /^BEIN SPORT 1$/i.test(s.name)); console.log('beIN 1:', b && b.cat, b && b.variants.join(' , '));
  console.log('odd titles sample:', D.movieList.filter(m => /[\[\]()]/.test(m.title)).slice(0, 12).map(m => m.title).join(' ¦ '));
  console.log('big merges:', [...D.movieList].sort((a, b) => b.raws.length - a.raws.length).slice(0, 5).map(m => m.title + ' <= ' + m.raws.join(' / ')).join('\n   '));
  console.log('short titles:', D.movieList.filter(m => m.title.length <= 2).slice(0, 20).map(m => m.title + '<=' + m.raws[0]).join(' ¦ '));
} else {
  const show = q => { const r = T.search(q); console.log(JSON.stringify(q), '| tags:', r.tags.join(','), '| ch:', r.channels.slice(0,5).map(x => x.name + ' [' + x.variants.length + ']').join('; '), '| pr:', r.programmes.slice(0,3).map(x => x.title).join('; '), '| mv:', r.movies.slice(0,5).map(x => x.title).join('; '), '| sr:', r.series.slice(0,5).map(x => x.title).join('; ')); };
  ['bein 1','bein1','mbc1','ramadan 2026 egypt','arabic comedy movies','tom cruise','tom cruise action','مسلسلات تركي مدبلج','english horror 2026','egypt channels','BEIN SPORT 1 H265 FHD 4M','[SD] Knight And Day','mission imposible','الكينج','news','zzzz','stranger things','sports channels 4k','kids','مسلسلات رمضان 2026'].forEach(show);
  [D.movieList[0], D.movieList.find(m => m.raws.length > 3), D.seriesList.find(s => s.raws.length > 2), D.seriesList.find(s => s.cats.includes('RAMADAN 2026 EGYPT HD'))].forEach(it => console.log(it.title, '||', T.caption(it), '||', T.metaLine(it), '||', T.tagLine(it), '|| raws:', it.raws.join(' / '), '|| cats:', it.cats.join(' / ')));
  console.log('favs:', T.stations.filter(s => s.fav).map(s => s.name + '[' + s.variants.join(',') + ']').join(' ; '));
  console.log('live cats:', D.categories.join(' | '));
}
