"""Écart entre l'ordre, calculé avec chaque profil de rates publié, et le gyro, sous 1,5 Hz, en % du gyro.
Usage : profils.py <dossier des CSV>
"""
import numpy as np,glob,os,sys
from scipy import signal as S
T=sys.argv[1]; sos=S.butter(2,1.5,fs=100,output='sos')
def ask(x,rc,sr):
    rc=rc/100; rc=rc+14.54*(rc-2) if rc>2 else rc
    return 200*rc*x/(1-np.minimum(abs(x)*sr/100,.99))
R={}
for f in sorted(glob.glob(T+'/channels*.csv')):
    n=os.path.basename(f)[16:-4]; g_=(int(n[:2])>12)+2*(n[2]=='p')
    c=np.genfromtxt(f,delimiter=',',skip_header=1); i=np.genfromtxt(f'{T}/imu_flight-{n}.csv',delimiter=',',names=True); m=np.genfromtxt(f'{T}/motors_thrust_flight-{n}.csv',delimiter=',',skip_header=1)
    ti=i['timestamp']*1e-6; t0=ti[0]; tg=np.arange(1,ti[-1]-t0-1,.01)
    u=np.interp(tg,m[:,0]*1e-6-t0,m[:,1:].mean(1)); fly=np.flatnonzero(u>.12); s=slice(fly[100],fly[-100])
    lp=lambda x:S.sosfiltfilt(sos,x)[s]
    e=[]
    for a,k,sg in(('x',1,1),('y',2,1),('z',4,-1)):
        w=lp(np.interp(tg,ti-t0,np.degrees(i['gyro_'+a]))); x=sg*np.interp(tg,c[:,0]*1e-6-t0,(c[:,k]-1500)/500)
        e.append([min(100*np.sqrt((((lp(np.interp(tg-d,tg,ask(x,*p)))-w)**2).mean())/(w**2).mean()) for d in np.arange(0,.08,.01)) for p in((80,70),(202,0))])
    R.setdefault(g_,[]).append(e)
for g_,e in sorted(R.items()): print('montage',g_,'écart médian % r,t,l : profil 0',np.median(e,0)[:,0].round(),'profil 1',np.median(e,0)[:,1].round())
