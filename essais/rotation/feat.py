exec(open(__import__('os').path.join(__import__('os').environ['SCRIPTS'],'common.py')).read())
X=np.array([-1,1,-1,1.]); Y=np.array([-1,-1,1,1.]); SP=np.array([-1,1,1,-1.]); L=.076
KF,KQ,LA,KH,KM,DI=1.78e-6,2.21e-8,4.67e-5,8.13e-3,5.05e-6,.1295; RHO=1.19/1.225
JT=[-.3,0,.45,.9,1.5]; CT=[1.15,1,.6,0,-.9]; CQ=[1.05,1,.75,.2,-.6]
def rotors(d,rev,cg=(0,0,0),kf=KF,la=LA,kh=KH,km=KM):
    """efforts par helice, bras geometriques (origine : point suivi)"""
    W=d['W']; v=d['v']; w=d['w']; s=SP*(-1 if rev else 1)
    px,py,pz=X*L,Y*L,0*X
    hx=v[:,:1]+w[:,1:2]*pz-w[:,2:3]*py; hy=v[:,1:2]+w[:,2:3]*px-w[:,:1]*pz; hz=v[:,2:3]+w[:,:1]*py-w[:,1:2]*px
    J=2*np.pi*hz/(np.maximum(W,1)*DI); ct=np.interp(J,JT,CT); cq=np.interp(J,JT,CQ)
    side=np.hypot(hx,hy); lim=np.minimum(25,.25*W*DI); k=np.where(side>lim,lim/np.maximum(side,1e-9),1)
    bx,by=hx*k,hy*k; stat=kf*W**2
    lift=np.minimum(kh*(bx**2+by**2),.7*stat)*np.clip(ct,0,1)
    return dict(s=s,hx=hx,hy=hy,hz=hz,J=J,bx=bx,by=by,ax=RHO*stat*ct,lift=RHO*lift,T=RHO*(stat*ct+lift),Q=RHO*KQ*W**2*cq,
      Fx=-RHO*la*W*hx,Fy=-RHO*la*W*hy,Mx=RHO*km*W*by,My=-RHO*km*W*bx,W=W)
