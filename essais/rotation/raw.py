exec(open(__import__('os').path.join(__import__('os').environ['SCRIPTS'],'common.py')).read())
D=os.environ['TII']+'/'   # CSV publies
def raw(n):
    m=np.loadtxt(D+f'motors_thrust_flight-{n}.csv',delimiter=',',skiprows=1); g=np.loadtxt(D+f'imu_flight-{n}.csv',delimiter=',',skiprows=1)
    c=np.loadtxt(D+f'mocap_flight-{n}.csv',delimiter=',',skiprows=1,usecols=range(18))
    b=np.loadtxt(D+f'battery_flight-{n}.csv',delimiter=',',skiprows=1)
    t0=c[0,0]
    return dict(tm=(m[:,0]-t0)*1e-6,u=m[:,1:],tg=(g[:,0]-t0)*1e-6,a=g[:,1:4],w=g[:,4:7],tc=(c[:,0]-t0)*1e-6,x=c[:,2:5],R=c[:,9:18],tb=(b[:,0]-t0)*1e-6,vb=b[:,1],res=c[:,8])
NAMES=sorted(os.path.basename(f)[13:-4] for f in glob.glob(D+'mocap_flight-*.csv')); CAL=[n for n in NAMES if int(n[:2])%6 not in(3,4)]
