import { readFileSync, writeFileSync } from 'node:fs';
import { MeshoptSimplifier } from './package/meshopt_simplifier.module.js';
await MeshoptSimplifier.ready;

const [dir,name,count]=process.argv.slice(2);
const gltf=JSON.parse(readFileSync(`${dir}/${name}.gltf`));
const data=readFileSync(`${dir}/${name}.bin`);
const p=gltf.meshes[0].primitives[0];
function read(no, arity) {
  const item=gltf.accessors[no], view=gltf.bufferViews[item.bufferView];
  if (view.byteStride) throw Error('unexpected interleaved scan');
  const begin=(view.byteOffset??0)+(item.byteOffset??0);
  const bytes={5126:4,5125:4,5123:2}[item.componentType];
  const fn={5126:'readFloatLE',5125:'readUInt32LE',5123:'readUInt16LE'}[item.componentType];
  return Array.from({length: item.count*arity},(_,i)=>data[fn](begin+i*bytes));
}
const flat=read(p.attributes.POSITION,3);
const keys=new Map(), points=[], welded=[];
for(let i=0;i<flat.length;i+=3) {
  const point=flat.slice(i,i+3);
  const key=point.map(v=>Math.round(v*1e5)).join(',');
  if(!keys.has(key)){keys.set(key,points.length/3); points.push(...point);}
  welded.push(keys.get(key));
}
const full=read(p.indices,1).map(i=>welded[i]);
const triangles=[];
for(let i=0;i<full.length;i+=3) {
  const [a,b,c]=full.slice(i,i+3);
  if(a!==b && a!==c && b!==c) triangles.push(a,b,c);
}
const [reduced,error]=MeshoptSimplifier.simplify(Uint32Array.from(triangles),
  Float32Array.from(points),3,Number(count)*3,.025,['Prune']);
const reindex=new Map(), compact=[];
const idx=Array.from(reduced,k=>{
  if(!reindex.has(k)){ reindex.set(k,compact.length); compact.push(points.slice(k*3,k*3+3)); }
  return reindex.get(k);
});
const lo=[Infinity,Infinity,Infinity], hi=[-Infinity,-Infinity,-Infinity];
for(const p of compact) for(let j=0;j<3;j++){lo[j]=Math.min(lo[j],p[j]);hi[j]=Math.max(hi[j],p[j]);}
const dims=lo.map((v,j)=>hi[j]-v);
const offset=lo.map((v,j)=>j===1?v:(v+hi[j])/2);
const verts=compact.map(v=>v.map((a,j)=>+((a-offset[j])/dims[j]).toFixed(7)));
const faces=[];
const edges=new Map();
for(let i=0;i<idx.length;i+=3) {
  const [a,b,c]=idx.slice(i,i+3);
  faces.push([a,b,c]);
  for(const [u,v] of [[a,b],[b,c],[c,a]]) {
    const key=[Math.min(u,v),Math.max(u,v)].join(',');
    if(!edges.has(key)) edges.set(key,[]);
    edges.get(key).push([u,v]);
  }
}
const boundary=[...edges.values()].filter(e=>e.length===1).flat(1);
if([...edges.values()].some(e=>e.length>2)) throw Error('non-manifold scan');
const next=new Map(boundary);
if(next.size!==boundary.length) throw Error('branching boundary');
let seals=0;
while(next.size) {
  const start=next.keys().next().value, loop=[];
  let at=start;
  do {
    if(!next.has(at)) throw Error('open boundary chain');
    loop.push(at);
    const after=next.get(at);next.delete(at);at=after;
  } while(at!==start);
  const c=[0,0,0];
  for(const k of loop) for(let a=0;a<3;a++) c[a]+=verts[k][a]/loop.length;
  c[1]-=.028;
  const centre=verts.length;verts.push(c.map(x=>+x.toFixed(7)));
  for(let i=0;i<loop.length;i++) faces.push([loop[(i+1)%loop.length],loop[i],centre]);
  seals++;
}
console.log(name, {points:verts.length, triangles:faces.length, error, dims, seals, boundary:boundary.length});
writeFileSync(`${dir}/${name}-reduced.json`,JSON.stringify({points:verts,triangles:faces})+'\n');
