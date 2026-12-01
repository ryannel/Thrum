import fs from 'node:fs/promises';

const shader = [
  'crates/thrum-render/src/contribution/views/record.wgsl',
  'crates/thrum-water/src/optics/mirror/projection.wgsl',
  'crates/thrum-water/src/optics/mirror/sharp.wgsl',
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
      const backing=[record[70],record[71]];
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
      const module=device.createShaderModule({code:${JSON.stringify(source)}});
      const pipeline=entryPoint=>device.createComputePipeline({layout:'auto',compute:{module,entryPoint}});
      const data=(floats,usage)=>{
        const buffer=device.createBuffer({size:floats.byteLength,usage,mappedAtCreation:true});
        new Float32Array(buffer.getMappedRange()).set(floats);
        buffer.unmap();return buffer;
      };
      const input=data(record,GPUBufferUsage.UNIFORM);
      const positions=data(new Float32Array(cases.flatMap(c=>[...c.water,1])),GPUBufferUsage.STORAGE);
      const bytes=cases.length*24;
      const texels=device.createBuffer({size:bytes,usage:GPUBufferUsage.STORAGE|GPUBufferUsage.COPY_SRC});
      const readback=device.createBuffer({size:bytes,usage:GPUBufferUsage.MAP_READ|GPUBufferUsage.COPY_DST});
      const bankCase=device.createBuffer({size:4,usage:GPUBufferUsage.STORAGE});
      const image=label=>device.createTexture({label,size:[...backing,2],format:'rgba16float',
        usage:GPUTextureUsage.STORAGE_BINDING|GPUTextureUsage.TEXTURE_BINDING});
      const textures=[image('address-coded mirror colour'),image('shallow bank test depth')];
      const [colour,depth]=textures.map(texture=>texture.createView({dimension:'2d-array'}));
      const sampler=device.createSampler({minFilter:'linear',magFilter:'linear'});
      const resources=[{buffer:input},{buffer:positions},{buffer:texels},colour,depth,sampler,{buffer:bankCase},colour,depth];
      const encoder=device.createCommandEncoder();
      for(const [entry,bindings,workgroups] of [
        ['seed',[7,8],[...backing.map(extent=>Math.ceil(extent/8)),2]],
        ['place_bank',[0,1,6,7,8],[1]],
        ['project',[0,1,2,3,4,5,6],[Math.ceil(cases.length/32)]],
      ]){
        const compute=pipeline(entry);
        const group=device.createBindGroup({layout:compute.getBindGroupLayout(0),entries:
          bindings.map(binding=>({binding,resource:resources[binding]}))});
        const pass=encoder.beginComputePass();
        pass.setPipeline(compute);pass.setBindGroup(0,group);
        pass.dispatchWorkgroups(...workgroups);pass.end();
      }
      encoder.copyBufferToBuffer(texels,0,readback,0,bytes);
      device.queue.submit([encoder.finish()]);
      await readback.mapAsync(GPUMapMode.READ);
      const mapped=readback.getMappedRange();
      const integers=Array.from(new Int32Array(mapped));
      const floats=Array.from(new Float32Array(mapped));
      readback.unmap();
      [input,positions,texels,readback,bankCase,...textures].forEach(resource=>resource.destroy());
      const colourCoordinate=(pixel,axis)=>{
        const center=Math.max(0.5,Math.min(pixel,size[axis]-0.5))-0.5;
        const low=Math.floor(center)%8;
        return low+(center-Math.floor(center))*((low+1)%8-low);
      };
      return {eye,size,cases:cases.map(({expected,unjittered,location},i)=>({
        expected,unjittered,actual:integers.slice(6*i,6*i+2),
        expectedColourAddress:location.map(colourCoordinate),
        colourAddress:floats.slice(6*i+2,6*i+4),
        bank:floats[6*i+4]>=0?floats.slice(6*i+4,6*i+6):null,
      }))};
    };
  `;
};
