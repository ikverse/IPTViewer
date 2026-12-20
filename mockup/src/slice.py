import json,io,sys,re,collections
sys.stdout.reconfigure(encoding='utf-8')
import os
HERE=os.path.dirname(os.path.abspath(__file__))
SD=os.path.join(HERE,'..','..','sample','')
L=lambda n: json.load(io.open(SD+n+'.json',encoding='utf-8-sig'))
def cats(n): return {str(c['category_id']):c['category_name'].strip() for c in L(n)}
lc,vc,sc=cats('get_live_categories'),cats('get_vod_categories'),cats('get_series_categories')
live,vod,ser=L('get_live_streams'),L('get_vod_streams'),L('get_series')
def key(n):
    n=re.sub(r'[\(\[][^\)\]]*[\)\]]',' ',n or ''); n=re.sub(r'(?<![A-Za-z])(4K|UHD|FHD|HD|SD|HEVC|H\.?265|CAM)(?![A-Za-z])',' ',n,flags=re.I)
    return re.sub(r'[\W_]+','',n.lower())
# the provider's poster folder, read from the lists (kept out of the code: it names the provider)
BASE=collections.Counter(u.rsplit('/',1)[0]+'/' for u in (x.get('stream_icon') for x in vod) if u and '/' in u).most_common(1)[0][0]
def pick(items,catmap,want,img):
    bycat=collections.defaultdict(list)
    for x in items: bycat[catmap.get(str(x['category_id']),'?')].append(x)
    chosen=[]; keys=set()
    for c,n in want:
        assert c in bycat,c
        for x in bycat[c][:n]: chosen.append(x); keys.add(key(x.get('name')))
    ids={id(x) for x in chosen}
    extra=[x for x in items if id(x) not in ids and key(x.get('name')) in keys and key(x.get('name'))]
    out=[]; catlist=[]
    for x in chosen+extra:
        c=catmap.get(str(x['category_id']),'?')
        if c not in catlist: catlist.append(c)
        u=x.get(img) or ''
        out.append([catlist.index(c),(x.get('name') or '').strip(),u[len(BASE):] if u.startswith(BASE) else ''])
    return catlist,out,len(extra)
LW=[(c,99) for c in lc.values() if c.startswith('BEIN SPORT') and 'XTRA' not in c]+[('ARABIC SPORTS',40),('MBC CHANNELS',30),('ROTANA CHANNELS',20),('NEWS CHANNELS',18),('ARABIC KIDS CHANNELS',20),('OSN HD',20),('BEIN MOVIES HD',12),('EGYPT CHANNELS',45),('SYRIA CHANNELS',12),('KUWAIT CHANNELS',12),('SAUDIA CHANNELS',12),('DUBAI CHANNELS',10),('TURKY CHANNELS',10),('FRENCH CHANNELS',10),('USA CHANNELS',10),('DISCOVERY CHANNELS',12),('ISLAMIC CHANNELS',10)]
VW=[('أفلام اضيفت حديثا',30),('ENGLISH MOVIES 2026',40),('ENGLISH ACTION 2026',25),('ENGLISH HORROR 2026',15),('ARABIC MOVIES 2026',30),('HENDY MOVIES 2026',15),('ASIAN MOVIES 2026',10),('ENGLISH MOVIES 2025',30),('ARABIC MOVIES 2025',30),('ARABIC MOVIES 2024',20),('ARABIC COMEDY MOVIES',30),('ARABIC CLASSIC MOVIES',20),('ARABIC MOVIES HEVC+ 720P',20),('NETFLIX MOVIES',20),('ENGLISH ACTION MOVIES',30),('ENGLISH DRAMA MOVIES',25),('ENGLISH COMEDY MOVIES',25),('ENGLISH SCI-FI MOVIES',20),('ENGLISH THRILLER  MOVIES',15),('MARVEL & DC MOVIES',25),('TOP IMDB RATING MOVIES',30),('TURKY MOVIES',12),('TOM CRUISE MOVIES',28),('KEANU REEVES MOVIES',20),('DENZEL WASHINGTON MOVIES',20),('JASON STATHAM MOVIES',20),('BRAD PITT MOVIES',20),('LEONARDO DICAPRIO MOVIES',20),('JACKIE CHAN MOVIES',20),('KIDS Animation - مترجم',25),('KIDS BEL ARABI - مدبلج',25),('FRENCH MOVIES SUB',10)]
SW=[('( اضيف حديثا )',30),('RAMADAN 2026 EGYPT SD',25),('RAMADAN 2026 EGYPT HD',43),('RAMADAN 2026 KUWAIT',10),('RAMADAN 2026 SYRIA',10),('RAMADAN 2026 GULF',10),('RAMADAN 2026 TVSHOW',10),('ARABIC SERIES 2026',40),('ENGLISH SERIES 2026',40),('TURKY SERIES 2026',20),('ASIAN SERIES 2026',12),('HENDY SERIES',10),('ARABIC SERIES 2025',25),('ENGLISH SERIES 2025',40),('RAMADAN EGYPT HD 2025',20),('RAMADAN EGYPT H265 2024',15),('ARABIC SERIES CLASSIC',20),('TURKY SERIES - مدبلج',20),('TURKY SERIES - مترجم',15),('NETFLIX TOP SERIES',30),('TOP IMDB ENGLISH SERIES',31),('ENGLISH ACTION TO 2021',20),('ENGLISH DRAMA TO 2021',20),('ENGLISH COMEDY TO 2021',15),('KIDS SERIES',12),('ANIME SERIES 2022-2023',12),('TV SHOW',15),('DOCUMENTARY SERIES',12)]
lcat,lout,_=pick(live,lc,LW,'stream_icon'); lout=[[a,b] for a,b,_ in lout if key(b)]
# keep only real copies for channels that were picked (no cross-category sweep needed beyond the ladder)
vcat,vout,ve=pick(vod,vc,VW,'stream_icon'); scat,sout,se=pick(ser,sc,SW,'cover')
data={'posterBase':BASE,'liveCats':lcat,'live':lout,'movieCats':vcat,'movies':vout,'seriesCats':scat,'series':sout,
      'totals':{'live':len(live),'movies':len(vod),'series':len(ser)}}
js='// A slice of the real provider lists (names, category names and poster links only; no login).\n// Everything the app shows about a title is worked out from this text by the script below.\nwindow.MOCK_NOW = 21 * 60 + 4;   // the mockup clock is fixed at 21:04\nwindow.EPG_START = 18 * 60;\nwindow.DATA = '+json.dumps(data,ensure_ascii=False,separators=(',',':'))+';\n'
assert '</script' not in js.lower()
io.open(os.path.join(HERE,'data.js'),'w',encoding='utf-8',newline='\n').write(js)
print('live',len(lout),len(lcat),'| movies',len(vout),len(vcat),'copies added',ve,'| series',len(sout),len(scat),'copies added',se,'| bytes',len(js.encode('utf-8')))
