struct Sortie {
 @builtin(position) pos: vec4f,
 @location(0) uv: vec2f,
 @location(1) rgb: vec3f,
 @location(2) mat: f32,
}
@vertex fn vs(@builtin(vertex_index) i:u32,@location(0) rect:vec4f,@location(1) teinte:vec4f)->Sortie {
 let p=array(vec2f(-1,-1),vec2f(1,-1),vec2f(-1,1),vec2f(-1,1),vec2f(1,-1),vec2f(1,1))[i];
 return Sortie(vec4f((rect.xy+p*rect.zw)/vec2f(640,-300)+vec2f(-1,1),0,1),p,pow(teinte.xyz,vec3f(2.2)),teinte.w);
}
@fragment fn fs(v:Sortie)->@location(0) vec4f {
 let p=v.uv;
 let r=dot(p,p);
 if v.mat==7 {
    if abs(p.x)>(p.y+1.)*.5 {discard;}
    return vec4f(v.rgb*(1.-.22*p.x),1);
 }
 if v.mat==8 {
    if abs(p.x)>(p.y+1.)*.55 || r>1. {discard;}
    return vec4f(v.rgb+vec3f(.12,.06,.02)*p.y,1);
 }
 if v.mat==6 {
 let a=atan2(p.x,-p.y);
 if sqrt(r)>.72+.23*cos(5.*a){discard;}
 }
 let grain=fract(52.982*fract(dot(floor(v.pos.xy),vec2f(.06711,.00584))));
 if v.mat<0 {return vec4f(v.rgb*(1.-.14*p.y),1);}
 if v.mat==2 {
 if pow(abs(p.x),6.)+pow(abs(p.y),6.)>1.{discard;}
 return vec4f(v.rgb*(1.-.2*p.y-.32*pow(abs(p.y),8.)+.23*exp(-120.*pow(abs(p.y+.78),2.))),1);
 }
 if r>1.+select(0.,(grain-.5)*.11,v.mat==3){discard;}
 if v.mat==4 && r>.87 {return vec4f(.13,.06,.22,1);}
 let n=vec3f(p,sqrt(max(0.,1.-r)));
 let l=max(0.,dot(n,vec3f(-.39,-.74,.54)));
 var c=v.rgb*(.64+.53*l)+vec3f(.22,.15,.3)*pow(1.-n.z,3.)+.55*pow(max(0.,dot(n,normalize(vec3f(-.26,-.46,.86)))),55.);
 if v.mat==3 {c*=.79+.41*grain;}
 if v.mat==5 {c*=.91+.1*sin(92.*p.y+2.*sin(p.x*45.));}
 return vec4f(c,1);
}
