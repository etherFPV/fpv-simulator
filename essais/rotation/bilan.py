exec(open(__import__('os').path.join(__import__('os').environ['SCRIPTS'],'feat.py')).read())
A=load('dump');B=load('dump500'); I0=[4.46e-3,5.19e-3,5.42e-3]; I1=[3.1e-3,3.6e-3,3.2e-3]; nm=['roulis','tangage','lacet']
rms=lambda x:np.sqrt(np.mean(np.concatenate(x)**2))
def go(sel,t):
  print('##',t)
  for i in range(3):
    c={k:[] for k in 'reel tot bas haut haut500 hautI hautI500 bas500 alias filtre bras T'.split()}
    for n,d in A.items():
        if rig(n) not in sel: continue
        u=d['used'] if t!='stationnaire' else d['used']&(np.linalg.norm(d['v'],axis=1)<1)&(abs(d['t'][:,2]-9.80665)<.98)
        if u.sum()<50: continue
        y=d['t'][:,3+i];m=d['m'][:,3+i];q=B[n]['m'][:,3+i]; k=I0[i]/I1[i]; l=lambda x:lp(x,2); e=y-m
        T=.87*np.maximum(lp(d['t'][:,2],2),2)
        for a,x in dict(reel=y,tot=e,bas=l(e),haut=e-l(e),haut500=(y-q)-l(y-q),hautI=(y-m*k)-l(y-m*k),hautI500=(y-q*k)-l(y-q*k),bas500=l(y-q),alias=m-q,filtre=y-lp(y,60*.999 if 0 else 45),bras=l(e)*I0[i]/T*1e3,T=T).items(): c[a].append(x[u])
    r={k:rms(v) for k,v in c.items()}; p=lambda x:'%3.0f%%'%(100*x/r['reel'])
    print('%-8s reel %5.2f erreur %5.2f rad/s2 (%s) | <2Hz %5.2f %s, >2Hz %5.2f %s : +500Hz %5.2f, +inertie %5.2f, les deux %5.2f | part <2Hz de E2 %.0f%% | repliement %.2f %s | erreur lente en decalage de poussee %.1f mm'%(nm[i],r['reel'],r['tot'],p(r['tot']),r['bas'],p(r['bas']),r['haut'],p(r['haut']),r['haut500'],r['hautI'],r['hautI500'],100*(r['bas']/r['tot'])**2,r['alias'],p(r['alias']),r['bras']))
go((0,1,2,3),'tous')
for g in range(4): go((g,),'montage %d'%g)
go((0,1,2,3),'stationnaire')
print('## vol fabrique : la verite est le modele nourri a 500 Hz, on ne garde que des commandes a 100 Hz ; bande >2 Hz')
for i in range(3):
  for g in range(4):
    x=[];y=[]
    for n in A:
        if rig(n)==g: u=A[n]['used']; h=lambda z:(z-lp(z,2))[u]; x.append(h(A[n]['m'][:,3+i])); y.append(h(B[n]['m'][:,3+i]))
    x=np.concatenate(x);y=np.concatenate(y); print(nm[i],g,'erreur %.0f%%, inertie retrouvee x%.2f'%(100*np.sqrt(((x-y)**2).mean()/(y**2).mean()),(x@x)/(x@y)),end=' ; ')
  print()
print('## retard : decalage du modele (ms) qui minimise l erreur >2 Hz, gain')
for i in range(3):
  for g in range(4):
    res=[]
    for sh in np.arange(-15,16,2.5):
        x=[];y=[]
        for n in B:
            if rig(n)==g: u=B[n]['used'];t=np.arange(len(u))*10.; m=np.interp(t-sh,t,B[n]['m'][:,3+i]); h=lambda z:(z-lp(z,2))[u]; x.append(h(m)); y.append(h(B[n]['t'][:,3+i]))
        x=np.concatenate(x);y=np.concatenate(y); k=x@y/(x@x); res.append((100*np.sqrt(((y-k*x)**2).mean()/(y**2).mean()),sh,k))
    z=[r for r in res if r[1]==0][0]; b=min(res); print(nm[i],g,'0 ms %.0f%% -> %+.1f ms %.0f%% (gain %.2f)'%(z[0],b[1],b[0],b[2]),end=' ; ')
  print()
f=np.array([5,10,15,20.]); print('filtre 60 Hz, gain en amplitude a',f,1/(1+(f/60)**4),' 40 Hz',1/(1+(f/40)**4))
