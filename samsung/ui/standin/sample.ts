// Made-up sample catalogue for trying the screens before the real brain is joined.
// Every name here is invented; nothing comes from the provider's lists or the mockup's data.

export interface SMovie {
  id: string; title: string; lang: string; year: number; genre: string; quality: string[];
  collection: string; actors: string[]; audio: string; country: string; added: number;
  color: string; minutes: number; cat: string;
}
export interface SSeries {
  id: string; title: string; lang: string; year: number; genre: string; quality: string[];
  collection: string; actors: string[]; audio: string; country: string; added: number;
  color: string; seasons: number[]; cat: string;
}
export interface SChannel { id: string; num: number; name: string; cat: string; color: string; versions: string[]; country: string; genre: string; }

export const COLORS = ['#1F3E63', '#5A2E1C', '#24354A', '#1E5E43', '#6A3A1F', '#2E2A44', '#4A3A1A', '#1E4A7A', '#5A2A3A', '#2D4A2D', '#3A4A6A', '#6A4A2A'];

const enA = ['Amber', 'Silver', 'Hollow', 'Northern', 'Velvet', 'Distant', 'Golden', 'Quiet', 'Winter', 'Crimson', 'Open', 'Hidden'];
const enB = ['Coast', 'Signal', 'Garden', 'Meridian', 'Station', 'Orchard', 'Frontier', 'Lantern Road', 'Bridge', 'Season', 'Current', 'Archive'];
const arA = ['بيت', 'طريق', 'ليل', 'صوت', 'أيام', 'حكاية', 'ظل', 'نجم'];
const arB = ['القمر', 'النهر', 'المدينة', 'البحر', 'الصيف', 'الجبل', 'الريح', 'الحارة'];
const genres = ['Drama', 'Thriller', 'Comedy', 'Action', 'Romance', 'Horror', 'Sci-fi', 'Animation', 'Crime', 'Western'];
const people = ['Maya Corran', 'Idris Vale', 'Lena Saroyan', 'Omar Haddad', 'Nour Selim', 'Tom Ashby', 'Rania Fouad', 'Karim Nassar', 'Elif Duman', 'Arjun Mehra'];

function pick<T>(a: T[], i: number): T { return a[i % a.length]; }

export const movies: SMovie[] = [];
export const series: SSeries[] = [];
export const channels: SChannel[] = [];

(function build() {
  let n = 0;
  // 48 English, 24 Arabic, a few French, Hindi and Turkish movies
  for (let i = 0; i < 48; i++) {
    movies.push({
      id: 'm' + (++n), title: (i % 7 === 3 ? 'The ' : '') + pick(enA, i) + ' ' + pick(enB, i * 5 + 1),
      lang: 'English', year: 2026 - (i % 4), genre: pick(genres, i), quality: i % 3 ? ['FHD', 'HD'] : ['HD', 'SD'],
      collection: i % 9 === 0 ? 'Award winners' : '', actors: [pick(people, i), pick(people, i + 3)], audio: 'English',
      country: 'USA', added: 1000 - n, color: pick(COLORS, i), minutes: 85 + (i * 7) % 60, cat: 'ENGLISH MOVIES ' + (i % 3 ? 'FHD' : 'HD'),
    });
  }
  for (let i = 0; i < 24; i++) {
    movies.push({
      id: 'm' + (++n), title: pick(arA, i) + ' ' + pick(arB, i * 3 + 1),
      lang: 'Arabic', year: 2026 - (i % 3), genre: pick(genres, i + 2), quality: ['HD', 'SD'],
      collection: i % 5 === 0 ? 'Ramadan 2026' : '', actors: [pick(people, i + 4), pick(people, i + 6)], audio: 'Arabic',
      country: i % 2 ? 'Egypt' : 'Gulf', added: 990 - n, color: pick(COLORS, i + 5), minutes: 95 + (i * 11) % 40, cat: 'ARABIC MOVIES',
    });
  }
  const others: [string, string, string][] = [['French', 'Les Jours Clairs', 'France'], ['French', 'Le Dernier Quai', 'France'], ['Hindi', 'Monsoon Letters', 'India'], ['Hindi', 'Seven Doors', 'India'], ['Turkish', 'Kış Yolu', 'Turkey'], ['Turkish', 'Mavi Liman', 'Turkey']];
  others.forEach(([lang, title, country], i) => movies.push({
    id: 'm' + (++n), title, lang, year: 2025, genre: pick(genres, i + 1), quality: ['HD'], collection: '', actors: [pick(people, i + 1)],
    audio: lang, country, added: 900 - n, color: pick(COLORS, i + 2), minutes: 110, cat: 'WORLD CINEMA',
  }));
  // a show from the Wrestling genre: never in the banner or the movie rows
  movies.push({ id: 'm' + (++n), title: 'Friday Night Grapple 2026-12-11', lang: 'English', year: 2026, genre: 'Wrestling', quality: ['HD'], collection: '', actors: [], audio: 'English', country: 'USA', added: 2000, color: '#3A2A2A', minutes: 120, cat: 'WRESTLING' });

  let s = 0;
  for (let i = 0; i < 18; i++) {
    const ar = i % 2 === 0;
    series.push({
      id: 's' + (++s), title: ar ? pick(arB, i + 2).replace('ال', '') + ' ' + pick(arA, i + 1) : pick(enA, i + 4) + ' ' + pick(['Street', 'Files', 'House', 'Bay', 'Circle'], i),
      lang: ar ? 'Arabic' : 'English', year: 2026 - (i % 3), genre: pick(genres, i + 1), quality: ['HD', 'SD'],
      collection: ar && i % 4 === 0 ? 'Ramadan 2026' : '', actors: [pick(people, i + 2)], audio: ar ? 'Arabic' : 'English',
      country: ar ? (i % 4 === 0 ? 'Egypt' : 'Gulf') : 'UK', added: 800 - s, color: pick(COLORS, i + 7),
      seasons: i % 3 === 0 ? [10, 8] : [12], cat: ar ? 'RAMADAN 2026 EGYPT HD' : 'ENGLISH SERIES',
    });
  }
  series.push({ id: 's' + (++s), title: 'Kuzey Limanı', lang: 'Turkish', year: 2025, genre: 'Drama', quality: ['HD'], collection: '', actors: ['Elif Duman'], audio: 'Turkish', country: 'Turkey', added: 700, color: '#1E4A7A', seasons: [30], cat: 'TURKISH SERIES' });

  const cats: [string, string[], string, string][] = [
    ['Stadium Sports', ['STADIUM 1', 'STADIUM 2', 'STADIUM 3', 'STADIUM EXTRA'], 'Gulf', 'Sports'],
    ['Valley Sports', ['VALLEY SPORT', 'VALLEY SPORT PLUS'], 'Egypt', 'Sports'],
    ['Delta Channels', ['DELTA ONE', 'DELTA DRAMA', 'DELTA COMEDY', 'DELTA LIFE', 'DELTA CLASSIC'], 'Egypt', 'General'],
    ['Gulf Channels', ['GULF ONE', 'GULF TWO', 'GULF LIVE'], 'Gulf', 'General'],
    ['News Channels', ['WORLD NEWS 24', 'DESERT NEWS', 'CITY NEWS'], 'Other', 'News'],
    ['Kids Channels', ['TOON TOWN', 'LITTLE STARS'], 'Other', 'Kids'],
    ['Cinema Channels', ['CINEMA ONE', 'CINEMA TWO', 'CINEMA ARABIA'], 'Gulf', 'Movies'],
    ['Music Channels', ['BEAT FM TV', 'OUD MUSIC'], 'Other', 'Music'],
    ['Documentary', ['PLANET DOCS', 'HISTORY NOW', 'OFF AIR TEST'], 'Other', 'Documentary'],
  ];
  let num = 0;
  cats.forEach(([cat, names, country, genre], ci) => {
    num = ci === 0 ? 1 : Math.ceil((num + 1) / 10) * 10;
    names.forEach((name, j) => channels.push({
      id: 'c' + (channels.length + 1), num: num + j, name, cat, color: pick(COLORS, ci * 3 + j), country, genre,
      versions: j === 0 ? ['4K', 'FHD', 'HD', 'SD'] : j % 2 ? ['HD'] : ['FHD', 'HD'],
    }));
    num += names.length - 1;
  });
})();

export const actorsOf = (id: string): string[] => {
  const m = movies.find(x => x.id === id) || series.find(x => x.id === id);
  return m ? m.actors : [];
};
