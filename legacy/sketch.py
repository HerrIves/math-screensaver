from math import *
from pathlib import Path
import random
random.seed(4)
out = open(Path(__file__).resolve().with_name('trefoil.svg'),'w')
def add(s): print(s,file=out)
add('<svg xmlns="http://www.w3.org/2000/svg" width="1600" height="900" viewBox="0 0 1600 900"><rect width="1600" height="900" fill="black"/>')
def path(p,c,w):
    add('<path fill="none" stroke="%s" stroke-width="%s" stroke-linecap="round" d="M%s"/>'%(c,w,' '.join('%.2f,%.2f'%v for v in p)))
def dot(x,y,r,c):
    add(f'<circle cx="{x}" cy="{y}" r="{r}" fill="{c}"/>')
def label(x,y,s):
    add(f'<text x="{x}" y="{y}" fill="#ffebbc" font-family="DejaVu Serif" font-size="20">{s}</text>')
for i,s in enumerate(['x(t) = sin(t) + 2 sin(2t)','y(t) = cos(t) − 2 cos(2t)','z(t) = −sin(3t)','0 ≤ t ≤ 2π']): label(60,77+30*i,s)
def xyz(t): return sin(t)+2*sin(2*t),cos(t)-2*cos(2*t),-sin(3*t)
ts=[i*tau/960 for i in range(961)]
for k,(a,b) in enumerate([(0,1),(0,2),(1,2)]):
    h=173+k*270
    label(1385,h-97,['XY','XZ','YZ'][k])
    path([(1308,h),(1492,h)],'#454545',1)
    path([(1400,h-80),(1400,h+80)],'#454545',1)
    path([(1400+25*xyz(t)[a],h-25*xyz(t)[b]) for t in ts],'#e8ac41',1.2)
for r,c in [(14,'#eeeeee'),(13,'black'),(10,'#edac3c')]: dot(65,813,r,c)
def pos(t,a=0,b=0):
    x,y,z=xyz(t)
    return 790+x*(107+a)+b*sin(4*t),390+y*(107+a)+b*cos(4*t)
for w,c in [(68,'#100903'),(55,'#201005'),(44,'#361a04')]: path([pos(t) for t in ts],c,w)
threads=[(random.uniform(-6,6),random.uniform(-6,6),random.choice(['#99531b','#d18728','#ffca62','#fff2ab'])) for _ in range(36)]
for i in sorted(range(0,960,12),key=lambda j:xyz(ts[j+6])[2]):
    sub=ts[i:i+13]
    path([pos(t) for t in sub[3:10]],'#472406',39)
    for a,b,c in threads: path([pos(t,a,b) for t in [j*tau/960 for j in range(i-6,i+19)]],c,0.85)
x,y=pos(0.94)
for r,c in [(14,'#dc922f'),(11,'#ffde72'),(8,'white')]: dot(x,y,r,c)
add('</svg>')
out.close()
