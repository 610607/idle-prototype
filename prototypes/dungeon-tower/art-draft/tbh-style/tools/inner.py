import sys
from PIL import Image
import os; sys.path.insert(0,os.path.dirname(os.path.abspath(__file__))); import sat
K=(31,25,25)
def near(a,b,t): return sum(abs(x-y) for x,y in zip(a,b))<=t
def classify(im,bgs=None,tol=12):
    """返回二维表：'.' 背景，'o' 外描边，'#' 内部黑线，'+' 有色像素。bgs=None 表示透明底的自家图。"""
    im=im.convert('RGBA'); w,h=im.size
    g=[[im.getpixel((x,y)) for x in range(w)] for y in range(h)]
    if bgs is None: isbg=lambda p:p[3]==0
    else: isbg=lambda p:(not near(p[:3],K,10)) and any(near(p[:3],b,tol) for b in bgs)
    bg=[[False]*w for _ in range(h)]
    st=[(x,y) for x in range(w) for y in (0,h-1)]+[(x,y) for y in range(h) for x in (0,w-1)]
    st=[(x,y) for x,y in st if isbg(g[y][x])]
    for x,y in st: bg[y][x]=True
    while st:
        x,y=st.pop()
        for dx,dy in ((1,0),(-1,0),(0,1),(0,-1)):
            a,b=x+dx,y+dy
            if 0<=a<w and 0<=b<h and not bg[b][a] and isbg(g[b][a]): bg[b][a]=True; st.append((a,b))
    out=[]
    for y in range(h):
        r=''
        for x in range(w):
            if bg[y][x]: r+='.'
            elif g[y][x][3] and near(g[y][x][:3],K,10):
                edge=any(not(0<=x+dx<w and 0<=y+dy<h) or bg[y+dy][x+dx] for dx,dy in ((1,0),(-1,0),(0,1),(0,-1)))
                r+='o' if edge else '#'
            else: r+='+'
        out.append(r)
    return out
def stat(name,m,show=True):
    inn=sum(r.count('#') for r in m); col=sum(r.count('+') for r in m); o=sum(r.count('o') for r in m)
    # 连续段长度（横向）
    import re
    segs=[len(s) for r in m for s in re.findall('#+',r)]
    print('%s 内黑 %d 外描边 %d 有色 %d  内黑/有色 %d%%  内黑/(内黑+有色) %d%%  横段长度 %s'%(name,inn,o,col,inn*100//max(1,col),inn*100//max(1,inn+col),sorted(segs,reverse=True)))
    if show: print('\n'.join(m)); print()
    return inn,col
if __name__=='__main__':
    n4=Image.open('work/n4.png'); n7=Image.open('work/n7.png')
    stat('TBH 弓手',classify(n4.crop((102,28,123,46)),sat.BG4))
    stat('TBH 法师',classify(n4.crop((135,29,153,46)),sat.BG4,14))
    KB=[sat.h(c) for c in '252422 262523 282523 272320 292522 2c2524 362c2a 41322d 44352c 2f231b 201c19 1c1c1a 1d1c1a 1e1a19 1f1b1a 211b19'.split()]
    for n in sys.argv[1:]: stat(n,classify(Image.open(n)))
