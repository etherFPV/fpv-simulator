"""Échelle voie -> rotation sous 1,5 Hz : dit quel profil de rates publié un vol utilisait.
Usage : echelle_voies.py <dossier des CSV>
"""
import numpy as np,glob,os,sys
from scipy import signal as S
T=sys.argv[1]; sos=S.butter(2,1.5,fs=100,output='sos')
print('vol | °/s pour 500 us, roulis tangage lacet (r) | moteurs min max | |gyro| max et |voie| max roulis')
for f in sorted(glob.glob(T+'/channels*.csv'),key=lambda f:(f.split('-')[1][2],f)):
    n=os.path.basename(f)[16:-4]
    c=np.genfromtxt(f,delimiter=',',skip_header=1); i=np.genfromtxt(f'{T}/imu_flight-{n}.csv',delimiter=',',names=True); m=np.genfromtxt(f'{T}/motors_thrust_flight-{n}.csv',delimiter=',',skip_header=1)
    ti=i['timestamp']*1e-6; t0=ti[0]; tg=np.arange(1,ti[-1]-t0-1,.01)
    g=np.column_stack([np.interp(tg,ti-t0,np.degrees(i['gyro_'+a])) for a in 'xyz'])
    ch=np.column_stack([np.interp(tg,c[:,0]*1e-6-t0,c[:,k]-1500) for k in(1,2,4)])
    u=np.column_stack([np.interp(tg,m[:,0]*1e-6-t0,m[:,k]) for k in range(1,5)])
    fly=np.flatnonzero(u.mean(1)>.12); s=slice(fly[100],fly[-100]); o=[]
    for k in range(3):
        a,b=S.sosfiltfilt(sos,ch[:,k])[s],S.sosfiltfilt(sos,g[:,k])[s]; a=a-a.mean();b=b-b.mean()
        o.append('%.0f (%.3f)'%(500*(a@b)/(a@a),(a@b)/np.sqrt((a@a)*(b@b))))
    print(n,'|',' '.join(o),'| %.3f %.3f'%(u[s].min(),u[s].max()),'|',int(abs(g[s][:,0]).max()),int(abs(ch[s][:,0]).max()))
