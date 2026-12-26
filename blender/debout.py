"""Calques du bonhomme debout (grand aperçu) et de face sans bras (vignettes, profil).

usage : nice python debout.py <assets> [echelle=0.9] [echantillons=32] [filtre]
Mêmes scènes que accueil_et_createur.py (bigA et vignettes), découpées en calques :
ce qui n'est pas gardé est « holdout », donc la lumière reste celle de la scène entière.
Le filtre ne rend que les fichiers dont le chemin le contient (essais).
"""
import os,sys;sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)))
from lib import *
import numpy as np
from PIL import Image
OUT=os.path.abspath(sys.argv[1]);q=float(sys.argv[2]) if len(sys.argv)>2 else .9;SP=int(sys.argv[3]) if len(sys.argv)>3 else 32
FILTRE=sys.argv[4] if len(sys.argv)>4 else ''
TMP=os.environ.get('TMPDIR','/tmp')
CORPS=dict(corail='#FF7A5C',soleil='#FFC23D',ciel='#5AB4F2',menthe='#4FC79A',bonbon='#FF8DB8',creme='#F0E2C4',pomme='#A9D65C',lavande='#A98BE8')
JOUES=dict(peche='#FF9C93',abricot='#FFB38A',rose='#FF6FA5',mauve='#D98AE0',miel='#F2B63C',menthe='#8ED9BC')
YEUX=dict(grands='rond',malin='chat',content='joie',fatigue='dodo')
ACC=dict(casquette='cap',casque='head',feuille='leaf',lunettes='glass',noeud='bow',cornes='horn',bonnet='bonnet');ACCT=dict(oreilles='cat',antennes='ant')
# Fond des avatars (avatars.py), un par couleur de corps, et violet des vignettes.
FONDS=dict(violet='#6B5298',corail='#BFE3D4',soleil='#F7B7C9',ciel='#FFD98A',menthe='#F2B48C',bonbon='#BFE0F5',creme='#7FA58F',pomme='#F5D6E6',lavande='#F2D9B0')
# Cadre du debout dans l'image 900 x 1080 : x, y, largeur, hauteur.
CADRE=(180,180,580,560)

def regler(s):
    s.render.threads_mode='FIXED';s.render.threads=12;s.render.image_settings.color_mode='RGBA'
def debout(col,acc,eye,talk):
    """La scène de bigA. Rend le décor et le bonhomme."""
    s=reset(int(1000*q),int(1200*q),SP,'#7A6BB0',.35,alpha=True);regler(s)
    avant=set(bpy.data.objects)
    m=mat('#5B4486',.95);box((0,7,4),(40,.1,30),m,0);box((0,0,-.75),(40,14.2,.1),m,0)
    p=mat('#E8B040',.9,bump=.6);cyl((0,0,-.35),1.55,.7,p,bev=min(.3,.7*.32),v=96)
    tube([(1.55*math.cos(a),1.55*math.sin(a),-.35) for a in[6.2832*i/60 for i in range(60)]],.035,mat('#F4EFE6',.8),cyc=True)
    random.seed(5)
    for i in range(14):sph((random.uniform(-4,4),6.6,random.uniform(1.8,5)),random.choice([.04,.06,.08]),mat('#FFE9B0',.5,emit=5))
    decor=[o for o in bpy.data.objects if o not in avant]
    e=char('Alexis',(0,0,0),1.05,.06,talk,spec=(col,acc,eye,True));perso=list(e.children)
    light((-4,-6,6),(0,0,1.5),3,620*1.15,'#FFE2BC');light((5,-4,3),(0,0,1.5),3,190*1.15,'#B9C6FF');light((3,4,6),(0,0,2),2,260*1.15,'#FF9FC4')
    cam((0,-9,1.6),(0,0,.66),72)
    return s,decor,perso
def face(col,acc,eye,talk,fond=None):
    """La scène des vignettes, cadrée assez large pour tous les accessoires."""
    s=reset(512,512,SP,'#FFFFFF',.25,alpha=True);regler(s)
    avant=set(bpy.data.objects)
    b=mat(fond or FONDS['violet'],.95);box((0,2.2,1),(12,.1,12),b,0);box((0,0,-.05),(12,8,.1),b,0)
    decor=[o for o in bpy.data.objects if o not in avant]
    e=char('Alexis',(0,0,-.32),1,0,talk,arms=False,spec=(col,acc,eye,False));perso=list(e.children)
    light((-3,-4,4),(0,0,.8),2.2,260,'#FFF1DE');light((3.5,-2,1.5),(0,0,.8),2,60,'#CFE0FF');light((1.5,2,3.5),(0,0,1),1,90)
    cam((0,-6,.85),(0,0,.8),100)
    return s,decor,perso

def voulu(nom):return FILTRE in nom
def rendre(s,nom,cadre=None,alpha=True):
    chemin=f'{OUT}/{nom}.png';os.makedirs(os.path.dirname(chemin),exist_ok=True)
    s.render.film_transparent=alpha
    if cadre:
        x,y,l,h=cadre;W,H=s.render.resolution_x,s.render.resolution_y;k=W/900
        r=s.render;r.use_border=True;r.use_crop_to_border=True
        r.border_min_x=x*k/W;r.border_max_x=(x+l)*k/W;r.border_min_y=1-(y+h)*k/H;r.border_max_y=1-y*k/H
    out(chemin)
    a=np.array(Image.open(chemin).convert('RGBA'))
    a[a[...,3]<3]=0
    Image.fromarray(a if alpha else a[...,:3]).save(chemin,optimize=True)
def calque(s,decor,perso,garder,nom,cadre=None):
    for o in decor+perso:o.is_holdout=o not in garder;o.hide_render=False
    for o in cacher:o.hide_render=True
    rendre(s,nom,cadre)
cacher=[]
def couleur(o):
    m=o.data.materials[0];b=next(n for n in m.node_tree.nodes if n.type=='BSDF_PRINCIPLED');return tuple(b.inputs['Base Color'].default_value)[:3]
egal=lambda a,b:all(abs(x-y)<1e-4 for x,y in zip(a,b))
def trier(perso,col):
    """corps (avec les pieds), bras, joues, visage, accessoire."""
    base=[o for o in perso if o.name in MARK];acc=[o for o in perso if o.name not in MARK]
    peau=[o for o in base if egal(couleur(o),hexc(col)[:3])]
    bras=[o for o in peau if o.type=='CURVE' and o.location.length<1e-6 and o.data.splines[0].points[0].co.z>.3 or o.type=='MESH' and len(o.data.vertices)<2000 and o.location.z>.3]
    joues=[o for o in base if egal(couleur(o),hexc('#FF9C93')[:3])]
    return [o for o in peau if o not in bras],bras,joues,[o for o in base if o not in peau and o not in joues],acc

def jeu(scene,dossier,cadre,bras_aussi,bouches):
    global cacher
    for n,c in CORPS.items():
        if voulu(f'{dossier}/corps-{n}'):
            s,d,p=scene(c,None,'rond',False);corps,bras,joues,vis,_=trier(p,c)
            cacher=joues+vis+bras;calque(s,d,p,corps,f'{dossier}/corps-{n}',cadre)
        if bras_aussi and voulu(f'{dossier}/bras-{n}'):
            s,d,p=scene(c,None,'rond',False);corps,bras,joues,vis,_=trier(p,c)
            assert bras;cacher=joues+vis;calque(s,d,p,bras,f'{dossier}/bras-{n}',cadre)
    for n,e in YEUX.items():
        for t in bouches:
            nom=f'{dossier}/visage-{n}-{"parle" if t else "ferme"}'
            if voulu(nom):
                s,d,p=scene('#FF7A5C',None,e,bool(t));corps,bras,joues,vis,_=trier(p,'#FF7A5C')
                cacher=joues;calque(s,d,p,vis,nom,cadre)
    for n,c in JOUES.items():
        if voulu(f'{dossier}/joues-{n}'):
            s,d,p=scene('#FF7A5C',None,'rond',False);corps,bras,joues,vis,_=trier(p,'#FF7A5C')
            for o in joues:
                b=next(x for x in o.data.materials[0].node_tree.nodes if x.type=='BSDF_PRINCIPLED');b.inputs['Base Color'].default_value=hexc(c)
            cacher=vis;calque(s,d,p,joues,f'{dossier}/joues-{n}',cadre)
    liste=[(f'accessoire-{n}',a,'#FF7A5C') for n,a in ACC.items()]+[(f'accessoire-{n}-{cn}',a,c) for n,a in ACCT.items() for cn,c in CORPS.items()]
    for fichier,a,c in liste:
        if voulu(f'{dossier}/{fichier}'):
            s,d,p=scene(c,a,'rond',False);acc=trier(p,c)[4]
            cacher=[];calque(s,d,p,acc,f'{dossier}/{fichier}',cadre)

# Décor vide avec le pouf : remplace le bigA retouché du créateur, au même format 864 x 1080.
if voulu('createur/fond') or voulu('bonhommes/debout/ombre'):
    s,d,p=debout('#FF7A5C',None,'rond',False)
    for o in p:o.hide_render=True
    rendre(s,'createur/fond',alpha=False)
    im=Image.open(f'{OUT}/createur/fond.png');marge=round((im.width-im.height*.8)/2)
    vide=np.array(im.crop((marge,0,im.width-marge,im.height)),float)
    im.crop((marge,0,im.width-marge,im.height)).save(f'{OUT}/createur/fond.png',optimize=True)
    # Ombre de contact : ce que le bonhomme, invisible à la caméra, enlève de lumière au pouf.
    for o in p:o.hide_render=False;o.visible_camera=False
    x,y,l,h=CADRE
    rendre(s,'bonhommes/debout/ombre',CADRE,alpha=False)
    avec=np.array(Image.open(f'{OUT}/bonhommes/debout/ombre.png'),float)
    k=s.render.resolution_x/900
    sans=vide[round(y*k):round(y*k)+avec.shape[0],round(x*k)-marge:round(x*k)-marge+avec.shape[1]]
    lum=lambda a:a@[.299,.587,.114]
    alpha=np.clip((1-(lum(avec)+1)/(lum(sans)+1)-.04)/.96,0,1)
    a=np.zeros(avec.shape[:2]+(4,),np.uint8);a[...,:3]=(28,14,24);a[...,3]=(alpha*255).round()
    Image.fromarray(a).save(f'{OUT}/bonhommes/debout/ombre.png',optimize=True)
# Ombre que la casquette et le bonnet portent sur le front, à poser sous eux.
for n in('casquette','bonnet'):
    if voulu(f'bonhommes/debout/ombre-{n}'):
        lu=[]
        for acc in(None,ACC[n]):
            s,d,p=debout('#FF7A5C',acc,'rond',False);corps,bras,joues,vis,coiffe=trier(p,'#FF7A5C')
            for o in coiffe:o.visible_camera=False
            cacher=joues+vis+bras;calque(s,d,p,corps+coiffe,f'bonhommes/debout/ombre-{n}',CADRE)
            lu.append(np.array(Image.open(f'{OUT}/bonhommes/debout/ombre-{n}.png'),float))
        lum=lambda a:a[...,:3]@[.299,.587,.114]
        alpha=np.clip((1-(lum(lu[1])+1)/(lum(lu[0])+1)-.04)/.96,0,1)*(lu[0][...,3]/255)
        a=np.zeros(lu[0].shape,np.uint8);a[...,:3]=(60,6,10);a[...,3]=(alpha*255).round()
        a[a[...,3]<3]=0
        Image.fromarray(a).save(f'{OUT}/bonhommes/debout/ombre-{n}.png',optimize=True)
cacher=[]
jeu(debout,'bonhommes/debout',CADRE,True,(0,1))
jeu(face,'bonhommes/debout/face',None,False,(0,))
for n,c in FONDS.items():
    if voulu(f'bonhommes/debout/face/fond-{n}'):
        s,d,p=face('#FF7A5C',None,'rond',False,fond=c)
        for o in p:o.visible_camera=False
        rendre(s,f'bonhommes/debout/face/fond-{n}',alpha=False)
