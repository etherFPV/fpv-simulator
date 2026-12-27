exec(open(__import__('os').path.join(__import__('os').environ['SCRIPTS'],'km2.py')).read().split("if __name__")[0])
sel=lambda D,g:[x for x in D if x[0] in g]
N=(0,1,2)
print('prediction sans re-ajustement (centrage libre) ; erreur rad/s2 <2Hz')
print('reference kM const   : roulis',s(err(RO,cst)))
for nm,D in(('tangage normal (0,1,2)',sel(TA,N)),('tangage normal (1)',sel(TA,(1,))),('tangage inverse (3)',sel(TA,(3,))),('roulis normal (0,1,2)',sel(RO,N)),('roulis inverse (3)',sel(RO,(3,)))):
    K=fit(D)[:ng]; print('table de',nm,'-> roulis',s(err(RO,K)),'| tangage',s(err(TA,K)))
# puissance : loi M = c * Omega^a * v , et part par |v_lat|
for ax,D,nm in((0,RO,'roulis'),(1,TA,'tangage')):
  for g in range(4):
    X_=[];Y_=[];Z=[]
    for n,d in F.items():
        if rig(n)!=g: continue
        q,y,I=axis(d,g==3,ax);u=d['used'];Om=lp(d['W'].mean(1),FC)[u];v=lp((1 if ax==0 else -1)*d['v'][:,1-ax],FC)[u];J=lp(rotors(d,0)['J'].mean(1),FC)[u];o=lp(d['v'][:,ax],FC)[u]
        X_.append(np.column_stack([Om,v,J,o]));Y_.append(y)
    X_=np.vstack(X_);Y_=np.concatenate(Y_);out=[]
    for lo,hi in((900,1300),(1300,1700),(1700,2100),(2100,2900)):
        k=(X_[:,0]>=lo)&(X_[:,0]<hi)&(X_[:,2]<.05); x=4*X_[k,0]*X_[k,1]
        out.append('%5.2f (n%5d, v rms %.1f)'%(x@Y_[k]/(x@x)*1e6 if k.sum()>50 else np.nan,k.sum(),np.sqrt((X_[k,1]**2).mean()) if k.sum() else 0))
    print(nm,g,'kM eff J<.05, par Omega 900-1300-1700-2100-2900 :',' | '.join(out))
