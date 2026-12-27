exec(open(__import__('os').path.join(__import__('os').environ['SCRIPTS'],'lent.py')).read().split("def pack")[0])
JK=np.array([-.3,-.05,.1,.25,.45]); MK=np.array([0,.07,.14,.25])
def hat(x,K):
    x=np.clip(x,K[0],K[-1]); return np.stack([np.interp(x,K,np.eye(len(K))[i]) for i in range(len(K))],-1)
def feats(d,rev,ax):
    r=rotors(d,rev); mu=np.hypot(r['hx'],r['hy'])/(np.maximum(r['W'],300)*DI/2)
    B=hat(r['J'],JK)[...,:,None]*hat(mu,MK)[...,None,:]
    vl=(r['hy'] if ax==0 else -r['hx'])
    return (B*(r['W']*vl)[...,None,None]).sum(1).reshape(len(vl),-1)*1e-6*RHO
def data(ax,rgs,FCl=2.):
    o=[]
    for n,d in F.items():
        if rig(n) not in rgs: continue
        q,y,I=axis(d,rig(n)==3,ax); u=d['used']; G=lp(feats(d,rig(n)==3,ax),FC)[u]
        o.append((rig(n),n,q,y,I,G))
    return o
def fit(D,extra=('T','lift1'),use=None):
    rg=sorted({x[0] for x in D}); N=0;R=0;ng=len(JK)*len(MK)
    for x in D:
        A=np.column_stack([x[5]]+[ (x[2]['T'] if x[0]==g else 0*x[2]['T'])*30 for g in rg])/x[4]; Y=(x[3]-x[2]['lift'])/x[4]
        N=N+A.T@A;R=R+A.T@Y
    N+=np.eye(len(N))*1e-6*np.trace(N)/len(N)
    return np.linalg.solve(N,R)
def err(D,K,trim=True,off=None):
    e={}
    for x in D:
        Y=(x[3]-x[2]['lift']-x[5]@K)/x[4]; e.setdefault(x[0],[]).append((Y,x[2]['T']/x[4]))
    o={}
    for g,l in e.items():
        Y=np.concatenate([a for a,_ in l]);T=np.concatenate([b for _,b in l]); c=(Y@T)/(T@T); o[g]=(np.sqrt(((Y-c*T)**2).mean()),c)
    return o
ng=len(JK)*len(MK); s=lambda e:' '.join('m%d %5.1f (cg %.1f mm)'%(g,e[g][0],e[g][1]) for g in sorted(e))
RO=data(0,(0,1,2,3)); TA=data(1,(0,1,2,3)); cst=np.full(ng,KM*1e6)
if __name__=='__main__':
  print('erreur rad/s2, <2Hz ; kM constant : roulis',s(err(RO,cst)),'| tangage',s(err(TA,cst)))
  KT=fit(TA)[:ng]; print('table kM(J,mu) tiree du TANGAGE seul\n',KT.reshape(len(JK),-1).round(2)); print(' -> tangage',s(err(TA,KT)),'| roulis (jamais vu)',s(err(RO,KT)))
  KR=fit(RO)[:ng]; print('table tiree du ROULIS\n',KR.reshape(len(JK),-1).round(2)); print(' -> roulis',s(err(RO,KR)),'| tangage (jamais vu)',s(err(TA,KR)))
  for g in range(4):
    K=fit([x for x in TA if x[0]!=g])[:ng]; print('sans montage',g,'-> son tangage %.1f, son roulis %.1f'%(err([x for x in TA if x[0]==g],K)[g][0],err([x for x in RO if x[0]==g],K)[g][0]))
