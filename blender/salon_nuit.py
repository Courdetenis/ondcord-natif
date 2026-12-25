import sys;sys.path.insert(0,__import__('os').path.dirname(__import__('os').path.abspath(__file__)));from lib import *
q=float(sys.argv[1]);sp=int(sys.argv[2])
s=reset(int(1720*q),int(1280*q),sp,'#6E7C90',.4)
wall=mat('#3B6E66',.9,bump=.15)
box((0,2.3,2.5),(14,.2,8),wall,0);box((-6,0,2.5),(.2,8,8),wall,0)
box((0,0,-.1),(14,9,.2),mat('#9A6238',.45,wood=True),0)
box((0,2.17,.12),(14,.06,.24),mat('#E9DDC8',.6),.02)
cyl((0,-1.15,.015),2.75,.04,mat('#E9D9B8',.95,bump=1));cyl((0,-1.15,.03),2.35,.03,mat('#D98B5F',.95,bump=1));cyl((0,-1.15,.04),1.95,.03,mat('#E9D9B8',.95,bump=1))
S=mat('#D9573F',.85,bump=.5);S2=mat('#E46A4F',.85,bump=.5)
box((0,1.0,.42),(4.7,1.5,.42),S,.14);box((0,1.65,1.05),(4.7,.5,1.5),S,.22)
for x in(-1,1):box((x*2.45,.95,.68),(.5,1.6,1.0),S,.2)
for x in(-1.45,0,1.45):box((x,.82,.72),(1.42,1.3,.34),S2,.13);
for x in(-1.45,0,1.45):box((x,1.42,1.32),(1.38,.32,1.0),S2,.15,rot=(-.14,0,0))
for x in(-2.4,2.4):
    for y in(.45,1.5):cyl((x,y,.1),.05,.2,mat('#5B3821',.5))
box((2.05,.9,1.12),(.62,.2,.6),mat('#F2C14B',.9,bump=.7),.1,rot=(-.25,.25,-.3))
pos={'Zélie':((-1.4,.78,.88),.05,True,.02),'Alexis':((0,.8,.88),0,False,0),'Nono':((1.25,.78,.88),-.08,True,-.02)}
for n,(l,r,t,k) in pos.items():char(n,l,.92,r,t,True,look=k)
P=mat('#3E7CA6',.9,bump=.6);cyl((-2.55,-1.35,.24),.62,.46,P,bev=.16);cyl((2.6,-1.3,.24),.62,.46,mat('#E0A63A',.9,bump=.6),bev=.16)
char('Baptou',(-2.55,-1.3,.46),.92,.55,False,True,look=.03);char('Kiwi',(2.6,-1.25,.46),.92,-.55,False,True,look=-.03)
# table
W=mat('#7A4A2A',.4,wood=True);cyl((0,-1.35,.5),.88,.09,W,bev=.03)
for a in(.6,2.7,4.7):tube([(.45*math.cos(a),-1.35+.45*math.sin(a),.47),(.66*math.cos(a),-1.35+.66*math.sin(a),.03)],.04,W)
lathe([(.02,.56),(.18,.56),(.3,.7),(.34,.8),(.32,.8),(.27,.7),(.15,.6),(.01,.6)],mat('#F4EFE6',.25,coat=.8)).location=(-.35,-1.2,0)
random.seed(4)
for i in range(46):
    a=random.random()*6.28;r=random.random()**.5*.26;sph((-.35+r*math.cos(a),-1.2+r*math.sin(a),.78+random.random()*.1*(1.3-r*3)),random.uniform(.045,.065),mat(random.choice(['#FFF0C4','#F9DD93','#FFF7DF']),.8))
for x,y,c in((.25,-1.75,'#4FC79A'),(.55,-1.2,'#5AB4F2')):
    lathe([(.001,.55),(.09,.55),(.1,.57),(.1,.76),(.085,.76),(.085,.6),(.001,.6)],mat(c,.3,coat=.7)).location=(x,y,0);tube([(x+.09,y,.7),(x+.17,y,.7),(x+.17,y,.62),(x+.09,y,.61)],.016,mat(c,.3,coat=.7))
g=mat('#2A2A30',.4,coat=.3);box((0,-1.68,.6),(.34,.18,.08),g,.04)
for x in(-1,1):sph((x*.17,-1.72,.59),(.09,.13,.055),g);cyl((x*.08,-1.7,.66),.03,.04,mat('#F2C14B' if x>0 else '#5AB4F2',.4),bev=0)
# lamp
B=mat('#C99A4B',.25,metal=1);cyl((-3.65,1.2,.04),.34,.06,B,bev=.02);tube([(-3.65,1.2,.05),(-3.65,1.2,1.5),(-3.65,1.2,2.4),(-3.65,1.2,3.0)],.025,B)
o=cyl((-3.65,1.2,3.1),.52,.66,mat('#FFDFA6',.9,emit=2.2),r2=.34,bev=0)
pl=bpy.data.lights.new('p','POINT');pl.energy=190;pl.color=(1,.62,.3);pl.shadow_soft_size=.3;po=bpy.data.objects.new('p',pl);bpy.context.collection.objects.link(po);po.location=(-3.3,.7,2.65)
# hifi
w=mat('#6E4226',.4,wood=True);box((3.85,1.45,.45),(1.5,.7,.9),w,.03)
box((3.85,1.4,1.02),(.9,.5,.22),mat('#D8D2C6',.3,metal=.6),.03)
for i in range(4):cyl((3.55+i*.2,1.13,1.02),.05,.05,mat('#2A2A30',.3),rot=(math.pi/2,0,0),bev=.01)
for x in(3.3,4.4):
    box((x,1.4,1.32 if x>4 else 1.32),(.34,.4,.62) if 0 else(.4,.42,.84),mat('#3A2A20',.4),.04)
    cyl((x,1.18,1.18),.15,.03,mat('#1E1D20',.7),rot=(math.pi/2,0,0),bev=.01);sph((x,1.17,1.18),(.06,.03,.06),mat('#F2C14B',.4));cyl((x,1.18,1.52),.08,.03,mat('#1E1D20',.6),rot=(math.pi/2,0,0),bev=.01)
# plant
cyl((4.3,.1,.28),.3,.56,mat('#E9DDC8',.6),r2=.38,bev=.03)
for i in range(15):
    a=i*2.4;h=1.0+.55*(i%4)/3;r=.35+.3*((i*7)%5)/5;x,y=4.3,.1;e=(x+r*math.cos(a),y+r*math.sin(a),h+.35)
    tube([(x,y,.5),(x+.1*math.cos(a),y+.1*math.sin(a),h*.75),(x+r*.6*math.cos(a),y+r*.6*math.sin(a),h+.2),e],.014,mat('#4C7A3A',.6))
    sph(e,(.27,.13,.025),mat(['#4F8F4A','#3F7A45','#6BA653'][i%3],.45,coat=.2),rot=(.2*math.sin(i),.35,a))
# frame + window
box((0,2.16,3.0),(1.7,.07,1.05),mat('#7A4A2A',.4,wood=True),.02);box((0,2.12,3.0),(1.54,.04,.89),mat('#F3E7CE',.8),0)
tube([(-.6+1.2*i/40,2.08,3.0+.27*math.sin(i*.62)*math.sin(math.pi*i/40)) for i in range(41)],.032,mat('#D9573F',.6))
box((2.55,2.17,3.0),(1.5,.06,1.6),mat('#E9DDC8',.6),.02);box((2.55,2.13,3.0),(1.32,.04,1.42),mat('#4B6FA8',.3,emit=.9),0)
box((2.55,2.09,3.0),(.05,.05,1.42),mat('#E9DDC8',.6),0);box((2.55,2.09,3.0),(1.32,.05,.05),mat('#E9DDC8',.6),0);sph((2.95,2.1,3.4),(.13,.015,.13),mat('#FFF6D8',.5,emit=4))
# books
box((-1.95,2.02,2.72),(1.3,.3,.05),w,.01)
x=-2.5
for h,c in((.42,'#D9573F'),(.36,'#F2C14B'),(.46,'#3E7CA6'),(.38,'#E9DDC8'),(.44,'#4FC79A')):box((x,2.0,2.75+h/2),(.09,.22,h),mat(c,.7),.01);x+=.105
sph((-1.55,2.0,2.88),(.13,.13,.14),mat('#FF8DB8',.3,coat=.6))
light((-3.5,-5,5.5),(0,0,.8),3.5,470,'#FFE3BF');light((4.5,-4.5,4),(0,0,1),3,210,'#B9D2FF');light((3.2,.6,4.8),(.5,0,.5),1.5,60,'#9DBEFF')
c=cam((0,-9.6,3.55),(0,.15,1.52),44);bpy.context.view_layer.update()
J={}
for n in('Zélie','Alexis','Nono','Baptou','Kiwi'):
    o=bpy.data.objects[n];v=w2c(s,c,o.matrix_world@Vector((0,0,1.9)));J[n]=(v.x,1-v.y)
json.dump(J,open('rendus/salon-nuit.json','w'));out('rendus/salon-nuit.png')
