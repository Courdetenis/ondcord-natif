import sys;sys.path.insert(0,__import__('os').path.dirname(__import__('os').path.abspath(__file__)));from lib import *
q=int(sys.argv[1]);sp=int(sys.argv[2])
BG={'Alexis':'#BFE3D4','Nono':'#FFD98A','Zélie':'#F7B7C9','Baptou':'#F2B48C','Kiwi':'#BFE0F5','Marlo':'#7FA58F','Inès':'#F5D6E6','Tim':'#F2D9B0'}
for n in CAST:
  for t in((0,1) if n in('Nono','Zélie') else(0,)):
    qq=704 if n=='Zélie' and not t else q;s=reset(qq,qq,sp,'#FFFFFF',.2);b=mat(BG[n],.9);box((0,2.2,1),(12,.1,12),b,0);box((0,0,-.05),(12,8,.1),b,0)
    char(n,(0,0,-.32),1,.0,bool(t),arms=False);light((-3,-4,4),(0,0,.8),2.2,260,'#FFF1DE');light((3.5,-2,1.5),(0,0,.8),2,60,'#CFE0FF');light((1.5,2,3.5),(0,0,1),1,90)
    cam((0,-6,.85),(0,0,.62 if CAST[n][1] not in('ant','horn') else .8),122 if CAST[n][1] not in('ant','horn') else 104);out(f'rendus/av-{n}{t}.png')
