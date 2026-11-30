import fs from 'node:fs/promises';

const shader = [
  'crates/thrum-render/src/contribution/views/record.wgsl',
  'crates/thrum-water/src/optics/mirror/projection.wgsl',
  'examples/water/tests/fixtures/mirror_projection.wgsl',
];

export const mirrorWitness = async () => {
  const source = (await Promise.all(shader.map(file => fs.readFile(file,'utf8')))).join('\n');
  return `
    globalThis.__mirrorRecords=new Map();
    globalThis.__mirrorFilters=0;
    const writeMirrorRecord=GPUQueue.prototype.writeBuffer;
    GPUQueue.prototype.writeBuffer=function(buffer,offset,data,start=0,size){
      if(buffer.label==='secondary view record'&&offset===0){
        const scale=data.BYTES_PER_ELEMENT??1;
        const begin=(data.byteOffset??0)+start*scale;
        const end=size===undefined?(data.byteOffset??0)+data.byteLength:begin+size*scale;
        __mirrorRecords.set(buffer,new Float32Array((data.buffer??data).slice(begin,end)));
      }
      return writeMirrorRecord.apply(this,arguments);
    };
    const setMirrorPipeline=GPUComputePassEncoder.prototype.setPipeline;
    GPUComputePassEncoder.prototype.setPipeline=function(pipeline){
      if(pipeline.label==='copy_mirror')__mirrorFilters++;
      return setMirrorPipeline.call(this,pipeline);
    };
    globalThis.__probeMirror=async(level,cameraHeight)=>{
      const record=[...__mirrorRecords.values()].find(record=>Math.abs(record[65]-(level-cameraHeight))<0.015);
      if(!record)throw Error('missing submitted mirror record at level '+level);
      const size=[record[68],record[69]];
      const eye=Array.from(record.slice(64,67));
      const project=(point,matrix)=>{
        const lanes=[...point,1];
        const at=row=>lanes.reduce((sum,value,lane)=>sum+matrix[lane*4+row]*value,0);
        const w=at(3);
        return [(0.5+0.5*at(0)/w)*size[0],(0.5-0.5*at(1)/w)*size[1]];
      };
      const scenery=[];
      for(const landmark of [[198,13,-18.95],[203,18,-22],[202,32,-62]]){
        for(let i=0;i<32;i++)scenery.push([landmark[0]+i*0.015,landmark[1],landmark[2]]);
      }
      const cases=scenery.map(point=>{
        const fraction=(level-eye[1])/(point[1]-eye[1]);
        const water=point.map((value,i)=>eye[i]+fraction*(value-eye[i]));
        const location=project(point,record);
        return {water,location,expected:location.map(Math.floor),
          unjittered:project(point,record.subarray(32)).map(Math.floor)};
      }).filter(({location})=>location.every((value,i)=>value>=0&&value<size[i]&&Math.abs(value-Math.round(value))>0.004));
      if(cases.length<3)throw Error('too few projected landmarks');
      if(cases.every(c=>c.expected.every((value,i)=>value===c.unjittered[i])))throw Error('jitter negative control did not move any texels');
      const device=__devices.at(-1);
      const pipeline=device.createComputePipeline({layout:'auto',compute:{
        module:device.createShaderModule({code:${JSON.stringify(source)}}),entryPoint:'project',
      }});
      const data=(floats,usage)=>{
        const buffer=device.createBuffer({size:floats.byteLength,usage,mappedAtCreation:true});
        new Float32Array(buffer.getMappedRange()).set(floats);
        buffer.unmap();return buffer;
      };
      const input=data(record,GPUBufferUsage.UNIFORM);
      const positions=data(new Float32Array(cases.flatMap(c=>[...c.water,1])),GPUBufferUsage.STORAGE);
      const bytes=cases.length*8;
      const texels=device.createBuffer({size:bytes,usage:GPUBufferUsage.STORAGE|GPUBufferUsage.COPY_SRC});
      const readback=device.createBuffer({size:bytes,usage:GPUBufferUsage.MAP_READ|GPUBufferUsage.COPY_DST});
      const group=device.createBindGroup({layout:pipeline.getBindGroupLayout(0),entries:
        [input,positions,texels].map((buffer,binding)=>({binding,resource:{buffer}}))});
      const encoder=device.createCommandEncoder();
      const pass=encoder.beginComputePass();
      pass.setPipeline(pipeline);pass.setBindGroup(0,group);
      pass.dispatchWorkgroups(Math.ceil(cases.length/32));pass.end();
      encoder.copyBufferToBuffer(texels,0,readback,0,bytes);
      device.queue.submit([encoder.finish()]);
      await readback.mapAsync(GPUMapMode.READ);
      const values=Array.from(new Int32Array(readback.getMappedRange()));
      readback.unmap();
      [input,positions,texels,readback].forEach(buffer=>buffer.destroy());
      return {eye,size,cases:cases.map(({expected,unjittered},i)=>({
        expected,unjittered,actual:values.slice(2*i,2*i+2),
      }))};
    };
  `;
};
