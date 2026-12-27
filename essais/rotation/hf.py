exec(open(__import__('os').path.join(__import__('os').environ['SCRIPTS'],'feat.py')).read())
np.set_printoptions(precision=1,suppress=True,linewidth=200)
import sys
F=load(sys.argv[1] if len(sys.argv)>1 else 'dump500')
print('accel angulaire (rad/s2) par N m de couple prevu (roulis,tangage,lacet) : 1/I attendu ; bande 3-15 Hz ; delais testes')
for g in range(4):
  for sh in (-1,0,1,2):
    A=[];B=[]
    for n,d in F.items():
        if rig(n)!=g: continue
        r=rotors(d,g==3); u=d['used']; w=d['w']; J=5e-6
        Tq=np.column_stack([(r['T']*Y).sum(1)*L+r['Mx'].sum(1),-(r['T']*X).sum(1)*L+r['My'].sum(1),-(r['Q']*r['s']).sum(1)])
        Hs=J*(r['W']*r['s']).sum(1); dH=-np.gradient(Hs,.01)
        Tq[:,0]-=w[:,1]*Hs; Tq[:,1]+=w[:,0]*Hs; Tq[:,2]+=dH
        f=lambda x:bp(x,3,15)[u]
        A.append(np.column_stack([f(np.roll(Tq,sh,axis=0)),f(w[:,1:2]*w[:,2:3]),f(w[:,:1]*w[:,2:3]),f(w[:,:1]*w[:,1:2])])); B.append(f(d['t'][:,3:]))
    A=np.vstack(A);B=np.vstack(B); C,*_=np.linalg.lstsq(A,B,rcond=None); r2=1-((B-A@C)**2).sum(0)/(B**2).sum(0)
    d2=[ (B[:,i]@B[:,i])/(A[:,i]@B[:,i]) for i in range(3)]; d1=[(A[:,i]@B[:,i])/(A[:,i]@A[:,i]) for i in range(3)]
    print('montage',g,'retard %+d ms'%(10*sh),'R2',r2.round(2),'H1',np.array(d1),'H2',np.array(d2),'I(H1)e-3',1e3/np.array(d1))
    if sh==0: print(C.T)
