exec(open(__import__('os').path.join(__import__('os').environ['SCRIPTS'],'common.py')).read())
import sys
NM=['axe','horiz','roulis','tangage','lacet']; CH=[[2],[0,1],[3],[4],[5]]; RG=['tout','stationnaire','vitesse','virage','plein gaz','bas regime']
def lire(d):
    F={}
    for f in glob.glob(H+d+'/*.csv'):
        a=np.genfromtxt(f,delimiter=',',names=True); n=os.path.basename(f)[:-4]; g=lambda p,k:np.column_stack([a[p+str(i)] for i in k]); t=g('t',range(6));m=g('m',range(6)); u=a['used']>0
        sp=np.sqrt(a['vx']**2+a['vy']**2+a['vz']**2); um=g('u',range(4)).mean(1); fo=np.linalg.norm(t[:,:3],axis=1); G=9.80665
        reg=[u,u&(sp<1)&(abs(t[:,2]-G)<.1*G),u&(sp>12),u&(fo>3*G),u&(um>.8),u&(um<.15)]
        e=m-t; el=lp(e,2);tl=lp(t,2); F[n]=np.array([[[ (x[k][:,c]**2).sum() for c in CH] for x in(e,t,el,tl,e-el,t-tl)]+[[k.sum()*1.]*5] for k in reg])
    return F
def ass(inn,h): 
    F={}
    for r in range(4): F.update(lire(f'loro/{inn}-{h}-{r}'))
    return F
for inn in('libre','hf'):
  A={h:ass(inn,h) for h in('const','j','ct','table')}; T={h:lire(f'loro/{inn}-{h}-9') for h in A}
  print('=====',inn); 
  for lab,B in(('un montage dehors',A),('ajuste sur tous',T)):
    print('--',lab,'% (rad/s2 ou m/s2) | <2 Hz | >2 Hz')
    for h,F in B.items():
        S_=sum(F.values()); q=S_[0]; p=lambda i,j:' '.join('%4.0f%%(%5.2f)'%(100*(q[i][c]/q[1][c])**.5,(q[i][c]/q[6][c])**.5) for c in range(5)); print('%-6s'%h,NM if 0 else '',p(0,1),'|',' '.join('%.2f'%(q[2][c]/q[6][c])**.5 for c in range(5)),'|',' '.join('%.2f'%(q[4][c]/q[6][c])**.5 for c in range(5)))
    C=B['const']
    for h in('j','ct','table'):
        F=B[h]; print('  %-6s vols en progres'%h,[sum(F[n][0][0][c]<C[n][0][0][c] for n in F) for c in range(5)],'par montage R/T',[(sum(F[n][0][0][2]<C[n][0][0][2] for n in F if rig(n)==r),sum(F[n][0][0][3]<C[n][0][0][3] for n in F if rig(n)==r)) for r in range(4)])
        S1,S0=sum(F.values()),sum(C.values())
        print('     variation en points par regime:',' ; '.join(RG[r]+' '+' '.join('%+.1f'%(100*((S1[r][0][c]/S1[r][1][c])**.5-(S0[r][0][c]/S0[r][1][c])**.5)) for c in range(5)) for r in range(6)))
        print('     par montage R T (const -> forme):',' ; '.join('m%d '%r+' '.join('%.0f->%.0f'%tuple(100*(sum(X[n][0][0][c] for n in X if rig(n)==r)/sum(X[n][0][1][c] for n in X if rig(n)==r))**.5 for X in(C,F)) for c in(2,3)) for r in range(4)))
