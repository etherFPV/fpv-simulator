exec(open(__import__('os').path.join(__import__('os').environ['SCRIPTS'],'common.py')).read())
import sys
F=load(sys.argv[1] if len(sys.argv)>1 else 'dump')
ed=[0,.3,1,2,4,8,14,25]
print('rms reel / rms erreur rad/s2 (coherence, gain reel/modele), par bande',ed)
for ch,nm in((3,'roulis'),(4,'tangage'),(5,'lacet')):
  for r in range(4):
    P=np.zeros((4,257),complex);tot=0
    for n,d in F.items():
      if rig(n)!=r: continue
      i=np.flatnonzero(d['used']); s=slice(i[0],i[-1]); t=d['t'][s,ch]; m=d['m'][s,ch]
      k=dict(fs=100,nperseg=512,detrend=False)
      f,a=S.welch(t,**k); b=S.welch(m,**k)[1]; c=S.csd(m,t,**k)[1]; e=S.welch(t-m,**k)[1]
      P+=np.array([a,b,c,e])*len(t); tot+=len(t)
    P/=tot; df=f[1]; o=[]
    for lo,hi in zip(ed,ed[1:]):
      q=(f>=lo)&(f<hi); A,B,C,E=[P[j][q].sum()*df for j in range(4)]
      o.append('%5.2f/%5.2f(%.2f,%5.2f)'%(A.real**.5,E.real**.5,abs(C)**2/(A*B).real,C.real/B.real))
    print('%-8s%d %5.1f/%5.1f |'%(nm,r,(P[0].sum().real*df)**.5,(P[3].sum().real*df)**.5),' '.join(o))
