# Rebuilds index.html and phone.html from the pieces in this folder.
# Both pages carry the same data and script inline, because the app's file preview does not run linked .js files.
#   python build.py
import io, os, re
HERE = os.path.dirname(os.path.abspath(__file__)); M = os.path.join(HERE, '..')
R = lambda p: io.open(os.path.join(HERE, p), encoding='utf-8').read()
data = R('data.js'); app = R('shared.js') + R('big-screen.js') + R('phone.js')
assert '</script' not in (app + data).lower()
scripts = '<script>\n' + data.rstrip() + '\n</script>\n<script>\n' + app.rstrip() + '\n</script>'
for f, css in [('index.html', 'big-screen-extra.css'), ('phone.html', 'phone-extra.css')]:
    p = os.path.join(M, f); s = io.open(p, encoding='utf-8').read()
    a = s.index('<script>'); b = s.rindex('</script>') + 9
    s = s[:a] + scripts + s[b:]
    s = re.sub(r'\n<style>.*?</style>', '', s, flags=re.S)
    link = re.search(r'<link rel="stylesheet" href="[a-z]+\.css">', s).group(0)
    s = s.replace(link, link + '\n<style>\n' + R(css).rstrip() + '\n</style>')
    io.open(p, 'w', encoding='utf-8', newline='\n').write(s)
print('written')
