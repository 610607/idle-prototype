import base64, json, os
from item_sheet import load_sheet, SHEET
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FOLK = os.path.join(ROOT, 'web/folk')
REPO = os.path.abspath(os.path.join(ROOT, '../..'))
import subprocess
try: COMMIT = subprocess.run(['git', 'rev-parse', '--short=8', 'HEAD'], cwd=ROOT, capture_output=True, text=True).stdout.strip() or 'unknown'
except Exception: COMMIT = 'unknown'
tpl = open(os.path.join(ROOT, 'web/template.html'), encoding='utf-8').read()
wasm = base64.b64encode(open(os.path.join(ROOT, 'target/wasm32-unknown-unknown/release/dicheng.wasm'), 'rb').read()).decode()
d = lambda p: 'data:image/png;base64,' + base64.b64encode(open(p, 'rb').read()).decode()
sprites = {f'folk-{i}': d(os.path.join(FOLK, f'folk-{i}.png')) for i in (3, 7, 12, 13)}
sprites['atlas'] = d(os.path.join(ROOT, 'web/atlas/atlas.png'))
atlas = json.load(open(os.path.join(ROOT, 'web/atlas/atlas.json')))
atlas = {k: atlas[k] for k in ('w', 'h', 'per_row', 'jobs', 'acc', 'sex')}
loc = json.load(open(os.path.join(ROOT, 'locales/zh.json'), encoding='utf-8'))
content = json.load(open(os.path.join(ROOT, 'content/dungeon.json'), encoding='utf-8'))
# 卡面和战场共享素材，每张 PNG 只内嵌一次，试玩页仍能离线运行。
with open(os.path.join(ROOT, 'web/item-art.json'), encoding='utf-8') as f:
    paths = json.load(f)
cards = {entry['id'] for group in ('furniture', 'room_types', 'passes', 'bosses') for entry in content[group]}
cards.update(content['utils'])
cards.update(kind['id'] for kind in content['kinds'] if kind.get('foe'))
expected = cards | {'pack-' + p['id'] for p in content['packs']} | {'good-' + g['id'] for g in content['goods']}
if expected - paths.keys():
    raise ValueError('Missing item art: ' + ', '.join(sorted(expected - paths.keys())))
sheet = load_sheet(paths)
sprites['items'] = d(SHEET)
for scene in ('dungeon', 'surface'):
    with open(os.path.join(ROOT, f'web/iso-{scene}-art.json'), encoding='utf-8') as f:
        for key, path in json.load(f).items():
            sprites[key] = d(os.path.join(REPO, path))
for script in ('iso_map', 'iso_surface', 'iso_dungeon'):
    with open(os.path.join(ROOT, 'web', script + '.js'), encoding='utf-8') as f:
        tpl = tpl.replace('__' + script.upper() + '__', f.read())
art_files = {path: i for i, path in enumerate(sorted(set(paths.values())))}
item_art = {item: art_files[path] for item, path in paths.items()}
skins = {name: 'web/src/assets/ui/' + name + '.png' for name in ('stone', 'seal-btn')}
skins['magic'] = 'art/out/icons/res-crystal.png'
skin_css = ''.join('--skin-' + name + ':url(' + d(os.path.join(REPO, path)) + ');' for name, path in skins.items())

fa = {f['id']: f['tags'] for f in content['furniture']}
import hashlib
terms = {'implies': content['implies'], 'beats': content['beats'], 'kinds': {k['id']: k['tags'] for k in content['kinds']}, 'cards': {**{r['id']: r['tags'] for r in content['room_types']}, **{r['id']: r['tags'] for r in content['passes']}, **{b['id']: b['tags'] for b in content.get('bosses', [])}}, 'bosses': {b['id']: {k: b.get(k) for k in ('hp', 'range', 'change', 'cost')} for b in content.get('bosses', [])}, 'rows': [{k: r.get(k) for k in ('id', 'who', 'room', 'other', 'at')} for r in content['rows']], 'skills': content.get('traits', {}).get('skills', {}).get('list', {}), 'mobs': {f['id']: {'hp': f['hp'], 'revive': f.get('revive')} for f in content['furniture'] if f.get('hp')}}
out = tpl.replace('__ITEM_ART__', json.dumps(item_art)).replace('__ITEM_GRID__', json.dumps({k: sheet[k] for k in ('cols', 'rows', 'cell')})).replace('__SKINS__', skin_css).replace('__BUILD__', hashlib.sha1(wasm.encode()).hexdigest()[:8]).replace('__COMMIT__', COMMIT).replace('__FURN_ATTRS__', json.dumps(fa)).replace('__TERMS__', json.dumps(terms)).replace('__WASM__', wasm).replace('__SPRITES__', json.dumps(sprites)).replace('__ATLAS__', json.dumps(atlas)).replace('__LOCALE__', json.dumps(loc, ensure_ascii=False))
os.makedirs(os.path.join(ROOT, 'dist'), exist_ok=True)
open(os.path.join(ROOT, 'dist/index.html'), 'w', encoding='utf-8').write(out)
print(len(out))
