"""Build a stand-in GLB (same layout and data format as the Blender export) for testing the viewer without Blender."""
# Builds a test GLB in the same shape Blender will export (Y-up, node TRS, COLOR_0)
import json, struct, math, numpy as np, time
import sys, os
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'scene'))
from layout import *
BUILD = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'build')
os.makedirs(BUILD, exist_ok=True)

C = np.array([[1,0,0],[0,0,1],[0,-1,0]], float)  # blender -> three
def euler_xyz(rx,ry,rz):
    cx,sx,cy,sy,cz,sz = math.cos(rx),math.sin(rx),math.cos(ry),math.sin(ry),math.cos(rz),math.sin(rz)
    Rx=np.array([[1,0,0],[0,cx,-sx],[0,sx,cx]]); Ry=np.array([[cy,0,sy],[0,1,0],[-sy,0,cy]]); Rz=np.array([[cz,-sz,0],[sz,cz,0],[0,0,1]])
    return Rz@Ry@Rx
def quat(M):
    t=np.trace(M)
    if t>0: s=math.sqrt(t+1)*2; w=s/4; x=(M[2,1]-M[1,2])/s; y=(M[0,2]-M[2,0])/s; z=(M[1,0]-M[0,1])/s
    else:
        i=int(np.argmax(np.diag(M)))
        if i==0: s=math.sqrt(1+M[0,0]-M[1,1]-M[2,2])*2; w=(M[2,1]-M[1,2])/s; x=s/4; y=(M[0,1]+M[1,0])/s; z=(M[0,2]+M[2,0])/s
        elif i==1: s=math.sqrt(1+M[1,1]-M[0,0]-M[2,2])*2; w=(M[0,2]-M[2,0])/s; x=(M[0,1]+M[1,0])/s; y=s/4; z=(M[1,2]+M[2,1])/s
        else: s=math.sqrt(1+M[2,2]-M[0,0]-M[1,1])*2; w=(M[1,0]-M[0,1])/s; x=(M[0,2]+M[2,0])/s; y=(M[1,2]+M[2,1])/s; z=s/4
    return [x,y,z,w]

def tri(faces):
    out=[]
    for f in faces:
        for k in range(1,len(f)-1): out.append((f[0],f[k],f[k+1]))
    return out
def normals(V,T):
    n=np.zeros_like(V); 
    for a,b,c in T:
        fn=np.cross(V[b]-V[a],V[c]-V[a]); n[a]+=fn;n[b]+=fn;n[c]+=fn
    n/=np.maximum(np.linalg.norm(n,axis=1,keepdims=True),1e-9); return n

bin_=bytearray(); views=[]; accs=[]; meshes=[]; nodes=[]
def add(arr, target, comp, typ, minmax=False):
    while len(bin_)%4: bin_.append(0)
    off=len(bin_); b=arr.tobytes(); bin_.extend(b)
    views.append(dict(buffer=0,byteOffset=off,byteLength=len(b),target=target))
    a=dict(bufferView=len(views)-1,componentType=comp,count=len(arr),type=typ)
    if minmax: a['min']=arr.min(0).tolist(); a['max']=arr.max(0).tolist()
    accs.append(a); return len(accs)-1
def mesh(name, V, faces, cols, loc=(0,0,0), rot=(0,0,0)):
    V=np.array(V,float)@C.T; T=np.array(tri(faces),np.uint32)
    # flat per-face verts for boxes would be nicer, fine for test
    N=normals(V,T)
    cols=np.array(cols,np.float32); cols=np.hstack([cols,np.ones((len(cols),1),np.float32)]); cols=np.round(np.clip(cols,0,1)*65535).astype(np.uint16)
    p=add(V.astype(np.float32),34962,5126,'VEC3',True); n=add(N.astype(np.float32),34962,5126,'VEC3')
    c=add(cols,34962,5123,'VEC4'); accs[c]['normalized']=True; i=add(T.reshape(-1).astype(np.uint16),34963,5123,'SCALAR')
    meshes.append(dict(name=name,primitives=[dict(attributes=dict(POSITION=p,NORMAL=n,COLOR_0=c),indices=i)]))
    R=C@euler_xyz(*rot)@C.T
    nodes.append(dict(name=name,mesh=len(meshes)-1,translation=(C@np.array(loc)).tolist(),rotation=quat(R)))

t=time.time()
V,F,COL=terrain(); mesh("Terrain",V,F,COL)
P=layout(); 
for p in P:
    if p['type']=='box': v,f=box_mesh(*p['dims'])
    else: v,f,_=drum_mesh(*p['dims'])
    mesh(p['name'],v,f,[(1,1,1)]*len(v),p['loc'],p['rot'])
gl=dict(asset=dict(version="2.0"),scene=0,scenes=[dict(name="StormRuins",nodes=list(range(len(nodes))))],nodes=nodes,meshes=meshes,accessors=accs,bufferViews=views,buffers=[dict(byteLength=len(bin_))])
js=json.dumps(gl).encode(); js+=b' '*((4-len(js)%4)%4)
while len(bin_)%4: bin_.append(0)
out=struct.pack('<III',0x46546C67,2,12+8+len(js)+8+len(bin_))+struct.pack('<II',len(js),0x4E4F534A)+js+struct.pack('<II',len(bin_),0x004E4942)+bin_
open(os.path.join(BUILD, 'test.glb'),'wb').write(out)
from collections import Counter
print("pieces",len(P),Counter(p['name'].split('_')[0] for p in P),"glb MB",round(len(out)/1e6,2),"t",round(time.time()-t,1))
print("hill spawn h", round(height(0,48),1), round(height(-8,48),1), "wall", [p for p in P if p['name']=='Static_WallBase'][0]['loc'])
