import { MAT } from './geometry';

// The full-screen triangle shares the program so both passes use identical tone mapping.
export const vertexShader = `#version 300 es
precision highp float;
layout(location=0) in vec3 position;
layout(location=1) in vec3 normal;
layout(location=2) in vec2 uv;
layout(location=3) in float material;
uniform mat3 rotation;
uniform vec3 focus;
uniform vec2 scale;
uniform float pixel;
uniform float elapsed;
uniform bool stage;
out vec3 point;
out vec3 eye;
out vec3 surface;
out vec2 coord;
flat out int kind;

// Select the turntable or guitar pass using the shared stage uniform.
void main() {
  if (stage) {
    // Cover the viewport with one oversized triangle to avoid a diagonal seam.
    vec2 corner = vec2(gl_VertexID == 1 ? 3. : -1., gl_VertexID == 2 ? 3. : -1.);
    gl_Position = vec4(corner, .99, 1.);
    return;
  }
  kind = int(material);
  point = position;
  coord = uv;
  if (kind == ${MAT.wire}) {
    // Slow the apparent frequency to resolve the fundamental and its first overtone at display rate.
    float t = max(0., elapsed - uv.y*.036);
    float phase = t*(42.+uv.y*7.);
    float envelope = exp(-2.35*t)*sin(3.141593*uv.x);
    point.x += .054*envelope*(sin(phase)+.38*cos(3.141593*uv.x)*sin(phase*2.));
    point.z += .019*envelope*sin(phase*.97);
    point.xz += normal.xz*max(0., pixel*.46-.005);
  }
  surface = rotation*normal;
  eye = rotation*(point-focus);
  gl_Position = vec4(eye.xy*scale, -eye.z/14., 1.-eye.z/24.);
}
`;

// Material colours arrive in sRGB. Compute all reflections and diffuse irradiance in linear light.
export const fragmentShader = `#version 300 es
precision highp float;
in vec3 point;
in vec3 eye;
in vec3 surface;
in vec2 coord;
flat in int kind;
out vec4 frag;
uniform vec3 body;
uniform vec3 edge;
uniform vec3 neck;
uniform vec3 board;
uniform vec3 guard;
uniform vec3 hardware;
uniform vec3 finish;
uniform int grain;
// How far the model was moved, and whether it is a guitar with its neck and saddle in the usual places.
uniform vec3 moved;
uniform float usual;
uniform bool stage;
uniform vec4 platter;
uniform float elapsed;
// Normalise the diffuse and microfacet distributions over the hemisphere.
const float PI = 3.14159265;

// Object-space noise stays locked to the timber as the player rotates it.
float hash(vec3 p) {
  p = fract(p * vec3(.1031,.1030,.0973));
  p += dot(p, p.yxz + 33.33);
  return fract((p.x + p.y)*p.z);
}
// Smooth neighbouring samples to avoid a visible grid in the grain.
float noise(vec3 p) {
  vec3 i=floor(p), f=fract(p);
  f=f*f*(3.-2.*f);
  return mix(mix(mix(hash(i),hash(i+vec3(1,0,0)),f.x),
                 mix(hash(i+vec3(0,1,0)),hash(i+vec3(1,1,0)),f.x),f.y),
             mix(mix(hash(i+vec3(0,0,1)),hash(i+vec3(1,0,1)),f.x),
                 mix(hash(i+vec3(0,1,1)),hash(i+vec3(1)),f.x),f.y), f.z);
}
// Vary fibre spacing, curl and pores by wood species.
float timber(vec3 p, int style, vec3 v) {
  float drift = noise(p*vec3(4.,1.6,7.));
  float fibres = noise(vec3(p.x*168.+drift*5.,p.y*4.,p.z*98.));
  if (style == 0) {
    // Bookmatched flame maple curls change direction at the centre seam.
    float fold = noise(vec3(abs(p.x)*2.8,p.y*8.,p.z*5.));
    float curl = sin(42.*p.y + fold*3.6 + 3.4*abs(p.x) + 2.*v.x*sign(p.x));
    return .86+.12*curl+.18*fibres+.055*sin(93.*p.y+drift*9.)-.09*fold;
  }
  if (style == 1) return .91+.09*fibres+.05*sin(194.*p.x+drift*2.);
  if (style == 2) return .89+.17*fibres-.18*pow(noise(p*vec3(199.,48.,142.)),6.);
  if (style == 3) return .88+.12*fibres+.11*sin(31.*p.x+8.*drift);
  if (style == 6) return .63+.52*fibres+.19*drift;
  return 1.;
}

// GGX microfacet distribution, Smith masking and Schlick Fresnel for a dielectric or conductor.
float distribution(float nh, float a) {
  float d=nh*nh*(a*a-1.)+1.;
  return a*a/max(.000001, PI*d*d);
}
// Attenuate grazing reflections where adjacent microfacets hide the light.
float visibility(float n, float k) { return n/(n*(1.-k)+k); }
// Integrate a studio light with a thin clear layer over the base material.
vec3 light(vec3 n, vec3 v, vec3 l, vec3 radiance, vec3 albedo, float metal, float rough, float coat) {
  vec3 h=normalize(v+l);
  float nl=max(dot(n,l),0.), nv=max(dot(n,v),.001), nh=max(dot(n,h),0.);
  float k=(rough+1.)*(rough+1.)*.125;
  float f=pow(1.-clamp(dot(v,h),0.,1.),5.);
  vec3 fresnel=mix(mix(vec3(.044),albedo,metal),vec3(1.),f);
  vec3 diffuse=(1.-fresnel)*(1.-metal)*albedo/PI;
  vec3 spec=distribution(nh,rough*rough)*visibility(nv,k)*visibility(nl,k)*fresnel/max(4.*nl*nv,.001);
  float gloss=coat*distribution(nh,.063)*(.04+.96*f)*.22;
  return (diffuse + spec + gloss)*radiance*nl;
}

// Roll off the amber practicals before encoding for the canvas.
vec3 film(vec3 x) {
  return pow(clamp((x*(2.51*x+.03))/(x*(2.43*x+.59)+.14),0.,1.),vec3(1./2.2));
}

// An elliptical machined deck, contact occlusion, and a reflected pool of the selected finish.
vec4 turntable() {
  vec2 q=(gl_FragCoord.xy-platter.xy)/platter.zw;
  float r=length(q), lower=length(q+vec2(0.,.23));
  float aa=max(fwidth(r),.001);
  if (min(r,lower)>1.+aa) discard;
  // Combine circular brush marks with the reflection of a narrow softbox.
  float brushed=.88+.065*sin(360.*r)+.1*hash(vec3(floor(gl_FragCoord.xy),1.));
  float glint=pow(max(0.,cos(atan(q.y,q.x)*3.+.7)),12.);
  vec3 floorLight=mix(vec3(.038,.043,.044),vec3(.154,.13,.093),glint*.49)*brushed;
  floorLight+=pow(body,vec3(2.2))*.34*exp(-dot(q*vec2(3.8,1.7),q*vec2(3.8,1.7)));
  floorLight*=1.-.85*exp(-dot(q*vec2(2.9,4.),q*vec2(2.9,4.)));
  // Outline the two machined edges separately from the recessed deck.
  float ring=1.-smoothstep(.002,.007+aa,abs(r-.93));
  floorLight+=vec3(.67,.39,.14)*ring*(.34+glint);
  vec3 wall=vec3(.016,.019,.02)+vec3(.092,.077,.049)*glint;
  wall+=vec3(.075,.059,.04)*(1.-smoothstep(.0,.032+aa,abs(lower-.974)));
  vec3 color=mix(floorLight,wall,smoothstep(1.-aa,1.+aa,r));
  return vec4(film(color),1.-smoothstep(1.-aa,1.+aa,min(r,lower)));
}

// Select the turntable or guitar pass using the shared stage uniform.
void main() {
  if (stage) { frag=turntable(); return; }
  // Evaluate surface and viewing directions in camera space.
  vec3 n=normalize(surface), v=normalize(vec3(0.,0.,24.)-eye);
  vec3 base=vec3(.93,.84,.66);
  float metal=0., rough=.4, coat=.12;
  if (kind==${MAT.lacquer} || kind==${MAT.side} || kind==${MAT.back}) {
    // A narrow dark waist and wider lower bout give the sprayed edge a guitar-shaped falloff.
    vec3 spot=point-moved;
    float radius=length(vec2(spot.x/(1.52-.38*exp(-pow(abs(spot.y-.25)*2.,2.))),spot.y/2.13));
    float burst=smoothstep(.34,1.04,radius);
    if (kind==${MAT.side}) burst=.97;
    if (kind==${MAT.back}) burst=.76;
    base=mix(body,edge,burst)*timber(point,grain,v);
    // Longer contact shadows under the neck and the bridge recess soften the join to the top.
    vec2 neckGap=max(abs(point.xy-vec2(.02,1.91))-vec2(.304,1.00),vec2(0.));
    vec2 saddleGap=max(abs(point.xy-vec2(.024,-.814))-vec2(.418,.074),vec2(0.));
    base*=1.-usual*(.45*exp(-length(neckGap)*17.)+.42*exp(-length(saddleGap)*19.));
    metal=finish.x; rough=finish.y; coat=finish.z;
    if (grain==4) base+=.075*pow(hash(floor(point*440.)),6.);
  } else if (kind==${MAT.neck}) {
    base=neck*timber(point,3,v); coat=.44;
  } else if (kind==${MAT.board}) {
    base=board*timber(point,6,v); rough=.56;
  } else if (kind==${MAT.guard}) {
    base=guard; coat=.51;
  } else if (kind==${MAT.metal} || kind==${MAT.brass} || kind==${MAT.wire}) {
    base=kind==${MAT.brass} ? vec3(.94,.68,.33) : hardware;
    if (kind==${MAT.wire}) base=vec3(.84,.81,.75);
    metal=.94; rough=.232+.055*hash(floor(point*vec3(33.,1900.,900.)));
  } else if (kind==${MAT.dark}) {
    base=vec3(.088,.08,.075); rough=.34;
  } else if (kind==${MAT.pearl}) {
    base=vec3(.97,.95,.86)*(.81+.24*noise(point*46.)); coat=.54;
  } else if (kind==${MAT.recess}) {
    frag=vec4(.044,.032,.023,1.); return;
  } else if (kind==${MAT.dial}) {
    base=vec3(.58,.29,.085); coat=.83;
  }
  base=pow(max(base,vec3(.001)),vec3(2.2));
  // Mix warm floor bounce with a cooler ceiling before applying direct light.
  vec3 sky=mix(vec3(.16,.115,.081),vec3(.34,.405,.46),n.y*.5+.5);
  vec3 color=base*sky*(1.-metal*.74);
  color+=light(n,v,normalize(vec3(-.63,1.,.97)),vec3(3.54,2.68,1.96),base,metal,rough,coat);
  color+=light(n,v,normalize(vec3(.95,.27,.57)),vec3(.83,1.14,1.54),base,metal,rough,coat);
  color+=light(n,v,normalize(vec3(-1.,.18,-.67)),vec3(4.5,2.41,.71),base,metal,rough,coat);
  // Long softbox reflections describe the carve even between the three direct lights.
  vec3 r=reflect(-v,n);
  float strip=exp(-pow(abs(r.x+.68)*11.,2.))*.88+exp(-pow(abs(r.x-.74)*19.,2.));
  float ceiling=smoothstep(.42,.6,r.y)*(1.-smoothstep(.64,.92,r.y));
  vec3 room=vec3(.15,.18,.2)+vec3(1.,.89,.71)*(strip+.84*ceiling);
  room+=vec3(.7,.41,.16)*pow(max(0.,1.-abs(dot(v,n))),3.);
  // Reflected studio flags alternate with the narrow light panels in the brushed hardware.
  float band=r.y+.27*r.x+.09*point.y;
  float flag=smoothstep(-.06,.045,band)*(1.-smoothstep(.12,.21,band));
  room*=1.-.86*flag;
  room+=vec3(.81,.91,1.)*exp(-pow(abs(band+.18)*14.,2.));
  color+=room*(metal*base+.058*coat);
  if (kind==${MAT.metal} || kind==${MAT.brass}) color*=.63+.12*sin(17.*point.y+4.*r.y);
  if (kind==${MAT.wire}) {
    color+=vec3(.28,.244,.19)*(.64+1.85*exp(-2.3*elapsed)*abs(sin(45.*elapsed+coord.y)));
  }
  frag=vec4(film(color),1.);
}
`;
