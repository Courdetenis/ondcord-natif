import sys;sys.path.insert(0,__import__('os').path.dirname(__import__('os').path.abspath(__file__)));from lib import *
q=int(sys.argv[1]);sp=int(sys.argv[2])
def couch():
    S=mat('#E2583F',.85,bump=.4);S2=mat('#F0745A',.85,bump=.4)
    box((0,.1,.35),(2.2,1.1,.4),S,.13);box((0,.55,.8),(2.2,.4,1.1),S,.18)
    for x in(-1,1):box((x*1.05,.05,.52),(.38,1.2,.75),S,.17);box((x*.43,-.05,.62),(.84,.95,.26),S2,.11);cyl((x*.9,-.35,.08),.05,.2,mat('#5B3821'))
def fire():
    for i in range(3):a=i*2.1;cyl((0,0,.2),.13,1.7,mat('#7A4A2A',.8),rot=(math.pi/2-.1,0,a),bev=.03)
    for r,h,c,e in((.5,1.5,'#FF6A2B',1.2),(.33,1.05,'#FFB02E',1.8),(.18,.65,'#FFE79A',2.5)):
        o=lathe([(.001,0)]+[(r*math.sin(math.pi*(t/20)**.62)*(1-.25*t/20)+.001,h*t/20) for t in range(1,20)]+[(.001,h)],mat(c,.6,emit=e));o.location=(0,-.33+r*.0-(.5-r)*.9,.28)
    for i in range(9):a=i*.698;sph((.95*math.cos(a),.95*math.sin(a),.1),(.24,.2,.17),mat('#A9A5A0',.9))
def clap():
    K=mat('#25252B',.5);W=mat('#F6F1E6',.5);box((0,0,.65),(1.9,.16,1.15),K,.05);
    for i in range(5):
        for z,ro in((1.35,0),(1.6,.0)):box((-.76+i*.38,-.01,z),(.38,.17,.2),W if(i+(z>1.5))%2 else K,.012)
    box((0,-.09,.62),(1.5,.02,.05),W,.0);box((-.2,-.09,.35),(1.1,.02,.05),W,0);sph((.62,-.1,.95),(.12,.03,.12),mat('#5AB4F2',.4))
def cheese():
    C=mat('#FFC637',.45,sss=.2);v=[(-1,-.6,.1),(1,-.75,.1),(.9,.8,.1),(-1,-.6,.95),(1,-.75,.95),(.9,.8,.95)];f=[(0,2,1),(3,4,5),(0,1,4,3),(1,2,5,4),(2,0,3,5)]
    me=bpy.data.meshes.new('c');me.from_pydata(v,[],f);o=bpy.data.objects.new('c',me);bpy.context.collection.objects.link(o);b=o.modifiers.new('b','BEVEL');b.width=.07;b.segments=5;fin(o,C)
    for p,r in(((.55,-.72,.55),.2),((0,-.67,.35),.13),((.05,-.68,.75),.09),((-.45,-.64,.5),.11),((.8,-.74,.25),.08)):sph(p,(r,.045,r),mat('#D98F14',.6))
for n,fn,bg in(('couch',couch,'#F2D3B8'),('fire',fire,'#2F5D57'),('clap',clap,'#B9D9EE'),('cheese',cheese,'#F28C6B')):
    s=reset(q,q,sp,'#FFFFFF',.35);b=mat(bg,.9);box((0,3,1),(14,.1,14),b,0);box((0,0,-.05),(14,8,.1),b,0);fn()
    light((-3,-4,4.5),(0,0,.6),2,300,'#FFF1DE');light((3.5,-2,1.5),(0,0,.6),2,60,'#CFE0FF');cam((-1.6,-6,2.7),(0,0,.72),82);out(f'rendus/obj-{n}.png')
