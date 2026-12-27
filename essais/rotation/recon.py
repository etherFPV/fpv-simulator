exec(open(__import__('os').path.join(__import__('os').environ['SCRIPTS'],'raw.py')).read())
np.set_printoptions(precision=2,suppress=True,linewidth=220)
MIX=np.array([[-1,-1,1,1],[1,-1,1,-1],[1,-1,-1,1]])/4
hp=lambda x,fc,fs:S.sosfiltfilt(sos(fc,fs,2,'high'),x,axis=0)
LAG=np.arange(-8,31,2)*1e-3
def recon(r,keep=False):
    fly=np.flatnonzero(r['u'].mean(1)>.12); k=np.arange(fly[50],fly[-50]); tm=r['tm'][k]
    # passe-haut 4 Hz des deux cotes : seule la partie rapide est en cause
    U=r['u'][k]@MIX.T
    tg=np.arange(tm[0]-.2,tm[-1]+.2,.002); w=np.column_stack([np.interp(tg,r['tg'],x) for x in r['w'].T])
    wh=hp(w,4,500); Uh=hp(U,4,100)
    f=lambda t,i:np.column_stack([np.interp(t-l,tg,wh[:,i]) for l in LAG])
    out=[]
    for i in range(3):
        X=f(tm,i); half=len(tm)//2; r2=[]
        for tr,te in((slice(0,half),slice(half,None)),(slice(half,None),slice(0,half))):
            b=np.linalg.lstsq(X[tr],Uh[tr,i],rcond=None)[0]; e=Uh[te,i]-X[te]@b; r2.append(1-(e**2).sum()/(Uh[te,i]**2).sum())
        b=np.linalg.lstsq(X,Uh[:,i],rcond=None)[0]
        t5=tg[(tg>tm[0])&(tg<tm[-1])]; full=f(t5,i)@b           # commande rapide reconstruite a 500 Hz
        lin=np.interp(t5,tm,X@b)                                   # la meme, vue a 100 Hz puis interpolee
        ff,Pf=S.welch(full,500,nperseg=1024); _,Pd=S.welch(full-lin,500,nperseg=1024); q=(ff>2)&(ff<20)
        out.append((min(r2),np.sqrt(Pf[q].sum()*ff[1]),np.sqrt(Pd[q].sum()*ff[1]),b))
    return out
if __name__=='__main__':
  print('par axe : R2 hors echantillon | commande 2-20 Hz vraie, erreur de repliement 2-20 Hz')
  for n in CAL:
    o=recon(raw(n)); print(n,' || '.join('%.2f | %.4f %.4f'%x[:3] for x in o))
    if n in('01p-ellipse','13a-trackRATM'):
      for x in o: print('    ',x[3])
