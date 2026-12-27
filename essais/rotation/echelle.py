exec(open(__import__('os').path.join(__import__('os').environ['SCRIPTS'],'feat.py')).read())
import sys
np.set_printoptions(precision=2,suppress=True,linewidth=200)
JK=np.array([-.3,-.05,.1,.25,.45]); MK=np.array([0,.07,.14,.25]); ng=20
def hat(x,K):
    x=np.clip(x,K[0],K[-1]); return np.stack([np.interp(x,K,np.eye(len(K))[i]) for i in range(len(K))],-1)
def build(F):
    P=[]
    for n,d in F.items():
        g=rig(n); rev=g==3; r=rotors(d,rev); w=d['w'];u=d['used'];H=5e-6*(r['W']*r['s']).sum(1)
        mu=np.hypot(r['hx'],r['hy'])/(np.maximum(r['W'],300)*DI/2); B=hat(r['J'],JK)[...,:,None]*hat(mu,MK)[...,None,:]
        for ax in(0,1):
            arm=Y if ax==0 else -X; vl=r['hy'] if ax==0 else -r['hx']; bl=r['by'] if ax==0 else -r['bx']
            M0=(r['T']*arm*L).sum(1)+(-w[:,1]*H if ax==0 else w[:,0]*H)
            G=(B*(r['W']*vl)[...,None,None]).sum(1).reshape(len(vl),-1)*RHO*1e-6
            km=(r['W']*bl).sum(1)*RHO*1e-6; T=r['T'].sum(1)*1e-3
            cp=(w[:,1]*w[:,2] if ax==0 else w[:,0]*w[:,2])
            f=lambda x:lp(x,20)[u]
            P.append(dict(g=g,ax=ax,n=n,y=d['t'][u,3+ax],M0=f(M0),km=f(km),G=f(G),T=f(T),cp=f(cp),lo=lambda x:x))
    return P
def run(P,mode,ax,rigs=(0,1,2,3),KMc=5.05,per_rig_I=False,cvv=True):
    D=[p for p in P if p['ax']==ax and p['g'] in rigs]; gs=sorted({p['g'] for p in D})
    def A(p):
        c=[p['M0'] if per_rig_I is False else None]
        cen=[p['T']*(p['g']==g) for g in gs]
        if mode=='const': c=[p['M0']+KMc*p['km']]
        elif mode=='kM libre': c=[p['M0'],p['km']]
        elif mode=='table': c=[p['M0'],p['G']]
        elif mode=='table sens': c=[p['M0'],p['G']*(p['g']!=3),p['G']*(p['g']==3)]
        return np.column_stack(c+[p['cp']]+cen)
    AA=[A(p) for p in D]; N=[a.T@a for a in AA]; R=[a.T@p['y'] for a,p in zip(AA,D)]; sN=sum(N);sR=sum(R)
    sc=np.sqrt(np.diag(sN))+1e-12; sol=lambda N,R:np.linalg.solve(N/sc/sc[:,None]+1e-6*np.eye(len(sc)),R/sc)/sc
    b=sol(sN,sR); se={};E=0;Y2=0
    for i,p in enumerate(D):
        bb=sol(sN-N[i],sR-R[i]) if cvv else b; e=p['y']-AA[i]@bb; q=se.setdefault(p['g'],[0,0]); q[0]+=(e**2).sum(); q[1]+=(p['y']**2).sum(); E+=(e**2).sum();Y2+=(p['y']**2).sum()
    return 1e3/b[0],100*(E/Y2)**.5,{g:100*(q[0]/q[1])**.5 for g,q in se.items()},b
if __name__=='__main__':
    for dd in('dump','dump500'):
        F=load(dd); P=build(F); print('=====',dd,'(un vol dehors a chaque fois)')
        for ax,nm in((0,'roulis'),(1,'tangage')):
            e=y=0
            for n,d in F.items(): u=d['used']; e+=((d['t'][u,3+ax]-d['m'][u,3+ax])**2).sum(); y+=(d['t'][u,3+ax]**2).sum()
            print(nm,'fiche actuelle %.0f%%'%(100*(e/y)**.5))
            for km,l in((5.05,'kM 5,05'),(7.568,'kM ancien 7,57')):
                for rg in((0,1,2,3),(0,1),(0,1,2),(1,),(3,)):
                    I,t,g,b=run(P,'const',ax,rg,km); print('   %-15s vols %-13s I=%.1fe-3 err %.0f%%'%(l,rg,I,t),{k:round(v) for k,v in g.items()})
            for m in('kM libre','table'):
                for rg in((0,1,2,3),(0,1),(0,1,2),(1,),(3,)):
                    I,t,g,b=run(P,m,ax,rg); print('   %-15s vols %-13s I=%.1fe-3 err %.0f%%'%(m,rg,I,t),{k:round(v) for k,v in g.items()}, 'kM %.1f'%(b[1]/b[0]) if m=='kM libre' else '')
            I,t,g,b=run(P,'table sens',ax); print('   table par sens     I=%.1fe-3 err %.0f%%'%(I,t),{k:round(v) for k,v in g.items()})
