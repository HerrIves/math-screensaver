"""Predict the frame counts with an independent Python port of the loop model."""
import math, struct, sys
S=10**9; I30=33_333_333
f32=lambda x: struct.unpack('f',struct.pack('f',x))[0]
grid=lambda k,hz: k*S//hz
def nextv(t,hz):
    k=t*hz//S
    while grid(k,hz)<=t: k+=1
    return grid(k,hz)
def orbit_dl(d,now): return d if now<d else d+I30*((now-d)//I30+1)
def exp_dl(d,now,iv):
    n=orbit_dl(d,now)
    return n+iv if n-now<iv//2 else n
class Cam:
    def __init__(s,m,auto,zoom=None):
        s.f=m; s.oz=1.; s.zoom=zoom or {'O':1.,'C':64.,'H':3.}[m]; s.auto=0. if auto else None; s.tr=None
    def advance(s,dt):
        w=min(max(f32(dt),0.),.5)
        if s.auto is not None:
            e=s.auto+w
            if e>=10-1e-6:
                s.auto=max(e-10,0.); a=s.zoom; n={'O':'C','C':'H','H':'O'}[s.f]
                if s.f=='O': s.oz=s.zoom
                s.f=n; s.tr=[a,{'O':s.oz,'C':64.,'H':3.}[n],0.]
            else: s.auto=min(e,10.)
        if s.tr:
            s.tr[2]=f32(s.tr[2]+f32(w)); t=min(s.tr[2]/1.5,1.); u=t*t*(3-2*t)
            s.zoom=math.exp(math.log(s.tr[0])+(math.log(s.tr[1])-math.log(s.tr[0]))*u)
            if s.tr[2]>=1.5: s.zoom=s.tr[1]; s.tr=None
def run(mode='O',auto=False,hz=60,rate='current',late=0,moves=0,w0=5*S+10**7,secs=60,zoom=None,paused=False,info=None):
    c=Cam(mode,auto,zoom); t=0; last=0; nxt=0; shown=0; red=False; fr=[]; mv=0; w1=w0+secs*S; low=1e9
    while t<w1:
        while moves and mv<=t:
            mv+=S//moves
            if paused: red=True
        if red:
            red=False; draw=True
            if rate=='30':
                if t<nxt: draw=False
                else: nxt=exp_dl(nxt,t,I30)
            if draw:
                if not paused: c.advance((t-last)/S)
                last=t; t=max(t,shown); fr.append(t); shown=nextv(t,hz); low=min(low,abs(c.zoom-1.5))
        full=c.zoom>=1.5 or c.f!='O'
        timer=not(rate=='display' or(rate=='current' and full))
        if paused: wake=t+S//2; poll=False
        elif timer:
            if t>=nxt:
                red=True
                if rate=='current': nxt=orbit_dl(nxt,t)
            wake=nxt; poll=False
        else: red=True; nxt=t; poll=True
        if not red and not poll:
            wake=wake+late if wake>t else t
            if moves: wake=min(wake,max(mv,t))
            t=max(t,wake)
    return sum(w0<=x<w1 for x in fr)
if __name__=='__main__':
    for hz in(60,120):
        p=lambda n,**k: print(f'{n:28s}{hz:4d} Hz {run(hz=hz,**k)}')
        p('current orbit'); p('current center',mode='C'); p('current chase',mode='H'); p('current orbit zoom 1.69',zoom=1.69)
        p('current auto',auto=True); p('thirty orbit',rate='30'); p('thirty chase',mode='H',rate='30'); p('thirty auto',rate='30',auto=True)
        p('display orbit',rate='display'); p('display auto',rate='display',auto=True)
        p('current orbit, wake 2 ms late',late=2*10**6); p('thirty orbit, wake 2 ms late',rate='30',late=2*10**6)
        p('current orbit + 1000 Hz mouse',moves=1000); p('current center + 1000 Hz mouse',mode='C',moves=1000); p('thirty orbit + 1000 Hz mouse',rate='30',moves=1000)
        p('paused + 1000 Hz mouse',paused=True,moves=1000); p('auto, 2 ms late',auto=True,late=2*10**6)
    print('naive window 0..60 s', run(w0=0));
    for d in (-3,-1,1,3): print('auto window shifted',d,'ms', run(auto=True,w0=5*S+10**7+d*10**6), run(auto=True,hz=120,w0=5*S+10**7+d*10**6))
