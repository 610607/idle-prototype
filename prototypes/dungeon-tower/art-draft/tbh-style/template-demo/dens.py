import sys
from PIL import Image
K=(31,25,25)
def near(a,b,t=14): return sum(abs(x-y) for x,y in zip(a,b))<=t
def metrics(im, rows=None):
    """im: RGB/RGBA 图；返回 (最大同色矩形面积, 最长横向同色, 最长竖向同色, 颜色簇数)。描边色不算。"""
    im=im.convert('RGBA'); w,h=im.size; g=[[im.getpixel((x,y)) for x in range(w)] for y in range(h)]
    ok=lambda p: p[3]>0 and not near(p[:3],K,10)
    same=lambda p,q: ok(p) and ok(q) and near(p[:3],q[:3])
    ys=range(h) if rows is None else rows
    best=0; hr=0; vr=0
    for y in ys:
        for x in range(w):
            if not ok(g[y][x]): continue
            # 横
            n=1
            while x+n<w and same(g[y][x],g[y][x+n]): n+=1
            hr=max(hr,n)
            m=1
            while y+m<h and (y+m) in ys and same(g[y][x],g[y+m][x]): m+=1
            vr=max(vr,m)
            for ww in range(1,n+1):
                hh=1
                while y+hh<h and (y+hh) in ys and all(same(g[y][x],g[y+hh][x+i]) for i in range(ww)): hh+=1
                best=max(best,ww*hh)
    # 簇数：四邻连通的同色块
    seen=set(); cl=0
    for y in ys:
        for x in range(w):
            if (x,y) in seen or not ok(g[y][x]): continue
            cl+=1; st=[(x,y)]; seen.add((x,y))
            while st:
                a,b=st.pop()
                for dx,dy in ((1,0),(-1,0),(0,1),(0,-1)):
                    c,d=a+dx,b+dy
                    if 0<=c<w and d in ys and (c,d) not in seen and same(g[b][a],g[d][c]): seen.add((c,d)); st.append((c,d))
    return best,hr,vr,cl
if __name__=='__main__':
    n4=Image.open('work/n4.png').convert('RGB')
    print('TBH 弓手身子',metrics(n4.crop((106,38,120,45))))
    print('TBH 法师身子',metrics(n4.crop((139,36,152,45))))
    for n in sys.argv[1:]:
        im=Image.open(n); print(n,metrics(im,range(im.height-7,im.height)))
