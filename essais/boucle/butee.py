"""Temps passé en butée et écart lent moyen : vrai vol contre SITL.
Usage : butee.py <sorties « ouverte »> <dossier des CSV>
"""
import sys,glob,os
import numpy as np
from porte import *
print('vol | temps en butée % réel, SITL | écart lent moyen |r| |t| |l| réel, SITL')
for f in sorted(glob.glob(sys.argv[1]+'/*.csv')):
    n=os.path.basename(f)[:-4]; (t,u),(ts,s)=lire(f'{sys.argv[2]}/motors_thrust_flight-{n}.csv'),lire(f)
    s=np.column_stack([np.interp(t,ts,x) for x in s.T]); k=u.mean(1)>.12
    b=lambda x:100*((x[k]<.0565)|(x[k]>.995)).any(1).mean()
    print(n,'| %.0f %.0f |'%(b(u),b(s)),abs((u[k]@MIX.T)).mean(0).round(3),abs((s[k]@MIX.T)).mean(0).round(3))
