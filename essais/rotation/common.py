import numpy as np,glob,os
from scipy import signal as S
H=os.environ['TRAVAIL']+'/'   # dossiers dump, dump500, tii500
def rig(n): return (int(n[:2])>12)+2*(n[2]=='p')
def sos(fc,fs=100,o=2,bt='low'): return S.butter(o,fc,bt,fs=fs,output='sos')
def lp(x,fc,fs=100): return S.sosfiltfilt(sos(fc,fs),x,axis=0)
def bp(x,a,b,fs=100): return S.sosfiltfilt(sos([a,b],fs,2,'band'),x,axis=0)
def load(d='dump'):
    F={}
    for f in sorted(glob.glob(H+d+'/*.csv')):
        a=np.genfromtxt(f,delimiter=',',names=True); n=os.path.basename(f)[:-4]
        g=lambda p,k:np.column_stack([a[p+str(i)] for i in k])
        F[n]=dict(used=a['used']>0,z=a['z'],vb=a['vbat'],v=np.column_stack([a[c] for c in('vx','vy','vz')]),w=np.column_stack([a[c] for c in 'pqr']),u=g('u',range(4)),W=g('w',range(4)),t=g('t',range(6)),m=g('m',range(6)))
    return F
