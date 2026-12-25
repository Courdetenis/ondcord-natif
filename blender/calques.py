"""Rend les bonshommes en calques PNG transparents.
usage : python calques.py <dossier_sortie> [taille=512] [echantillons=24] [angles=face,gauche,droite]
Ordre d'empilement : corps -> joues -> visage -> accessoire. Tous les PNG ont le meme cadrage."""
import sys,os;sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
from lib import *
OUT=sys.argv[1];Q=int(sys.argv[2]) if len(sys.argv)>2 else 512;SP=int(sys.argv[3]) if len(sys.argv)>3 else 24
AN={'face':0,'gauche':.5,'droite':-.5}
if len(sys.argv)>4:AN={k:AN[k] for k in sys.argv[4].split(',')}
COL=dict(corail='#FF7A5C',soleil='#FFC23D',ciel='#5AB4F2',menthe='#4FC79A',bonbon='#FF8DB8',creme='#F0E2C4',pomme='#A9D65C',lavande='#A98BE8')
JOUES=dict(peche='#FF9C93',abricot='#FFB38A',rose='#FF6FA5',mauve='#D98AE0',miel='#F2B63C',menthe='#8ED9BC')
YEUX=dict(grands='rond',malin='chat',content='joie',fatigue='dodo')
ACC=dict(casquette='cap',casque='head',feuille='leaf',lunettes='glass',noeud='bow',cornes='horn',bonnet='bonnet');ACCT=dict(oreilles='cat',antennes='ant')
META={}
def scene(col,acc,eye,talk,rz):
    s=reset(Q,Q,SP,'#DCE4F2',.55,alpha=True);s.render.image_settings.color_mode='RGBA'
    e=char('Alexis',(0,0,0),1,rz,talk,True,spec=(col,acc,eye,False))
    light((-3.5,-5,5),(0,0,.8),3,420,'#FFF0DC');light((4.5,-4,3.5),(0,0,.8),3,170,'#D5E2FF');light((1,3.5,5),(0,0,1),2,160,'#FFFFFF')
    c=cam((0,-10.2,2.45),(0,0,.86),150);bpy.context.view_layer.update()
    a=w2c(s,c,Vector((0,0,0)));b=w2c(s,c,Vector((0,0,1)));META.update(ancre=[round(a.x,4),round(1-a.y,4)],unite=round(b.y-a.y,4))
    return list(e.children)
def go(objs,keep,path):
    for o in objs:o.is_holdout=o not in keep
    os.makedirs(os.path.dirname(path),exist_ok=True);out(path)
hx_=lambda h:hexc(h)[:3]
def color(o):
    m=o.data.materials[0];b=next(n for n in m.node_tree.nodes if n.type=='BSDF_PRINCIPLED');return tuple(b.inputs['Base Color'].default_value)[:3]
same=lambda a,b:all(abs(x-y)<1e-4 for x,y in zip(a,b))
def tri(objs,col):
    corps=[o for o in objs if same(color(o),hx_(col))];joues=[o for o in objs if same(color(o),hx_('#FF9C93'))];return corps,joues,[o for o in objs if o not in corps and o not in joues]
for an,rz in AN.items():
    d=f'{OUT}/{an}'
    for n,c in COL.items():
        ob=scene(c,None,'rond',False,rz);co,jo,vi=tri(ob,c)
        for o in jo+vi:o.hide_render=True
        go(co,co,f'{d}/corps-{n}.png')
    for n,e in YEUX.items():
        for t in(0,1):
            ob=scene('#FF7A5C',None,e,bool(t),rz);co,jo,vi=tri(ob,'#FF7A5C')
            for o in jo:o.hide_render=True
            go(co+vi,vi,f'{d}/visage-{n}-{"parle" if t else "ferme"}.png')
    for n,c in JOUES.items():
        ob=scene('#FF7A5C',None,'rond',False,rz);co,jo,vi=tri(ob,'#FF7A5C')
        for o in vi:o.hide_render=True
        for o in jo:
            b=next(x for x in o.data.materials[0].node_tree.nodes if x.type=='BSDF_PRINCIPLED');b.inputs['Base Color'].default_value=hexc(c)
        go(co+jo,jo,f'{d}/joues-{n}.png')
    for n,a in ACC.items():
        ob=scene('#FF7A5C',a,'rond',False,rz);go(ob,[o for o in ob if o.name not in MARK],f'{d}/accessoire-{n}.png')
    for n,a in ACCT.items():
        for cn,c in COL.items():ob=scene(c,a,'rond',False,rz);go(ob,[o for o in ob if o.name not in MARK],f'{d}/accessoire-{n}-{cn}.png')
json.dump(dict(taille=Q,**META),open(f'{OUT}/cadrage.json','w'),indent=1)
