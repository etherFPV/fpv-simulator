exec(open(__import__('os').path.join(__import__('os').environ['SCRIPTS'],'recon.py')).read().split("if __name__")[0])
import sys
out=H+'tii500/'; os.makedirs(out,exist_ok=True)
IM=np.linalg.pinv(MIX)
for n in CAL:
    for k in('mocap','imu','battery'):
        p=out+f'{k}_flight-{n}.csv'
        if not os.path.lexists(p): os.symlink(D+f'{k}_flight-{n}.csv',p)
    r=raw(n); tm=r['tm']; u=r['u']; fly=np.flatnonzero(u.mean(1)>.12); a,b=fly[50],fly[-50]
    tg=np.arange(tm[0]-.2,tm[-1]+.2,.002); w=np.column_stack([np.interp(tg,r['tg'],x) for x in r['w'].T]); wh=hp(w,4,500)
    U=u@MIX.T; Uh=hp(U,4,100); t5=np.arange(tm[0],tm[-1],.002); add=np.zeros((len(t5),3))
    for i in range(3):
        f=lambda t:np.column_stack([np.interp(t-l,tg,wh[:,i]) for l in LAG])
        X=f(tm); mid=(a+b)//2; X5=f(t5)
        for tr,te5 in((slice(a,mid),t5>=tm[mid]),(slice(mid,b),t5<tm[mid])): # coefficients croises
            c=np.linalg.lstsq(X[tr],Uh[tr,i],rcond=None)[0]; pm=X@c
            add[te5,i]=(X5@c-np.interp(t5,tm,pm))[te5]
    base=np.column_stack([np.interp(t5,tm,x) for x in u.T])
    air=(t5>tm[a])&(t5<tm[b])
    new=np.clip(base+(add@IM.T)*air[:,None],0,1)
    t0=np.loadtxt(D+f'mocap_flight-{n}.csv',delimiter=',',skiprows=1,usecols=0,max_rows=1)
    np.savetxt(out+f'motors_thrust_flight-{n}.csv',np.column_stack([t5*1e6+t0,new]),delimiter=',',header='timestamp,thrust[0],thrust[1],thrust[2],thrust[3]',comments='',fmt=['%.0f']+['%.6f']*4)
