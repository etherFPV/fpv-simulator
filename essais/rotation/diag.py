exec(open(__import__('os').path.join(__import__('os').environ['SCRIPTS'],'feat.py')).read())
F=load('dump500'); DG=np.array([-1,1,1,-1.])
def z(n):
    d=F[n]; r=rotors(d,rig(n)==3); u=d['used']; s=r['s']; H=5e-6*(r['W']*s).sum(1)
    f=lambda x:lp(x,20)[u]
    return f(-(r['Q']*s).sum(1)-np.gradient(H,.01)),f((r['Q']*s*DG).sum(1)),f(r['T'].sum(1)*1e-3),d['t'][u,5]
Z={n:z(n) for n in F}
def sc(I,eps,tl):
    o=[]
    for g in range(4):
        e=np.concatenate([(M+eps*D+tl*T)/I-y for n,(M,D,T,y) in Z.items() if rig(n)==g]); y=np.concatenate([Z[n][3] for n in Z if rig(n)==g]); o.append('%d: %.2f (%.0f%%)'%(g,np.sqrt((e**2).mean()),100*np.sqrt((e**2).mean()/(y**2).mean())))
    return ' | '.join(o)
def fit(gs,use,I=None):
    A=np.vstack([np.column_stack([Z[n][k] for k in [0]+use]) for n in Z if rig(n) in gs]); y=np.concatenate([Z[n][3] for n in Z if rig(n) in gs]); b=np.linalg.lstsq(A,y,rcond=None)[0]; return b
print('effort par montage, rad/s2'); 
for I in (5.42e-3,3.2e-3): print('sans biais, Iz=%.2fe-3'%(I*1e3),sc(I,0,0))
for nm,use in(('moteurs 1 et 2 plus faibles',[1]),('moteurs inclines (couple ~ T)',[2])):
    for gs in((0,1,2),(3,),(0,1,2,3)):
        b=fit(gs,use); e,t=(b[1]/b[0],0) if use==[1] else (0,b[1]/b[0]); print(nm,'ajuste sur',gs,'Iz=%.2fe-3 valeur %.4f'%(1e3/b[0],e or t),'->',sc(1/b[0],e,t))
print('vol calme : part de poussee de la diagonale 1+2, par vol')
for n,d in F.items():
    k=d['used']&(np.linalg.norm(d['v'],axis=1)<2.5)&(abs(d['w']).max(1)<.5)
    if k.sum()>100: W=(d['W'][k]**2).mean(0); print(n,'%.3f'%((W[1]+W[2])/W.sum()),end='  ')
print()
