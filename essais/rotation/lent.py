exec(open(__import__('os').path.join(__import__('os').environ['SCRIPTS'],'feat.py')).read())
np.set_printoptions(precision=3,suppress=True,linewidth=200)
F=load('dump500'); FC=2.
IX,IY,IZ=3.1e-3,3.6e-3,3.8e-3
def axis(d,rev,ax):
    r=rotors(d,rev); w=d['w']; a=lp(np.gradient(w,.01,axis=0),20); v=d['v']; V=np.linalg.norm(v,axis=1); T=r['T'].sum(1); Om=r['W'].sum(1)
    m=.87; F_=d['t'][:,:3]*m
    if ax==0: arm=Y;I=IX;o=1;sg=1.;al=a[:,0]+0*w[:,0]; gyro=(IZ-IY)*w[:,1]*w[:,2]; b=r['by']; lat=F_[:,1]*-1; oth=r['bx']; mk=r['Mx']; ww=w[:,0]
    else: arm=-X;I=IY;o=0;sg=-1.;al=a[:,1]; gyro=(IX-IZ)*w[:,0]*w[:,2]; b=-r['bx']; lat=F_[:,0]; oth=r['by']; mk=r['My']; ww=w[:,1]
    H=5e-6*(r['W']*r['s']).sum(1); g2=(w[:,1]*H if ax==0 else -w[:,0]*H)
    y=I*al+gyro+g2-(r['ax']*arm*L).sum(1)   # moment a expliquer, hors difference de poussee dans l'axe
    vl=sg*v[:,o]
    q={'T':T*1e-3,'lift':(r['lift']*arm*L).sum(1),'kM':mk.sum(1),'zF':lat*1e-3,'dT':(r['ax']*arm*L).sum(1),'cop':vl*V*1e-3,'v':vl*1e-2,
       'Tv':T*vl*1e-3,'W2v':(r['W']**2).sum(1)*vl*1e-8,'wake':T*vl/np.sqrt(T/4+.5)*1e-3,'spin':(r['W']*r['s']*oth).sum(1)*1e-5,'sT':(r['T']*r['s']).sum(1)*1e-3,
       'damp':-ww*Om*1e-6,'vvz':vl*v[:,2]*1e-3,'dvz':(r['W']*arm).sum(1)*v[:,2]*1e-5,'dax2':(r['W']**2*arm*L).sum(1)*KF*v[:,2]/20}
    u=d['used']; f=lambda x:lp(x,FC)[u]
    return {k:f(x) for k,x in q.items()},f(y),I
def pack(rigs):
    out=[]
    for r in rigs:
        for ax in(0,1):
            for n in F:
                if rig(n)==r: q,y,I=axis(F[n],r==3,ax); out.append((r,ax,n,q,y,I))
    return out
P=pack(range(4))
def solve(keys,P=P,test=None,local=('T',)):
    """coefs communs a tous les montages, sauf T (centrage) par montage et axe"""
    g=sorted({(p[0],p[1]) for p in P}); nl=len(local)
    def A(p):
        M=np.zeros((len(p[4]),len(g)*nl+len(keys))); i=g.index((p[0],p[1]))*nl
        for j,k in enumerate(local): M[:,i+j]=p[3][k]
        for j,k in enumerate(keys): M[:,len(g)*nl+j]=p[3][k]
        return M/p[5]
    N=0;R=0
    for p in P: a=A(p); N=N+a.T@a; R=R+a.T@(p[4]/p[5])
    b=np.linalg.solve(N+1e-12*np.trace(N)*np.eye(len(N))/len(N),R)
    e={}
    for p in (test or P):
        x=((p[4]/p[5]-A(p)@b)**2); k=(p[0],p[1]); s=e.setdefault(k,[0,0]); s[0]+=x.sum(); s[1]+=len(x)
    return b[len(g)*nl:],{k:(s[0]/s[1])**.5 for k,s in e.items()}
fm=lambda e:' '.join('%s%d %4.1f'%('RT'[k[1]],k[0],e[k]) for k in sorted(e,key=lambda k:(k[1],k[0])))
tot=lambda e:sum(np.log(x) for x in e.values())
if __name__=='__main__':
  print('erreur rad/s2 sous %g Hz (R roulis, T tangage, montage)'%FC)
  for ks in ([],['lift'],['kM'],['lift','kM']): b,e=solve(ks); print(ks,b,fm(e))
  # modele actuel : coefficients imposes a 1
  cur=[(p[0],p[1],p[2],p[3],p[4]-p[3]['lift']-p[3]['kM'],p[5]) for p in P]; b,e=solve([],cur); print('actuel (lift,kM=1, centrage libre)',fm(e))
  b,e=solve(['zF'],cur); print('actuel + zF commun',b,fm(e))
  T=['lift','kM']; left=[k for k in P[0][3] if k not in T+['T']]
  for _ in range(6):
    s={k:tot(solve(T+[k])[1]) for k in left}; best=min(s,key=s.get); T.append(best); left.remove(best); b,e=solve(T); print('+',best,dict(zip(T,b.round(3))),fm(e))
