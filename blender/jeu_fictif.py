import sys;sys.path.insert(0,__import__('os').path.dirname(__import__('os').path.abspath(__file__)));from lib import *
q=float(sys.argv[1]);sp=int(sys.argv[2]);s=reset(int(1920*q),int(1080*q),sp,'#9FB9D8',.95);random.seed(7)
def road(y):return 1.5*math.sin(y*.09)+.00*y
N=90;v=[];f=[]
def H(x,y):
    d=abs(x-road(y));return max(0,d-3.0)*.16*(1+.7*math.sin(x*.35+y*.21))+max(0,d-9)*.32*(1+.5*math.sin(x*.17-y*.13)) + (random.random()-.5)*.22*(d>3.4)
for j in range(N):
    for i in range(N):x=-45+90*i/(N-1);y=-12+90*j/(N-1);v.append((x,y,H(x,y)-.06))
for j in range(N-1):
    for i in range(N-1):k=j*N+i;f.append((k,k+1,k+N+1,k+N))
me=bpy.data.meshes.new('t');me.from_pydata(v,[],f);o=bpy.data.objects.new('t',me);bpy.context.collection.objects.link(o);fin(o,mat('#8FB25A',.95),None,False)
def strip(a,b,z,m,seg=None):
    v=[];f=[];ys=[-12+i*.5 for i in range(170)]
    for y in ys:v+= [(road(y)+a,y,z),(road(y)+b,y,z)]
    for i in range(len(ys)-1):
        if seg and i%seg>=seg/2:continue
        f.append((2*i,2*i+1,2*i+3,2*i+2))
    me=bpy.data.meshes.new('r');me.from_pydata(v,[],f);o=bpy.data.objects.new('r',me);bpy.context.collection.objects.link(o);fin(o,m,None,False)
strip(-3.2,3.2,.03,mat('#C89B6A',.95));strip(-2.5,2.5,.05,mat('#4B4650',.8));strip(-.07,.07,.06,mat('#F7E7C2',.7),8)
for a in(-2.35,2.25):strip(a,a+.1,.06,mat('#F7E7C2',.7))
gs=['#3F7350','#54875A','#2F5F4C','#C77B3E','#D99A45']
for i in range(150):
    y=random.uniform(-2,70);x=road(y)+random.choice((-1,1))*random.uniform(4.6,26)
    if y<4 and abs(x)<7:continue
    d=abs(x-road(y));z=max(0,d-3)*.16+max(0,d-9)*.3;h=random.uniform(1.3,2.8);m=mat(random.choice(gs),.9)
    cyl((x,y,z+.3),.12,1.1,mat('#5A3B2A',.9),bev=0,v=8)
    for k in range(3):cyl((x,y,z+.9+k*h*.27),(.95-.24*k)*h*.42,h*.5,m,r2=.02,bev=0,v=9,rot=(0,0,k))
for i in range(26):
    y=random.uniform(0,40);x=road(y)+random.choice((-1,1))*random.uniform(3.5,5);r=random.uniform(.15,.45);bpy.ops.mesh.primitive_ico_sphere_add(subdivisions=1,radius=r,location=(x,y,.1));fin(bpy.context.object,mat('#B9A08E',.95),None,False)
for x,y,h,c in((-34,78,19,'#B8697A'),(-10,86,25,'#C97B80'),(17,84,21,'#B8697A'),(38,76,17,'#A65F78')):
    o=cyl((x,y,h/2-2),h*.95,h,mat(c,1),r2=.3,bev=0,v=7);o2=cyl((x,y,h-2-h*.125),h*.95*.25+.075,h*.25,mat('#FFF0DE',.9),r2=.35,bev=0,v=7);o2.scale=(1.04,1.04,1.02)
e=bpy.data.objects.new('car',None);bpy.context.collection.objects.link(e);R_=mat('#28B78D',.25,coat=1);G=mat('#22313A',.08,coat=1);K=mat('#1C1B1F',.7);W=mat('#FFF4DF',.35,coat=.6)
box((0,0,.62),(1.75,3.5,.52),R_,.17,e);box((0,-.15,1.1),(1.46,1.85,.6),G,.2,e);box((0,-.15,1.38),(1.42,1.55,.12),W,.055,e)
for sx in(-1,1):
    for y in(-1.1,1.1):cyl((sx*.82,y,.38),.39,.3,K,e,rot=(0,math.pi/2,0),bev=.06);cyl((sx*.975,y,.38),.21,.03,W,e,rot=(0,math.pi/2,0))
    box((sx*.62,-1.76,.72),(.36,.06,.16),mat('#FF3B30',.3,emit=3.5),.03,e);box((sx*.89,0,.66),(.02,2.0,.22),W,.005,e);box((sx*.55,-1.68,1.27),(.07,.1,.3),K,.02,e)
    pl=bpy.data.lights.new('h','SPOT');pl.energy=900;pl.spot_size=.8;pl.color=(1,.85,.6);po=bpy.data.objects.new('h',pl);bpy.context.collection.objects.link(po);po.parent=e;po.location=(sx*.6,1.85,.75);po.rotation_euler=(math.pi/2-.12,0,0)
box((0,-1.72,1.44),(1.62,.36,.06),R_,.025,e);box((0,-1.77,.5),(1.3,.05,.18),K,.02,e);box((0,-1.785,.72),(.5,.03,.16),W,.01,e);cyl((.45,-1.8,.33),.06,.12,mat('#999999',.2,metal=1),e,rot=(math.pi/2,0,0),bev=0)
e.location=(.7,1.2,.06);e.rotation_euler=(0,0,.24)
e2=box((road(17)-1,17,.75),(1.6,3,.6),mat('#F2C14B',.3,coat=1),.15,rot=(0,0,-.05));box((road(17)-1,17,1.2),(1.3,1.6,.5),G,.15)
for sx in(-1,1):box((road(17)-1+sx*.55,15.5,.8),(.3,.06,.14),mat('#FF3B30',.3,emit=4),.02)
D=mat('#D9B28A',1)
for i in range(26):
    t=random.random();sx=random.choice((-1,1));r=.08+.2*t;sph((.7+.42*0+sx*.75+random.uniform(-.3,.3)*(1+t)+.3*t,-.6-2.6*t,.12+.3*random.random()*(1+t)),r*random.uniform(.5,.9),D)
sd=bpy.data.lights.new('s','SUN');sd.energy=5;sd.angle=.05;sd.color=(1,.78,.55);so=bpy.data.objects.new('s',sd);bpy.context.collection.objects.link(so);so.rotation_euler=(math.radians(62),0,math.radians(118))
n=bpy.context.scene.world.node_tree;l=n.links;bg=next(x for x in n.nodes if x.type=='BACKGROUND');tc=n.nodes.new('ShaderNodeTexCoord');sp_=n.nodes.new('ShaderNodeSeparateXYZ');ra=n.nodes.new('ShaderNodeValToRGB');l.new(tc.outputs['Generated'],sp_.inputs[0]);l.new(sp_.outputs[2],ra.inputs[0]);l.new(ra.outputs[0],bg.inputs[0]);E_=ra.color_ramp.elements;E_[0].position=0;E_[0].color=hexc('#FFD9A8');E_[1].position=.42;E_[1].color=hexc('#5C9BD6');m_=E_.new(.16);m_.color=hexc('#F6B7A8')
cam((-1.1,-8.2,3.3),(.5,6,1.35),30);out('rendus/rally.png')
