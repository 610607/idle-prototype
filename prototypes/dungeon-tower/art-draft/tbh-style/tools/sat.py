import colorsys, sys
from PIL import Image
h=lambda s:tuple(int(s[i:i+2],16) for i in (0,2,4))
def hsv(c):
    H,S,V=colorsys.rgb_to_hsv(*[x/255 for x in c]); return round(H*360),round(S*100),round(V*100)
BG4=[h(c) for c in '250d1d 230e1d 1d0c1c 141b22 1b2727 2b302c 0a0d11 30332c 121b20 151f23 181816 0f1312 212119 575046 05090c 0c1317 43423d 2f2120 2a2c29 3a3a34 4a463e 62594c 000000'.split()]
def tbh_pixels(f,b,bgs,tol=12):
    im=Image.open(f).convert('RGB').crop(b); out=[]
    for p in im.get_flattened_data():
        if sum(abs(a-c) for a,c in zip(p,(31,25,25)))<=10: continue
        if any(sum(abs(a-c) for a,c in zip(p,g))<=tol for g in bgs): continue
        out.append(p)
    return out
def stats(px):
    hs=[hsv(p) for p in px]; S=[x[1] for x in hs]; V=[x[2] for x in hs]
    return round(sum(S)/len(S)),round(sum(V)/len(V)),max(S)
def ours(f):
    im=Image.open(f).convert('RGBA')
    return [p[:3] for p in im.get_flattened_data() if p[3] and p[:3]!=(31,25,25) and p[:3] not in ((255,255,255),(255,240,170))]
if __name__=='__main__':
    M={'皮肤':'f2dad0 eac3b5 e1b3a4','金发':'e7c983 cda160 bc8948 9f7237 834b31 653b2a','绿布':'8db06c 678f51 437039','棕皮革':'917462 7a483f 482218','紫布':'8458a1 634398 54316b 342649','白布':'e9eef2 bac5cb 958585','钢':'c5d0d4 9caeb8 80909d 617583 425a68','红布':'bc575a 9e2d2e 590f1e','眼(蓝)':'18466f 6297c9','眼(紫)':'3e2c68 6f648f'}
    for k,v in M.items(): print(k,[ (c,)+hsv(h(c)) for c in v.split()])
    print('TBH 弓手 S均,V均,S最大',stats(tbh_pixels('work/n4.png',(103,29,121,45),BG4)))
    print('TBH 法师',stats(tbh_pixels('work/n4.png',(137,30,152,45),BG4)))
    for n in sys.argv[1:]: print(n,stats(ours(n)))
