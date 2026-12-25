import bpy,math,sys,json,random
from mathutils import Vector
from bpy_extras.object_utils import world_to_camera_view as w2c
def hexc(h):
    h=h.lstrip('#');f=lambda c:c/12.92 if c<=.04045 else((c+.055)/1.055)**2.4
    return tuple(f(int(h[i:i+2],16)/255) for i in(0,2,4))+(1,)
M={};MARK=[]
def mat(h,rough=.55,coat=0,emit=0,sss=0,metal=0,wood=False,bump=0):
    k=(h,rough,coat,emit,sss,metal,wood,bump)
    if k in M:return M[k]
    m=bpy.data.materials.new('m');m.use_nodes=True;n=m.node_tree.nodes;l=m.node_tree.links
    b=next(x for x in n if x.type=='BSDF_PRINCIPLED')
    b.inputs['Base Color'].default_value=hexc(h);b.inputs['Roughness'].default_value=rough;b.inputs['Metallic'].default_value=metal
    b.inputs['Coat Weight'].default_value=coat
    if sss:b.inputs['Subsurface Weight'].default_value=sss;b.inputs['Subsurface Radius'].default_value=(.3,.15,.1);b.inputs['Subsurface Scale'].default_value=.12
    if emit:b.inputs['Emission Color'].default_value=hexc(h);b.inputs['Emission Strength'].default_value=emit
    if bump or wood:
        t=n.new('ShaderNodeTexNoise');c=n.new('ShaderNodeTexCoord');mp=n.new('ShaderNodeMapping')
        l.new(c.outputs['Object'],mp.inputs['Vector']);l.new(mp.outputs['Vector'],t.inputs['Vector'])
        t.inputs['Scale'].default_value=6 if wood else 60;t.inputs['Detail'].default_value=5
        if wood:
            mp.inputs['Scale'].default_value=(.5,5,5);r=n.new('ShaderNodeValToRGB');c0=hexc(h)
            r.color_ramp.elements[0].position=.3;r.color_ramp.elements[1].position=.75
            r.color_ramp.elements[0].color=tuple(x*.6 for x in c0[:3])+(1,);r.color_ramp.elements[1].color=c0
            l.new(t.outputs[0],r.inputs[0]);l.new(r.outputs[0],b.inputs['Base Color'])
        else:
            bp=n.new('ShaderNodeBump');bp.inputs['Strength'].default_value=bump;bp.inputs['Distance'].default_value=.02
            l.new(t.outputs[0],bp.inputs['Height']);l.new(bp.outputs[0],b.inputs['Normal'])
    M[k]=m;return m
def fin(o,m,par=None,smooth=True):
    if m:o.data.materials.append(m)
    if smooth and o.type=='MESH':
        for p in o.data.polygons:p.use_smooth=True
    if par:o.parent=par
    return o
def sph(loc,s,m,par=None,rot=(0,0,0)):
    bpy.ops.mesh.primitive_uv_sphere_add(segments=48,ring_count=24,location=loc,rotation=rot);o=bpy.context.object
    o.scale=s if hasattr(s,'__len__') else(s,)*3;return fin(o,m,par)
def box(loc,s,m,bev=.05,par=None,rot=(0,0,0),seg=6):
    bpy.ops.mesh.primitive_cube_add(size=1,location=loc,rotation=rot);o=bpy.context.object;o.scale=s
    bpy.context.view_layer.update();bpy.ops.object.transform_apply(location=False,rotation=False,scale=True)
    if bev:
        b=o.modifiers.new('b','BEVEL');b.width=bev;b.segments=seg;b.limit_method='NONE'
        o.modifiers.new('w','WEIGHTED_NORMAL')
    return fin(o,m,par)
def cyl(loc,r,h,m,par=None,rot=(0,0,0),r2=None,bev=.01,v=64):
    bpy.ops.mesh.primitive_cone_add(vertices=v,radius1=r,radius2=r if r2 is None else r2,depth=h,location=loc,rotation=rot);o=bpy.context.object
    if bev:
        b=o.modifiers.new('b','BEVEL');b.width=bev;b.segments=4;b.angle_limit=.8
        o.modifiers.new('w','WEIGHTED_NORMAL')
    return fin(o,m,par)
def tube(pts,r,m,par=None,cyc=False):
    c=bpy.data.curves.new('c','CURVE');c.dimensions='3D';c.bevel_depth=r;c.bevel_resolution=6;c.use_fill_caps=True
    s=c.splines.new('NURBS' if len(pts)>3 else 'POLY');s.points.add(len(pts)-1);s.use_cyclic_u=cyc
    if len(pts)>3:s.order_u=4;s.use_endpoint_u=not cyc
    for p,q in zip(s.points,pts):p.co=(*q,1)
    o=bpy.data.objects.new('c',c);bpy.context.collection.objects.link(o);c.materials.append(m)
    if par:o.parent=par
    return o
def lathe(prof,m,par=None,n=64):
    v=[];f=[]
    for r,z in prof:
        for i in range(n):a=2*math.pi*i/n;v.append((r*math.cos(a),r*math.sin(a),z))
    for j in range(len(prof)-1):
        for i in range(n):f.append((j*n+i,j*n+(i+1)%n,(j+1)*n+(i+1)%n,(j+1)*n+i))
    me=bpy.data.meshes.new('l');me.from_pydata(v,[],f);o=bpy.data.objects.new('l',me);bpy.context.collection.objects.link(o)
    return fin(o,m,par)
INK='#17161A'
CAST={'Alexis':('#FF7A5C','cap'),'Nono':('#5AB4F2','ant'),'Zélie':('#FFC23D','cat'),'Baptou':('#4FC79A','head'),'Kiwi':('#FF8DB8','leaf'),'Marlo':('#F0E2C4','glass'),'Inès':('#A9D65C','bow'),'Tim':('#E05252','horn')}
def R(z): # body radius, z 0..1.5
    t=z/1.5
    if t<=.12:return .56*math.sqrt(max(0,1-((.12-t)/.12)**2))*.2+.45*math.sin(math.pi/2*t/.12)
    if t<.55:return .56+.0*(t)
    return .56*math.sqrt(max(0,1-((t-.55)/.45)**2))
def char(name,loc=(0,0,0),s=1,rz=0,talk=False,sit=False,arms=True,look=0,spec=None):
    h,k,ey,hi=(tuple(spec or CAST[name])+('rond',False))[:4] if len(tuple(spec or CAST[name]))<4 else spec;e=bpy.data.objects.new(name,None);bpy.context.collection.objects.link(e)
    e.location=loc;e.scale=(s,)*3;e.rotation_euler=(0,0,rz)
    B=mat(h,.5,sss=.25,bump=.12);D=mat(INK,.12,coat=1);W=mat('#FFF8EC',.4)
    n=60;lathe([(max(R(1.5*i/n),.0005),1.5*i/n) for i in range(n+1)],B,e)
    def surf(x,z,out=0):
        r=R(z);y=-math.sqrt(max(r*r-x*x,0));return (x+look*.0,y-out,z)
    for sx in(-1,1):
        x,y,z=surf(sx*.17+look,.93)
        if (ey=='joie' or (spec is None and k=='leaf')):
            tube([(x+dx,surf(x+dx,.93+dz)[1]-.01,.93+dz) for dx,dz in((-.075,-.02),(-.045,.035),(0,.055),(.045,.035),(.075,-.02))],.018,D,e)
        elif ey=='dodo':tube([(x+dx,surf(x+dx,.93+dz)[1]-.022,.93+dz) for dx,dz in((-.075,.02),(-.045,-.03),(0,-.045),(.045,-.03),(.075,.02))],.018,D,e)
        elif ey=='chat':
            sph((x,y+.012,z),(.092,.05,.07),mat('#F2C14B',.2,coat=1),e);sph((x,y-.026,z),(.036,.022,.062),D,e);sph((x-.018,y-.046,z+.026),(.014,.008,.016),mat('#FFFFFF',.2,emit=.6),e)
        else:
            sph((x,y+.012,z),(.062,.042,.078),D,e);sph((x-.02,y-.028,z+.03),(.017,.01,.02),mat('#FFFFFF',.2,emit=.6),e)
        x,y,z=surf(sx*.31+look,.78);sph((x,y+.018,z),(.07,.035,.045),mat('#FF9C93' if k!='horn' else '#FFB3A0',.6),e,rot=(0,0,sx*.6))
        if arms:
            a=[(sx*.52,-.05,.68),(sx*.66,-.16,.55),(sx*.62,-.36,.45),(sx*.45,-.5,.46)] if sit else ([(sx*.5,0,.68),(sx*.7,-.05,.74),(sx*.8,-.1,.9),(sx*.82,-.12,1.02)] if hi and sx>0 else [(sx*.52,0,.7),(sx*.68,-.04,.55),(sx*.74,-.1,.4)])
            tube(a+([a[-1]] if len(a)<4 else []),.1,B,e);sph(a[-1],.1,B,e)
        if arms and not sit:sph((sx*.25,-.2,.04),(.19,.27,.1),B,e)
        if sit:
            tube([(sx*.24,-.35,.14),(sx*.26,-.6,.13),(sx*.27,-.8,.09),(sx*.27,-.86,.0)],.13,B,e);sph((sx*.27,-.9,-.03),(.14,.19,.11),B,e)
    if talk:
        x,y,z=surf(look,.73);sph((x,y+.02,z),(.088,.05,.078),mat('#5A1620',.5),e);sph((x,y-.008,z-.034),(.05,.035,.03),mat('#FF6E70',.4),e)
    else:tube([(dx+look,surf(dx+look,.76+dz)[1]-.004,.76+dz) for dx,dz in((-.085,.015),(-.05,-.028),(0,-.045),(.05,-.028),(.085,.015))],.016,D,e)
    MARK[:]=[o.name for o in bpy.data.objects]
    if k=='cap':
        C=mat('#2C4A6B',.75,bump=.3);p=[(.575*math.cos(a),1.13+.43*math.sin(a)) for a in[math.pi/2*i/16 for i in range(17)]]
        lathe([(max(r,.001),z) for r,z in p],C,e);b=sph((.0,-.6,1.17),(.38,.32,.04),C,e,rot=(-.1,0,0));sph((0,0,1.565),(.06,.06,.03),mat('#FFC23D',.6),e)
    if k=='ant':
        for sx in(-1,1):tube([(sx*.18,0,1.42),(sx*.2,0,1.58),(sx*.26,-.02,1.7),(sx*.34,-.04,1.78)],.032,B,e);sph((sx*.35,-.04,1.8),.095,mat('#FFF1C9',.3,coat=.6),e)
    if k in('cat',):
        for sx in(-1,1):
            cyl((sx*.31,0,1.4),.2,.38,B,e,rot=(0,sx*.38,0),r2=.03,bev=.03);cyl((sx*.315,-.07,1.385),.12,.27,mat('#FF9FA8',.6),e,rot=(.1,sx*.38,0),r2=.02,bev=.02)
            for dz in(0,.07):tube([(sx*.36,surf(sx*.36,.82)[1]-.02,.83+dz*.8),(sx*.52,-.42,.84+dz*1.4)],.008,mat('#6B4A12',.6),e)
        x,y,z=surf(0,.83);sph((x,y,z),(.035,.02,.025),mat('#D8605F',.3),e)
    if k=='head':
        H=mat('#F4EFE6',.35,coat=.5);tube([(.6*math.cos(a),0,.98+.66*math.sin(a)) for a in[math.pi*i/14 for i in range(15)]],.05,H,e)
        for sx in(-1,1):cyl((sx*.59,-.02,.96),.2,.16,H,e,rot=(0,math.pi/2,0),bev=.05);cyl((sx*.67,-.02,.96),.12,.03,mat('#FF7A5C',.4),e,rot=(0,math.pi/2,0))
    if k=='leaf':
        tube([(0,0,1.46),(.0,0,1.56),(.03,0,1.63),(.05,0,1.68)],.028,mat('#6B4B2E',.7),e);sph((.2,-.02,1.66),(.2,.1,.035),mat('#6FBF4B',.5),e,rot=(.2,-.35,.2))
    if k=='glass':
        G=mat('#2B2523',.25,coat=.8);hair=spec is None
        for sx in(-1,1):
            c=surf(sx*.19,.93);tube([(c[0]+.135*math.cos(a),c[1]-.05+abs(sx*.19+.135*math.cos(a))*.18,.93+.135*math.sin(a)) for a in[2*math.pi*i/20 for i in range(20)]],.02,G,e,cyc=True)
        tube([(-.06,-.6,.94),(.06,-.6,.94)],.018,G,e)
        for i,(x,y) in enumerate(() if not hair else ((-.2,0),(-.07,-.1),(.08,-.06),(.2,.02),(0,.1))):sph((x,y,1.45),(.15,.15,.15),mat('#5B3A26',.8,bump=.6),e)
    if k=='bow':
        for sx in(-1,1):sph((.22+sx*.13,-.12,1.44),(.13,.06,.1),mat('#F25F7C',.45),e,rot=(0,sx*.3-.25,0))
        sph((.22,-.15,1.44),.05,mat('#C9405C',.4),e)
    if k=='bonnet':
        C=mat('#7A5BB0',.85,bump=.6);p=[(.58*math.cos(a),1.1+.5*math.sin(a)) for a in[math.pi/2*i/16 for i in range(17)]]
        lathe([(max(r_,.001),z) for r_,z in p],C,e);tube([(.575*math.cos(a),.575*math.sin(a),1.12) for a in[2*math.pi*i/24 for i in range(24)]],.075,mat('#F4EFE6',.9,bump=.8),e,cyc=True);sph((0,0,1.68),(.15,.15,.15),mat('#F4EFE6',.95,bump=1),e)
    if k=='horn':
        for sx in(-1,1):tube([(sx*.28,0,1.32),(sx*.4,0,1.45),(sx*.44,0,1.58),(sx*.38,0,1.7)],.06,W,e);sph((sx*.375,0,1.71),.06,W,e)
    return e
def light(loc,to,size,power,col='#FFFFFF'):
    d=bpy.data.lights.new('a','AREA');d.size=size;d.energy=power;d.color=hexc(col)[:3];o=bpy.data.objects.new('a',d);bpy.context.collection.objects.link(o)
    o.location=loc;o.rotation_euler=(Vector(to)-Vector(loc)).to_track_quat('-Z','Y').to_euler();return o
def cam(loc,to,lens):
    c=bpy.data.cameras.new('c');c.lens=lens;o=bpy.data.objects.new('c',c);bpy.context.collection.objects.link(o);o.location=loc
    o.rotation_euler=(Vector(to)-Vector(loc)).to_track_quat('-Z','Y').to_euler();bpy.context.scene.camera=o;return o
def reset(w,h,sp,bg='#202020',bgs=.4,alpha=False):
    bpy.ops.wm.read_factory_settings(use_empty=True);M.clear();s=bpy.context.scene;s.render.engine='CYCLES';s.cycles.device='CPU';s.cycles.samples=sp
    s.cycles.use_denoising=True;s.cycles.use_adaptive_sampling=True;s.cycles.adaptive_threshold=.03;s.cycles.max_bounces=5
    s.render.resolution_x=w;s.render.resolution_y=h;s.render.film_transparent=alpha;s.view_settings.view_transform='AgX'
    try:s.view_settings.look='AgX - Medium High Contrast'
    except Exception as e:print(e)
    W=bpy.data.worlds.new('w');s.world=W;W.use_nodes=True;b=W.node_tree.nodes.get('Background') or W.node_tree.nodes.new('ShaderNodeBackground')
    b.inputs[0].default_value=hexc(bg);b.inputs[1].default_value=bgs;return s
def out(p):
    s=bpy.context.scene;s.render.filepath=p;s.render.image_settings.file_format='PNG';bpy.ops.render.render(write_still=True)
