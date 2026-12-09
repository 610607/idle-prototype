import base64, json, os
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FOLK = os.path.join(ROOT, 'web/folk')
tpl = open(os.path.join(ROOT, 'web/template.html'), encoding='utf-8').read()
wasm = base64.b64encode(open(os.path.join(ROOT, 'target/wasm32-unknown-unknown/release/dicheng.wasm'), 'rb').read()).decode()
d = lambda p: 'data:image/png;base64,' + base64.b64encode(open(p, 'rb').read()).decode()
sprites = {f'folk-{i}': d(os.path.join(FOLK, f'folk-{i}.png')) for i in (3, 7, 12, 13)}
sprites['atlas'] = d(os.path.join(ROOT, 'web/atlas/atlas.png'))
atlas = json.load(open(os.path.join(ROOT, 'web/atlas/atlas.json')))
atlas = {k: atlas[k] for k in ('w', 'h', 'per_row', 'jobs', 'acc', 'sex')}
loc = json.load(open(os.path.join(ROOT, 'locales/zh.json'), encoding='utf-8'))
content = json.load(open(os.path.join(ROOT, 'content/dungeon.json'), encoding='utf-8'))
fa = {f['id']: f['tags'] for f in content['furniture']}
import hashlib
terms = {'implies': content['implies'], 'beats': content['beats'], 'kinds': {k['id']: k['tags'] for k in content['kinds']}, 'cards': {**{r['id']: r['tags'] for r in content['room_types']}, **{r['id']: r['tags'] for r in content['passes']}, **{b['id']: b['tags'] for b in content.get('bosses', [])}}, 'bosses': {b['id']: {k: b.get(k) for k in ('hp', 'range', 'change', 'cost')} for b in content.get('bosses', [])}, 'rows': [{k: r.get(k) for k in ('id', 'who', 'room', 'other', 'at')} for r in content['rows']], 'skills': content.get('traits', {}).get('skills', {}).get('list', {}), 'mobs': {f['id']: {'hp': f['hp'], 'revive': f.get('revive')} for f in content['furniture'] if f.get('hp')}}
out = tpl.replace('__BUILD__', hashlib.sha1(wasm.encode()).hexdigest()[:8]).replace('__FURN_ATTRS__', json.dumps(fa)).replace('__TERMS__', json.dumps(terms)).replace('__WASM__', wasm).replace('__SPRITES__', json.dumps(sprites)).replace('__ATLAS__', json.dumps(atlas)).replace('__LOCALE__', json.dumps(loc, ensure_ascii=False))
os.makedirs(os.path.join(ROOT, 'dist'), exist_ok=True)
open(os.path.join(ROOT, 'dist/index.html'), 'w', encoding='utf-8').write(out)
print(len(out))
