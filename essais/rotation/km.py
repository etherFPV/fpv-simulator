exec(open(__import__('os').path.join(__import__('os').environ['SCRIPTS'],'lent.py')).read().split("def pack")[0])
print('kM effectif (1e-6) par tranche : moment qu il faut / (somme Omega x v) ; ligne J axial, colonne v_perp/(Omega D/2)... n')
ej=[-.4,-.1,.05,.15,.25,.35,.45,.6,.8]; em=[0,.03,.06,.09,.12,.16,.2,.3]
for ax in(0,1):
  for rg in((0,1),(2,3),(0,),(1,),(2,),(3,)):
    acc={}
    for n,d in F.items():
        if rig(n) not in rg: continue
        q,y,I=axis(d,rig(n)==3,ax); u=d['used']; r=rotors(d,False); f=lambda x:lp(x,FC)[u]
        Om=f(r['W'].sum(1)); v=(1 if ax==0 else -1)*f(d['v'][:,1-ax]); J=f(r['J'].mean(1)); vh=f(np.hypot(d['v'][:,0],d['v'][:,1])); mu=vh/(Om/4*DI/2)
        k=np.digitize(J,ej)*100+np.digitize(mu,em)
        for b in np.unique(k):
            s=k==b; e=acc.setdefault(b,np.zeros((3,)) ); x=Om[s]*v[s]; e+=np.array([(x*x).sum(),(x*y[s]).sum(),s.sum()])
    print('roulis' if ax==0 else 'tangage','montages',rg,'colonnes mu',em)
    for i in range(1,len(ej)):
        row=[acc.get(i*100+j) for j in range(1,len(em))]
        if any(e is not None and e[2]>100 for e in row): print('  J %5.2f..%5.2f '%(ej[i-1],ej[i]),' '.join('%6.2f(%5d)'%(e[1]/e[0]*1e6,e[2]) if e is not None and e[2]>100 else '      -      ' for e in row))
