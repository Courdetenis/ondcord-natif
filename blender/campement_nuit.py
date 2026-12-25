import sys;sys.path.insert(0,__import__('os').path.dirname(__import__('os').path.abspath(__file__)));from lib import *
q=float(sys.argv[1]);sp=int(sys.argv[2]);s=reset(int(1720*q),int(1280*q),sp,'#26356B',1.3);random.seed(5)
n=s.world.node_tree;l=n.links;bg=next(x for x in n.nodes if x.type=='BACKGROUND');tc=n.nodes.new('ShaderNodeTexCoord');se=n.nodes.new('ShaderNodeSeparateXYZ');ra=n.nodes.new('ShaderNodeValToRGB')
l.new(tc.outputs['Generated'],se.inputs[0]);l.new(se.outputs[2],ra.inputs[0]);l.new(ra.outputs[0],bg.inputs[0]);E=ra.color_ramp.elements
E[0].position=0;E[0].color=hexc('#5A3E78');E[1].position=.5;E[1].color=hexc('#141C46');m_=E.new(.15);m_.color=hexc('#33306E')
N=70;v=[];f=[]
for j in range(N):
    for i in range(N):
        x=-30+60*i/(N-1);y=-9+50*j/(N-1);d=max(0,math.hypot(x*.8,y)-5.5);v.append((x,y,d*.1*(1+.6*math.sin(x*.4+y*.3))+(random.random()-.5)*.12*(d>0)))
for j in range(N-1):
    for i in range(N-1):k=j*N+i;f.append((k,k+1,k+N+1,k+N))
me=bpy.data.meshes.new('t');me.from_pydata(v,[],f);o=bpy.data.objects.new('t',me);bpy.context.collection.objects.link(o);fin(o,mat('#6FA35A',.95),None,False)
cyl((0,-.9,.0),3.4,.05,mat('#C9A06E',.95),bev=0,v=40)
gs=['#2F7F62','#3F9270','#25695A','#E08A3E','#4BA37B']
def tree(x,y,h):
    z=max(0,math.hypot(x*.8,y)-5.5)*.1;m=mat(random.choice(gs),.9);cyl((x,y,z+.3),.12,1.1,mat('#5A3B2A',.9),bev=0,v=8)
    for k in range(3):cyl((x,y,z+.9+k*h*.27),(.95-.24*k)*h*.42,h*.5,m,r2=.02,bev=0,v=9,rot=(0,0,k))
for x,y,h in((-5.6,3.2,2.6),(-7.5,5,3.2),(5.9,3.6,2.8),(7.6,5.5,3.3),(-3.2,6.5,2.8),(1.2,9,3),(4.2,8,2.6)):tree(x,y,h)
for i in range(45):tree(random.uniform(-26,26),random.uniform(10,34),random.uniform(2.4,3.6))
for x,y,h,c in((-14,40,13,'#C46C93'),(3,40,16,'#D77F94'),(19,40,12,'#B2608F')):
    cyl((x,y,h/2-1),h*.95,h,mat(c,1),r2=.3,bev=0,v=7);cyl((x,y,h-1-h*.125),h*.95*.25+.12,h*.25+.05,mat('#FFF0DE',.9),r2=.35,bev=0,v=7)
# tente
T=mat('#FFC23D',.8);T2=mat('#F0745A',.8);a,b,c_=3.0,3.4,2.1
me=bpy.data.meshes.new('te');x0,y0=3.1,3.1;me.from_pydata([(x0-1.7,y0-1,0),(x0+1.7,y0-1,0),(x0,y0-1,2.5),(x0-1.7,y0+2,0),(x0+1.7,y0+2,0),(x0,y0+2,2.5)],[],[(0,2,5,3),(1,4,5,2)]);o=bpy.data.objects.new('te',me);bpy.context.collection.objects.link(o);so=o.modifiers.new('s','SOLIDIFY');so.thickness=.06;fin(o,T,None,False)
me=bpy.data.meshes.new('t2');me.from_pydata([(x0-1.6,y0-.95,0),(x0-.75,y0-1.05,0),(x0,y0-.97,2.4),(x0+1.6,y0-.95,0),(x0+.75,y0-1.05,0)],[],[(0,1,2),(3,2,4)]);o=bpy.data.objects.new('t2',me);bpy.context.collection.objects.link(o);fin(o,T2,None,False);box((x0,y0+.4,.9),(1.7,.05,1.8),mat('#5A3340',1),0)
# guirlande
pts=[(-6.4+12.8*i/30,2.3,4.0-.55*math.sin(math.pi*((i%10)/10))) for i in range(31)];tube(pts,.015,mat('#3A2A20'))
for i,p in enumerate(pts):
    if i%2:sph((p[0],p[1],p[2]-.1),.085,mat(['#FFD36B','#FF8465','#7FE0B5','#7CC8FF','#FF9CC4'][i//2%5],.4,emit=6))
L=mat('#8A5532',.8,bump=.6);E_=mat('#E8C294',.7)
def log(x,y,w,rz,r=.42,z=.42):
    cyl((x,y,z),r,w,L,rot=(math.pi/2,0,rz+math.pi/2),bev=.05)
    for sx in(-1,1):cyl((x+sx*(w/2+.005)*math.cos(rz),y+sx*(w/2+.005)*math.sin(rz),z),r*.86,.02,E_,rot=(math.pi/2,0,rz+math.pi/2),bev=0)
log(0,.95,4.7,0);log(-2.75,-1.1,1.5,.85);log(2.75,-1.1,1.5,-.85)
for nme,(lo,r,t) in {'Zélie':((-1.4,.8,.8),.05,True),'Alexis':((0,.8,.8),0,True),'Nono':((1.4,.8,.8),-.05,False),'Baptou':((-2.7,-1.15,.8),.7,False),'Marlo':((2.7,-1.15,.8),-.7,False)}.items():char(nme,lo,.92,r,t,True)
# feu
for i in range(4):a=i*1.6;cyl((0,-1.35,.18),.1,1.3,L,rot=(math.pi/2-.12,0,a),bev=.02)
for (dx,r,h,c,e) in((0,.33,.98,'#FF5A1F',.9),(-.2,.19,.62,'#FF7A1F',.95),(.22,.17,.55,'#FF7A1F',.95),(0,.21,.62,'#FFA51F',1.1),(0,.11,.34,'#FFD75A',1.4)):
    o=lathe([(.001,0)]+[(r*math.sin(math.pi*(t/20)**.62)*(1-.25*t/20)+.001,h*t/20) for t in range(1,20)]+[(.001,h)],mat(c,.6,emit=e));o.location=(dx,-1.35-(.4-r)*.8,.22)
for i in range(11):a=i*.571;sph((.72*math.cos(a),-1.35+.72*math.sin(a),.08),(.2,.17,.14),mat('#B9B2AA',.9))
pl=bpy.data.lights.new('p','POINT');pl.energy=620;pl.color=(1,.5,.2);pl.shadow_soft_size=.3;po=bpy.data.objects.new('p',pl);bpy.context.collection.objects.link(po);po.location=(0,-1.9,1.0)
box((-1.25,-2.35,.2),(.5,.35,.3),mat('#4FA3E0',.4),.06);box((-1.25,-2.35,.37),(.52,.37,.08),mat('#F4EFE6',.4),.03)
for i in range(70):sph((random.uniform(-30,30),44,random.uniform(9,30)),random.choice([.06,.09,.13]),mat('#FFF3D0',.5,emit=6))
light((-4,-6,6),(0,0,.8),4,430,'#C9D4FF');light((6,3,5),(0,0,1),3,300,'#7E8BE0')
c=cam((0,-9.6,3.55),(0,.15,1.52),44);bpy.context.view_layer.update()
J={}
for k in('Zélie','Alexis','Nono','Baptou','Marlo'):v=w2c(s,c,bpy.data.objects[k].matrix_world@Vector((0,0,1.9)));J[k]=(v.x,1-v.y)
json.dump(J,open('/dev/null','w'));out('rendus/campement-nuit.png')
