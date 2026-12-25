import sys;sys.path.insert(0,__import__('os').path.dirname(__import__('os').path.abspath(__file__)));from lib import *
q=float(sys.argv[1]);sp=int(sys.argv[2]);what=sys.argv[3:];T='rendus/'
WALL='#5B4486'
def fond(h=WALL,z=0):
    m=mat(h,.95);box((0,7,4),(40,.1,30),m,0);box((0,0,z-.05),(40,14.2,.1),m,0)
def pouf(z,r,h,c):
    m=mat(c,.9,bump=.6);cyl((0,0,z+h/2),r,h,m,bev=min(.3,h*.32),v=96);tube([((r+.0)*math.cos(a),(r+.0)*math.sin(a),z+h*.5) for a in[6.2832*i/60 for i in range(60)]],.035,mat('#F4EFE6',.8),cyc=True)
def lampes(k=1):
    light((-4,-6,6),(0,0,1.5),3,620*k,'#FFE2BC');light((5,-4,3),(0,0,1.5),3,190*k,'#B9C6FF');light((3,4,6),(0,0,2),2,260*k,'#FF9FC4')
if 'hero' in what:
    reset(int(1152*q),int(1440*q),sp,'#7A6BB0',.35);fond();pouf(0,3.3,1.05,'#D9573F');pouf(1.05,2.15,1.15,'#E8B040');pouf(2.2,1.05,1.1,'#3E7CA6')
    for n,l,r,t in(('Baptou',(-2.1,-1.95,1.05),.25,0),('Kiwi',(-.72,-2.5,1.05),.1,0),('Marlo',(.72,-2.5,1.05),-.1,0),('Tim',(2.1,-1.95,1.05),-.25,1),('Zélie',(-1.08,-1.35,2.2),.15,1),('Inès',(1.08,-1.35,2.2),-.15,0),('Nono',(0,-1.62,2.2),0,0)):char(n,l,.86,r,bool(t))
    char('Alexis',(0,0,3.3),.92,0,True,spec=('#FF7A5C','cap','rond',True))
    random.seed(3)
    for i in range(26):sph((random.uniform(-6,6),6.6,random.uniform(3.5,10)),random.choice([.04,.06,.09]),mat('#FFE9B0',.5,emit=5))
    lampes(1.5);cam((0,-15,5.0),(0,0,2.6),58);out(T+'hero.png')
for n,sc,t in(('bigA',('#FF7A5C',None,'rond',True),0),('bigB',('#FF7A5C','cap','rond',True),0),('bigC',('#FF7A5C','head','rond',True),1)):
    if n in what:
        reset(int(1000*q),int(1200*q),sp,'#7A6BB0',.35);fond(z=-.7);pouf(-.7,1.55,.7,'#E8B040');char('Alexis',(0,0,0),1.05,.06,bool(t),spec=sc);random.seed(5)
        for i in range(14):sph((random.uniform(-4,4),6.6,random.uniform(1.8,5)),random.choice([.04,.06,.08]),mat('#FFE9B0',.5,emit=5))
        lampes(1.15);cam((0,-9,1.6),(0,0,.66),72);out(T+n+'.png')
def th(n,sc,bg='#6B5298'):
    z=int(260*max(q,.5));reset(z,z,sp,'#FFFFFF',.25);b=mat(bg,.95);box((0,2.2,1),(12,.1,12),b,0);box((0,0,-.05),(12,8,.1),b,0)
    tall=sc[1] in('ant','horn','bonnet','leaf');char('Alexis',(0,0,-.32),1,0,False,arms=False,spec=sc);light((-3,-4,4),(0,0,.8),2.2,260,'#FFF1DE');light((3.5,-2,1.5),(0,0,.8),2,60,'#CFE0FF');light((1.5,2,3.5),(0,0,1),1,90)
    cam((0,-6,.85),(0,0,.8 if tall else .62),104 if tall else 122);out(T+n+'.png')
if 'th' in what:
    for i,c in enumerate(['#FF7A5C','#FFC23D','#5AB4F2','#4FC79A','#FF8DB8','#F0E2C4','#A9D65C','#A98BE8']):th(f'co-{i}',(c,None,'rond',False))
    for a in(None,'cap','head','cat','ant','leaf','glass','bow','horn','bonnet'):th('ac-'+str(a),('#FF7A5C',a,'rond',False))
    for e in('rond','chat','joie','dodo'):th('ey-'+e,('#FF7A5C',None,e,False))
