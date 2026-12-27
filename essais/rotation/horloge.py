exec(open(__import__('os').path.join(__import__('os').environ['SCRIPTS'],'raw.py')).read())
print('gyro/capture par fenetre de 10 s : horloge (ms) debut..fin, ecart type ; erreur alpha gyro-capture 20 Hz rad/s2 (R,T,L) en vol et part du reel ; echelle gyro')
for n in CAL:
    r=raw(n); t=np.arange(0,r['tc'][-1],.002); R=r['R'].reshape(-1,3,3).transpose(0,2,1) # colonnes -> matrice
    dt=np.diff(r['tc'])[:,None,None]; dR=np.einsum('nji,njk->nik',R[:-1],R[1:]); wc=np.column_stack([dR[:,2,1]-dR[:,1,2],dR[:,0,2]-dR[:,2,0],dR[:,1,0]-dR[:,0,1]])/2/dt[:,:,0]
    tm=(r['tc'][1:]+r['tc'][:-1])/2; wc=np.column_stack([np.interp(t,tm,x) for x in wc.T]); wg=np.column_stack([np.interp(t,r['tg'],x) for x in r['w'].T]); a,b=lp(wc,20,500),lp(wg,20,500)
    fl=np.interp(t,r['tc'],r['x'][:,2])>.4; fl[:500]=False;fl[-500:]=False; ii=np.flatnonzero(fl)
    def off(s,ext=60):
        best=[]
        for l in range(-ext,ext+1): best.append(((a[s]-b[s+l])**2).sum())
        k=int(np.clip(np.argmin(best),1,2*ext-1)); L_,M_,R_=best[k-1:k+2]; return (k-ext+.5*(L_-R_)/(L_-2*M_+R_))*2
    s=ii[(ii>100)&(ii<len(t)-100)]; g0=off(s); win=[off(s[i:i+5000]) for i in range(0,max(len(s)-4000,1),5000)]
    bb=np.column_stack([np.interp(t+g0*1e-3,t,x) for x in b.T]); A=np.linalg.lstsq(a[s],bb[s],rcond=None)[0]
    da=np.gradient(a@A,.002,axis=0);db=np.gradient(bb,.002,axis=0); e=np.sqrt(((da-db)[s]**2).mean(0));rr=np.sqrt((db[s]**2).mean(0))
    print(n,'%6.1f'%g0,'fen',np.round([win[0],win[-1]],1),'et %.1f'%np.std(win),'| err',e.round(2),'part %',(100*e/rr).round(0),'| diag',np.diag(A).round(3))
